package dev.ridetelemetry.analytics

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.ridetelemetry.common.Figures
import dev.ridetelemetry.common.Signal
import dev.ridetelemetry.common.Units
import dev.ridetelemetry.common.durationText
import dev.ridetelemetry.store.RideSource
import dev.ridetelemetry.store.RideStatus
import dev.ridetelemetry.store.RideSummary
import java.time.Instant
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import java.time.format.FormatStyle

@Composable
fun HistoryScreen(rides: List<RideSummary>?, units: Units, onOpen: (Long) -> Unit, modifier: Modifier = Modifier) {
    val done = rides?.filter { it.status == RideStatus.COMPLETED } ?: return
    if (done.isEmpty()) {
        Box(modifier.fillMaxSize().padding(32.dp), contentAlignment = Alignment.Center) {
            Text("Rides you record will be listed here.", color = Signal.Muted)
        }
        return
    }
    LazyColumn(modifier.fillMaxSize(), contentPadding = PaddingValues(vertical = 16.dp)) {
        items(done, key = { it.id }) { ride ->
            RideRow(ride, units) { onOpen(ride.id) }
            HorizontalDivider(Modifier.padding(horizontal = 24.dp))
        }
    }
}

@Composable
private fun RideRow(ride: RideSummary, units: Units, onClick: () -> Unit) {
    Row(
        Modifier.fillMaxWidth().clickable(onClick = onClick).padding(horizontal = 24.dp, vertical = 16.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Text(units.distanceText(ride.totals.distanceM), style = Figures, fontSize = 26.sp)
            val label = if (ride.source == RideSource.REPLAY) "Replay" else ride.bikeTag
            Text(
                listOf(startText(ride), durationText(ride.totals.elapsedMs.toLong()), label)
                    .filter { it.isNotEmpty() }
                    .joinToString(" · "),
                style = MaterialTheme.typography.bodyMedium,
                color = Signal.Muted,
            )
        }
        ride.smoothness?.let {
            Column(Modifier.semantics(mergeDescendants = true) {}, horizontalAlignment = Alignment.End) {
                Text("$it", style = Figures, fontSize = 26.sp, color = scoreColor(it.toInt()))
                Text("smoothness", style = MaterialTheme.typography.bodySmall, color = Signal.Muted)
            }
        }
    }
}

internal fun startText(ride: RideSummary): String =
    DateTimeFormatter.ofLocalizedDateTime(FormatStyle.MEDIUM, FormatStyle.SHORT)
        .format(Instant.ofEpochMilli(ride.startMs.toLong()).atZone(ZoneId.systemDefault()))

internal fun scoreColor(score: Int) = when {
    score >= 80 -> Signal.Go
    score >= 50 -> Signal.Amber
    else -> Signal.Stop
}
