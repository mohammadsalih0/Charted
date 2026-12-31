package app.charted

import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.ui.unit.sp
import androidx.compose.ui.text.style.TextDirection
import androidx.compose.ui.text.style.TextAlign
import android.text.format.DateUtils
import androidx.compose.foundation.clickable
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.TextField
import androidx.compose.material3.TextFieldDefaults
import androidx.compose.ui.Alignment
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import uniffi.charted_ffi.Charted
import uniffi.charted_ffi.ScanItem

/** Saved scans with search, and the trash. */
@OptIn(ExperimentalLayoutApi::class, ExperimentalFoundationApi::class)
@Composable
fun LibraryScreen(onOpen: (String, String, List<String>) -> Unit, onSettings: () -> Unit, footer: @Composable ColumnScope.() -> Unit) {
    val context = LocalContext.current.applicationContext
    val scope = rememberCoroutineScope()
    var query by rememberSaveable { mutableStateOf("") }
    var trash by rememberSaveable { mutableStateOf(false) }
    var confirming by rememberSaveable { mutableStateOf(false) }
    var changes by remember { mutableStateOf(0) }
    var items by remember { mutableStateOf(emptyList<ScanItem>()) }
    var message by remember { mutableStateOf("") }
    var days by remember { mutableStateOf(30) }
    var renaming by rememberSaveable { mutableStateOf<String?>(null) }
    var name by rememberSaveable { mutableStateOf("") }

    suspend fun <T> core(work: (Charted) -> T): T =
        withContext(Dispatchers.IO) { openCharted(context).use(work) }

    fun act(work: (Charted) -> Unit, after: () -> Unit = {}) {
        scope.launch {
            try {
                core(work)
                after()
                changes++
            } catch (e: Exception) {
                message = "That did not work: ${e.message}"
            }
        }
    }

    LaunchedEffect(query, trash, changes) {
        try {
            items = core { it.scans(trash, query) }
            days = core { it.retentionDays().toInt() }
            message = when {
                items.isNotEmpty() -> ""
                trash -> "The trash is empty"
                query.isNotBlank() -> "Nothing found"
                else -> "No scans yet"
            }
        } catch (e: kotlinx.coroutines.CancellationException) {
            throw e
        } catch (e: Exception) {
            message = "Could not read your scans: ${e.message}"
        }
    }

    BackHandler(enabled = trash) { trash = false }

    Column(Modifier.fillMaxSize().safeDrawingPadding().imePadding().padding(20.dp)) {
        Row(Modifier.height(48.dp), verticalAlignment = Alignment.CenterVertically) {
            if (trash) IconAction(Glyph.Back, "Back") { trash = false }
            Text(
                if (trash) "Trash" else "Charted",
                Modifier.weight(1f),
                style = MaterialTheme.typography.titleLarge.copy(fontSize = 23.sp, fontWeight = FontWeight.Bold)
            )
            // Nudged out so the dots line up with the content's edge.
            if (!trash) Box(Modifier.offset(x = 12.dp)) {
                var more by remember { mutableStateOf(false) }
                IconAction(Glyph.More, "More") { more = true }
                DropdownMenu(expanded = more && !appCovered, onDismissRequest = { more = false }) {
                    DropdownMenuItem(text = { Text("Settings") }, onClick = { more = false; onSettings() })
                    DropdownMenuItem(text = { Text("Trash") }, onClick = { more = false; trash = true; items = emptyList() })
                }
            }
        }
        if (trash) {
            Text("Scans here are deleted for good after " + if (days == 1) "1 day" else "$days days")
            if (items.isNotEmpty()) TextButton(onClick = { confirming = true }) { Text("Empty trash") }
        }
        if (message.isNotEmpty()) Text(message, Modifier.padding(vertical = 16.dp))
        LazyColumn(Modifier.weight(1f)) {
            items(items, key = { it.id }) { item ->
                var menu by remember { mutableStateOf(false) }
                val open: () -> Unit = {
                    scope.launch {
                        try {
                            onOpen(item.id, core { it.text(item.id) }, item.languages)
                        } catch (e: Exception) {
                            message = "Could not open the scan: ${e.message}"
                        }
                    }
                }
                Row(
                    Modifier.animateItem().fillMaxWidth().glass(12)
                        .combinedClickable(enabled = !trash, onLongClickLabel = "Rename or delete", onLongClick = { menu = true }, onClick = open)
                        .padding(vertical = 12.dp),
                    horizontalArrangement = Arrangement.spacedBy(16.dp),
                    verticalAlignment = Alignment.CenterVertically
                ) {
                    PageThumbnail(item.id, Modifier.size(52.dp, 68.dp))
                    Column(Modifier.weight(1f)) {
                        Text(
                            item.title.ifEmpty { item.preview.ifBlank { "Scan with no text" } },
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                            // Each title reads and lines up by its own language.
                            modifier = Modifier.fillMaxWidth(),
                            style = MaterialTheme.typography.titleMedium.copy(textDirection = TextDirection.Content, textAlign = TextAlign.Start)
                        )
                        Text(
                            DateUtils.getRelativeTimeSpanString(
                                item.created * 1000, System.currentTimeMillis(), DateUtils.DAY_IN_MILLIS
                            ).toString() + item.languages.mapNotNull { code -> LANGUAGES.find { it.code == code }?.name }
                                .joinToString(", ").let { if (it.isEmpty()) "" else " · $it" },
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                            style = MaterialTheme.typography.bodyMedium
                        )
                    }
                    if (trash) {
                        TextButton(onClick = { act({ it.restore(item.id) }) }) { Text("Restore") }
                    } else Box {
                        DropdownMenu(expanded = menu && !appCovered, onDismissRequest = { menu = false }) {
                            DropdownMenuItem(text = { Text("Rename") }, onClick = { menu = false; name = item.title; renaming = item.id })
                            DropdownMenuItem(text = { Text("Move to trash") }, onClick = { menu = false; act({ it.trash(item.id) }) })
                        }
                    }
                }
            }
        }
        if (!trash) {
            // Search sits with the buttons, within reach of a thumb.
            TextField(
                value = query,
                onValueChange = { query = it },
                placeholder = { Text("Search your scans") },
                leadingIcon = { GlyphIcon(Glyph.Search, MaterialTheme.colorScheme.onSurfaceVariant) },
                singleLine = true,
                colors = TextFieldDefaults.colors(
                    focusedContainerColor = Color.Transparent, unfocusedContainerColor = Color.Transparent,
                    focusedIndicatorColor = Color.Transparent, unfocusedIndicatorColor = Color.Transparent
                ),
                modifier = Modifier.fillMaxWidth().offset(x = (-12).dp)
            )
            footer()
        }
    }

    renaming?.takeUnless { appCovered }?.let { id ->
        AlertDialog(
            onDismissRequest = { renaming = null },
            title = { Text("Name this scan") },
            text = { TextField(value = name, onValueChange = { name = it }, singleLine = true) },
            confirmButton = {
                TextButton(onClick = {
                    val title = name
                    renaming = null
                    act({ it.rename(id, title) })
                }) { Text("Save") }
            },
            dismissButton = { TextButton(onClick = { renaming = null }) { Text("Cancel") } }
        )
    }

    if (confirming && !appCovered) {
        AlertDialog(
            onDismissRequest = { confirming = false },
            title = { Text("Empty the trash?") },
            text = { Text("These scans are deleted for good.") },
            confirmButton = {
                TextButton(onClick = {
                    confirming = false
                    act({ it.emptyTrash() })
                }) { Text("Delete") }
            },
            dismissButton = { TextButton(onClick = { confirming = false }) { Text("Cancel") } }
        )
    }
}
