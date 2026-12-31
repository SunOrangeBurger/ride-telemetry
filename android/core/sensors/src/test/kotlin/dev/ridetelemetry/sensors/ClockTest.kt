package dev.ridetelemetry.sensors

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class ClockTest {
    private val started = 50_000L
    private val now = 80_000L

    @Test
    fun `a fix keeps its own time, even when it arrives late`() {
        assertEquals(79_400L, fixTimeMs(79_400, now, started))
        assertEquals(55_000L, fixTimeMs(55_000, now, started))
    }

    @Test
    fun `a fix stamped with the wrong clock counts from its arrival`() {
        assertEquals(now, fixTimeMs(1_798_742_337_365, now, started))
        assertEquals(now, fixTimeMs(0, now, started))
    }

    @Test
    fun `a remembered fix from before the ride is ignored`() {
        assertNull(fixTimeMs(20_000, now, started))
    }
}
