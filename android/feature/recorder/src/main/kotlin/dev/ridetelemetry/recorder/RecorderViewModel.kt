package dev.ridetelemetry.recorder

import android.content.Context
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import dagger.Lazy
import dagger.hilt.android.lifecycle.HiltViewModel
import dagger.hilt.android.qualifiers.ApplicationContext
import dev.ridetelemetry.common.Settings
import dev.ridetelemetry.common.SettingsRepository
import dev.ridetelemetry.ffi.RideLibrary
import dev.ridetelemetry.sensors.RideController
import dev.ridetelemetry.sensors.RideService
import dev.ridetelemetry.sensors.RideState
import dev.ridetelemetry.sensors.appExits
import dev.ridetelemetry.store.Lifetime
import dev.ridetelemetry.store.RideSummary
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.launch
import javax.inject.Inject

data class HomeState(
    val lifetime: Lifetime? = null,
    /** A ride that was cut short and can be recovered. */
    val unfinished: RideSummary? = null,
    /** Why Android closed the app during [unfinished], if it knows. */
    val cutShortBecause: String? = null,
    val error: String? = null,
)

@HiltViewModel
class RecorderViewModel @Inject constructor(
    @ApplicationContext private val context: Context,
    private val library: Lazy<RideLibrary>,
    private val controller: RideController,
    private val settingsRepository: SettingsRepository,
) : ViewModel() {
    val ride: StateFlow<RideState> = controller.state

    /** Null until loaded. */
    val settings: StateFlow<Settings?> =
        settingsRepository.settings.stateIn(viewModelScope, SharingStarted.Eagerly, null)

    private val _home = MutableStateFlow(HomeState())
    val home: StateFlow<HomeState> = _home.asStateFlow()

    fun refresh() = viewModelScope.launch(Dispatchers.IO) {
        _home.value = try {
            val cutShort = controller.unfinished()
            HomeState(library.get().lifetime(), cutShort, cutShort?.let(::whyCutShort))
        } catch (e: Exception) {
            HomeState(error = e.message)
        }
    }

    private fun whyCutShort(ride: RideSummary): String? =
        context.appExits().firstOrNull { it.timeMs >= ride.startMs.toLong() }?.reason

    fun start() = RideService.start(context)

    fun resume(rideId: Long) = RideService.start(context, rideId)

    fun finalize(rideId: Long) = viewModelScope.launch(Dispatchers.IO) {
        try {
            library.get().finalizeRide(rideId)
        } catch (e: Exception) {
            _home.value = _home.value.copy(error = e.message)
            return@launch
        }
        refresh()
    }

    fun playDemo() = controller.playDemo(DEMO_SPEED)

    fun setPaused(paused: Boolean) = controller.setPaused(paused)

    fun stop() = controller.stop()

    fun acknowledge() = controller.acknowledge()

    fun finishOnboarding() = viewModelScope.launch { settingsRepository.setOnboarded() }

    private companion object {
        /** The demo is a two and a half minute ride; this keeps it readable but short. */
        const val DEMO_SPEED = 3
    }
}
