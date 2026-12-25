// Uses the engine the way the Android app will. Run with ../test.sh kotlin
import io.github.philiplus.ghkrit.engine.*
import java.io.File
import kotlin.io.path.createTempDirectory

class Memory(var secret: String? = null, private val broken: Boolean = false) : SecretStore {
    override fun load() = if (broken) throw StoreException.Failed("locked") else secret
    override fun save(secret: String) { this.secret = secret }
    override fun clear() { secret = null }
}

fun main() {
    check(checks().size == 43)
    check(archetypes().all { it.weights.values.sum() == 100.0 })

    val folder = createTempDirectory("krit").toFile()
    try {
        ProcessBuilder("git", "init", "-q", folder.path).start().waitFor()
        File(folder, "Cargo.toml").writeText("[package]\nname = \"demo\"\n")
        File(folder, "README.md").writeText("# Demo\n\nA small tool that does one thing.\n")
        GitHubAccess.none().use { nobody ->
            Repository.open(folder.path, nobody).use { repo ->
                val before = repo.critique("oss-library")
                val fixes = repo.fixes(before).filter { it.kind is FixKind.Files }
                val preview = repo.preview(fixes)
                check(repo.isFolder() && repo.canSendFiles() && preview.any { it.path == "AGENTS.md" })
                val written = repo.applyFiles(fixes) as Applied.Files
                check(written.v1.size == preview.size)
                val after = Repository.open(folder.path, nobody).use { it.critique("oss-library") }
                check(after.score > before.score + 15) { "${before.score} -> ${after.score}" }
            }
            fails<KritException.Other> { Repository.open("not a repo", nobody) }
            fails<KritException.Other> { Repository.openOnGithub(folder.path, nobody) }
            fails<KritException.SignIn> { Repository.open("cli/cli", nobody) }
        }
    } finally {
        folder.deleteRecursively()
    }

    check(signedIn(Memory()) == null)
    val memory = Memory("something")
    signOut(memory)
    check(memory.secret == null)
    fails<KritException.SignIn> { signedIn(Memory(broken = true)) }

    val token = System.getenv("KRIT_TEST_TOKEN")
    if (token.isNullOrEmpty()) return println("ok, without GitHub (KRIT_TEST_TOKEN isn't set)")
    BrowserSignIn.start().use { s ->
        check(s.code().length == 9 && s.url().startsWith("https://github.com/"))
        s.cancel()
        fails<KritException.SignIn> { s.wait(memory) }
        check(memory.secret == null)
    }
    GitHubAccess.fromToken(null, token).use { access ->
        Repository.open("philiplus/gh-krit", access).use { repo ->
            val c = repo.critique()
            check(c.findings.size == 43 && c.score > 0 && !repo.isFolder())
            println("ok, with GitHub: ${c.name} ${Math.round(c.score)}/100 ${c.grade}")
        }
    }
}

inline fun <reified E : Exception> fails(what: () -> Unit) {
    try {
        what()
    } catch (e: Exception) {
        check(e is E && !e.message.isNullOrBlank()) { "wrong error: $e" }
        return
    }
    error("should have failed")
}
