package dev.ridetelemetry.recorder

import android.Manifest
import android.content.ActivityNotFoundException
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import android.os.PowerManager
import android.provider.Settings
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts.RequestMultiplePermissions
import androidx.activity.result.contract.ActivityResultContracts.RequestPermission
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import androidx.core.content.ContextCompat
import androidx.core.net.toUri
import dev.ridetelemetry.common.Signal

fun Context.canUsePreciseLocation(): Boolean =
    ContextCompat.checkSelfPermission(this, Manifest.permission.ACCESS_FINE_LOCATION) == PackageManager.PERMISSION_GRANTED

/** Explains each permission before Android asks for it. */
@Composable
fun OnboardingScreen(onDone: () -> Unit) {
    var step by rememberSaveable { mutableIntStateOf(0) }
    when (step) {
        0 -> LocationStep(onNext = { step = 1 })
        1 -> NotificationStep(onNext = { step = 2 })
        else -> BatteryStep(onDone)
    }
}

/** Also shown on its own when the location permission has been taken away since. */
@Composable
fun LocationStep(onNext: () -> Unit) {
    val context = LocalContext.current
    var refused by rememberSaveable { mutableStateOf(false) }
    val request = rememberLauncherForActivityResult(RequestMultiplePermissions()) {
        if (context.canUsePreciseLocation()) onNext() else refused = true
    }
    Step(
        title = "Your location, on this phone only",
        text = "Speed, distance and the path you rode come from GPS. It is used only while you record a ride, " +
            "and nothing is uploaded: there is no account and no server.",
        note = if (refused) "Recording needs precise location. You can allow it in the app's settings." else null,
        action = if (refused) "Open app settings" else "Allow location",
        onAction = {
            if (refused) {
                context.startActivity(
                    Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, "package:${context.packageName}".toUri()),
                )
            } else {
                // Android requires the approximate permission to be requested alongside.
                request.launch(
                    arrayOf(Manifest.permission.ACCESS_FINE_LOCATION, Manifest.permission.ACCESS_COARSE_LOCATION),
                )
            }
        },
        skip = "Not now",
        onSkip = onNext,
    )
}

@Composable
private fun NotificationStep(onNext: () -> Unit) {
    val request = rememberLauncherForActivityResult(RequestPermission()) { onNext() }
    Step(
        title = "Controls on your lock screen",
        text = "While you ride, a notification shows time and distance, with buttons to pause and stop. " +
            "There are no other notifications.",
        action = "Allow notifications",
        onAction = {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                request.launch(Manifest.permission.POST_NOTIFICATIONS)
            } else {
                onNext()
            }
        },
        skip = "Not now",
        onSkip = onNext,
    )
}

@Composable
private fun BatteryStep(onDone: () -> Unit) {
    val context = LocalContext.current
    Step(
        title = "Keep recording with the screen off",
        text = "Some phones stop apps in the background to save battery, which would cut your ride short. " +
            batteryAdvice(Build.MANUFACTURER),
        action = "Open battery settings",
        onAction = { context.openBatterySettings() },
        skip = if (context.isBatteryUnrestricted()) "Done" else "Continue",
        onSkip = onDone,
    )
}

@Composable
private fun Step(
    title: String,
    text: String,
    action: String,
    onAction: () -> Unit,
    skip: String,
    onSkip: () -> Unit,
    note: String? = null,
) {
    Column(Modifier.fillMaxSize().safeDrawingPadding().padding(24.dp)) {
        Column(
            Modifier.weight(1f).verticalScroll(rememberScrollState()),
            verticalArrangement = Arrangement.spacedBy(16.dp, androidx.compose.ui.Alignment.Bottom),
        ) {
            Text(title, style = MaterialTheme.typography.headlineMedium)
            Text(text, style = MaterialTheme.typography.bodyLarge, color = Signal.Muted)
            if (note != null) Text(note, color = Signal.Amber)
        }
        Button(onAction, Modifier.fillMaxWidth().padding(top = 32.dp).heightIn(min = 56.dp)) { Text(action) }
        TextButton(onSkip, Modifier.fillMaxWidth().heightIn(min = 56.dp)) { Text(skip) }
    }
}

fun Context.isBatteryUnrestricted(): Boolean =
    getSystemService(PowerManager::class.java).isIgnoringBatteryOptimizations(packageName)

/**
 * Opens Android's own list rather than the one-tap exemption prompt: Google Play allows
 * that prompt only for a few kinds of app, and this may not be one of them.
 */
fun Context.openBatterySettings() {
    try {
        startActivity(Intent(Settings.ACTION_IGNORE_BATTERY_OPTIMIZATION_SETTINGS))
    } catch (_: ActivityNotFoundException) {
        startActivity(Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.fromParts("package", packageName, null)))
    }
}

/** Where each maker hides the switch. Menus move between versions, so this stays general. */
fun batteryAdvice(manufacturer: String): String = when (manufacturer.lowercase()) {
    "xiaomi", "redmi", "poco" -> "On Xiaomi phones, set Battery saver to No restrictions for this app, and turn on Autostart."
    "oneplus", "oppo", "realme" -> "On this phone, allow background activity for this app in its battery settings, and " +
        "lock the app in recent apps: long-press it there and tap Lock."
    "samsung" -> "On Samsung phones, set Battery to Unrestricted for this app, and add it to Never sleeping apps."
    "vivo", "iqoo" -> "On this phone, allow high background power use for this app in the battery settings."
    else -> "In the next screen, find this app and choose not to optimise it."
}
