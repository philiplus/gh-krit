package io.github.philiplus.ghkrit

import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.Checkbox
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBar
import androidx.compose.runtime.Composable
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import androidx.compose.ui.window.DialogWindowProvider
import androidx.core.view.WindowCompat
import io.github.philiplus.ghkrit.engine.DiffLine
import io.github.philiplus.ghkrit.engine.Fix
import io.github.philiplus.ghkrit.engine.FixKind
import io.github.philiplus.ghkrit.engine.SettingFix
import io.github.philiplus.ghkrit.engine.diffLines

/** Choosing, previewing and applying fixes. Nothing changes without a dialog that says what will. */
@Composable
fun FixesPage(model: AppModel, onCritique: () -> Unit) {
    val data = (model.shown as? Shown.Ready)?.data
    if (data == null) {
        Page {
            item { Notice(R.drawable.build, "No fixes yet", "Critique a repository first.") { TextButton(onCritique) { Text("Go to Critique") } } }
        }
        return
    }
    val who = model.access?.login().orEmpty()
    val evidence = remember(data) { data.critique.findings.associate { it.check.id to it.evidence } }
    fun about(f: Fix) = listOfNotNull(evidence[f.check], f.note).joinToString("\n")
    var asking by rememberSaveable(data) { mutableStateOf<String?>(null) }

    val files = data.fixes.filter { it.kind is FixKind.Files }
    val settings = data.fixes.filter { it.kind is FixKind.Setting }
    val guides = data.fixes.filter { it.kind is FixKind.Guide }
    Page {
        if (files.isNotEmpty()) {
            item("files") {
                Section("Files", if (data.canSendFiles) "Sent together as one pull request" else "Preview only: $who can't push to this repository")
            }
            item("files-list") {
                Panel {
                    for (f in files) {
                        val on = f.id in model.chosen
                        Item(
                            f.title,
                            about(f),
                            Modifier.toggleable(on, role = Role.Checkbox) { if (it) model.chosen += f.id else model.chosen -= f.id },
                            start = { Checkbox(on, null) },
                            end = { Gain(f.gain) },
                        )
                    }
                }
            }
            item("review") {
                val n = files.count { it.id in model.chosen }
                Button({ model.openReview(data) }, Modifier.fillMaxWidth(), enabled = n > 0) { Text(if (n == 0) "Choose what to fix" else "Review $n…") }
            }
        }
        if (settings.isNotEmpty()) {
            item("settings") { Section("Settings on GitHub", "Changed one at a time, after you confirm") }
            item("settings-list") {
                Panel {
                    for (f in settings) {
                        val done = f.id in model.changed
                        Item(f.title, about(f), end = {
                            Column(horizontalAlignment = Alignment.End) {
                                Gain(f.gain)
                                TextButton({ asking = f.id }, enabled = !done && !model.applying) { Text(if (done) "Changed" else "Change…") }
                            }
                        })
                    }
                }
            }
        }
        if (guides.isNotEmpty()) {
            item("guides") { Section("By hand", "These need your judgement, or access this account doesn't have") }
            items(guides, { it.id }) { f ->
                Panel { Item(f.title, about(f) + "\n" + (f.kind as FixKind.Guide).v1, end = { Gain(f.gain) }) }
            }
        }
        if (data.fixes.isEmpty()) item { Notice(R.drawable.check_circle, "Nothing to fix", "This repository passes every check gh-krit could see.") }
    }

    settings.find { it.id == asking }?.let { f ->
        val s = (f.kind as FixKind.Setting).v1
        SettingDialog(f, s, data.critique.name, who, onClose = { asking = null }) { value ->
            asking = null
            model.applySetting(data, f, s, value)
        }
    }
    model.review?.let { ReviewDialog(it, data, who, model) }
}

@Composable
private fun SettingDialog(fix: Fix, setting: SettingFix, repo: String, who: String, onClose: () -> Unit, onChange: (String) -> Unit) {
    var value by rememberSaveable(fix.id) { mutableStateOf(setting.proposed) }
    AlertDialog(
        onDismissRequest = onClose,
        title = { Text(fix.title) },
        text = {
            Column(Modifier.verticalScroll(rememberScrollState()), Arrangement.spacedBy(12.dp)) {
                Text("On $repo as $who.")
                Text("Now: " + setting.current.ifEmpty { "empty" })
                if (setting.editable) OutlinedTextField(value, { value = it }, label = { Text("New value") }) else Text("New: ${setting.proposed}")
                fix.note?.let { Text(it, style = MaterialTheme.typography.bodySmall) }
            }
        },
        confirmButton = { TextButton({ onChange(value) }) { Text("Change on GitHub") } },
        dismissButton = { TextButton(onClose) { Text("Cancel") } },
    )
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun ReviewDialog(review: Review, data: Loaded, who: String, model: AppModel) {
    val repo = data.critique.name
    Dialog(model::closeReview, DialogProperties(usePlatformDefaultWidth = false, decorFitsSystemWindows = false)) {
        // A dialog is its own window, with its own colour for the status bar's icons.
        val view = LocalView.current
        val light = !isSystemInDarkTheme()
        SideEffect {
            (view.parent as? DialogWindowProvider)?.window?.let { WindowCompat.getInsetsController(it, view).isAppearanceLightStatusBars = light }
        }
        Scaffold(
            Modifier.fillMaxSize(),
            topBar = {
                TopAppBar(
                    title = { Text("Review changes") },
                    navigationIcon = { IconButton(model::closeReview, enabled = !model.applying) { Icon(painterResource(R.drawable.close), "Close") } },
                )
            },
            bottomBar = {
                Surface(tonalElevation = 3.dp) {
                    Row(Modifier.fillMaxWidth().navigationBarsPadding().padding(16.dp), Arrangement.spacedBy(16.dp), Alignment.CenterVertically) {
                        val count = review.edits.size.let { if (it == 1) "1 file" else "$it files" }
                        Text(
                            if (data.canSendFiles) "Opens one pull request on $repo as $who, with $count. Nothing is merged."
                            else "$who can't push to $repo, so this is only a preview.",
                            Modifier.weight(1f),
                            style = MaterialTheme.typography.bodySmall,
                        )
                        if (data.canSendFiles) {
                            Button({ model.applyFiles(data, review.fixes) }, enabled = !model.applying) { Text(if (model.applying) "Opening…" else "Open pull request") }
                        }
                    }
                }
            },
        ) { padding ->
            Column(Modifier.padding(padding)) {
                Page {
                    for (e in review.edits) {
                        val before = e.before
                        item(e.path) { Section(e.path, if (before == null) "New file" else "Edit") }
                        item(e.path + "-text") {
                            // In a new file every line is new, so marking them says nothing.
                            Code(remember(e) { diffLines(e).map { DiffLine(it.text, it.added && before != null) } })
                        }
                    }
                }
            }
        }
    }
}
