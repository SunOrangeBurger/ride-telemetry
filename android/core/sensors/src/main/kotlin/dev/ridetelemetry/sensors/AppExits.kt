package dev.ridetelemetry.sensors

import android.app.ActivityManager
import android.app.ApplicationExitInfo
import android.content.Context
import android.os.Build

/** One time the app's process ended, as Android recorded it. */
data class AppExit(val timeMs: Long, val reason: String)

/** The latest times the app was closed, newest first. Android 11 and later remember them. */
fun Context.appExits(): List<AppExit> {
    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.R) return emptyList()
    return getSystemService(ActivityManager::class.java)
        .getHistoricalProcessExitReasons(packageName, 0, 0)
        .map { AppExit(it.timestamp, exitText(it.reason, it.status, it.description)) }
}

/** Keeps Android's own wording too: phone makers put their reasons there. */
internal fun exitText(reason: Int, status: Int, description: String?): String {
    val text = when (reason) {
        ApplicationExitInfo.REASON_CRASH, ApplicationExitInfo.REASON_CRASH_NATIVE -> "The app crashed"
        ApplicationExitInfo.REASON_ANR -> "The app stopped responding"
        ApplicationExitInfo.REASON_LOW_MEMORY -> "The phone ran out of memory"
        ApplicationExitInfo.REASON_EXCESSIVE_RESOURCE_USAGE -> "The phone said the app used too much power"
        ApplicationExitInfo.REASON_SIGNALED -> "The phone killed the app"
        ApplicationExitInfo.REASON_USER_REQUESTED, ApplicationExitInfo.REASON_USER_STOPPED ->
            "The app was closed from recent apps or settings, or by the phone's battery manager"
        ApplicationExitInfo.REASON_PERMISSION_CHANGE -> "A permission was changed"
        ApplicationExitInfo.REASON_EXIT_SELF -> "The app closed itself"
        else -> "The phone closed the app"
    }
    val detail = listOfNotNull("code $reason/$status", description?.takeIf { it.isNotBlank() }).joinToString(", ")
    return "$text ($detail)"
}
