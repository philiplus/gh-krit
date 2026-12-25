package io.github.philiplus.ghkrit

import android.app.Application
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.mutableStateSetOf
import androidx.compose.runtime.setValue
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import io.github.philiplus.ghkrit.engine.Applied
import io.github.philiplus.ghkrit.engine.BrowserSignIn
import io.github.philiplus.ghkrit.engine.Critique
import io.github.philiplus.ghkrit.engine.FileEdit
import io.github.philiplus.ghkrit.engine.Fix
import io.github.philiplus.ghkrit.engine.GitHubAccess
import io.github.philiplus.ghkrit.engine.KritException
import io.github.philiplus.ghkrit.engine.Repository
import io.github.philiplus.ghkrit.engine.SettingFix
import io.github.philiplus.ghkrit.engine.installUrl
import io.github.philiplus.ghkrit.engine.revokeUrl
import io.github.philiplus.ghkrit.engine.signOut
import io.github.philiplus.ghkrit.engine.signedIn
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/** One finished critique and what it was made from. */
class Loaded(val repo: Repository, val critique: Critique, val fixes: List<Fix>, val canSendFiles: Boolean)

sealed interface Shown {
    data object Nothing : Shown
    data object Reading : Shown
    class Failed(val message: String) : Shown
    class Ready(val data: Loaded) : Shown
}

/** A line at the bottom of the screen, with a page to open if there is one. */
class Message(val text: String, val url: String? = null)

/** The chosen file fixes and what they would do. */
class Review(val fixes: List<Fix>, val edits: List<FileEdit>)

/** What the screens show. It outlives rotation, and does everything slow off the UI thread. */
class AppModel(app: Application) : AndroidViewModel(app) {
    private val store = KeystoreStore(app)

    var access by mutableStateOf<GitHubAccess?>(null)
        private set
    /** False until we know whether someone is signed in. */
    var ready by mutableStateOf(false)
        private set
    var signIn by mutableStateOf<BrowserSignIn?>(null)
        private set
    var shown by mutableStateOf<Shown>(Shown.Nothing)
        private set
    /** An archetype's id; none means detect it. */
    var kind by mutableStateOf<String?>(null)
        private set
    var review by mutableStateOf<Review?>(null)
        private set
    var applying by mutableStateOf(false)
        private set
    val chosen = mutableStateSetOf<String>()
    /** Settings changed since the repository was read. */
    val changed = mutableStateSetOf<String>()
    val messages = Channel<Message>(Channel.UNLIMITED)
    private var reading: Job? = null

    init {
        viewModelScope.launch {
            access = attempt { signedIn(store) }
            ready = true
        }
    }

    /** Runs engine work in the background; a failure becomes a message and null. */
    private suspend fun <T> attempt(work: () -> T): T? = try {
        withContext(Dispatchers.IO) { work() }
    } catch (e: Exception) {
        if (e is CancellationException) throw e
        say(e.text())
        null
    }

    private fun Exception.text() = when (this) {
        is KritException.Network -> "Can't reach GitHub. Check your connection and try again."
        is KritException -> message.orEmpty()
        else -> "The engine stopped unexpectedly."
    }

    fun say(text: String, url: String? = null) {
        messages.trySend(Message(text, url))
    }

    fun startSignIn() {
        viewModelScope.launch {
            val s = attempt { BrowserSignIn.start() } ?: return@launch
            signIn = s
            try {
                val a = withContext(Dispatchers.IO) { s.wait(store) }
                access = a
                say("Signed in as ${a.login()}. Choose the repos gh-krit may change.", installUrl())
            } catch (e: KritException) {
                // Null once the user closed it, which needs no message.
                if (signIn === s) say(e.text())
            }
            if (signIn === s) signIn = null
        }
    }

    fun cancelSignIn() {
        signIn?.cancel()
        signIn = null
    }

    fun signOut() {
        viewModelScope.launch {
            attempt { signOut(store) } ?: return@launch
            reading?.cancel()
            access = null
            shown = Shown.Nothing
            say("Signed out on this phone", revokeUrl())
        }
    }

    fun read(target: String) {
        val access = access ?: return
        // A newer request replaces this one, so an old answer can't.
        reading?.cancel()
        shown = Shown.Reading
        val kind = kind
        reading = viewModelScope.launch {
            shown = try {
                val data = withContext(Dispatchers.IO) {
                    judge(Repository.openOnGithub(target.trim(), access), kind)
                }
                chosen.clear()
                changed.clear()
                Shown.Ready(data)
            } catch (e: KritException) {
                Shown.Failed(e.text())
            }
            // The kind may have been changed while this was reading.
            if (kind != this@AppModel.kind) weigh(this@AppModel.kind)
        }
    }

    private fun judge(repo: Repository, kind: String?): Loaded {
        val critique = repo.critique(kind)
        return Loaded(repo, critique, repo.fixes(critique), repo.canSendFiles())
    }

    /** Scores what was already read with other weights. */
    fun weigh(kind: String?) {
        this.kind = kind
        val old = (shown as? Shown.Ready)?.data ?: return
        viewModelScope.launch {
            val new = attempt { judge(old.repo, kind) } ?: return@launch
            if ((shown as? Shown.Ready)?.data === old) shown = Shown.Ready(new)
        }
    }

    fun openReview(data: Loaded) {
        val fixes = data.fixes.filter { it.id in chosen }
        viewModelScope.launch { review = attempt { data.repo.preview(fixes) }?.let { Review(fixes, it) } }
    }

    fun closeReview() {
        if (!applying) review = null
    }

    fun applyFiles(data: Loaded, fixes: List<Fix>) {
        if (applying) return
        applying = true
        viewModelScope.launch {
            val done = attempt { data.repo.applyFiles(fixes) }
            applying = false
            if (done is Applied.PullRequest) {
                review = null
                chosen.clear()
                say("Pull request opened", done.url)
            }
        }
    }

    fun applySetting(data: Loaded, fix: Fix, setting: SettingFix, value: String) {
        if (applying) return
        applying = true
        viewModelScope.launch {
            val done = attempt { data.repo.applySetting(setting, value) }
            applying = false
            if (done != null) {
                changed += fix.id
                say("Changed on GitHub")
            }
        }
    }

    override fun onCleared() {
        signIn?.cancel()
    }
}
