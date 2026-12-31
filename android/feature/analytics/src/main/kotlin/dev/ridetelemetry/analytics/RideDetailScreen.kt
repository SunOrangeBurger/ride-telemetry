package dev.ridetelemetry.analytics

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Slider
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import dev.ridetelemetry.common.Settings
import dev.ridetelemetry.common.Signal
import dev.ridetelemetry.common.Stat
import dev.ridetelemetry.common.TraceMetric
import dev.ridetelemetry.common.Units
import dev.ridetelemetry.common.durationText
import dev.ridetelemetry.common.gText
import dev.ridetelemetry.common.splitText
import dev.ridetelemetry.store.RideSource
import dev.ridetelemetry.store.RoutePoint
import dev.ridetelemetry.telemetry.EventType
import dev.ridetelemetry.telemetry.RideEvent
import java.util.Locale
import kotlin.math.abs
import kotlin.math.roundToInt

@Composable
fun RideDetailScreen(
    detail: RideDetail,
    settings: Settings,
    onHeight: (TraceMetric) -> Unit,
    onColor: (TraceMetric) -> Unit,
    onShareGpx: (hideEnds: Boolean) -> Unit,
    onShareCsv: () -> Unit,
    onSaveRawLog: () -> Unit,
    onDelete: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val units = settings.units
    val ride = detail.ride
    Column(modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(bottom = 32.dp)) {
        Column(Modifier.padding(horizontal = 24.dp, vertical = 16.dp)) {
            Text(startText(ride), style = MaterialTheme.typography.titleLarge)
            val tag = if (ride.source == RideSource.REPLAY) "Replay, not counted in your totals" else ride.bikeTag
            if (tag.isNotEmpty()) Text(tag, color = Signal.Muted)
        }
        if (detail.route.size > 1) Trace(detail, settings, onHeight, onColor)

        Section("Ride") {
            StatRow(
                "Distance" to units.distanceText(ride.totals.distanceM),
                "Total time" to durationText(ride.totals.elapsedMs.toLong()),
                "Moving" to durationText(ride.totals.movingMs.toLong()),
            )
            StatRow(
                "Top speed" to units.speedText(ride.totals.topSpeedMps.toDouble()),
                "Average moving" to units.speedText(ride.avgMovingSpeedMps),
                "Climbed" to units.heightText(ride.totals.elevationGainM),
            )
        }
        Section("Forces") {
            StatRow(
                "Hardest braking" to "${gText(ride.totals.maxBrakeG.toDouble())} G",
                "Acceleration" to "${gText(ride.totals.maxAccelG.toDouble())} G",
                "Cornering" to "${gText(ride.totals.maxLateralG.toDouble())} G",
            )
            StatRow(
                "0–40 km/h" to splitText(ride.totals.best040Ms?.toLong()),
                "0–60 km/h" to splitText(ride.totals.best060Ms?.toLong()),
                "0–100 km/h" to splitText(ride.totals.best0100Ms?.toLong()),
            )
        }
        Section("Riding") {
            ride.smoothness?.let { Stat("Smoothness, out of 100", "$it", large = true) }
            Events(detail.events, ride.startMs.toLong(), units)
        }
        Share(detail, onShareGpx, onShareCsv, onSaveRawLog, onDelete)
    }
}

@Composable
private fun Trace(detail: RideDetail, settings: Settings, onHeight: (TraceMetric) -> Unit, onColor: (TraceMetric) -> Unit) {
    val route = detail.route
    var position by rememberSaveable { mutableFloatStateOf(0f) }
    val marker = (position * (route.size - 1)).roundToInt()
    PathTrace(
        route,
        settings.traceHeight,
        settings.traceColor,
        marker,
        "Path you rode, ${settings.units.distanceText(detail.ride.totals.distanceM)}",
        Modifier.fillMaxWidth().aspectRatio(1.15f),
    )
    Column(Modifier.padding(horizontal = 24.dp)) {
        val at = route[marker]
        PointReadout(at, settings.units)
        Slider(
            position,
            { position = it },
            Modifier.semantics { contentDescription = "Position along the ride" },
        )
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            MetricPicker("Height", settings.traceHeight, onHeight)
            MetricPicker("Colour", settings.traceColor, onColor)
        }
    }
}

@Composable
private fun PointReadout(p: RoutePoint, units: Units) {
    Row(Modifier.fillMaxWidth()) {
        Stat("Time", durationText(p.timeMs.toLong()), Modifier.weight(1f))
        Stat("Speed", units.speedText(p.speedMps.toDouble()), Modifier.weight(1.2f))
        Stat(if (p.longG < 0) "Braking" else "Accelerating", "${gText(abs(p.longG).toDouble())} G", Modifier.weight(1.1f))
        Stat("Height", units.heightText(p.heightM.toDouble()), Modifier.weight(0.8f))
    }
}

@Composable
private fun MetricPicker(name: String, selected: TraceMetric, onSelect: (TraceMetric) -> Unit) {
    var open by remember { mutableStateOf(false) }
    Box {
        OutlinedButton({ open = true }) { Text("$name: ${selected.label}") }
        DropdownMenu(open, { open = false }) {
            for (m in TraceMetric.entries) {
                val label = if (m == TraceMetric.NONE && name == "Colour") "Plain" else m.label
                DropdownMenuItem({ Text(label, color = if (m == selected) Signal.Amber else Signal.Ink) }, {
                    onSelect(m)
                    open = false
                })
            }
        }
    }
}

@Composable
private fun Section(title: String, content: @Composable () -> Unit) {
    Column(Modifier.padding(horizontal = 24.dp).padding(top = 28.dp), verticalArrangement = Arrangement.spacedBy(16.dp)) {
        HorizontalDivider()
        Text(title, style = MaterialTheme.typography.titleMedium)
        content()
    }
}

@Composable
private fun StatRow(vararg stats: Pair<String, String>) {
    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(12.dp)) {
        for ((label, value) in stats) Stat(label, value, Modifier.weight(1f))
    }
}

@Composable
private fun Events(events: List<RideEvent>, startMs: Long, units: Units) {
    if (events.isEmpty()) {
        Text("No hard braking, launches or cornering.", color = Signal.Muted)
        return
    }
    Column(verticalArrangement = Arrangement.spacedBy(14.dp)) {
        for (e in events) {
            Row(Modifier.fillMaxWidth().semantics(mergeDescendants = true) {}, verticalAlignment = Alignment.CenterVertically) {
                Box(Modifier.size(10.dp).background(eventColor(e.eventType), CircleShape))
                Column(Modifier.weight(1f).padding(horizontal = 14.dp)) {
                    Text(eventName(e.eventType))
                    Text(eventText(e, units), style = MaterialTheme.typography.bodyMedium, color = Signal.Muted)
                }
                Text(durationText((e.timestampMs.toLong() - startMs).coerceAtLeast(0)), color = Signal.Muted)
            }
        }
    }
}

private fun eventName(type: EventType) = when (type) {
    EventType.HARD_BRAKE -> "Hard braking"
    EventType.EMERGENCY_BRAKE -> "Emergency braking"
    EventType.AGGRESSIVE_LAUNCH -> "Hard acceleration"
    EventType.HARD_CORNER -> "Hard cornering"
    EventType.ROUGH_ROAD -> "Rough road"
}

private fun eventColor(type: EventType) = when (type) {
    EventType.HARD_BRAKE, EventType.EMERGENCY_BRAKE -> Signal.Stop
    EventType.AGGRESSIVE_LAUNCH, EventType.HARD_CORNER -> Signal.Amber
    EventType.ROUGH_ROAD -> Signal.Muted
}

private fun eventText(e: RideEvent, units: Units): String {
    val force = "${gText(abs(e.peakG).toDouble())} G"
    val seconds = String.format(Locale.getDefault(), "%.1f s", e.durationMs.toLong() / 1000.0)
    val speed = units.speedText(e.startSpeedMps.toDouble())
    return when (e.eventType) {
        EventType.ROUGH_ROAD -> "$force at $speed"
        EventType.HARD_CORNER -> "$force ${if (e.peakG < 0) "left" else "right"} at $speed for $seconds"
        else -> "${units.speed(e.startSpeedMps.toDouble())} to ${units.speedText(e.endSpeedMps.toDouble())} in $seconds, $force"
    }
}

@Composable
private fun Share(
    detail: RideDetail,
    onShareGpx: (Boolean) -> Unit,
    onShareCsv: () -> Unit,
    onSaveRawLog: () -> Unit,
    onDelete: () -> Unit,
) {
    var hideEnds by rememberSaveable { mutableStateOf(true) }
    var confirmDelete by rememberSaveable { mutableStateOf(false) }
    Section("Share and export") {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Column(Modifier.weight(1f).padding(end = 16.dp)) {
                Text("Hide start and end")
                Text(
                    "Leaves out everything within 200 m of where the ride began and ended. GPX only.",
                    style = MaterialTheme.typography.bodyMedium,
                    color = Signal.Muted,
                )
            }
            Switch(hideEnds, { hideEnds = it }, Modifier.semantics { contentDescription = "Hide start and end" })
        }
        Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
            val wide = Modifier.fillMaxWidth().heightIn(min = 48.dp)
            OutlinedButton({ onShareGpx(hideEnds) }, wide) { Text("Share as GPX") }
            OutlinedButton(onShareCsv, wide) { Text("Share as CSV") }
            if (detail.hasRawLog) OutlinedButton(onSaveRawLog, wide) { Text("Save raw sensor log to Downloads") }
            TextButton({ confirmDelete = true }, wide) { Text("Delete ride", color = Signal.Stop) }
        }
    }
    if (confirmDelete) {
        AlertDialog(
            onDismissRequest = { confirmDelete = false },
            title = { Text("Delete this ride?") },
            text = { Text("Its path, stats and raw sensor log will be gone for good.") },
            confirmButton = {
                TextButton({
                    confirmDelete = false
                    onDelete()
                }) { Text("Delete ride", color = Signal.Stop) }
            },
            dismissButton = { TextButton({ confirmDelete = false }) { Text("Keep it") } },
        )
    }
}
