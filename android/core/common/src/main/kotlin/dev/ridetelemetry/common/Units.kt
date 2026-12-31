package dev.ridetelemetry.common

import java.util.Locale
import kotlin.math.roundToInt

/** Display units. Everything stored or computed is in SI units. */
enum class Units(val speedLabel: String, val distanceLabel: String, val heightLabel: String) {
    METRIC("km/h", "km", "m"),
    IMPERIAL("mph", "mi", "ft"),
    ;

    fun speed(mps: Double): Int = (mps * if (this == METRIC) 3.6 else 2.236_936).roundToInt()

    fun distance(meters: Double): String {
        val d = meters / if (this == METRIC) 1000.0 else 1609.344
        return String.format(Locale.getDefault(), if (d < 100) "%.2f" else "%.0f", d)
    }

    fun height(meters: Double): Int = (meters * if (this == METRIC) 1.0 else 3.28084).roundToInt()

    fun speedText(mps: Double) = "${speed(mps)} $speedLabel"
    fun distanceText(meters: Double) = "${distance(meters)} $distanceLabel"
    fun heightText(meters: Double) = "${height(meters)} $heightLabel"
}

fun durationText(ms: Long): String {
    val s = ms / 1000
    val h = s / 3600
    return if (h > 0) "%d:%02d:%02d".format(h, s / 60 % 60, s % 60) else "%d:%02d".format(s / 60, s % 60)
}

fun gText(g: Double): String = String.format(Locale.getDefault(), "%.2f", g)

fun splitText(ms: Long?): String =
    if (ms == null) "–" else String.format(Locale.getDefault(), "%.1f s", ms / 1000.0)
