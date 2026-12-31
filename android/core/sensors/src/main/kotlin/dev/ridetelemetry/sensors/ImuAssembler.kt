package dev.ridetelemetry.sensors

import dev.ridetelemetry.telemetry.ImuSample
import kotlin.math.abs

/**
 * Pairs acceleration with attitude. Android delivers them as separate streams, and with
 * batching on, in blocks that may arrive in either order.
 */
internal class ImuAssembler {
    private class Reading(val timeMs: Long, val v: FloatArray)

    private val accels = ArrayDeque<Reading>()
    private val rotations = ArrayDeque<Reading>()

    val pending: Int @Synchronized get() = accels.size

    @Synchronized
    fun addAccel(timeMs: Long, xyz: FloatArray) {
        accels.addLast(Reading(timeMs, xyz))
        while (accels.first().timeMs < timeMs - MAX_WAIT_MS) accels.removeFirst()
    }

    @Synchronized
    fun addRotation(timeMs: Long, wxyz: FloatArray) {
        rotations.addLast(Reading(timeMs, wxyz))
        while (rotations.first().timeMs < timeMs - MAX_WAIT_MS) rotations.removeFirst()
    }

    @Synchronized
    fun drain(): List<ImuSample> {
        val out = ArrayList<ImuSample>(accels.size)
        while (accels.isNotEmpty()) {
            val a = accels.first()
            // The nearest attitude is known once one at or after the sample has arrived,
            // or when the last one is as close as a sample interval gets.
            val newest = rotations.lastOrNull() ?: break
            if (newest.timeMs < a.timeMs - SAME_MOMENT_MS) break
            accels.removeFirst()
            while (rotations.size > 1 && abs(rotations[1].timeMs - a.timeMs) <= abs(rotations[0].timeMs - a.timeMs)) {
                rotations.removeFirst()
            }
            val r = rotations.first()
            if (abs(r.timeMs - a.timeMs) > MAX_APART_MS) continue
            out += ImuSample(
                timestampMs = a.timeMs.toULong(),
                linAccelX = a.v[0], linAccelY = a.v[1], linAccelZ = a.v[2],
                rotW = r.v[0], rotX = r.v[1], rotY = r.v[2], rotZ = r.v[3],
            )
        }
        return out
    }

    private companion object {
        const val SAME_MOMENT_MS = 10L
        const val MAX_APART_MS = 100L
        const val MAX_WAIT_MS = 1000L
    }
}
