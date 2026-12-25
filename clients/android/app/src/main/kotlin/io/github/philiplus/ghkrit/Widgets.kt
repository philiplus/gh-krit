package io.github.philiplus.ghkrit

import androidx.compose.animation.animateContentSize
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.rememberScrollState
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.Icon
import androidx.compose.material3.ListItem
import androidx.compose.material3.ListItemDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import io.github.philiplus.ghkrit.engine.DiffLine
import io.github.philiplus.ghkrit.engine.Status
import java.util.Locale

/** A scrolling page, kept readable on wide screens. */
@Composable
fun Page(content: LazyListScope.() -> Unit) {
    Box(Modifier.fillMaxSize(), Alignment.TopCenter) {
        LazyColumn(
            Modifier.widthIn(max = 840.dp).fillMaxSize(),
            contentPadding = PaddingValues(start = 16.dp, end = 16.dp, top = 8.dp, bottom = 96.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
            content = content,
        )
    }
}

@Composable
fun Section(title: String, about: String? = null) {
    Column(Modifier.padding(top = 12.dp)) {
        Text(title, Modifier.semantics { heading() }, style = MaterialTheme.typography.titleMedium)
        about?.let { Text(it, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant) }
    }
}

@Composable
fun Panel(content: @Composable ColumnScope.() -> Unit) {
    Card(Modifier.fillMaxWidth(), colors = CardDefaults.cardColors(MaterialTheme.colorScheme.surfaceContainer), content = content)
}

@Composable
fun Item(title: String, about: String, modifier: Modifier = Modifier, start: (@Composable () -> Unit)? = null, end: (@Composable () -> Unit)? = null) {
    ListItem(
        headlineContent = { Text(title) },
        modifier = modifier,
        supportingContent = if (about.isBlank()) null else ({ Text(about) }),
        leadingContent = start,
        trailingContent = end,
        colors = ListItemDefaults.colors(containerColor = Color.Transparent),
    )
}

/** A row that opens to show more. */
@Composable
fun Expander(title: String, about: String, end: String? = null, content: @Composable ColumnScope.() -> Unit) {
    var open by rememberSaveable(title) { mutableStateOf(false) }
    Panel {
        Column(Modifier.animateContentSize()) {
            Item(
                title,
                about,
                Modifier.clickable { open = !open }.semantics { stateDescription = if (open) "Open" else "Closed" },
                end = {
                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
                        end?.let { Text(it, style = MaterialTheme.typography.labelLarge) }
                        Icon(painterResource(R.drawable.expand_more), null, Modifier.rotate(if (open) 180f else 0f))
                    }
                },
            )
            if (open) content()
        }
    }
}

@Composable
fun Gain(points: Double) {
    if (points >= 0.05) {
        Text("+" + String.format(Locale.US, "%.1f", points), style = MaterialTheme.typography.labelLarge, color = MaterialTheme.colorScheme.primary)
    }
}

@Composable
fun StatusIcon(status: Status) {
    val colors = MaterialTheme.colorScheme
    val (icon, color, label) = when (status) {
        Status.PASS -> Triple(R.drawable.check_circle, colors.primary, "Pass")
        Status.PARTIAL -> Triple(R.drawable.contrast, colors.tertiary, "Partial")
        Status.FAIL -> Triple(R.drawable.cancel, colors.error, "Fail")
        Status.UNKNOWN -> Triple(R.drawable.help, colors.outline, "Unknown")
        Status.NOT_APPLICABLE -> Triple(R.drawable.do_not_disturb_on, colors.outline, "Doesn't count here")
    }
    Icon(painterResource(icon), label, tint = color)
}

/** Text as it is in a file. Long lines scroll sideways, and marked ones are highlighted. */
@Composable
fun Code(lines: List<DiffLine>) {
    val mark = MaterialTheme.colorScheme.primaryContainer
    Panel {
        Column(Modifier.horizontalScroll(rememberScrollState()).padding(vertical = 12.dp)) {
            for (l in lines) {
                Text(
                    l.text,
                    Modifier
                        .then(if (l.added) Modifier.background(mark).semantics { contentDescription = "Added: ${l.text}" } else Modifier)
                        .padding(horizontal = 12.dp),
                    fontFamily = FontFamily.Monospace,
                    style = MaterialTheme.typography.bodySmall,
                    softWrap = false,
                )
            }
        }
    }
}

@Composable
fun Notice(icon: Int, title: String, about: String, action: (@Composable () -> Unit)? = null) {
    Column(Modifier.fillMaxWidth().padding(top = 64.dp), Arrangement.spacedBy(12.dp), Alignment.CenterHorizontally) {
        Icon(painterResource(icon), null, tint = MaterialTheme.colorScheme.primary)
        Text(title, style = MaterialTheme.typography.titleLarge, textAlign = TextAlign.Center)
        Text(about, textAlign = TextAlign.Center, color = MaterialTheme.colorScheme.onSurfaceVariant)
        action?.invoke()
    }
}
