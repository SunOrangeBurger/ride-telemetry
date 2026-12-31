package dev.ridetelemetry.common

import org.junit.Assert.assertEquals
import org.junit.Before
import org.junit.Test
import java.util.Locale

class UnitsTest {
    @Before
    fun fixLocale() = Locale.setDefault(Locale.US)

    @Test
    fun `speed converts from metres per second`() {
        assertEquals(100, Units.METRIC.speed(27.7778))
        assertEquals(62, Units.IMPERIAL.speed(27.7778))
    }

    @Test
    fun `distance and height convert`() {
        assertEquals("12.35 km", Units.METRIC.distanceText(12_345.0))
        assertEquals("1.00 mi", Units.IMPERIAL.distanceText(1609.344))
        assertEquals("328 ft", Units.IMPERIAL.heightText(100.0))
    }

    @Test
    fun `durations show hours only when needed`() {
        assertEquals("0:05", durationText(5_400))
        assertEquals("59:59", durationText(3_599_000))
        assertEquals("1:00:00", durationText(3_600_000))
    }

    @Test
    fun `missing splits show a dash`() {
        assertEquals("–", splitText(null))
        assertEquals("3.8 s", splitText(3_770))
    }
}
