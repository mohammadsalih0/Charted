package app.charted

import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.TextButton
import androidx.compose.ui.graphics.Color
import androidx.activity.compose.BackHandler
import androidx.compose.ui.semantics.Role
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.RadioButton
import androidx.compose.material3.Switch
import android.content.Context
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import uniffi.charted_ffi.Charted

@Composable
fun SettingsScreen(onBack: () -> Unit) {
    val context = LocalContext.current.applicationContext
    val scope = rememberCoroutineScope()
    var days by remember { mutableStateOf<Int?>(null) }
    var message by remember { mutableStateOf("") }

    suspend fun <T> core(work: (Charted) -> T): T =
        withContext(Dispatchers.IO) { openCharted(context).use(work) }

    LaunchedEffect(Unit) {
        try {
            days = core { it.retentionDays().toInt() }
        } catch (e: Exception) {
            message = "Could not read the setting: ${e.message}"
        }
    }
    BackHandler(onBack = onBack)

    Column(
        Modifier.fillMaxSize().safeDrawingPadding().verticalScroll(rememberScrollState()).padding(20.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp)
    ) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            IconAction(Glyph.Back, "Back", onBack)
            Text("Settings", style = MaterialTheme.typography.titleLarge)
        }
        if (message.isNotEmpty()) Text(message)

        Column(Modifier.fillMaxWidth()) {
            Text("Keep trashed scans for", style = MaterialTheme.typography.titleMedium)
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                listOf(30 to "30 days", 7 to "7 days", 1 to "1 day").forEach { (value, words) ->
                    val on = days == value
                    TextButton(
                        onClick = {
                            scope.launch {
                                try {
                                    core { it.setRetentionDays(value.toUInt()) }
                                    days = value
                                } catch (e: Exception) {
                                    message = "Could not save the setting: ${e.message}"
                                }
                            }
                        },
                        colors = ButtonDefaults.textButtonColors(
                            containerColor = if (on) Lavender.fill else Color.Transparent,
                            contentColor = if (on) Lavender.ink else MaterialTheme.colorScheme.onSurface
                        )
                    ) { Text(words) }
                }
            }
            Text("Also applies to what is already in the trash.")
        }

        LockSetting()

        val settings = remember { context.getSharedPreferences("settings", Context.MODE_PRIVATE) }
        var small by remember { mutableStateOf(limited(context)) }
        Column(Modifier.fillMaxWidth()) {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(16.dp)) {
                Text("Optimize for limited resources", Modifier.weight(1f), style = MaterialTheme.typography.titleMedium)
                Switch(
                    colors = switchColours(),
                    checked = small,
                    onCheckedChange = {
                        small = it
                        settings.edit().putBoolean("limited", it).apply()
                    }
                )
            }
            Text("Smaller pictures, no language detection.")
        }

        Column(Modifier.fillMaxWidth()) {
            Text("Connections", style = MaterialTheme.typography.titleMedium)
            LinkSetting()
        }

        var privacy by rememberSaveable { mutableStateOf(false) }
        Column(Modifier.fillMaxWidth().clickable(role = Role.Button) { privacy = !privacy }.padding(vertical = 12.dp)) {
            Text(if (privacy) "Privacy ▾" else "Privacy ▸", style = MaterialTheme.typography.titleMedium)
            if (privacy) Text("Scans stay on this device. Charted goes online only for updates. What you share follows the other app's rules.")
        }

        var update by remember { mutableStateOf<UpdateInfo?>(null) }
        var checked by remember { mutableStateOf("") }
        Column(Modifier.fillMaxWidth()) {
            Text("About", style = MaterialTheme.typography.titleMedium)
            TextButton(onClick = {
                checked = "Checking…"
                scope.launch {
                    update = UpdateManager.checkForUpdates(context, force = true)
                    checked = if (update == null) "No newer version found." else ""
                }
            }) { Text("Check for updates") }
            if (checked.isNotEmpty()) Text(checked)
            val activity = LocalContext.current
            TextButton(onClick = { UpdateManager.openReleasePage(activity, "https://github.com/mohammadsalih0/Charted") }) {
                Text("github.com/mohammadsalih0/Charted")
            }
        }
        update?.let { UpdateDialog(it) { update = null } }
    }
}
