package io.github.philiplus.ghkrit

import android.content.ActivityNotFoundException
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.widget.Toast
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.DialogProperties
import androidx.core.net.toUri
import io.github.philiplus.ghkrit.engine.BrowserSignIn
import io.github.philiplus.ghkrit.engine.installUrl

fun Context.browse(url: String) = try {
    startActivity(Intent(Intent.ACTION_VIEW, url.toUri()))
} catch (_: ActivityNotFoundException) {
    Toast.makeText(this, "No browser to open $url", Toast.LENGTH_LONG).show()
}

fun Context.copy(text: String) =
    getSystemService(ClipboardManager::class.java).setPrimaryClip(ClipData.newPlainText("gh-krit", text))

/** The code to type on GitHub, shown until the user is done there. */
@Composable
fun SignInDialog(signIn: BrowserSignIn, onCancel: () -> Unit) {
    val context = LocalContext.current
    val code = remember(signIn) { signIn.code() }
    AlertDialog(
        onDismissRequest = onCancel,
        // A stray tap beside it shouldn't throw the code away.
        properties = DialogProperties(dismissOnClickOutside = false),
        title = { Text("Sign in to GitHub") },
        text = {
            Column(Modifier.fillMaxWidth(), Arrangement.spacedBy(16.dp), Alignment.CenterHorizontally) {
                Text("Enter this code on GitHub to let gh-krit use your account, then come back here.")
                SelectionContainer { Text(code, style = MaterialTheme.typography.headlineMedium, fontFamily = FontFamily.Monospace) }
                Button(onClick = { context.copy(code); context.browse(signIn.url()) }) { Text("Copy code and open GitHub") }
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
                    CircularProgressIndicator(Modifier.size(16.dp), strokeWidth = 2.dp)
                    Text("Waiting for GitHub", style = MaterialTheme.typography.bodySmall)
                }
            }
        },
        confirmButton = {},
        dismissButton = { TextButton(onCancel) { Text("Cancel") } },
    )
}

@Composable
fun AccountDialog(login: String?, onSignIn: () -> Unit, onSignOut: () -> Unit, onClose: () -> Unit) {
    val context = LocalContext.current
    if (login == null) {
        AlertDialog(
            onDismissRequest = onClose,
            title = { Text("Sign in to GitHub") },
            text = { Text("gh-krit reads repositories with your GitHub account. You'll approve it in your browser.") },
            confirmButton = { TextButton(onSignIn) { Text("Sign in") } },
            dismissButton = { TextButton(onClose) { Text("Cancel") } },
        )
    } else {
        AlertDialog(
            onDismissRequest = onClose,
            title = { Text("Signed in as $login") },
            text = {
                Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                    Text("gh-krit reads and changes private repos only where you installed its GitHub App.")
                    TextButton({ context.browse(installUrl()) }) { Text("Choose repos") }
                }
            },
            confirmButton = { TextButton(onClose) { Text("Close") } },
            dismissButton = { TextButton(onSignOut) { Text("Sign out") } },
        )
    }
}
