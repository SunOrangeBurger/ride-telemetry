package dev.ridetelemetry.analytics

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.geometry.toRect
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextMeasurer
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.drawText
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.unit.toSize
import dev.ridetelemetry.common.Signal
import dev.ridetelemetry.common.TraceMetric
import dev.ridetelemetry.store.RoutePoint
import kotlin.math.floor
import kotlin.math.log10
import kotlin.math.pow

private val Quiet = Color(0xFF6B675F)
private val Ramp = listOf(Color(0xFF7A4B12), Signal.Amber, Color(0xFFFFF4D6))

/** The colour of a value between 0 and 1. More of the metric is always brighter or stronger. */
internal fun TraceMetric.color(fraction: Float): Color {
    val f = fraction.coerceIn(0f, 1f)
    return when (this) {
        TraceMetric.ELEVATION, TraceMetric.SPEED -> if (f < 0.5f) lerp(Ramp[0], Ramp[1], f * 2) else lerp(Ramp[1], Ramp[2], f * 2 - 1)
        TraceMetric.BRAKING -> lerp(Quiet, Signal.Stop, f)
        TraceMetric.CORNERING -> lerp(Quiet, Signal.Go, f)
        TraceMetric.NONE -> Signal.Amber
    }
}

/**
 * The path ridden, drawn in 2.5D: seen from an angle, with [height] raising the line off
 * the ground and [color] tinting it. Drag sideways to turn it. [marker] is a vertex index.
 */
@Composable
internal fun PathTrace(
    route: List<RoutePoint>,
    height: TraceMetric,
    color: TraceMetric,
    marker: Int?,
    description: String,
    modifier: Modifier = Modifier,
) {
    var turn by rememberSaveable { mutableFloatStateOf(0.35f) }
    var size by remember { mutableStateOf(Size.Zero) }
    val text = rememberTextMeasurer()
    // Colours are worked out once, and positions only when the view turns.
    val colors = remember(route, color) {
        val full = color.fullScale(route)
        route.map { color.color(color.of(it) / full) }
    }
    val trace = remember(route, height, turn, size) { projectTrace(route, height, turn, size) }
    val curtain = remember(trace) { curtain(trace) }

    Canvas(
        modifier
            .onSizeChanged { size = it.toSize() }
            .semantics { contentDescription = description }
            .pointerInput(Unit) {
                detectHorizontalDragGestures { change, dx ->
                    change.consume()
                    turn += dx / 300.dp.toPx() * Math.PI.toFloat()
                }
            },
    ) {
        if (size.isEmpty()) return@Canvas
        drawGround(trace, text)
        if (height != TraceMetric.NONE) drawPath(curtain, Signal.Ink.copy(alpha = 0.10f))
        for (i in 1 until route.size) {
            // Where GPS was lost the way is a guess, so it is drawn thin and grey.
            val guess = route[i].interpolated || route[i - 1].interpolated
            drawLine(
                if (guess) Quiet else colors[i],
                Offset(trace.x[i - 1], trace.top[i - 1]),
                Offset(trace.x[i], trace.top[i]),
                (if (guess) 1.5.dp else 3.5.dp).toPx(),
                StrokeCap.Round,
            )
        }
        if (route.isNotEmpty()) {
            drawCircle(Signal.Ink, 4.dp.toPx(), Offset(trace.x[0], trace.top[0]))
        }
        if (marker != null && marker in route.indices) {
            val at = Offset(trace.x[marker], trace.top[marker])
            drawLine(Signal.Ink, at, Offset(at.x, trace.ground[marker]), 1.5.dp.toPx())
            drawCircle(Color.Black, 9.dp.toPx(), at)
            drawCircle(Signal.Ink, 7.dp.toPx(), at)
        }
    }
}

/** The sheet between the line and the ground, as one shape, so it takes a single draw call. */
private fun curtain(t: ProjectedTrace) = Path().apply {
    for (i in 1 until t.x.size) {
        // All pieces wind the same way; opposite ones would cancel out where they overlap.
        val (a, b) = if (t.x[i] >= t.x[i - 1]) i - 1 to i else i to i - 1
        moveTo(t.x[a], t.top[a])
        lineTo(t.x[b], t.top[b])
        lineTo(t.x[b], t.ground[b])
        lineTo(t.x[a], t.ground[a])
        close()
    }
}

private fun DrawScope.drawGround(trace: ProjectedTrace, text: TextMeasurer) {
    val r = trace.radius
    val step = roundStep(r / 3)
    val count = floor(r / step).toInt()
    for (i in -count..count) {
        val d = i * step
        drawLine(Signal.Track, trace.onGround(d, -r), trace.onGround(d, r))
        drawLine(Signal.Track, trace.onGround(-r, d), trace.onGround(r, d))
    }
    val label = text.measure("N", TextStyle(color = Signal.Muted, fontSize = 13.sp))
    val north = trace.onGround(0f, r * 1.02f) - Offset(label.size.width / 2f, label.size.height / 2f)
    if (size.toRect().contains(north)) drawText(label, topLeft = north)
}

/** The nearest 1, 2 or 5 times a power of ten below [x]. */
private fun roundStep(x: Float): Float {
    val p = 10f.pow(floor(log10(x)))
    return p * if (x / p >= 5) 5 else if (x / p >= 2) 2 else 1
}
