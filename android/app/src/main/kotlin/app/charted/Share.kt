package app.charted

import android.content.ClipData
import android.content.Context
import android.content.Intent
import androidx.core.content.FileProvider
import java.io.File

/** The stored page picture, and whether it is a PNG (otherwise a JPEG). */
fun pagePicture(context: Context, id: String): Pair<ByteArray, Boolean> {
    val bytes = openCharted(context).use { it.pageImage(id) }
    return bytes to (bytes.firstOrNull() == 0x89.toByte())
}

/** Writes the PDF or picture where another app may read it. Call off the UI thread. */
fun shareFile(context: Context, id: String, pdf: Boolean): Intent {
    val (bytes, type, name) = if (pdf) {
        Triple(openCharted(context).use { it.exportPdf(id) }, "application/pdf", "Scan.pdf")
    } else {
        val (picture, png) = pagePicture(context, id)
        Triple(picture, if (png) "image/png" else "image/jpeg", if (png) "Scan.png" else "Scan.jpg")
    }
    val folder = File(context.cacheDir, "share").apply { mkdirs() }
    folder.listFiles()?.forEach { it.delete() }
    val file = File(folder, name).apply { writeBytes(bytes) }
    val uri = FileProvider.getUriForFile(context, "app.charted.files", file)
    val send = Intent(Intent.ACTION_SEND).setType(type).putExtra(Intent.EXTRA_STREAM, uri)
        .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
    send.clipData = ClipData.newRawUri(null, uri)
    return Intent.createChooser(send, null)
}
