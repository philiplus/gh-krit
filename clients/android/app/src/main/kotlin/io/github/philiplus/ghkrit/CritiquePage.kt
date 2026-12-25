package io.github.philiplus.ghkrit

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.Button
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import io.github.philiplus.ghkrit.engine.Critique
import io.github.philiplus.ghkrit.engine.Finding
import io.github.philiplus.ghkrit.engine.PillarScore
import io.github.philiplus.ghkrit.engine.Status
import io.github.philiplus.ghkrit.engine.archetypes
import io.github.philiplus.ghkrit.engine.installUrl
import kotlin.math.roundToInt

@Composable
fun CritiquePage(model: AppModel) {
    var target by rememberSaveable { mutableStateOf("") }
    val context = LocalContext.current
    val shown = model.shown
    val signedIn = model.access != null
    Page {
        if (signedIn) {
            item("ask") { Ask(target, { target = it }) { model.read(target) } }
            item("kind") { KindMenu(model.kind, detect = true) { model.weigh(it) } }
        } else if (model.ready) {
            item("welcome") {
                Notice(R.drawable.account_circle, "Critique a repository", "Sign in to GitHub to score a repo on 43 checks and see what to fix.") {
                    Button(model::startSignIn) { Text("Sign in") }
                }
            }
        }
        when (shown) {
            Shown.Nothing -> if (signedIn) item("empty") { Notice(R.drawable.search, "Critique a repository", "Type owner/repo or paste a GitHub URL.") }
            Shown.Reading -> item("reading") {
                Column(Modifier.fillMaxWidth().padding(top = 64.dp), Arrangement.spacedBy(16.dp), Alignment.CenterHorizontally) {
                    CircularProgressIndicator()
                    Text("Reading…")
                }
            }
            is Shown.Failed -> item("failed") {
                val install = remember { installUrl() }
                Notice(R.drawable.help, "That didn't work", shown.message) {
                    if (install in shown.message) TextButton({ context.browse(install) }) { Text("Choose the repos gh-krit may reach") }
                }
            }
            is Shown.Ready -> critique(shown.data.critique)
        }
    }
}

@Composable
private fun Ask(target: String, onChange: (String) -> Unit, onGo: () -> Unit) {
    val focus = LocalFocusManager.current
    val go = {
        if (target.isNotBlank()) {
            focus.clearFocus()
            onGo()
        }
    }
    OutlinedTextField(
        target,
        onChange,
        Modifier.fillMaxWidth(),
        label = { Text("Repository") },
        placeholder = { Text("owner/repo or a GitHub URL") },
        singleLine = true,
        trailingIcon = { IconButton(go, enabled = target.isNotBlank()) { Icon(painterResource(R.drawable.search), "Critique") } },
        keyboardOptions = KeyboardOptions(KeyboardCapitalization.None, autoCorrectEnabled = false, KeyboardType.Uri, ImeAction.Go),
        keyboardActions = KeyboardActions(onGo = { go() }),
    )
}

/** Kinds of repository, which set the weights. */
@Composable
fun KindMenu(kind: String?, detect: Boolean, onPick: (String?) -> Unit) {
    val kinds = remember { archetypes() }
    var open by remember { mutableStateOf(false) }
    Box {
        TextButton({ open = true }) {
            Text("Kind: " + (kinds.find { it.id == kind }?.name ?: "detect it"))
            Icon(painterResource(R.drawable.expand_more), null)
        }
        DropdownMenu(open, { open = false }) {
            if (detect) DropdownMenuItem({ Text("Detect it") }, { open = false; onPick(null) })
            for (k in kinds) DropdownMenuItem({ Text(k.name) }, { open = false; onPick(k.id) })
        }
    }
}

private fun LazyListScope.critique(c: Critique) {
    item("head") { Head(c) }
    items(c.warnings) { Text(it, style = MaterialTheme.typography.bodySmall) }

    item("pillars") { Section("Pillars", "Weighed as: ${c.archetype.name}") }
    item("bars") { Panel { Column(Modifier.padding(16.dp), Arrangement.spacedBy(14.dp)) { c.pillars.forEach { PillarBar(it) } } } }

    val byId = c.findings.associateBy { it.check.id }
    list("Quick wins", "Under 15 minutes each, most valuable first", c.quickWins.take(6).mapNotNull(byId::get))
    list("Strengths", "The most valuable checks this repository already passes", c.strengths.take(6).mapNotNull(byId::get))

    item("every") { Section("Every check") }
    items(c.pillars, { "every-" + it.pillar.id }) { p ->
        val mine = c.findings.filter { it.check.pillar == p.pillar.id }
        Expander(p.pillar.name, "${mine.count { it.status == Status.PASS }} of ${mine.size} pass") { mine.forEach { FindingRow(it) } }
    }
}

private fun LazyListScope.list(title: String, about: String, findings: List<Finding>) {
    if (findings.isEmpty()) return
    item(title) { Section(title, about) }
    item("$title-list") { Panel { findings.forEach { FindingRow(it) } } }
}

@Composable
private fun Head(c: Critique) {
    val colors = MaterialTheme.colorScheme
    val (back, front) = when (c.grade.first()) {
        'A' -> colors.primaryContainer to colors.onPrimaryContainer
        'B' -> colors.secondaryContainer to colors.onSecondaryContainer
        else -> colors.errorContainer to colors.onErrorContainer
    }
    Row(Modifier.fillMaxWidth().padding(top = 8.dp), Arrangement.spacedBy(16.dp), Alignment.CenterVertically) {
        Box(Modifier.size(76.dp).background(back, RoundedCornerShape(20.dp)), Alignment.Center) {
            Text(c.grade, style = MaterialTheme.typography.displaySmall, color = front)
        }
        Column(Modifier.weight(1f)) {
            Text("${c.score.roundToInt()}/100 · ${c.gradeLabel}", style = MaterialTheme.typography.titleLarge)
            Text(c.name, style = MaterialTheme.typography.titleMedium)
            Text(c.summary, style = MaterialTheme.typography.bodySmall, color = colors.onSurfaceVariant)
            val t = c.tally
            val counts = buildList {
                add("${t.pass} pass")
                add("${t.partial} partial")
                add("${t.fail} fail")
                if (t.unknown > 0u) add("${t.unknown} unknown")
                if (t.notApplicable > 0u) add("${t.notApplicable} not for private repos")
            }
            Text(counts.joinToString(" · "), style = MaterialTheme.typography.bodySmall, color = colors.onSurfaceVariant)
        }
    }
}

@Composable
private fun PillarBar(p: PillarScore) {
    val percent = p.percent
    Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
        Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp)) {
            Text(p.pillar.name, Modifier.weight(1f), style = MaterialTheme.typography.bodyMedium)
            Text("weight ${p.weight.roundToInt()}", style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
            Text(if (percent == null) "?" else "${percent.roundToInt()}%", style = MaterialTheme.typography.labelLarge)
        }
        LinearProgressIndicator({ ((percent ?: 0.0) / 100).toFloat() }, Modifier.fillMaxWidth(), drawStopIndicator = {})
    }
}

@Composable
private fun FindingRow(f: Finding) = Item(f.check.title, f.evidence, start = { StatusIcon(f.status) }, end = { Gain(f.gain) })
