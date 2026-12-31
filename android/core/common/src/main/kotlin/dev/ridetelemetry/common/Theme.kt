package dev.ridetelemetry.common

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.Typography
import androidx.compose.material3.darkColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.DeviceFontFamilyName
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.sp

/** Colours with a fixed meaning. All text colours reach at least 7:1 contrast on black. */
object Signal {
    val Amber = Color(0xFFFFB424)
    val Go = Color(0xFF4FD8A4)
    val Stop = Color(0xFFFF7A6B)
    val Ink = Color(0xFFF3F1EC)
    val Muted = Color(0xFFABA79E)
    val Track = Color(0xFF2A2824)
}

/** Narrow figures of equal width, so that a changing number does not jitter. */
val Figures = TextStyle(
    fontFamily = FontFamily(Font(DeviceFontFamilyName("sans-serif-condensed"), weight = FontWeight.Medium)),
    fontWeight = FontWeight.Medium,
    fontFeatureSettings = "tnum",
)

private val colors = darkColorScheme(
    primary = Signal.Amber,
    onPrimary = Color(0xFF241800),
    secondaryContainer = Color(0xFF3A2C0C),
    onSecondaryContainer = Signal.Amber,
    background = Color.Black,
    onBackground = Signal.Ink,
    surface = Color.Black,
    onSurface = Signal.Ink,
    onSurfaceVariant = Signal.Muted,
    surfaceContainer = Color(0xFF12110F),
    surfaceContainerHigh = Color(0xFF1B1A17),
    surfaceContainerHighest = Color(0xFF242220),
    outline = Color(0xFF6B675F),
    outlineVariant = Signal.Track,
    error = Signal.Stop,
    onError = Color(0xFF3A0500),
)

@Composable
fun RideTheme(content: @Composable () -> Unit) =
    MaterialTheme(colorScheme = colors, typography = Typography()) {
        // Sets the text colour too; without it, plain text would be black on black.
        Surface(Modifier.fillMaxSize(), content = content)
    }

/** A figure with its name, read out as one item. */
@Composable
fun Stat(label: String, value: String, modifier: Modifier = Modifier, large: Boolean = false) {
    Column(modifier.semantics(mergeDescendants = true) {}) {
        Text(value, style = Figures, fontSize = if (large) 34.sp else 22.sp, lineHeight = if (large) 38.sp else 26.sp)
        Text(label, style = MaterialTheme.typography.bodySmall, color = Signal.Muted)
    }
}
