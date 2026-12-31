package dev.ridetelemetry.sensors

import android.annotation.SuppressLint
import android.content.Context
import android.hardware.Sensor
import android.hardware.SensorEvent
import android.hardware.SensorEventListener
import android.hardware.SensorManager
import android.location.Location
import android.location.LocationListener
import android.location.LocationManager
import android.os.Bundle
import android.os.Handler
import android.os.HandlerThread
import android.os.SystemClock
import com.google.android.gms.common.ConnectionResult
import com.google.android.gms.common.GoogleApiAvailability
import com.google.android.gms.location.LocationCallback
import com.google.android.gms.location.LocationRequest
import com.google.android.gms.location.LocationResult
import com.google.android.gms.location.LocationServices
import com.google.android.gms.location.Priority
import dagger.hilt.android.qualifiers.ApplicationContext
import dev.ridetelemetry.telemetry.BaroSample
import dev.ridetelemetry.telemetry.GpsFix
import dev.ridetelemetry.telemetry.ImuSample
import javax.inject.Inject
import kotlin.math.abs

internal class SensorBatch(val imu: List<ImuSample>, val gps: List<GpsFix>, val baro: List<BaroSample>)

/** Collects GPS, motion and pressure readings until they are drained. */
internal class SensorFeed @Inject constructor(@ApplicationContext private val context: Context) {
    private val sensors = context.getSystemService(SensorManager::class.java)
    private val fusedLocation = LocationServices.getFusedLocationProviderClient(context)
    private val locationManager = context.getSystemService(LocationManager::class.java)

    private var thread: HandlerThread? = null
    private var toWallMs = 0L
    private var startedMs = 0L
    private var imu = ImuAssembler()
    private val lock = Any()
    private var gps = ArrayList<GpsFix>()
    private var baro = ArrayList<BaroSample>()

    /** Requires the location permission. */
    @SuppressLint("MissingPermission")
    fun start() {
        check(thread == null) { "already started" }
        val thread = HandlerThread("sensors").also { thread = it; it.start() }
        val handler = Handler(thread.looper)
        // GPS and motion share the boot clock. One fixed offset turns it into wall time, so
        // a network time correction in mid-ride cannot pull the two apart.
        startedMs = SystemClock.elapsedRealtime()
        toWallMs = System.currentTimeMillis() - startedMs
        imu = ImuAssembler()

        // The game rotation vector leaves out the compass, which engines and steel frames
        // disturb. It lacks true north, but the forward axis is found from GPS anyway.
        val rotation = sensors.getDefaultSensor(Sensor.TYPE_GAME_ROTATION_VECTOR)
            ?: sensors.getDefaultSensor(Sensor.TYPE_ROTATION_VECTOR)
        val accel = sensors.getDefaultSensor(Sensor.TYPE_LINEAR_ACCELERATION)
        if (rotation != null && accel != null) {
            listen(rotation, IMU_PERIOD_US, handler)
            listen(accel, IMU_PERIOD_US, handler)
        }
        sensors.getDefaultSensor(Sensor.TYPE_PRESSURE)?.let { listen(it, BARO_PERIOD_US, handler) }

        val playServices = GoogleApiAvailability.getInstance().isGooglePlayServicesAvailable(context)
        if (playServices == ConnectionResult.SUCCESS) {
            val request = LocationRequest.Builder(Priority.PRIORITY_HIGH_ACCURACY, GPS_PERIOD_MS)
                .setMinUpdateIntervalMillis(GPS_PERIOD_MS)
                .build()
            fusedLocation.requestLocationUpdates(request, fusedListener, thread.looper)
        } else {
            // Phones without Google Play services still have a GPS receiver.
            locationManager.requestLocationUpdates(
                LocationManager.GPS_PROVIDER, GPS_PERIOD_MS, 0f, gpsListener, thread.looper,
            )
        }
    }

    fun stop() {
        sensors.unregisterListener(sensorListener)
        fusedLocation.removeLocationUpdates(fusedListener)
        locationManager.removeUpdates(gpsListener)
        thread?.quitSafely()
        thread = null
    }

    fun drain(): SensorBatch {
        val (g, b) = synchronized(lock) {
            (gps to baro).also {
                gps = ArrayList()
                baro = ArrayList()
            }
        }
        return SensorBatch(imu.drain(), g, b)
    }

    private fun listen(sensor: Sensor, periodUs: Int, handler: Handler) {
        // Batching lets the processor sleep between deliveries.
        sensors.registerListener(sensorListener, sensor, periodUs, BATCH_US, handler)
    }

    private val sensorListener = object : SensorEventListener {
        override fun onAccuracyChanged(sensor: Sensor, accuracy: Int) = Unit

        override fun onSensorChanged(event: SensorEvent) {
            val t = wallMs(event.timestamp)
            when (event.sensor.type) {
                Sensor.TYPE_LINEAR_ACCELERATION -> imu.addAccel(t, event.values.copyOf(3))
                Sensor.TYPE_PRESSURE -> synchronized(lock) {
                    baro += BaroSample(t.toULong(), event.values[0])
                }
                else -> {
                    val wxyz = FloatArray(4)
                    SensorManager.getQuaternionFromVector(wxyz, event.values)
                    imu.addRotation(t, wxyz)
                }
            }
        }
    }

    /**
     * Sensor timestamps should count from boot, including sleep. Some phones leave sleep
     * out; those are far off, and their samples are stamped on arrival instead.
     */
    private fun wallMs(sensorNanos: Long): Long {
        val now = SystemClock.elapsedRealtime()
        val t = sensorNanos / 1_000_000
        return toWallMs + if (abs(now - t) < MAX_SENSOR_AGE_MS) t else now
    }

    private val fusedListener = object : LocationCallback() {
        override fun onLocationResult(result: LocationResult) = result.locations.forEach(::addFix)
    }

    // An object, not a lambda: before Android 11 the other methods have no default.
    private val gpsListener = object : LocationListener {
        override fun onLocationChanged(location: Location) = addFix(location)
        override fun onProviderEnabled(provider: String) = Unit
        override fun onProviderDisabled(provider: String) = Unit

        @Deprecated("Called before Android 10 only")
        override fun onStatusChanged(provider: String?, status: Int, extras: Bundle?) = Unit
    }

    private fun addFix(location: Location) {
        val t = fixTimeMs(
            stampMs = location.elapsedRealtimeNanos / 1_000_000,
            nowMs = SystemClock.elapsedRealtime(),
            startedMs = startedMs,
        ) ?: return
        synchronized(lock) { gps += location.toFix(toWallMs + t) }
    }

    private fun Location.toFix(wallMs: Long) = GpsFix(
        timestampMs = wallMs.toULong(),
        lat = latitude,
        lon = longitude,
        altM = if (hasAltitude()) altitude else Double.NaN,
        speedMps = if (hasSpeed()) speed else Float.NaN,
        bearingDeg = if (hasBearing()) bearing else Float.NaN,
        accuracyM = if (hasAccuracy()) accuracy else Float.NaN,
        speedAccuracyMps = if (hasSpeedAccuracy()) speedAccuracyMetersPerSecond else Float.NaN,
    )

    private companion object {
        const val IMU_PERIOD_US = 20_000
        const val BARO_PERIOD_US = 500_000
        const val BATCH_US = 200_000
        const val GPS_PERIOD_MS = 1000L
        const val MAX_SENSOR_AGE_MS = 10_000L
    }
}
