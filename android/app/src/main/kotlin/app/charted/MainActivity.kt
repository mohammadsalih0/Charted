package app.charted

import androidx.compose.foundation.layout.width
import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.togetherWith
import android.os.Bundle
import android.content.ActivityNotFoundException
import android.content.Context
import android.net.Uri
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import androidx.compose.ui.geometry.Offset
import androidx.core.content.FileProvider
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.TextButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.LocalTextStyle
import androidx.compose.ui.text.style.TextDirection
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import java.io.File
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import uniffi.charted_ffi.Charted
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.ui.Modifier
import uniffi.charted_ffi.detectLanguage
import uniffi.charted_ffi.detectScript
import uniffi.charted_ffi.detectionModels
import uniffi.charted_ffi.findPage

/** Asks for the screen's fastest mode at its present resolution. The system may still refuse, e.g. to save battery. */
@Suppress("DEPRECATION")
private fun ComponentActivity.useFastestRefreshRate() {
    val screen = windowManager.defaultDisplay
    val now = screen.mode
    val best = screen.supportedModes
        .filter { it.physicalWidth == now.physicalWidth && it.physicalHeight == now.physicalHeight }
        .maxByOrNull { it.refreshRate } ?: return
    window.attributes = window.attributes.apply { preferredDisplayModeId = best.modeId }
}

class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        enableEdgeToEdge()
        useFastestRefreshRate()
        super.onCreate(savedInstanceState)
        setContent {
            ChartedTheme {
                Surface(Modifier.fillMaxSize()) {
                    LockGate { ImportScreen(); UpdatePrompt() }
                }
            }
        }
    }
}

/** Copies the models that are needed out of the APK, because Tesseract needs real files. */
internal fun openCharted(context: Context, languages: List<String> = emptyList()): Charted {
    val tessdata = File(context.filesDir, "tessdata").apply { mkdirs() }
    LANGUAGES.filter { it.code in languages }.forEach { installModel(context, it.model) }
    return Charted(libraryDir(context), tessdata.path, LockKey.stored(context))
}

private fun installModel(context: Context, name: String): File {
    val tessdata = File(context.filesDir, "tessdata").apply { mkdirs() }
    val model = File(tessdata, "$name.traineddata")
    if (!model.exists()) {
        val part = File(tessdata, "$name.part")
        context.assets.open("tessdata/$name.traineddata").use { input -> part.outputStream().use { input.copyTo(it) } }
        check(part.renameTo(model)) { "Could not install a language model" }
    }
    return tessdata
}

/** The page's language, or null when it is not clear. Never stops a scan: any failure means "not clear". */
private fun detect(context: Context, image: ByteArray): String? = runCatching {
    val tessdata = installModel(context, "osd").path
    val script = detectScript(image, tessdata)
    val needed = detectionModels(script)
    LANGUAGES.filter { it.code in needed }.forEach { installModel(context, it.model) }
    detectLanguage(image, tessdata, script).takeIf { code -> LANGUAGES.any { it.code == code } }
}.getOrNull()

private suspend fun saveImage(context: Context, id: String?, uri: Uri): String = withContext(Dispatchers.IO) {
    try {
        val bytes = pagePicture(context, checkNotNull(id)).first
        context.contentResolver.openOutputStream(uri, "wt")?.use { it.write(bytes) } ?: error("Could not open the file")
        "Image saved"
    } catch (e: Exception) {
        "Could not save the image: ${e.message}"
    }
}

/** The image waiting to be cropped; a file, so it survives turning the phone. */
private fun pendingFile(context: Context) = File(context.cacheDir, "pending.img")

private fun cameraFile(context: Context) =
    File(context.cacheDir, "camera/photo.jpg").apply { parentFile?.mkdirs() }

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun ImportScreen() {
    val context = LocalContext.current.applicationContext
    val clipboard = LocalClipboardManager.current
    val scope = rememberCoroutineScope()
    var status by rememberSaveable { mutableStateOf("") }
    var scanId by rememberSaveable { mutableStateOf<String?>(null) }
    var text by rememberSaveable { mutableStateOf("") }
    var busy by remember { mutableStateOf(false) }
    val settings = remember { context.getSharedPreferences("settings", Context.MODE_PRIVATE) }
    var languages by remember {
        mutableStateOf(
            settings.getString("languages", "en").orEmpty().split(",")
                .filter { code -> LANGUAGES.any { it.code == code } }
                .ifEmpty { listOf("en") }
        )
    }
    var picking by rememberSaveable { mutableStateOf(false) }
    var cropping by rememberSaveable { mutableStateOf(false) }
    var found by rememberSaveable { mutableStateOf(floatArrayOf()) }
    var reviewing by rememberSaveable { mutableStateOf(false) }
    var settingUp by rememberSaveable { mutableStateOf(false) }
    var sending by rememberSaveable { mutableStateOf(false) }
    var noting by rememberSaveable { mutableStateOf(false) }
    var readAs by rememberSaveable { mutableStateOf("") }
    // How the language was settled: "detected", "unsure", or "" when the person chose it.
    var how by rememberSaveable { mutableStateOf("") }
    var rereading by rememberSaveable { mutableStateOf(false) }
    val hasMuCephei = remember { muCepheiInstalled(context) }
    val activity = LocalContext.current

    /** Keeps an upright copy of the image and opens the crop screen. */
    fun load(uri: Uri, fromCamera: Boolean) {
        busy = true
        status = "Opening…"
        scope.launch {
            try {
                withContext(Dispatchers.IO) {
                    val bytes = context.contentResolver.openInputStream(uri)?.use { it.readBytes() }
                        ?: error("Could not open the image")
                    val image = upright(bytes, limited(context))
                    pendingFile(context).writeBytes(image)
                    // Only a suggestion: if it fails, the whole image is offered.
                    found = runCatching { findPage(image).toFloatArray() }.getOrDefault(floatArrayOf())
                }
                status = ""
                cropping = true
            } catch (e: Exception) {
                status = "Could not open the image: ${e.message}"
            } finally {
                if (fromCamera) cameraFile(context).delete()
            }
            busy = false
        }
    }

    fun read(quarterTurns: Int, corners: List<Offset>) {
        cropping = false
        busy = true
        scanId = null
        text = ""
        status = if (limited(context)) "Reading…" else "Finding the language…"
        scope.launch {
            try {
                val (scan, found, used) = withContext(Dispatchers.IO) {
                    val image = straighten(pendingFile(context).readBytes(), quarterTurns, corners)
                    // Finding the language means reading the page once more.
                    val saving = limited(context)
                    val found = if (saving) null else detect(context, image)
                    // Not clear: fall back to what was used last.
                    val used = found?.let { listOf(it) } ?: languages
                    withContext(Dispatchers.Main) { status = "Reading…" }
                    Triple(openCharted(context, used).use { it.importImage(image, used) }, found, used)
                }
                languages = used
                settings.edit().putString("languages", used.joinToString(",")).apply()
                how = when {
                    found != null -> "detected"
                    limited(context) -> ""
                    else -> "unsure"
                }
                scanId = scan.id
                text = scan.text
                readAs = used.joinToString(",")
                status = if (scan.text.isBlank()) "No text found" else ""
            } catch (e: Exception) {
                status = "Could not read the image: ${e.message}"
            } finally {
                pendingFile(context).delete() // the scan keeps its own copy
            }
            busy = false
        }
    }

    /** Reads the stored picture again. The earlier reading moves to the trash, so it can be restored. */
    fun reread(id: String, codes: List<String>) {
        busy = true
        status = "Reading…"
        scope.launch {
            try {
                val scan = withContext(Dispatchers.IO) {
                    openCharted(context, codes).use { core ->
                        val title = core.scans(false, "").find { it.id == id }?.title.orEmpty()
                        val new = core.importImage(core.pageImage(id), codes)
                        if (title.isNotEmpty()) core.rename(new.id, title)
                        core.trash(id)
                        new
                    }
                }
                scanId = scan.id
                text = scan.text
                readAs = codes.joinToString(",")
                how = ""
                status = if (scan.text.isBlank()) "No text found" else "The earlier reading is in Trash"
            } catch (e: Exception) {
                status = "Could not read it again: ${e.message}"
            }
            busy = false
        }
    }

    val picker = rememberLauncherForActivityResult(ActivityResultContracts.GetContent()) { uri ->
        if (uri != null) load(uri, fromCamera = false)
    }

    fun cameraUri() = FileProvider.getUriForFile(context, "app.charted.files", cameraFile(context))

    val camera = rememberLauncherForActivityResult(ActivityResultContracts.TakePicture()) { taken ->
        if (taken) load(cameraUri(), fromCamera = true)
    }

    val pdfSaver = rememberLauncherForActivityResult(
        ActivityResultContracts.CreateDocument("application/pdf")
    ) { uri ->
        val id = scanId
        if (uri == null || id == null) return@rememberLauncherForActivityResult
        busy = true
        status = "Saving PDF…"
        scope.launch {
            status = try {
                withContext(Dispatchers.IO) {
                    val pdf = openCharted(context).use { it.exportPdf(id) }
                    context.contentResolver.openOutputStream(uri, "wt")?.use { it.write(pdf) }
                        ?: error("Could not open the file")
                }
                "PDF saved"
            } catch (e: Exception) {
                "Could not save the PDF: ${e.message}"
            }
            busy = false
        }
    }

    val jpegSaver = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument("image/jpeg")) { uri ->
        if (uri != null) scope.launch { status = saveImage(context, scanId, uri) }
    }
    val pngSaver = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument("image/png")) { uri ->
        if (uri != null) scope.launch { status = saveImage(context, scanId, uri) }
    }

    fun share(pdf: Boolean) {
        val id = scanId ?: return
        scope.launch {
            try {
                activity.startActivity(withContext(Dispatchers.IO) { shareFile(context, id, pdf) })
            } catch (e: Exception) {
                status = "Could not share: ${e.message}"
            }
        }
    }

    val sendId = scanId
    if (noting && sendId != null) NoteDialog(sendId, text, onDismiss = { noting = false })
    if (sending && sendId != null) {
        CapsuleDialog(
            onDismiss = { sending = false },
            onSend = { withPicture ->
                sending = false
                scope.launch {
                    try {
                        sendToMuCephei(activity, sendId, text, withPicture)
                    } catch (e: Exception) {
                        status = "Could not send to MuCephei. Open it once, then try again."
                    }
                }
            }
        )
    }
    if (picking) {
        LanguagePicker(
            chosen = languages,
            onDone = {
                languages = it
                settings.edit().putString("languages", it.joinToString(",")).apply()
                picking = false
            },
            onDismiss = { picking = false }
        )
    }

    val rereadId = scanId
    if (rereading && rereadId != null) {
        LanguagePicker(
            chosen = readAs.split(",").filter { it.isNotEmpty() },
            onDone = {
                rereading = false
                languages = it
                settings.edit().putString("languages", it.joinToString(",")).apply()
                reread(rereadId, it)
            },
            onDismiss = { rereading = false }
        )
    }

    val screen = when {
        cropping -> "crop"
        reviewing && scanId != null -> "review"
        settingUp -> "settings"
        scanId != null -> "result"
        else -> "home"
    }
    val close = { scanId = null; text = ""; status = "" }

    AnimatedContent(
        targetState = screen,
        transitionSpec = {
            // Going deeper drifts in from the end side, going back from the start side.
            fun depth(s: String) = when (s) { "home" -> 0; "review" -> 2; else -> 1 }
            val side = if (depth(targetState) >= depth(initialState)) 1 else -1
            (fadeIn(tween(220, delayMillis = 60)) + slideInHorizontally(tween(280)) { side * it / 12 }) togetherWith
                fadeOut(tween(90))
        },
        label = "screen"
    ) { shown ->
        when (shown) {
            "crop" -> {
                val preview by produceState<Bitmap?>(null) {
                    value = withContext(Dispatchers.IO) { BitmapFactory.decodeFile(pendingFile(context).path) }
                }
                BackHandler { cropping = false }
                preview?.let { CropScreen(it, found.toList(), onRead = ::read, onCancel = { cropping = false }) }
            }
            "review" -> scanId?.let { id ->
                ReviewScreen(id, onDone = { text = it; reviewing = false })
            }
            "settings" -> SettingsScreen(onBack = { settingUp = false })
            "result" -> scanId?.let { id ->
                BackHandler(onBack = close)
                ResultScreen(
                    id, text, status, busy,
                    language = readAs.split(",").mapNotNull { code -> LANGUAGES.find { it.code == code }?.name }.joinToString(", "),
                    how = how,
                    onLanguage = { rereading = true },
                    onBack = close,
                    onCopy = { clipboard.setText(AnnotatedString(text)); status = "Text copied" },
                    onFix = { reviewing = true },
                    onSharePdf = { share(true) },
                    onShareImage = { share(false) },
                    onSavePdf = { pdfSaver.launch("Scan.pdf") },
                    onSaveImage = {
                        val id = scanId
                        if (id != null) scope.launch {
                            try {
                                val png = withContext(Dispatchers.IO) { pagePicture(context, id).second }
                                if (png) pngSaver.launch("Scan.png") else jpegSaver.launch("Scan.jpg")
                            } catch (e: Exception) {
                                status = "Could not save the image: ${e.message}"
                            }
                        }
                    },
                    onCapsule = if (hasMuCephei) ({ sending = true }) else null,
                    onNote = { noting = true }
                )
            }
            else -> LibraryScreen(
                onOpen = { id, saved, codes -> scanId = id; text = saved; readAs = codes.joinToString(","); how = ""; status = "" },
                onSettings = { settingUp = true }
            ) {
                if (busy) LinearProgressIndicator(Modifier.fillMaxWidth())
                if (status.isNotEmpty()) Text(status)
                Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                    Pill("Scan a page", Glyph.Camera, Peach, Modifier.weight(1f), enabled = !busy) {
                        try {
                            camera.launch(cameraUri())
                        } catch (e: ActivityNotFoundException) {
                            status = "No camera app found"
                        }
                    }
                    Pill("Import", Glyph.Picture, Mint, Modifier.width(104.dp), enabled = !busy, stacked = true) {
                        picker.launch("image/*")
                    }
                }
            }
        }
    }
}
