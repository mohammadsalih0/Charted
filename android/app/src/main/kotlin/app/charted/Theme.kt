package app.charted

import androidx.compose.ui.draw.alpha
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.unit.dp

// A star chart: brass instruments and sea glass on a night with no light at all.
private val Night = darkColorScheme(
    primary = Color(0xFFFFC9B0), onPrimary = Color(0xFF4A1D0A),
    background = Color.Black, onBackground = Color(0xFFF2F4F7),
    surface = Color.Black, onSurface = Color(0xFFF2F4F7),
    onSurfaceVariant = Color(0xFF9BA1AB), outline = Color.Transparent,
    surfaceContainerHigh = Color(0xFF14161A), error = Color(0xFFFF9C8F)
)

private val Day = lightColorScheme(
    primary = Color(0xFF8A3D1C), onPrimary = Color.White,
    background = Color.White, onBackground = Color(0xFF12161C),
    surface = Color.White, onSurface = Color(0xFF12161C),
    onSurfaceVariant = Color(0xFF6B7280), outline = Color.Transparent,
    surfaceContainerHigh = Color(0xFFF7F7F8), error = Color(0xFFA9231B)
)

/** A soft fill and the ink that reads on it; the same by day and night. */
class Soft(val fill: Color, val ink: Color)
val Peach = Soft(Color(0xFFFFD6C2), Color(0xFF5A230D))
val Mint = Soft(Color(0xFFD3F1E5), Color(0xFF0F4434))
val Lavender = Soft(Color(0xFFE6E0FF), Color(0xFF2D2168))

@Composable
fun Pill(words: String, glyph: Glyph, soft: Soft, modifier: Modifier = Modifier, enabled: Boolean = true, stacked: Boolean = false, onClick: () -> Unit) {
    val shape = RoundedCornerShape(32.dp)
    val base = modifier.height(64.dp).alpha(if (enabled) 1f else 0.4f).clip(shape).background(soft.fill)
        .clickable(enabled = enabled, role = Role.Button, onClick = onClick)
    if (stacked) {
        Column(base, Arrangement.Center, Alignment.CenterHorizontally) {
            GlyphIcon(glyph, soft.ink)
            Text(words, color = soft.ink, style = MaterialTheme.typography.labelMedium)
        }
    } else {
        Row(base, Arrangement.spacedBy(10.dp, Alignment.CenterHorizontally), Alignment.CenterVertically) {
            GlyphIcon(glyph, soft.ink)
            Text(words, color = soft.ink, style = MaterialTheme.typography.titleMedium)
        }
    }
}

@Composable
fun ChartedTheme(content: @Composable () -> Unit) {
    val base = Typography()
    MaterialTheme(
        colorScheme = if (isSystemInDarkTheme()) Night else Day,
        typography = base.copy(
            displayMedium = base.displayMedium.copy(fontFamily = FontFamily.Serif),
            titleLarge = base.titleLarge.copy(fontFamily = FontFamily.Serif)
        ),
        content = content
    )
}

/** The theme has no outline colour, which an off switch needs for its thumb and rim. */
@Composable
fun switchColours() = SwitchDefaults.colors(
    uncheckedThumbColor = MaterialTheme.colorScheme.onSurfaceVariant,
    uncheckedBorderColor = MaterialTheme.colorScheme.onSurfaceVariant,
    uncheckedTrackColor = MaterialTheme.colorScheme.surfaceContainerHigh
)

/** Rounds the corners and nothing else: elements sit directly on the page. */
fun Modifier.glass(corner: Int = 22): Modifier = clip(RoundedCornerShape(corner.dp))

enum class Glyph { Camera, Picture, Stack, Copy, Pen, Export, Send, Back, Gear, Trash, More, Search }

/** Line icons drawn here, so no icon library comes along. */
@Composable
fun GlyphIcon(glyph: Glyph, colour: Color) {
    Canvas(Modifier.size(26.dp)) {
        val u = size.width / 24f
        val line = Stroke(1.8f * u)
        fun l(a: Float, b: Float, c: Float, d: Float) = drawLine(colour, Offset(a * u, b * u), Offset(c * u, d * u), line.width)
        fun box(x: Float, y: Float, w: Float, h: Float) =
            drawRect(colour, Offset(x * u, y * u), Size(w * u, h * u), style = line)
        when (glyph) {
            Glyph.Camera -> { box(3f, 7f, 18f, 13f); l(8f, 7f, 10f, 4f); l(10f, 4f, 14f, 4f); l(14f, 4f, 16f, 7f); drawCircle(colour, 3.5f * u, Offset(12f * u, 13.5f * u), style = line) }
            Glyph.Picture -> { box(3f, 4f, 18f, 16f); l(4f, 18f, 10f, 11f); l(10f, 11f, 15f, 17f); l(13f, 15f, 16f, 12f); l(16f, 12f, 20f, 17f) }
            Glyph.Stack -> { box(4f, 8f, 13f, 13f); l(8f, 8f, 8f, 4f); l(8f, 4f, 20f, 4f); l(20f, 4f, 20f, 17f); l(20f, 17f, 17f, 17f) }
            Glyph.Copy -> { box(9f, 9f, 11f, 12f); l(5f, 15f, 4f, 15f); l(4f, 15f, 4f, 3f); l(4f, 3f, 15f, 3f); l(15f, 3f, 15f, 5f) }
            Glyph.Pen -> { l(4f, 20f, 8f, 19f); l(8f, 19f, 20f, 7f); l(20f, 7f, 17f, 4f); l(17f, 4f, 5f, 16f); l(5f, 16f, 4f, 20f) }
            Glyph.Send -> { l(3f, 4f, 21f, 12f); l(21f, 12f, 3f, 20f); l(3f, 20f, 6f, 12f); l(6f, 12f, 3f, 4f); l(6f, 12f, 21f, 12f) }
            Glyph.Back -> { l(15f, 5f, 8f, 12f); l(8f, 12f, 15f, 19f) }
            Glyph.Gear -> { l(4f, 7f, 20f, 7f); l(4f, 17f, 20f, 17f); drawCircle(colour, 3f * u, Offset(15f * u, 7f * u)); drawCircle(colour, 3f * u, Offset(9f * u, 17f * u)) }
            Glyph.Trash -> { l(4f, 7f, 20f, 7f); l(9f, 4f, 15f, 4f); box(6f, 7f, 12f, 14f) }
            Glyph.More -> listOf(5f, 12f, 19f).forEach { drawCircle(colour, 1.8f * u, Offset(12f * u, it * u)) }
            Glyph.Search -> { drawCircle(colour, 7f * u, Offset(11f * u, 11f * u), style = line); l(16f, 16f, 20f, 20f) }
            Glyph.Export -> { l(12f, 3f, 12f, 15f); l(7f, 8f, 12f, 3f); l(12f, 3f, 17f, 8f); l(4f, 14f, 4f, 21f); l(4f, 21f, 20f, 21f); l(20f, 21f, 20f, 14f) }
        }
    }
}

@Composable
fun IconAction(glyph: Glyph, label: String, onClick: () -> Unit) {
    // The arrow is nudged out so it lines up with the content's edge.
    val nudge = if (glyph == Glyph.Back) (-12).dp else 0.dp
    IconButton(onClick = onClick, modifier = Modifier.offset(x = nudge).semantics { contentDescription = label }) {
        GlyphIcon(glyph, MaterialTheme.colorScheme.onSurface)
    }
}

