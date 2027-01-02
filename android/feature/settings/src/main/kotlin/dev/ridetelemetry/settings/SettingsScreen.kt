package dev.ridetelemetry.settings

import android.content.Context
import android.net.Uri
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts.OpenDocument
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.SegmentedButton
import androidx.compose.material3.SegmentedButtonDefaults
import androidx.compose.material3.SingleChoiceSegmentedButtonRow
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import dagger.hilt.android.lifecycle.HiltViewModel
import dagger.hilt.android.qualifiers.ApplicationContext
import dev.ridetelemetry.common.Settings
import dev.ridetelemetry.common.SettingsRepository
import dev.ridetelemetry.common.Signal
import dev.ridetelemetry.common.Units
import dev.ridetelemetry.sensors.AppExit
import dev.ridetelemetry.sensors.RideController
import dev.ridetelemetry.sensors.appExits
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.launch
import java.io.File
import java.io.IOException
import java.text.DateFormat
import java.util.Date
import javax.inject.Inject

@HiltViewModel
class SettingsViewModel @Inject constructor(
    @ApplicationContext private val context: Context,
    private val repository: SettingsRepository,
    private val controller: RideController,
) : ViewModel() {
    /** Null until loaded. */
    val settings: StateFlow<Settings?> = repository.settings.stateIn(viewModelScope, SharingStarted.Eagerly, null)

    private val _error = MutableStateFlow<String?>(null)
    val error: StateFlow<String?> = _error.asStateFlow()

    val exits: List<AppExit> = context.appExits().take(5)

    fun setUnits(units: Units) = viewModelScope.launch { repository.setUnits(units) }
    fun setBikeTag(tag: String) = viewModelScope.launch { repository.setBikeTag(tag) }
    fun setKeepRawLog(keep: Boolean) = viewModelScope.launch { repository.setKeepRawLog(keep) }

    fun replay(log: Uri, speed: Int) = viewModelScope.launch(Dispatchers.IO) {
        // Rust reads plain files, and what the picker returns may not be one.
        val copy = File(context.cacheDir, "replay.csv")
        try {
            val input = context.contentResolver.openInputStream(log) ?: throw IOException("The file could not be opened")
            input.use { from -> copy.outputStream().use { from.copyTo(it) } }
            _error.value = null
            controller.playLog(copy, speed)
        } catch (e: IOException) {
            _error.value = e.message
        }
    }
}

@Composable
fun SettingsScreen(
    settings: Settings,
    error: String?,
    batteryAdvice: String,
    exits: List<AppExit>,
    onUnits: (Units) -> Unit,
    onBikeTag: (String) -> Unit,
    onKeepRawLog: (Boolean) -> Unit,
    onReplay: (Uri, Int) -> Unit,
    onBatterySettings: () -> Unit,
    modifier: Modifier = Modifier,
) {
    Column(
        modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(horizontal = 24.dp, vertical = 32.dp),
        verticalArrangement = Arrangement.spacedBy(32.dp),
    ) {
        Group("Units") {
            Choice(listOf("Kilometres" to Units.METRIC, "Miles" to Units.IMPERIAL), settings.units, onUnits)
        }
        Group("Bike", "Saved with each new ride, to tell your bikes apart.") {
            var tag by rememberSaveable { mutableStateOf(settings.bikeTag) }
            OutlinedTextField(
                tag,
                {
                    tag = it
                    onBikeTag(it.trim())
                },
                Modifier.fillMaxWidth(),
                label = { Text("Bike name") },
                singleLine = true,
            )
        }
        Group("Background recording", batteryAdvice) {
            OutlinedButton(onBatterySettings) { Text("Open battery settings") }
        }
        if (exits.isNotEmpty()) {
            Group("When the app was last closed", "Android's own record, newest first. Useful if a ride is cut short.") {
                val format = remember { DateFormat.getDateTimeInstance(DateFormat.MEDIUM, DateFormat.SHORT) }
                for (exit in exits) {
                    Column {
                        Text(format.format(Date(exit.timeMs)))
                        Text(exit.reason, style = MaterialTheme.typography.bodyMedium, color = Signal.Muted)
                    }
                }
            }
        }
        Group(
            "Raw sensor log",
            "Keeps every GPS and motion reading of a ride on this phone, about 15 MB an hour. " +
                "It is used to tune how braking and potholes are detected.",
        ) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text("Keep raw logs", Modifier.weight(1f))
                Switch(
                    settings.keepRawLog,
                    onKeepRawLog,
                    Modifier.semantics { contentDescription = "Keep raw logs" },
                )
            }
        }
        Group("Replay a raw log", "Plays a saved log through the app as if you were riding it again.") {
            var speed by rememberSaveable { mutableIntStateOf(10) }
            val pick = rememberLauncherForActivityResult(OpenDocument()) { if (it != null) onReplay(it, speed) }
            Choice(listOf("Real speed" to 1, "10× speed" to 10), speed) { speed = it }
            OutlinedButton({ pick.launch(arrayOf("*/*")) }) { Text("Choose a log") }
            if (error != null) Text(error, color = MaterialTheme.colorScheme.error)
        }
    }
}

@Composable
private fun Group(title: String, note: String? = null, content: @Composable () -> Unit) {
    Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
        Column {
            Text(title, style = MaterialTheme.typography.titleMedium)
            if (note != null) Text(note, style = MaterialTheme.typography.bodyMedium, color = Signal.Muted)
        }
        content()
    }
}

@Composable
private fun <T> Choice(options: List<Pair<String, T>>, selected: T, onSelect: (T) -> Unit) {
    SingleChoiceSegmentedButtonRow(Modifier.fillMaxWidth()) {
        options.forEachIndexed { i, (label, value) ->
            SegmentedButton(value == selected, { onSelect(value) }, SegmentedButtonDefaults.itemShape(i, options.size)) {
                Text(label)
            }
        }
    }
}
