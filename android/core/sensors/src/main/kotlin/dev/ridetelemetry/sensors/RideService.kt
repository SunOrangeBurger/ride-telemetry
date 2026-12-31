package dev.ridetelemetry.sensors

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.os.IBinder
import android.os.PowerManager
import androidx.core.app.NotificationCompat
import androidx.core.app.ServiceCompat
import androidx.core.content.ContextCompat
import dagger.hilt.android.AndroidEntryPoint
import dev.ridetelemetry.common.Settings
import dev.ridetelemetry.common.SettingsRepository
import dev.ridetelemetry.common.durationText
import dev.ridetelemetry.telemetry.MotionState
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.MainScope
import kotlinx.coroutines.cancel
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import javax.inject.Inject

/** Keeps a ride recording while the screen is off or another app is open. */
@AndroidEntryPoint
class RideService : Service() {
    @Inject lateinit var controller: RideController
    @Inject lateinit var settings: SettingsRepository

    private val scope: CoroutineScope = MainScope()
    private var wakeLock: PowerManager.WakeLock? = null

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        when (intent?.action) {
            ACTION_START -> begin(if (intent.hasExtra(EXTRA_RIDE_ID)) intent.getLongExtra(EXTRA_RIDE_ID, 0) else null)
            ACTION_PAUSE -> controller.setPaused(true)
            ACTION_CONTINUE -> controller.setPaused(false)
            ACTION_STOP -> controller.stop()
        }
        // Android does not let a killed service return to using location from the
        // background, so the app offers to recover the ride when it is next opened.
        return START_NOT_STICKY
    }

    private fun begin(resumeRideId: Long?) {
        if (wakeLock != null) return
        createChannel()
        ServiceCompat.startForeground(
            this, NOTIFICATION_ID, notification("Starting", "", false), ServiceInfo.FOREGROUND_SERVICE_TYPE_LOCATION,
        )
        // Without this the processor sleeps with the screen off, and motion samples are lost.
        wakeLock = getSystemService(PowerManager::class.java)
            .newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "ride:recording")
            .apply { acquire(MAX_RIDE_MS) }

        scope.launch {
            withContext(Dispatchers.Default) { controller.recordLive(resumeRideId) }
            // Several updates a second would be wasted work; the text changes once a second.
            combine(controller.state, settings.settings, ::content)
                .distinctUntilChanged()
                .collect { content ->
                    if (content == null) {
                        ServiceCompat.stopForeground(this@RideService, ServiceCompat.STOP_FOREGROUND_REMOVE)
                        stopSelf()
                    } else {
                        getSystemService(NotificationManager::class.java)
                            .notify(NOTIFICATION_ID, notification(content.title, content.text, content.paused))
                    }
                }
        }
    }

    private data class Content(val title: String, val text: String, val paused: Boolean)

    private fun content(state: RideState, settings: Settings): Content? {
        val live = (state as? RideState.Active)?.live ?: return null
        val title = when (live.hud.motion) {
            MotionState.MOVING -> "Recording your ride"
            MotionState.AUTO_PAUSED -> "Stopped, waiting for you to move"
            MotionState.PAUSED -> "Ride paused"
        }
        val totals = live.totals
        val text = "${durationText(totals.elapsedMs.toLong())} · ${settings.units.distanceText(totals.distanceM)}"
        return Content(title, text, live.hud.motion == MotionState.PAUSED)
    }

    private fun notification(title: String, text: String, paused: Boolean): Notification {
        val open = packageManager.getLaunchIntentForPackage(packageName)?.let {
            PendingIntent.getActivity(this, 0, it, PendingIntent.FLAG_IMMUTABLE)
        }
        val toggle = if (paused) action("Continue", ACTION_CONTINUE) else action("Pause", ACTION_PAUSE)
        return NotificationCompat.Builder(this, CHANNEL_ID)
            .setSmallIcon(R.drawable.ic_ride)
            .setContentTitle(title)
            .setContentText(text)
            .setContentIntent(open)
            .setOngoing(true)
            .setOnlyAlertOnce(true)
            .setCategory(NotificationCompat.CATEGORY_WORKOUT)
            .setVisibility(NotificationCompat.VISIBILITY_PUBLIC)
            .setForegroundServiceBehavior(NotificationCompat.FOREGROUND_SERVICE_IMMEDIATE)
            .addAction(toggle)
            .addAction(action("Stop", ACTION_STOP))
            .build()
    }

    private fun action(label: String, action: String): NotificationCompat.Action {
        val intent = Intent(this, RideService::class.java).setAction(action)
        val pending = PendingIntent.getService(this, 0, intent, PendingIntent.FLAG_IMMUTABLE)
        return NotificationCompat.Action(0, label, pending)
    }

    private fun createChannel() {
        val channel = NotificationChannel(CHANNEL_ID, "Ride recording", NotificationManager.IMPORTANCE_LOW)
        getSystemService(NotificationManager::class.java).createNotificationChannel(channel)
    }

    override fun onDestroy() {
        scope.cancel()
        wakeLock?.takeIf { it.isHeld }?.release()
        wakeLock = null
        super.onDestroy()
    }

    companion object {
        private const val CHANNEL_ID = "ride"
        private const val NOTIFICATION_ID = 1
        private const val ACTION_START = "start"
        private const val ACTION_PAUSE = "pause"
        private const val ACTION_CONTINUE = "continue"
        private const val ACTION_STOP = "stop"
        private const val EXTRA_RIDE_ID = "ride_id"

        /** Frees the processor if a ride is ever left running by mistake. */
        private const val MAX_RIDE_MS = 24 * 60 * 60 * 1000L

        /** Starts recording, or carries on with [resumeRideId]. Needs the location permission. */
        fun start(context: Context, resumeRideId: Long? = null) {
            val intent = Intent(context, RideService::class.java).setAction(ACTION_START)
            if (resumeRideId != null) intent.putExtra(EXTRA_RIDE_ID, resumeRideId)
            ContextCompat.startForegroundService(context, intent)
        }
    }
}
