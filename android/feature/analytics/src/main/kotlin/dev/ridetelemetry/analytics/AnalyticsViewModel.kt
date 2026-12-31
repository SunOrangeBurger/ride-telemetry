package dev.ridetelemetry.analytics

import android.content.ContentValues
import android.content.Context
import android.content.Intent
import android.os.Environment
import android.provider.MediaStore
import androidx.core.content.FileProvider
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import dagger.Lazy
import dagger.hilt.android.lifecycle.HiltViewModel
import dagger.hilt.android.qualifiers.ApplicationContext
import dev.ridetelemetry.common.Settings
import dev.ridetelemetry.common.SettingsRepository
import dev.ridetelemetry.common.TraceMetric
import dev.ridetelemetry.ffi.RideLibrary
import dev.ridetelemetry.store.RideSummary
import dev.ridetelemetry.store.RoutePoint
import dev.ridetelemetry.telemetry.RideEvent
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.io.File
import java.time.Instant
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import javax.inject.Inject

data class RideDetail(
    val ride: RideSummary,
    val route: List<RoutePoint>,
    val events: List<RideEvent>,
    val hasRawLog: Boolean,
)

@HiltViewModel
class AnalyticsViewModel @Inject constructor(
    @ApplicationContext private val context: Context,
    private val library: Lazy<RideLibrary>,
    private val settingsRepository: SettingsRepository,
) : ViewModel() {
    val settings: StateFlow<Settings> =
        settingsRepository.settings.stateIn(viewModelScope, SharingStarted.WhileSubscribed(5000), Settings())

    /** Null until loaded. */
    private val _rides = MutableStateFlow<List<RideSummary>?>(null)
    val rides: StateFlow<List<RideSummary>?> = _rides.asStateFlow()

    private val _detail = MutableStateFlow<RideDetail?>(null)
    val detail: StateFlow<RideDetail?> = _detail.asStateFlow()

    /** What to tell the rider about the last thing they did. */
    private val _message = MutableStateFlow<String?>(null)
    val message: StateFlow<String?> = _message.asStateFlow()

    fun loadRides() = work { _rides.value = library.get().rides() }

    fun loadDetail(id: Long) = work {
        val lib = library.get()
        _detail.value = RideDetail(lib.ride(id), lib.route(id), lib.events(id), lib.rawLogPath(id) != null)
    }

    fun delete(id: Long, onDeleted: () -> Unit) = work {
        library.get().deleteRide(id)
        withContext(Dispatchers.Main) { onDeleted() }
    }

    fun setTraceHeight(metric: TraceMetric) = viewModelScope.launch { settingsRepository.setTraceHeight(metric) }

    fun setTraceColor(metric: TraceMetric) = viewModelScope.launch { settingsRepository.setTraceColor(metric) }

    fun shareGpx(ride: RideSummary, hideEnds: Boolean) = share("application/gpx+xml", exportFile(ride, "gpx")) {
        library.get().exportGpx(ride.id, it.path, if (hideEnds) PRIVACY_RADIUS_M else null)
    }

    fun shareCsv(ride: RideSummary) = share("text/csv", exportFile(ride, "csv")) {
        library.get().exportCsv(ride.id, it.path)
    }

    fun saveRawLog(ride: RideSummary) = work {
        val log = File(library.get().rawLogPath(ride.id) ?: error("This ride has no raw log"))
        val folder = "${Environment.DIRECTORY_DOWNLOADS}/${appName()}/raw"
        val name = "${fileStem(ride)}-raw.csv"
        val resolver = context.contentResolver
        val target = resolver.insert(
            MediaStore.Downloads.EXTERNAL_CONTENT_URI,
            ContentValues().apply {
                put(MediaStore.Downloads.DISPLAY_NAME, name)
                put(MediaStore.Downloads.MIME_TYPE, "text/csv")
                put(MediaStore.Downloads.RELATIVE_PATH, folder)
            },
        ) ?: error("Android did not allow saving to Downloads")
        try {
            resolver.openOutputStream(target)!!.use { out -> log.inputStream().use { it.copyTo(out) } }
        } catch (e: Exception) {
            resolver.delete(target, null, null)
            throw e
        }
        _message.value = "Saved to $folder"
    }

    fun messageShown() {
        _message.value = null
    }

    private fun share(type: String, file: File, export: (File) -> Unit) = work {
        // Leftovers of earlier exports contain location history, so they are not kept.
        file.parentFile!!.run {
            deleteRecursively()
            mkdirs()
        }
        export(file)
        val uri = FileProvider.getUriForFile(context, "${context.packageName}.files", file)
        val send = Intent(Intent.ACTION_SEND)
            .setType(type)
            .putExtra(Intent.EXTRA_STREAM, uri)
            .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
        send.clipData = android.content.ClipData.newRawUri(null, uri)
        context.startActivity(Intent.createChooser(send, null).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
    }

    private fun work(block: suspend () -> Unit) = viewModelScope.launch(Dispatchers.IO) {
        try {
            block()
        } catch (e: Exception) {
            _message.value = e.message ?: "Something went wrong"
        }
    }

    private fun exportFile(ride: RideSummary, extension: String) =
        context.cacheDir.resolve("exports/${fileStem(ride)}.$extension")

    private fun fileStem(ride: RideSummary): String {
        val start = Instant.ofEpochMilli(ride.startMs.toLong()).atZone(ZoneId.systemDefault())
        return "ride-" + DateTimeFormatter.ofPattern("yyyy-MM-dd-HHmm").format(start)
    }

    private fun appName() = context.applicationInfo.loadLabel(context.packageManager)

    companion object {
        const val PRIVACY_RADIUS_M = 200.0
    }
}
