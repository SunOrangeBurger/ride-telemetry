package dev.ridetelemetry.sensors

private const val MAX_AHEAD_MS = 1000L

/**
 * When a GPS fix was taken, in milliseconds since boot, or null if it should be ignored.
 *
 * Fixes may arrive late in a batch, so an old time is kept. Some phones stamp fixes with
 * another clock or not at all; those count from their arrival. A fix from before the
 * ride is one the phone remembered, and may be from another place.
 */
internal fun fixTimeMs(stampMs: Long, nowMs: Long, startedMs: Long): Long? = when {
    stampMs <= 0 || stampMs > nowMs + MAX_AHEAD_MS -> nowMs
    stampMs < startedMs -> null
    else -> stampMs
}
