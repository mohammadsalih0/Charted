package app.charted

import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Canvas as BitmapCanvas
import android.graphics.Matrix
import android.graphics.Paint
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.foundation.layout.*
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.listSaver
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import java.io.ByteArrayOutputStream
import kotlin.math.hypot
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt

/** Corners as fractions of the image: top left, top right, bottom right, bottom left. */
private val WHOLE = listOf(Offset(0f, 0f), Offset(1f, 0f), Offset(1f, 1f), Offset(0f, 1f))

/** Keeps the chosen corners when the phone is turned. */
private val CORNERS_SAVER = listSaver<List<Offset>, Float>(
    save = { corners -> corners.flatMap { listOf(it.x, it.y) } },
    restore = { saved -> saved.chunked(2) { Offset(it[0], it[1]) } }
)

/** The four corners still make a page: no crossed or folded edges. */
private fun convex(c: List<Offset>): Boolean = (0 until 4).all { i ->
    val a = c[i]
    val b = c[(i + 1) % 4]
    val d = c[(i + 2) % 4]
    (b.x - a.x) * (d.y - b.y) - (b.y - a.y) * (d.x - b.x) > 0.0005f
}

/**
 * Turns the image by quarter turns, then stretches the chosen four-sided area
 * into a rectangle. Returns [bytes] untouched if nothing was changed.
 */
fun straighten(bytes: ByteArray, quarterTurns: Int, corners: List<Offset>): ByteArray {
    if (quarterTurns % 4 == 0 && corners == WHOLE) return bytes
    val options = BitmapFactory.Options()
    var image = BitmapFactory.decodeByteArray(bytes, 0, bytes.size, options)
        ?: error("This is not an image Charted can open")
    val png = options.outMimeType == "image/png"
    if (quarterTurns % 4 != 0) {
        val turn = Matrix().apply { postRotate(90f * (quarterTurns % 4)) }
        image = Bitmap.createBitmap(image, 0, 0, image.width, image.height, turn, true)
    }
    if (corners != WHOLE) {
        val from = FloatArray(8)
        corners.forEachIndexed { i, c ->
            from[2 * i] = c.x * image.width
            from[2 * i + 1] = c.y * image.height
        }
        fun side(a: Int, b: Int) = hypot(from[2 * a] - from[2 * b], from[2 * a + 1] - from[2 * b + 1])
        val width = max(side(0, 1), side(3, 2)).roundToInt().coerceIn(1, 4000)
        val height = max(side(0, 3), side(1, 2)).roundToInt().coerceIn(1, 4000)
        val to = floatArrayOf(0f, 0f, width.toFloat(), 0f, width.toFloat(), height.toFloat(), 0f, height.toFloat())
        val matrix = Matrix()
        check(matrix.setPolyToPoly(from, 0, to, 0, 4)) { "Those corners do not make a page" }
        val flat = Bitmap.createBitmap(width, height, Bitmap.Config.ARGB_8888)
        BitmapCanvas(flat).drawBitmap(image, matrix, Paint(Paint.FILTER_BITMAP_FLAG))
        image = flat
    }
    val format = if (png) Bitmap.CompressFormat.PNG else Bitmap.CompressFormat.JPEG
    return ByteArrayOutputStream().also { image.compress(format, 95, it) }.toByteArray()
}

/** Lets the person turn the image and drag the corners onto the page before reading it. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
fun CropScreen(source: Bitmap, found: List<Float>, onRead: (Int, List<Offset>) -> Unit, onCancel: () -> Unit) {
    var turns by rememberSaveable { mutableStateOf(0) }
    var corners by rememberSaveable(stateSaver = CORNERS_SAVER) {
        mutableStateOf(
            found.chunked(2) { Offset(it[0], it[1]) }.takeIf { it.size == 4 && convex(it) } ?: WHOLE
        )
    }
    var dragged by remember { mutableStateOf(0) }
    val shown = remember(source, turns) {
        if (turns == 0) source
        else Bitmap.createBitmap(
            source, 0, 0, source.width, source.height,
            Matrix().apply { postRotate(90f * turns) }, true
        )
    }
    val picture = remember(shown) { shown.asImageBitmap() }
    val colour = MaterialTheme.colorScheme.primary
    BackHandler(onBack = onCancel)

    // Where the image sits inside the drawing area: offset and size in pixels.
    fun placed(width: Float, height: Float): Pair<Offset, Offset> {
        val scale = min(width / shown.width, height / shown.height)
        val size = Offset(shown.width * scale, shown.height * scale)
        return Offset((width - size.x) / 2, (height - size.y) / 2) to size
    }

    Column(Modifier.fillMaxSize().safeDrawingPadding().padding(16.dp)) {
        Text("Drag the corners onto the page")
        Canvas(
            Modifier.weight(1f).fillMaxWidth().padding(16.dp).pointerInput(shown) {
                detectDragGestures(
                    onDragStart = { at ->
                        val (origin, area) = placed(size.width.toFloat(), size.height.toFloat())
                        dragged = (0 until 4).minBy { i ->
                            val c = corners[i]
                            hypot(origin.x + c.x * area.x - at.x, origin.y + c.y * area.y - at.y)
                        }
                    },
                    onDrag = { change, amount ->
                        change.consume()
                        val (_, area) = placed(size.width.toFloat(), size.height.toFloat())
                        val old = corners[dragged]
                        val moved = Offset(
                            (old.x + amount.x / area.x).coerceIn(0f, 1f),
                            (old.y + amount.y / area.y).coerceIn(0f, 1f)
                        )
                        val next = corners.toMutableList().also { it[dragged] = moved }
                        if (convex(next)) corners = next
                    }
                )
            }
        ) {
            val (origin, area) = placed(size.width, size.height)
            drawImage(
                picture,
                dstOffset = IntOffset(origin.x.roundToInt(), origin.y.roundToInt()),
                dstSize = IntSize(area.x.roundToInt(), area.y.roundToInt())
            )
            val points = corners.map { Offset(origin.x + it.x * area.x, origin.y + it.y * area.y) }
            points.forEachIndexed { i, p ->
                drawLine(colour, p, points[(i + 1) % 4], strokeWidth = 3.dp.toPx())
                drawCircle(colour, radius = 12.dp.toPx(), center = p)
            }
        }
        FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Button(onClick = { onRead(turns, corners) }) { Text("Read") }
            OutlinedButton(onClick = { turns = (turns + 1) % 4
                // The corners turn with the picture; bottom left becomes top left.
                corners = listOf(3, 0, 1, 2).map { Offset(1f - corners[it].y, corners[it].x) }
             }) { Text("Rotate") }
            OutlinedButton(onClick = { corners = WHOLE }) { Text("Reset") }
            OutlinedButton(onClick = onCancel) { Text("Cancel") }
        }
    }
}
