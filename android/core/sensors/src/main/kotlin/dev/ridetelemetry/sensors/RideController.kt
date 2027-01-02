package dev.ridetelemetry.sensors

import android.util.Log
import dagger.Lazy
import dev.ridetelemetry.common.SettingsRepository
import dev.ridetelemetry.ffi.RideLibrary
import dev.ridetelemetry.ffi.RideRecorder
import dev.ridetelemetry.ffi.RideReplay
import dev.ridetelemetry.store.LiveState
import dev.ridetelemetry.store.RideSummary
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancelAndJoin
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import java.io.File
import javax.inject.Inject
import javax.inject.Singleton

sealed interface RideState {
    data object Idle : RideState

    data class Active(val live: LiveState, val isReplay: Boolean) : RideState

    /** A ride has just ended; shown until the rider moves on. */
    data class Finished(val rideId: Long) : RideState

    data class Failed(val message: String) : RideState
}

/**
 * Runs the ride in progress, if any. The recording itself happens in Rust; this moves
 * data from the sensors, or from a replay, into it.
 */
@Singleton
class RideController internal constructor(
    private val library: Lazy<RideLibrary>,
    private val settings: SettingsRepository,
    private val feed: Lazy<SensorFeed>,
    dispatcher: CoroutineDispatcher,
) {
    @Inject
    internal constructor(library: Lazy<RideLibrary>, settings: SettingsRepository, feed: Lazy<SensorFeed>) :
        this(library, settings, feed, Dispatchers.Default)

    private val scope = CoroutineScope(SupervisorJob() + dispatcher)
    private val mutex = Mutex()
    @Volatile private var recorder: RideRecorder? = null
    private var loop: Job? = null
    private var isReplay = false

    private val _state = MutableStateFlow<RideState>(RideState.Idle)
    val state: StateFlow<RideState> = _state.asStateFlow()

    /**
     * Carries on with the ride that was being recorded when the app was killed. Does
     * nothing if there is none.
     */
    internal suspend fun carryOn() = begin(replay = false) {
        val ride = library.get().unfinished() ?: return@begin
        val rec = library.get().resumeRide(ride.id, settings.settings.first().keepRawLog)
        recorder = rec
        startFeed(rec)
    }

    /** Records from the sensors. Call it through [RideService], which keeps the app alive. */
    internal suspend fun recordLive(resumeRideId: Long?) = begin(replay = false) {
        val prefs = settings.settings.first()
        val rec = if (resumeRideId == null) {
            library.get().startRide(System.currentTimeMillis().toULong(), prefs.bikeTag, prefs.keepRawLog)
        } else {
            library.get().resumeRide(resumeRideId, prefs.keepRawLog)
        }
        recorder = rec
        startFeed(rec)
    }

    /** Plays the built-in demo ride. */
    fun playDemo(speed: Int) = play(speed) { RideReplay.demo(System.currentTimeMillis().toULong()) }

    /** Plays a raw log, and deletes the given copy of it afterwards. */
    fun playLog(copy: File, speed: Int) = play(speed, onEnd = { copy.delete() }) { RideReplay.open(copy.path) }

    private fun play(speed: Int, onEnd: () -> Unit = {}, open: () -> RideReplay) = scope.launch {
        begin(replay = true) {
            val replay = open()
            val rec = library.get().startReplay(replay)
            recorder = rec
            loop = scope.launch {
                try {
                    while (isActive) {
                        val live = replay.step(rec) ?: break
                        _state.value = RideState.Active(live, isReplay = true)
                        delay(STEP_MS / speed)
                    }
                    scope.launch { finish() }
                } finally {
                    replay.close()
                    onEnd()
                }
            }
        }
    }

    fun setPaused(paused: Boolean) = scope.launch {
        mutex.withLock {
            val rec = recorder ?: return@launch
            if (isReplay) return@launch
            // The sensors are off during a pause, which is where the battery goes.
            stopFeed()
            _state.value = RideState.Active(rec.setPaused(paused), isReplay = false)
            if (!paused) startFeed(rec)
        }
    }

    suspend fun finish() = mutex.withLock {
        val rec = recorder ?: return@withLock
        stopFeed()
        try {
            val id = rec.finish()
            recorder = null
            rec.close()
            _state.value = RideState.Finished(id)
        } catch (e: Exception) {
            // What was saved stays recoverable, so the ride can still be finalized later.
            recorder = null
            rec.close()
            _state.value = RideState.Failed(e.message ?: "The ride could not be saved")
        }
    }

    fun stop() = scope.launch { finish() }

    /** Dismisses the result of the last ride. */
    fun acknowledge() {
        _state.value.let { if (it !is RideState.Active) _state.compareAndSet(it, RideState.Idle) }
    }

    /** A ride that a crash or a flat battery cut short. */
    suspend fun unfinished(): RideSummary? = mutex.withLock {
        if (recorder != null) null else library.get().unfinished()
    }

    private suspend fun begin(replay: Boolean, start: suspend () -> Unit) = mutex.withLock {
        if (recorder != null) return@withLock
        isReplay = replay
        try {
            start()
            recorder?.let { _state.value = RideState.Active(it.live(), replay) }
        } catch (e: Exception) {
            stopFeed()
            recorder?.close()
            recorder = null
            _state.value = RideState.Failed(e.message ?: "The ride could not be started")
        }
    }

    private fun startFeed(rec: RideRecorder) {
        val sensors = feed.get()
        sensors.start()
        loop = scope.launch {
            var current = rec
            var justReopened = false
            try {
                while (isActive) {
                    delay(STEP_MS)
                    val batch = sensors.drain()
                    try {
                        _state.value = RideState.Active(current.ingest(batch.imu, batch.gps, batch.baro), isReplay = false)
                        justReopened = false
                    } catch (e: Exception) {
                        // An error in mid-ride must not close the app. Carry on from the last
                        // save, a few seconds back, unless that fails straight away as well.
                        if (justReopened) throw e
                        Log.e(TAG, "recording failed, reopening the ride", e)
                        current = reopen(current)
                        justReopened = true
                    }
                }
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                Log.e(TAG, "recording failed", e)
                // From outside this loop, because ending a ride waits for the loop.
                scope.launch { fail(e) }
            } finally {
                sensors.stop()
            }
        }
    }

    private suspend fun reopen(broken: RideRecorder): RideRecorder {
        val rideId = (_state.value as RideState.Active).live.rideId
        broken.close()
        return library.get().resumeRide(rideId, settings.settings.first().keepRawLog).also { recorder = it }
    }

    /** Gives up on recording. What was saved can be recovered from the home screen. */
    private suspend fun fail(e: Exception) = mutex.withLock {
        val rec = recorder ?: return@withLock
        stopFeed()
        recorder = null
        rec.close()
        _state.value = RideState.Failed(e.message ?: "The recording failed")
    }

    private suspend fun stopFeed() {
        loop?.cancelAndJoin()
        loop = null
    }

    private companion object {
        const val TAG = "RideController"

        /** Sensor data crosses into Rust in batches, five times a second. */
        const val STEP_MS = 200L
    }
}
