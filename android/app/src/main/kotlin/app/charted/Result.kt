package app.charted

import androidx.compose.ui.graphics.Color
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.background
import android.graphics.BitmapFactory
import androidx.compose.foundation.Image
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.style.TextDirection
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

/** The stored page, decoded small so a list of them costs little memory. */
@Composable
fun PageThumbnail(id: String, modifier: Modifier) {
    val context = LocalContext.current.applicationContext
    val picture by produceState<android.graphics.Bitmap?>(null, id) {
        value = withContext(Dispatchers.IO) {
            runCatching {
                val bytes = openCharted(context).use { it.pageImage(id) }
                val options = BitmapFactory.Options().apply { inJustDecodeBounds = true }
                BitmapFactory.decodeByteArray(bytes, 0, bytes.size, options)
                var sample = 1
                while (maxOf(options.outWidth, options.outHeight) / sample > 480) sample *= 2
                options.inJustDecodeBounds = false
                options.inSampleSize = sample
                BitmapFactory.decodeByteArray(bytes, 0, bytes.size, options)
            }.getOrNull()
        }
    }
    Box(modifier.glass(8)) {
        picture?.let {
            Image(it.asImageBitmap(), null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop)
        }
    }
}

@Composable
fun ResultScreen(
    id: String,
    text: String,
    status: String,
    busy: Boolean,
    language: String,
    how: String,
    onLanguage: () -> Unit,
    onBack: () -> Unit,
    onCopy: () -> Unit,
    onFix: () -> Unit,
    onSharePdf: () -> Unit,
    onShareImage: () -> Unit,
    onSavePdf: () -> Unit,
    onSaveImage: () -> Unit,
    onCapsule: (() -> Unit)?,
    onNote: () -> Unit
) {
    var sharing by remember { mutableStateOf(false) }
    var saving by remember { mutableStateOf(false) }
    // Asked each time Share opens, because a link can be removed from MuCephei.
    var linked by remember { mutableStateOf(false) }
    val context = LocalContext.current.applicationContext
    LaunchedEffect(sharing) {
        linked = sharing && withContext(Dispatchers.IO) { muCepheiLinked(context) }
    }
    Column(
        Modifier.fillMaxSize().safeDrawingPadding().padding(20.dp),
        verticalArrangement = Arrangement.spacedBy(14.dp)
    ) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            IconAction(Glyph.Back, "Back", onBack)
            Text("Scan", style = MaterialTheme.typography.titleLarge)
        }
        PageThumbnail(
            id,
            Modifier.align(Alignment.CenterHorizontally).size(220.dp, 170.dp)
        )
        val unsure = how == "unsure"
        TextButton(
            onClick = onLanguage,
            enabled = !busy,
            colors = ButtonDefaults.textButtonColors(
                containerColor = if (unsure) Color(0xFFFFEDB0) else MaterialTheme.colorScheme.surfaceContainerHigh,
                contentColor = if (unsure) Color(0xFF3D2E00) else MaterialTheme.colorScheme.onSurface
            ),
            modifier = Modifier.align(Alignment.CenterHorizontally).heightIn(min = 48.dp)
        ) {
            Box {
                Text("🌐")
                if (unsure) Box(
                    Modifier.align(Alignment.TopEnd).offset(x = 5.dp, y = (-3).dp).size(11.dp)
                        .background(Color(0xFFE8890C), CircleShape)
                )
            }
            Spacer(Modifier.width(10.dp))
            Text(
                when (how) {
                    "detected" -> "Detected $language · Change"
                    "unsure" -> "Language not detected · Choose"
                    else -> "Read as $language · Change"
                }
            )
        }
        if (busy) LinearProgressIndicator(Modifier.fillMaxWidth())
        if (status.isNotEmpty()) Text(status)
        // The box takes what is left, so long text scrolls and the bar stays on screen.
        Box(Modifier.weight(1f).fillMaxWidth().glass()) {
            SelectionContainer {
                Text(
                    text,
                    Modifier.fillMaxWidth().verticalScroll(rememberScrollState()).padding(18.dp),
                    style = MaterialTheme.typography.bodyLarge.copy(textDirection = TextDirection.Content)
                )
            }
        }
        Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            val ready = !busy && text.isNotBlank()
            Pill("Copy", Glyph.Copy, Mint, Modifier.weight(1f), ready, true, onCopy)
            Pill("Fix words", Glyph.Pen, Lavender, Modifier.weight(1f), ready, true, onFix)
            Pill("Share", Glyph.Export, Peach, Modifier.weight(1f), !busy, true) { sharing = true }
        }
    }
    if (sharing && !appCovered) {
        AlertDialog(
            onDismissRequest = { sharing = false },
            title = { Text("Share") },
            text = {
                Column {
                    TextButton(onClick = { sharing = false; onSharePdf() }) { Text("Share as PDF") }
                    TextButton(onClick = { sharing = false; onShareImage() }) { Text("Share as image") }
                    TextButton(onClick = { sharing = false; saving = true }) { Text("Save to device") }
                    if (onCapsule != null) {
                        TextButton(onClick = { sharing = false; onCapsule() }) { Text("Send to Capsule") }
                    }
                    if (linked) {
                        TextButton(onClick = { sharing = false; onNote() }) { Text("Save note to MuCephei") }
                    }
                }
            },
            confirmButton = {},
            dismissButton = { TextButton(onClick = { sharing = false }) { Text("Cancel") } }
        )
    }
    if (saving && !appCovered) {
        AlertDialog(
            onDismissRequest = { saving = false },
            title = { Text("Save to device") },
            text = {
                Column {
                    TextButton(onClick = { saving = false; onSavePdf() }) { Text("PDF") }
                    TextButton(onClick = { saving = false; onSaveImage() }) { Text("Image") }
                }
            },
            confirmButton = {},
            dismissButton = { TextButton(onClick = { saving = false }) { Text("Cancel") } }
        )
    }
}
