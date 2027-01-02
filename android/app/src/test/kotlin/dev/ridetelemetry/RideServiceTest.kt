package dev.ridetelemetry

import android.Manifest
import android.app.Application
import android.app.NotificationManager
import android.app.Service
import android.content.Intent
import android.hardware.Sensor
import android.hardware.SensorManager
import android.location.Location
import android.location.LocationManager
import android.os.Looper
import android.os.SystemClock
import androidx.test.core.app.ApplicationProvider
import dagger.hilt.android.EntryPointAccessors
import dev.ridetelemetry.ffi.RideRecorder
import dev.ridetelemetry.sensors.RideService
import dev.ridetelemetry.sensors.RideState
import dev.ridetelemetry.store.RideStatus
import dev.ridetelemetry.telemetry.MotionState
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import org.robolectric.android.controller.ServiceController
import org.robolectric.annotation.Config
import org.robolectric.shadows.ShadowSensor

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [36])
class RideServiceTest {
    private val app = ApplicationProvider.getApplicationContext<Application>()
    private val parts = EntryPointAccessors.fromApplication(app, Parts::class.java)
    private val sensors = shadowOf(app.getSystemService(SensorManager::class.java))
    private val live get() = (parts.controller.state.value as RideState.Active).live

    @Before
    fun setUp() {
        shadowOf(app).grantPermissions(Manifest.permission.ACCESS_FINE_LOCATION)
        for (type in listOf(Sensor.TYPE_LINEAR_ACCELERATION, Sensor.TYPE_GAME_ROTATION_VECTOR)) {
            sensors.addSensor(ShadowSensor.newInstance(type))
        }
    }

    private fun waitFor(what: String, done: () -> Boolean) {
        repeat(400) {
            shadowOf(Looper.getMainLooper()).idle()
            if (done()) return
            Thread.sleep(25)
        }
        throw AssertionError("waited in vain for $what")
    }

    private fun ServiceController<RideService>.send(action: String) =
        withIntent(Intent(app, RideService::class.java).setAction(action)).startCommand(0, 0)

    @Test
    fun `records in the foreground, turns the sensors off while paused, and saves on stop`() {
        val service = Robolectric.buildService(RideService::class.java).create()
        service.send("start")
        waitFor("the ride to start") { parts.controller.state.value is RideState.Active }
        assertTrue(shadowOf(service.get()).isLastForegroundNotificationAttached)
        waitFor("the sensors to be on") { sensors.listeners.isNotEmpty() }

        val gps = shadowOf(app.getSystemService(LocationManager::class.java))
        gps.simulateLocation(
            Location(LocationManager.GPS_PROVIDER).apply {
                latitude = 12.97
                longitude = 77.59
                accuracy = 5f
                speed = 4f
                time = System.currentTimeMillis()
                elapsedRealtimeNanos = SystemClock.elapsedRealtimeNanos()
            },
        )
        waitFor("the GPS fix") { live.hud.gpsOk && live.hud.speedMps > 3 }

        service.send("pause")
        waitFor("the pause") { live.hud.motion == MotionState.PAUSED }
        assertTrue(sensors.listeners.isEmpty())
        waitFor("the notification to say so") {
            shadowOf(app.getSystemService(NotificationManager::class.java)).allNotifications
                .any { it.extras.getString("android.title") == "Ride paused" }
        }

        service.send("continue")
        waitFor("the sensors to be on again") { sensors.listeners.isNotEmpty() }

        service.send("stop")
        waitFor("the ride to be saved") { parts.controller.state.value is RideState.Finished }
        waitFor("the service to end") { shadowOf(service.get()).isStoppedBySelf }
        assertTrue(sensors.listeners.isEmpty())
        assertEquals(RideStatus.COMPLETED, parts.library.rides().single().status)
        assertNull(parts.library.unfinished())
    }

    @Test
    fun `carries on with the same ride when Android restarts the service after killing the app`() {
        val cutShort = parts.library.startRide(1_700_000_000_000uL, "", false)
        val id = cutShort.live().rideId
        cutShort.close()

        // A restart arrives without an intent.
        val service = Robolectric.buildService(RideService::class.java).create()
        assertEquals(Service.START_STICKY, service.get().onStartCommand(null, 0, 1))
        waitFor("the ride to carry on") { parts.controller.state.value is RideState.Active }
        assertEquals(id, live.rideId)
        waitFor("the sensors to be on") { sensors.listeners.isNotEmpty() }
    }

    @Test
    fun `ends quietly when restarted with no ride to carry on`() {
        val service = Robolectric.buildService(RideService::class.java).create()
        service.get().onStartCommand(null, 0, 1)
        waitFor("the service to end") { shadowOf(service.get()).isStoppedBySelf }
        assertEquals(RideState.Idle, parts.controller.state.value)
    }

    @Test
    fun `an error while recording does not end the ride`() {
        val service = Robolectric.buildService(RideService::class.java).create()
        service.send("start")
        waitFor("the ride to start") { parts.controller.state.value is RideState.Active }
        val id = live.rideId

        // Every call to a closed recorder throws.
        val field = parts.controller.javaClass.getDeclaredField("recorder").apply { isAccessible = true }
        val broken = field.get(parts.controller) as RideRecorder
        broken.close()
        waitFor("a new recorder") { field.get(parts.controller).let { it != null && it !== broken } }
        service.send("stop")
        waitFor("the ride to be saved") { parts.controller.state.value is RideState.Finished }
        assertEquals(id, parts.library.rides().single().id)
    }
}
