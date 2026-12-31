package app.charted

import androidx.compose.material3.TextField
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.Alignment
import androidx.compose.material3.OutlinedButton
import androidx.compose.ui.text.LinkAnnotation
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextLinkStyles
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.withLink
import androidx.compose.ui.text.style.TextDirection
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.LocalTextStyle
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import uniffi.charted_ffi.Charted
import uniffi.charted_ffi.WordItem

/** The recognized words, line by line. Tapping one corrects it. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
fun ReviewScreen(id: String, onDone: (String) -> Unit) {
    val context = LocalContext.current.applicationContext
    val scope = rememberCoroutineScope()
    var lines by remember { mutableStateOf(emptyList<List<WordItem>>()) }
    var changes by remember { mutableStateOf(0) }
    var editing by remember { mutableStateOf<WordItem?>(null) }
    var typed by remember { mutableStateOf("") }
    var message by remember { mutableStateOf("") }

    suspend fun <T> core(work: (Charted) -> T): T =
        withContext(Dispatchers.IO) { openCharted(context).use(work) }

    fun done() {
        scope.launch {
            try {
                onDone(core { it.text(id) })
            } catch (e: Exception) {
                message = "Could not load the text: ${e.message}"
            }
        }
    }

    LaunchedEffect(id, changes) {
        try {
            lines = core { it.words(id) }.groupBy { Triple(it.page, it.block, it.line) }.values.toList()
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            message = "Could not read the scan: ${e.message}"
        }
    }

    BackHandler { done() }

    Column(Modifier.fillMaxSize().safeDrawingPadding().imePadding().padding(24.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            IconAction(Glyph.Back, "Done") { done() }
            Text("Fix words", style = MaterialTheme.typography.titleLarge)
        }
        Text("Tap any word to change it. Highlighted words may be wrong.")
        if (message.isNotEmpty()) Text(message)
        val plain = TextLinkStyles(SpanStyle(color = MaterialTheme.colorScheme.onSurface))
        val doubted = TextLinkStyles(
            SpanStyle(color = Color(0xFF3D2E00), background = Color(0xFFFFEDB0), textDecoration = TextDecoration.Underline)
        )
        // One paragraph per block; every word can be tapped, doubted or not.
        val blocks = lines.flatten().groupBy { it.page to it.block }.values.toList()
        LazyColumn(Modifier.weight(1f).fillMaxWidth().glass()) {
            items(blocks) { words ->
                Text(
                    buildAnnotatedString {
                        words.forEach { word ->
                            val link = LinkAnnotation.Clickable("word", if (word.unsure) doubted else plain) {
                                typed = word.text
                                editing = word
                            }
                            withLink(link) { append(word.text) }
                            append(" ")
                        }
                    },
                    modifier = Modifier.fillMaxWidth().padding(16.dp),
                    style = MaterialTheme.typography.headlineSmall.copy(textDirection = TextDirection.Content)
                )
            }
        }
        editing?.let { word ->
            WordEditor(typed, { typed = it }, { editing = null }) {
                val changed = typed
                editing = null
                scope.launch {
                    try {
                        core { it.correctWord(id, word.page, word.block, word.line, word.word, changed) }
                        changes++
                    } catch (e: Exception) {
                        message = "Could not save the word: ${e.message}"
                    }
                }
            }
        }
    }
}

@Composable
private fun WordEditor(typed: String, onType: (String) -> Unit, onCancel: () -> Unit, onSave: () -> Unit) {
    Column(Modifier.fillMaxWidth().glass().padding(16.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
        TextField(value = typed, onValueChange = onType, singleLine = true, modifier = Modifier.fillMaxWidth())
        Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            OutlinedButton(onClick = onCancel, modifier = Modifier.weight(1f)) { Text("Cancel") }
            Button(onClick = onSave, enabled = typed.isNotBlank(), modifier = Modifier.weight(1f)) { Text("Save") }
        }
    }
}
