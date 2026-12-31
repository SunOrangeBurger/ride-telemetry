package dev.ridetelemetry.analytics

import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import dev.ridetelemetry.common.TraceMetric
import dev.ridetelemetry.store.RoutePoint
import kotlin.math.abs
import kotlin.math.cos
import kotlin.math.hypot
import kotlin.math.sin

/** The path trace in screen coordinates: each vertex has a spot on the ground and one above it. */
internal class ProjectedTrace(
    val x: FloatArray,
    val top: FloatArray,
    val ground: FloatArray,
    /** Maps metres east and north of the ride's centre to the ground on screen. */
    val onGround: (east: Float, north: Float) -> Offset,
    /** Distance from the centre to the furthest vertex, in metres. */
    val radius: Float,
)

/** How far the view is tipped over: 1 looks straight down, 0 along the ground. */
private const val TILT = 0.5f
private const val MARGIN = 0.06f
private const val LIFT = 0.24f

internal fun TraceMetric.of(p: RoutePoint): Float = when (this) {
    TraceMetric.ELEVATION -> p.heightM
    TraceMetric.SPEED -> p.speedMps
    TraceMetric.BRAKING -> (-p.longG).coerceAtLeast(0f)
    TraceMetric.CORNERING -> abs(p.latG)
    TraceMetric.NONE -> 0f
}

/** The smallest full scale, so that a flat road does not turn into mountains. */
private val TraceMetric.minScale: Float
    get() = when (this) {
        TraceMetric.ELEVATION -> 40f
        TraceMetric.SPEED -> 14f
        TraceMetric.BRAKING, TraceMetric.CORNERING -> 0.6f
        TraceMetric.NONE -> 1f
    }

internal fun TraceMetric.fullScale(route: List<RoutePoint>): Float =
    maxOf(minScale, route.maxOfOrNull { of(it) } ?: 0f)

/** Projects [route] seen from an angle, turned by [turn] radians. The size does not change while turning. */
internal fun projectTrace(route: List<RoutePoint>, height: TraceMetric, turn: Float, screen: Size): ProjectedTrace {
    val n = route.size
    val east = if (n == 0) 0f else (route.minOf { it.eastM } + route.maxOf { it.eastM }) / 2
    val north = if (n == 0) 0f else (route.minOf { it.northM } + route.maxOf { it.northM }) / 2
    val radius = maxOf(10f, route.maxOfOrNull { hypot(it.eastM - east, it.northM - north) } ?: 0f)

    val lift = if (height == TraceMetric.NONE) 0f else screen.height * LIFT
    val width = screen.width * (1 - 2 * MARGIN)
    val depth = screen.height * (1 - 2 * MARGIN) - lift
    val scale = minOf(width / (2 * radius), depth / (2 * radius * TILT))
    val centerX = screen.width / 2
    val centerY = (screen.height + lift) / 2
    val (sin, cos) = sin(turn) to cos(turn)
    val onGround = { e: Float, nn: Float ->
        Offset(centerX + (cos * e - sin * nn) * scale, centerY - (sin * e + cos * nn) * scale * TILT)
    }

    val full = height.fullScale(route)
    val x = FloatArray(n)
    val top = FloatArray(n)
    val ground = FloatArray(n)
    for (i in 0 until n) {
        val p = onGround(route[i].eastM - east, route[i].northM - north)
        x[i] = p.x
        ground[i] = p.y
        top[i] = p.y - height.of(route[i]) / full * lift
    }
    return ProjectedTrace(x, top, ground, onGround, radius)
}
