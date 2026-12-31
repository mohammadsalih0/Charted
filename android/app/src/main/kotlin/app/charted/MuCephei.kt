package app.charted

import org.json.JSONObject
import androidx.activity.ComponentActivity
import androidx.compose.foundation.clickable
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleEventObserver
import kotlinx.coroutines.launch
import java.util.UUID
import java.util.Locale
import java.security.MessageDigest
import androidx.compose.ui.platform.LocalContext
import androidx.activity.result.contract.ActivityResultContracts
import androidx.activity.compose.rememberLauncherForActivityResult
import android.os.Build
import android.net.Uri
import android.graphics.BitmapFactory
import android.graphics.Bitmap
import android.content.ActivityNotFoundException
import android.content.ClipData
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import androidx.compose.foundation.layout.*
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.core.content.FileProvider
import java.io.File
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

private const val MUCEPHEI = "com.mucephei.app"

fun muCepheiInstalled(context: Context): Boolean =
    try {
        context.packageManager.getPackageInfo(MUCEPHEI, 0)
        true
    } catch (e: PackageManager.NameNotFoundException) {
        false
    }

/** Hands the text, and the page picture if wanted, to MuCephei's Capsule. */
suspend fun sendToMuCephei(context: Context, id: String, text: String, withPicture: Boolean) {
    val send = Intent(Intent.ACTION_SEND)
        .setClassName(MUCEPHEI, "$MUCEPHEI.ShareToCapsule")
        .putExtra(Intent.EXTRA_TEXT, text)
        .setType("text/plain")
    if (withPicture) {
        val (file, type) = withContext(Dispatchers.IO) {
            val bytes = openCharted(context).use { it.pageImage(id) }
            val png = bytes.firstOrNull() == 0x89.toByte()
            val folder = File(context.cacheDir, "share").apply { mkdirs() }
            folder.listFiles()?.forEach { it.delete() }
            // MuCephei keeps attachments by file name, so the name must be unique.
            val file = File(folder, "charted-$id." + if (png) "png" else "jpg")
            file.writeBytes(bytes)
            file to if (png) "image/png" else "image/jpeg"
        }
        val uri = FileProvider.getUriForFile(context, "app.charted.files", file)
        send.setType(type).putExtra(Intent.EXTRA_STREAM, uri)
            .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
        send.clipData = ClipData.newRawUri(null, uri)
    }
    context.startActivity(send)
}

private const val PAIR = "app.link.v1.PAIR"
private val LINK = Uri.parse("content://$MUCEPHEI.link")

/** One Link API call. Null when MuCephei cannot be reached or is too old. */
private fun call(context: Context, op: String, args: JSONObject): JSONObject? = runCatching {
    val request = JSONObject().put("link", 1).put("args", args).toString()
    context.contentResolver.call(LINK, op, request, null)?.getString("response")?.let(::JSONObject)
}.getOrNull()

internal fun muCepheiLinked(context: Context): Boolean =
    call(context, "meta.hello", JSONObject())?.optJSONObject("result")?.optBoolean("linked") == true

/** The same six digits MuCephei shows, worked out from both apps' signing certificates. */
@Suppress("DEPRECATION")
private fun pairingCode(context: Context): String {
    val pm = context.packageManager
    val data = listOf(context.packageName, MUCEPHEI).sorted().joinToString("|") { name ->
        val signatures = if (Build.VERSION.SDK_INT >= 28) {
            pm.getPackageInfo(name, PackageManager.GET_SIGNING_CERTIFICATES).signingInfo?.apkContentsSigners
        } else {
            pm.getPackageInfo(name, PackageManager.GET_SIGNATURES).signatures
        }
        name + ":" + (signatures ?: emptyArray()).map { sha256(it.toByteArray()).hex() }.toSet().sorted().joinToString(",")
    }
    val d = sha256(data.toByteArray())
    var n = 0L
    for (i in 0..3) n = (n shl 8) or (d[i].toLong() and 0xFF)
    val six = (n % 1_000_000).toInt()
    return String.format(Locale.ROOT, "%03d %03d", six / 1000, six % 1000)
}

private fun sha256(bytes: ByteArray) = MessageDigest.getInstance("SHA-256").digest(bytes)
private fun ByteArray.hex() = joinToString("") { String.format(Locale.ROOT, "%02x", it) }

/** Saves the scan as a private note without leaving Charted. Returns what to tell the person. */
private fun saveNote(context: Context, id: String, text: String, withPicture: Boolean): String {
    // The same scan with the same text is the same note, so a second tap adds nothing.
    val noteId = UUID.nameUUIDFromBytes("$id\n$text".toByteArray()).toString()
    val title = text.lineSequence().map { it.trim() }.firstOrNull { it.isNotEmpty() }?.take(80) ?: "Scan"
    val args = JSONObject().put("id", noteId).put("title", title).put("text", text).put("folder", "Scans")
    var file: File? = null
    var uri: Uri? = null
    try {
        if (withPicture) {
            val bytes = openCharted(context).use { it.pageImage(id) }
            // MuCephei takes a JPEG of at most 4096 pixels a side.
            var sample = 1
            val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
            BitmapFactory.decodeByteArray(bytes, 0, bytes.size, bounds)
            while (maxOf(bounds.outWidth, bounds.outHeight) / sample > 3000) sample *= 2
            val bitmap = BitmapFactory.decodeByteArray(bytes, 0, bytes.size, BitmapFactory.Options().apply { inSampleSize = sample })
                ?: error("Could not read the page picture")
            val folder = File(context.cacheDir, "share").apply { mkdirs() }
            val target = File(folder, "charted-link.jpg")
            file = target
            target.outputStream().use { bitmap.compress(Bitmap.CompressFormat.JPEG, 90, it) }
            val shared = FileProvider.getUriForFile(context, "app.charted.files", target)
            uri = shared
            context.grantUriPermission(MUCEPHEI, shared, Intent.FLAG_GRANT_READ_URI_PERMISSION)
            args.put("image_uri", shared.toString()).put("image_mime", "image/jpeg")
        }
        val reply = call(context, "notes.create", args) ?: return "MuCephei could not be reached"
        if (!reply.optBoolean("ok")) return reply.optJSONObject("error")?.optString("message") ?: "MuCephei could not save the note"
        val result = reply.optJSONObject("result")
        return when {
            result?.optBoolean("created") != true -> "This scan is already in MuCephei"
            withPicture && !result.optBoolean("image_saved") -> "Saved to MuCephei without the picture"
            else -> "Saved to MuCephei"
        }
    } finally {
        uri?.let { context.revokeUriPermission(it, Intent.FLAG_GRANT_READ_URI_PERMISSION) }
        file?.delete()
    }
}

@Composable
private fun PictureSwitch(on: Boolean, change: (Boolean) -> Unit) {
    Row(
        horizontalArrangement = Arrangement.SpaceBetween,
        verticalAlignment = Alignment.CenterVertically,
        modifier = Modifier.fillMaxWidth()
    ) {
        Text("Include page picture")
        Switch(checked = on, onCheckedChange = change, colors = switchColours())
    }
}

/** Opens MuCephei with the scan, which saves it through Capsule. */
@Composable
fun CapsuleDialog(onDismiss: () -> Unit, onSend: (Boolean) -> Unit) {
    var picture by remember { mutableStateOf(true) }
    if (appCovered) return
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text("Send to Capsule") },
        text = { PictureSwitch(picture) { picture = it } },
        confirmButton = { TextButton(onClick = { onSend(picture) }) { Text("Send") } },
        dismissButton = { TextButton(onClick = onDismiss) { Text("Cancel") } }
    )
}

/** Saves a note in a linked MuCephei without leaving Charted. */
@Composable
fun NoteDialog(id: String, text: String, onDismiss: () -> Unit) {
    val context = LocalContext.current.applicationContext
    val scope = rememberCoroutineScope()
    var picture by remember { mutableStateOf(true) }
    var message by remember { mutableStateOf("") }
    var working by remember { mutableStateOf(false) }
    if (appCovered) return
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text("Save note to MuCephei") },
        text = {
            Column {
                PictureSwitch(picture) { picture = it }
                if (message.isNotEmpty()) Text(message)
            }
        },
        confirmButton = {
            TextButton(
                enabled = !working,
                onClick = {
                    working = true
                    scope.launch {
                        message = withContext(Dispatchers.IO) {
                            runCatching { saveNote(context, id, text, picture) }.getOrElse { "Could not save: ${it.message}" }
                        }
                        working = false
                    }
                }
            ) { Text("Save note") }
        },
        dismissButton = { TextButton(onClick = onDismiss) { Text("Close") } }
    )
}

private const val MUCEPHEI_DOWNLOAD = "https://github.com/mohammadsalih0/MuCephei/releases/latest"

/** The MuCephei row in Settings. Tapping it opens the linking sheet. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun LinkSetting() {
    val activity = LocalContext.current as ComponentActivity
    val context = activity.applicationContext
    val scope = rememberCoroutineScope()
    var installed by remember { mutableStateOf(muCepheiInstalled(context)) }
    var isLinked by remember { mutableStateOf<Boolean?>(null) }
    var message by remember { mutableStateOf("") }
    var open by rememberSaveable { mutableStateOf(false) }
    var tick by remember { mutableIntStateOf(0) }

    // MuCephei can be installed, linked or unlinked while Charted is away.
    DisposableEffect(activity) {
        val observer = LifecycleEventObserver { _, event -> if (event == Lifecycle.Event.ON_RESUME) tick++ }
        activity.lifecycle.addObserver(observer)
        onDispose { activity.lifecycle.removeObserver(observer) }
    }
    LaunchedEffect(tick) {
        installed = muCepheiInstalled(context)
        isLinked = if (installed) withContext(Dispatchers.IO) { muCepheiLinked(context) } else false
    }
    val pair = rememberLauncherForActivityResult(ActivityResultContracts.StartActivityForResult()) { tick++ }

    Text(
        when {
            !installed -> "MuCephei is not installed."
            isLinked == null -> "Checking MuCephei…"
            isLinked == true -> "MuCephei is linked."
            else -> "MuCephei is not linked."
        },
        Modifier.fillMaxWidth().clickable(role = Role.Button, onClickLabel = "Open MuCephei linking") {
            message = ""
            open = true
        }.padding(vertical = 14.dp)
    )

    if (!open || appCovered) return
    val sheet = rememberModalBottomSheetState(skipPartiallyExpanded = true)
    val close: () -> Unit = {
        scope.launch { sheet.hide() }.invokeOnCompletion { if (!sheet.isVisible) open = false }
    }
    ModalBottomSheet(
        onDismissRequest = { open = false },
        sheetState = sheet,
        shape = RoundedCornerShape(topStart = 28.dp, topEnd = 28.dp),
        // A shade above true black at night, so the sheet's edge can be seen.
        containerColor = if (isSystemInDarkTheme()) MaterialTheme.colorScheme.surfaceContainerHigh
        else MaterialTheme.colorScheme.surface,
        tonalElevation = 0.dp,
        dragHandle = null
    ) {
        Column(
            Modifier.fillMaxWidth().verticalScroll(rememberScrollState())
                .padding(start = 24.dp, end = 24.dp, top = 28.dp, bottom = 24.dp),
            verticalArrangement = Arrangement.spacedBy(16.dp)
        ) {
            when {
                !installed -> {
                    SheetTitle("MuCephei is not installed")
                    SheetText("Save scans into your MuCephei notes.")
                    SheetText("“Get MuCephei” opens its download page in your browser.")
                    SheetActions(close, "Get MuCephei", Mint) {
                        try {
                            activity.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(MUCEPHEI_DOWNLOAD)))
                        } catch (e: ActivityNotFoundException) {
                            message = "No browser could open the page"
                        }
                    }
                }
                isLinked == null -> {
                    SheetTitle("Checking MuCephei…")
                    SheetActions(close)
                }
                isLinked == true -> {
                    SheetTitle("Linked with MuCephei")
                    SheetText("“Save note to MuCephei” is now in the Share menu.")
                    SheetText("Charted may only add new notes.")
                    SheetText("To unlink, open “Link an app” in MuCephei’s settings.")
                    SheetActions(close, "Open MuCephei", Mint) {
                        val start = activity.packageManager.getLaunchIntentForPackage(MUCEPHEI)
                        if (start != null) activity.startActivity(start) else message = "MuCephei could not be opened"
                    }
                }
                else -> {
                    val sameKey = remember(tick) {
                        activity.packageManager.checkSignatures(activity.packageName, MUCEPHEI) ==
                            PackageManager.SIGNATURE_MATCH
                    }
                    val code = remember(tick) { runCatching { pairingCode(context) }.getOrNull() }
                    SheetTitle("Link MuCephei")
                    SheetText("Save scans as notes without leaving Charted.")
                    if (sameKey) {
                        SheetText("Both apps are signed by the same key, so this takes one tap.")
                    } else if (code != null) {
                        SheetText("If MuCephei shows a code, check that it matches.")
                        Text(
                            code,
                            Modifier.align(Alignment.CenterHorizontally),
                            style = MaterialTheme.typography.displaySmall.copy(
                                fontFamily = FontFamily.SansSerif,
                                fontWeight = FontWeight.Bold,
                                fontSize = 40.sp,
                                letterSpacing = 2.sp,
                                fontFeatureSettings = "tnum"
                            )
                        )
                    }
                    SheetText("Charted may only add new notes. It cannot read, change or delete them.")
                    SheetActions(close, "Link", Peach) {
                        message = ""
                        try {
                            pair.launch(Intent(PAIR).setPackage(MUCEPHEI))
                        } catch (e: ActivityNotFoundException) {
                            message = "Update MuCephei to link it"
                        }
                    }
                }
            }
            if (message.isNotEmpty()) SheetText(message)
        }
    }
}

@Composable
private fun SheetTitle(words: String) {
    Text(words, style = MaterialTheme.typography.titleLarge)
}

@Composable
private fun SheetText(words: String) {
    Text(words, style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
}

/** "Close", then the one thing this state offers, both at the end of the row. */
@Composable
private fun SheetActions(close: () -> Unit, words: String? = null, soft: Soft? = null, act: () -> Unit = {}) {
    Row(
        Modifier.fillMaxWidth().padding(top = 8.dp),
        horizontalArrangement = Arrangement.spacedBy(8.dp, Alignment.End)
    ) {
        TextButton(
            onClick = close,
            modifier = Modifier.height(48.dp),
            colors = ButtonDefaults.textButtonColors(contentColor = MaterialTheme.colorScheme.onSurface)
        ) { Text("Close") }
        if (words != null && soft != null) {
            TextButton(
                onClick = act,
                modifier = Modifier.height(48.dp),
                colors = ButtonDefaults.textButtonColors(containerColor = soft.fill, contentColor = soft.ink)
            ) { Text(words) }
        }
    }
}
