package io.github.philiplus.ghkrit

import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.MaterialTheme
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
import io.github.philiplus.ghkrit.engine.DiffLine
import io.github.philiplus.ghkrit.engine.Scope
import io.github.philiplus.ghkrit.engine.archetypes
import io.github.philiplus.ghkrit.engine.checks
import io.github.philiplus.ghkrit.engine.effortLabel
import io.github.philiplus.ghkrit.engine.freeTier
import io.github.philiplus.ghkrit.engine.patterns
import io.github.philiplus.ghkrit.engine.pillars
import io.github.philiplus.ghkrit.engine.scopeLabel
import kotlin.math.roundToInt

@Composable
fun RubricPage() {
    val kinds = remember { archetypes() }
    val pillars = remember { pillars() }
    val checks = remember { checks().groupBy { it.pillar } }
    var id by rememberSaveable { mutableStateOf(kinds.first().id) }
    val kind = kinds.first { it.id == id }
    Page {
        item("kind") { KindMenu(id, detect = false) { id = it ?: id } }
        item("about") { Text(kind.description, color = MaterialTheme.colorScheme.onSurfaceVariant) }
        items(pillars, { it.id }) { p ->
            val mine = checks[p.id].orEmpty()
            Expander(p.name, "${mine.size} checks", end = kind.weights[p.id]?.roundToInt()?.toString()) {
                for (c in mine) {
                    val scope = if (c.scope == Scope.ALL) "" else " · " + scopeLabel(c.scope)
                    Item(c.title, "${c.tip}\n${effortLabel(c.effort)}$scope", end = { Text(c.points.roundToInt().toString()) })
                }
            }
        }
    }
}

@Composable
fun FreeTierPage() {
    val all = remember { freeTier() }
    Page {
        item { Section("What GitHub Free includes", "Public and private repositories get different things") }
        items(all) { m ->
            Expander(m.name, m.category) {
                Item("Public", m.public)
                Item("Private", m.private)
                Item("Free workaround", m.workaround)
            }
        }
    }
}

@Composable
fun PatternsPage() {
    val all = remember { patterns() }
    val context = LocalContext.current
    Page {
        for (p in all) {
            item(p.title) {
                Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                    Row(Modifier.weight(1f)) { Section(p.title, p.tag) }
                    TextButton({ context.copy(p.code) }) { Text("Copy") }
                }
            }
            item(p.title + "-code") { Code(remember(p) { p.code.lines().map { DiffLine(it, false) } }) }
        }
    }
}
