package dev.ridetelemetry.recorder

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.ridetelemetry.common.Figures
import dev.ridetelemetry.common.Signal
import dev.ridetelemetry.common.Stat
import dev.ridetelemetry.common.Units
import dev.ridetelemetry.common.durationText
import dev.ridetelemetry.common.splitText
import dev.ridetelemetry.store.Lifetime
import dev.ridetelemetry.store.RideSummary

@Composable
fun HomeScreen(
    home: HomeState,
    units: Units,
    error: String?,
    onStart: () -> Unit,
    onResume: (Long) -> Unit,
    onFinalize: (Long) -> Unit,
    onDemo: () -> Unit,
    /** Null when the phone leaves the app alone in the background. */
    batteryAdvice: String?,
    onBatterySettings: () -> Unit,
    modifier: Modifier = Modifier,
) {
    // Until it is known whether a ride needs recovering, no new one can be started.
    val ready = home.lifetime != null && home.unfinished == null
    Column(
        modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(horizontal = 24.dp, vertical = 32.dp),
        verticalArrangement = Arrangement.spacedBy(32.dp),
    ) {
        // Takes up its space while loading, so that the buttons do not move under a finger.
        LifetimeStats(home.lifetime ?: NothingYet, units, Modifier.alpha(if (home.lifetime == null) 0f else 1f))

        (error ?: home.error)?.let {
            Text(it, color = MaterialTheme.colorScheme.error)
        }
        home.unfinished?.let { RecoveryCard(it, home.cutShortBecause, units, onResume, onFinalize) }

        Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Button(
                onClick = onStart,
                enabled = ready,
                shape = RoundedCornerShape(20.dp),
                modifier = Modifier.fillMaxWidth().heightIn(min = 88.dp),
            ) {
                Text("Start ride", fontSize = 24.sp, fontWeight = FontWeight.SemiBold)
            }
            Text(
                "Put the phone on the bars or in a pocket, any way up. On the bars it can also measure " +
                    "short, sharp braking and 0–60 times.",
                style = MaterialTheme.typography.bodyMedium,
                color = Signal.Muted,
            )
        }
        if (batteryAdvice != null) BatteryCard(batteryAdvice, onBatterySettings)
        TextButton(onClick = onDemo, enabled = ready) {
            Text("Watch a demo ride")
        }
    }
}

@Composable
private fun BatteryCard(advice: String, onOpen: () -> Unit) {
    Surface(color = MaterialTheme.colorScheme.surfaceContainerHigh, shape = RoundedCornerShape(20.dp)) {
        Column(Modifier.padding(20.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Text("This phone may stop a ride early", style = MaterialTheme.typography.titleMedium)
            Text("Its battery saving is on for this app. $advice", color = Signal.Muted)
            TextButton(onClick = onOpen) { Text("Open battery settings") }
        }
    }
}

private val NothingYet = Lifetime(0u, 0.0, 0uL, 0f, null)

@Composable
private fun LifetimeStats(life: Lifetime, units: Units, modifier: Modifier) {
    Column(modifier, verticalArrangement = Arrangement.spacedBy(20.dp)) {
        Column {
            Text(units.distanceText(life.distanceM), style = Figures, fontSize = 52.sp, lineHeight = 56.sp)
            val rides = life.rides.toInt()
            Text(
                when (rides) {
                    0 -> "No rides yet"
                    1 -> "ridden in 1 ride"
                    else -> "ridden in $rides rides"
                },
                color = Signal.Muted,
            )
        }
        Row(Modifier.fillMaxWidth()) {
            Stat("Moving time", durationText(life.movingMs.toLong()), Modifier.weight(1f))
            Stat("Top speed", units.speedText(life.topSpeedMps.toDouble()), Modifier.weight(1f))
            Stat("Best 0–60 km/h", splitText(life.best060Ms?.toLong()), Modifier.weight(1f))
        }
    }
}

@Composable
private fun RecoveryCard(
    ride: RideSummary,
    because: String?,
    units: Units,
    onResume: (Long) -> Unit,
    onFinalize: (Long) -> Unit,
) {
    Surface(color = MaterialTheme.colorScheme.surfaceContainerHigh, shape = RoundedCornerShape(20.dp)) {
        Column(Modifier.padding(20.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Text("Your last ride was cut short", style = MaterialTheme.typography.titleMedium)
            val length = "${units.distanceText(ride.totals.distanceM)} in ${durationText(ride.totals.elapsedMs.toLong())}"
            Text("The first $length is saved. Carry on with it, or finish it as it is.", color = Signal.Muted)
            if (because != null) Text("$because.", style = MaterialTheme.typography.bodySmall, color = Signal.Muted)
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Button(onClick = { onResume(ride.id) }) { Text("Resume ride") }
                TextButton(onClick = { onFinalize(ride.id) }) { Text("Finish ride") }
            }
        }
    }
}
