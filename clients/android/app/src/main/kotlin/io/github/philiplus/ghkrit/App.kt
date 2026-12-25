package io.github.philiplus.ghkrit

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.Scaffold
import androidx.compose.material3.SnackbarDuration
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.SnackbarResult
import androidx.compose.material3.Text
import androidx.compose.material3.TopAppBar
import androidx.compose.material3.adaptive.navigationsuite.NavigationSuiteScaffold
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.saveable.rememberSaveableStateHolder
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.lifecycle.viewmodel.compose.viewModel

enum class Tab(val label: String, val icon: Int) {
    Critique("Critique", R.drawable.fact_check),
    Fixes("Fixes", R.drawable.build),
    Rubric("Rubric", R.drawable.grid_view),
    FreeTier("Free tier", R.drawable.redeem),
    Patterns("Patterns", R.drawable.content_copy),
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun App(model: AppModel = viewModel()) {
    var tab by rememberSaveable { mutableStateOf(Tab.Critique) }
    var account by rememberSaveable { mutableStateOf(false) }
    val snackbars = remember { SnackbarHostState() }
    val context = LocalContext.current
    LaunchedEffect(model) {
        for (m in model.messages) {
            val answer = snackbars.showSnackbar(
                m.text,
                actionLabel = m.url?.let { "Open" },
                withDismissAction = m.url != null,
                duration = if (m.url != null) SnackbarDuration.Indefinite else SnackbarDuration.Long,
            )
            if (answer == SnackbarResult.ActionPerformed) m.url?.let { context.browse(it) }
        }
    }

    NavigationSuiteScaffold(
        navigationSuiteItems = {
            for (t in Tab.entries) {
                item(
                    selected = t == tab,
                    onClick = { tab = t },
                    icon = { Icon(painterResource(t.icon), null) },
                    label = { Text(t.label, maxLines = 1, overflow = TextOverflow.Ellipsis) },
                )
            }
        },
    ) {
        Scaffold(
            topBar = {
                TopAppBar(
                    title = { Text(if (tab == Tab.Critique) "gh-krit" else tab.label) },
                    actions = {
                        IconButton(onClick = { account = true }, enabled = model.ready) {
                            Icon(painterResource(R.drawable.account_circle), "Account")
                        }
                    },
                )
            },
            snackbarHost = { SnackbarHost(snackbars) },
        ) { padding ->
            Column(Modifier.padding(padding).fillMaxSize()) {
                val pages = rememberSaveableStateHolder()
                pages.SaveableStateProvider(tab) {
                    when (tab) {
                        Tab.Critique -> CritiquePage(model)
                        Tab.Fixes -> FixesPage(model) { tab = Tab.Critique }
                        Tab.Rubric -> RubricPage()
                        Tab.FreeTier -> FreeTierPage()
                        Tab.Patterns -> PatternsPage()
                    }
                }
            }
        }
    }

    val access = model.access
    val signIn = model.signIn
    if (signIn != null) {
        SignInDialog(signIn, onCancel = model::cancelSignIn)
    } else if (account) {
        AccountDialog(
            login = access?.login(),
            onSignIn = { account = false; model.startSignIn() },
            onSignOut = { account = false; model.signOut() },
            onClose = { account = false },
        )
    }
}
