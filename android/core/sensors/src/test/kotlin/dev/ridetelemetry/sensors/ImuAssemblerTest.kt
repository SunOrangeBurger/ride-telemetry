package dev.ridetelemetry.sensors

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class ImuAssemblerTest {
    private val assembler = ImuAssembler()

    private fun accel(ms: Long) = assembler.addAccel(ms, floatArrayOf(ms.toFloat(), 0f, 0f))
    private fun rotation(ms: Long) = assembler.addRotation(ms, floatArrayOf(1f, ms.toFloat(), 0f, 0f))

    @Test
    fun `pairs each acceleration with the attitude nearest in time`() {
        rotation(0)
        rotation(20)
        rotation(40)
        accel(9)
        accel(11)
        accel(38)
        assertEquals(listOf(0f, 20f, 40f), assembler.drain().map { it.rotX })
    }

    @Test
    fun `waits for attitudes that arrive in a later batch`() {
        rotation(0)
        accel(5)
        accel(100)
        assertEquals(listOf(5uL), assembler.drain().map { it.timestampMs })
        rotation(99)
        rotation(119)
        val late = assembler.drain()
        assertEquals(listOf(100uL), late.map { it.timestampMs })
        assertEquals(99f, late[0].rotX)
    }

    @Test
    fun `gives up on an attitude sensor that stopped`() {
        rotation(0)
        for (t in 1000L..3000L step 20) accel(t)
        assertTrue(assembler.drain().isEmpty())
        assertTrue("old samples must not pile up", assembler.pending <= 51)
    }

    @Test
    fun `drained samples are not returned twice`() {
        rotation(0)
        rotation(20)
        accel(10)
        assertEquals(1, assembler.drain().size)
        assertEquals(0, assembler.drain().size)
    }
}
