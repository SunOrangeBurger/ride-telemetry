package dev.ridetelemetry.analytics

import androidx.compose.ui.geometry.Size
import dev.ridetelemetry.common.TraceMetric
import dev.ridetelemetry.store.RoutePoint
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class TraceProjectionTest {
    private fun point(east: Float, north: Float, height: Float = 0f, speed: Float = 0f, g: Float = 0f) =
        RoutePoint(0uL, east, north, height, speed, g, 0f, false)

    private val screen = Size(400f, 300f)
    private val square = listOf(point(0f, 0f), point(1000f, 0f, 50f), point(1000f, 1000f), point(0f, 1000f))

    @Test
    fun `trace fits the screen from every side`() {
        for (turn in 0..350 step 10) {
            val p = projectTrace(square, TraceMetric.ELEVATION, Math.toRadians(turn.toDouble()).toFloat(), screen)
            for (i in square.indices) {
                assertTrue(p.x[i] in 0f..400f && p.top[i] in 0f..300f && p.ground[i] in 0f..300f)
            }
        }
    }

    @Test
    fun `north is up and east is right before turning`() {
        val p = projectTrace(square, TraceMetric.NONE, 0f, screen)
        assertTrue(p.x[1] > p.x[0])
        assertTrue(p.ground[3] < p.ground[0])
    }

    @Test
    fun `height metric lifts the trace off the ground`() {
        val line = listOf(point(0f, 0f, 0f, 5f), point(100f, 0f, 40f, 20f), point(200f, 0f, 0f, 0f))
        val byHeight = projectTrace(line, TraceMetric.ELEVATION, 0f, screen)
        assertEquals(byHeight.ground[0], byHeight.top[0], 0.01f)
        assertTrue(byHeight.top[1] < byHeight.ground[1] - 20)
        val flat = projectTrace(line, TraceMetric.NONE, 0f, screen)
        assertEquals(flat.ground[1], flat.top[1], 0.01f)
    }

    @Test
    fun `a flat road is not blown up into hills`() {
        val road = listOf(point(0f, 0f, 0f), point(5000f, 0f, 3f), point(9000f, 0f, 0f))
        val p = projectTrace(road, TraceMetric.ELEVATION, 0f, screen)
        assertTrue("rise ${p.ground[1] - p.top[1]}", p.ground[1] - p.top[1] < 15)
    }

    @Test
    fun `degenerate rides do not produce broken numbers`() {
        for (line in listOf(emptyList(), listOf(point(0f, 0f)), listOf(point(0f, 0f), point(0f, 0f)))) {
            val p = projectTrace(line, TraceMetric.ELEVATION, 1f, screen)
            assertTrue((p.x + p.top + p.ground).all { it.isFinite() })
        }
    }

    @Test
    fun `braking counts deceleration only`() {
        assertEquals(0.5f, TraceMetric.BRAKING.of(point(0f, 0f, g = -0.5f)), 0f)
        assertEquals(0f, TraceMetric.BRAKING.of(point(0f, 0f, g = 0.5f)), 0f)
    }
}
