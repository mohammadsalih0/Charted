package app.charted

import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.launch

/** Checks on start (at most every six hours) and offers a newer version. */
@Composable
fun UpdatePrompt() {
    val context = LocalContext.current.applicationContext
    var found by remember { mutableStateOf<UpdateInfo?>(null) }
    LaunchedEffect(Unit) {
        UpdateManager.cleanupOldApks(context)
        found = UpdateManager.checkForUpdates(context)?.takeIf { UpdateManager.shouldPrompt(context, it) }
    }
    found?.let { info ->
        UpdateDialog(info) {
            UpdateManager.snooze(context, info)
            found = null
        }
    }
}

@Composable
fun UpdateDialog(info: UpdateInfo, onLater: () -> Unit) {
    if (appCovered) return
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    var state by remember { mutableStateOf<DownloadState>(DownloadState.Idle) }
    val busy = state is DownloadState.Downloading || state is DownloadState.Verifying
    val forced = UpdateManager.isForced(context, info)

    AlertDialog(
        onDismissRequest = { if (!busy && !forced) onLater() },
        title = { Text("Version ${info.versionName} is available") },
        text = {
            Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Text(info.changelog.ifBlank { "Fixes and improvements." })
                TextButton(onClick = { UpdateManager.openReleasePage(context, info.releaseUrl) }) { Text("Release page") }
                when (val now = state) {
                    is DownloadState.Downloading -> LinearProgressIndicator(progress = { now.progress }, modifier = Modifier.fillMaxWidth())
                    is DownloadState.Verifying -> Text("Checking the file…")
                    is DownloadState.CorruptHashMismatch -> Text("The file was damaged and has been removed. Try again.")
                    is DownloadState.Error -> Text(now.message)
                    else -> Unit
                }
            }
        },
        confirmButton = {
            val now = state
            if (now is DownloadState.ReadyToInstall) {
                TextButton(onClick = { UpdateManager.installApk(context, now.file) }) { Text("Install") }
            } else if (!busy) {
                TextButton(onClick = {
                    scope.launch {
                        val file = UpdateManager.downloadAndVerifyApk(context, info) { state = it }
                        if (file != null) UpdateManager.installApk(context, file)
                    }
                }) { Text("Update") }
            }
        },
        dismissButton = { if (!busy && !forced) TextButton(onClick = onLater) { Text("Later") } }
    )
}
