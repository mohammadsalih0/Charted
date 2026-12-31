package app.charted

import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Matrix
import android.media.ExifInterface
import java.io.ByteArrayInputStream
import java.io.ByteArrayOutputStream

private const val MAX_SIDE = 4000

/** The longest side kept when "Optimize for limited resources" is on. */
private const val LIMITED_SIDE = 2400

fun limited(context: Context): Boolean =
    context.getSharedPreferences("settings", Context.MODE_PRIVATE).getBoolean("limited", false)

/**
 * The image as an upright PNG or JPEG, which is what the core reads. Camera
 * photos are usually stored sideways with a note (EXIF) saying how to turn them.
 */
fun upright(bytes: ByteArray, small: Boolean = false): ByteArray {
    val most = if (small) LIMITED_SIDE else MAX_SIDE
    val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
    BitmapFactory.decodeByteArray(bytes, 0, bytes.size, bounds)
    val orientation = runCatching {
        ExifInterface(ByteArrayInputStream(bytes))
            .getAttributeInt(ExifInterface.TAG_ORIENTATION, ExifInterface.ORIENTATION_NORMAL)
    }.getOrDefault(ExifInterface.ORIENTATION_NORMAL)

    val turned = orientation > ExifInterface.ORIENTATION_NORMAL
    val readable = bounds.outMimeType == "image/png" || bounds.outMimeType == "image/jpeg"
    val longest = maxOf(bounds.outWidth, bounds.outHeight)
    if (readable && !turned && longest <= most) return bytes

    var sample = 1
    // Normally the decoder's halving is enough. The small size is reached exactly.
    while (longest / sample > (if (small) most * 2 - 1 else most)) sample *= 2
    val options = BitmapFactory.Options().apply { inSampleSize = sample }
    val bitmap = BitmapFactory.decodeByteArray(bytes, 0, bytes.size, options)
        ?: error("This is not an image Charted can open")

    val matrix = Matrix()
    when (orientation) {
        ExifInterface.ORIENTATION_FLIP_HORIZONTAL -> matrix.postScale(-1f, 1f)
        ExifInterface.ORIENTATION_ROTATE_180 -> matrix.postRotate(180f)
        ExifInterface.ORIENTATION_FLIP_VERTICAL -> matrix.postScale(1f, -1f)
        ExifInterface.ORIENTATION_TRANSPOSE -> { matrix.postRotate(90f); matrix.postScale(-1f, 1f) }
        ExifInterface.ORIENTATION_ROTATE_90 -> matrix.postRotate(90f)
        ExifInterface.ORIENTATION_TRANSVERSE -> { matrix.postRotate(270f); matrix.postScale(-1f, 1f) }
        ExifInterface.ORIENTATION_ROTATE_270 -> matrix.postRotate(270f)
    }
    val scale = most.toFloat() / maxOf(bitmap.width, bitmap.height)
    if (scale < 1f) matrix.postScale(scale, scale)
    val result = Bitmap.createBitmap(bitmap, 0, 0, bitmap.width, bitmap.height, matrix, true)
    return ByteArrayOutputStream().also { result.compress(Bitmap.CompressFormat.JPEG, 95, it) }.toByteArray()
}
