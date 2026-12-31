package dev.ridetelemetry.recorder

import android.view.WindowManager
import androidx.activity.compose.BackHandler
import androidx.activity.compose.LocalActivity
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.onLongClick
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.ridetelemetry.common.Figures
import dev.ridetelemetry.common.Signal
import dev.ridetelemetry.common.Stat
import dev.ridetelemetry.common.Units
import dev.ridetelemetry.common.durationText
import dev.ridetelemetry.common.gText
import dev.ridetelemetry.sensors.RideState
import dev.ridetelemetry.telemetry.CalibrationState
import dev.ridetelemetry.telemetry.HudSnapshot
import dev.ridetelemetry.telemetry.MotionState
import kotlinx.coroutines.launch
import kotlin.math.abs
import kotlin.math.cos
import kotlin.math.roundToInt
import kotlin.math.sin

/** Above this speed only "hold to stop" responds: 10 km/h. */
private const val LOCK_SPEED_MPS = 10 / 3.6f
private const val HOLD_MS = 900

@Composable
fun CockpitScreen(
    ride: RideState.Active,
    units: Units,
    onPause: (Boolean) -> Unit,
    onStop: () -> Unit,
    modifier: Modifier = Modifier,
) {
    KeepScreenOn()
    // A stray touch or a back gesture must not lose the display in mid-ride.
    BackHandler {}
    val hud = ride.live.hud
    val locked = !ride.isReplay && hud.speedMps > LOCK_SPEED_MPS

    BoxWithConstraints(modifier.fillMaxSize().background(Color.Black).safeDrawingPadding().padding(20.dp)) {
        if (maxWidth > maxHeight) {
            Row(horizontalArrangement = Arrangement.spacedBy(32.dp)) {
                Column(Modifier.weight(1.1f).fillMaxHeight(), verticalArrangement = Arrangement.SpaceBetween) {
                    Pills(ride)
                    Speed(hud, units, this@BoxWithConstraints.maxHeight * 0.52f)
                    RideStats(ride, units)
                }
                Column(Modifier.weight(1f).fillMaxHeight(), verticalArrangement = Arrangement.SpaceBetween) {
                    LeanGauge(hud, Modifier.fillMaxWidth().weight(1f).padding(bottom = 12.dp))
                    ForceBar(hud)
                    Controls(ride, locked, onPause, onStop, Modifier.padding(top = 16.dp))
                }
            }
        } else {
            Column(Modifier.fillMaxSize(), verticalArrangement = Arrangement.SpaceBetween) {
                Pills(ride)
                Speed(hud, units, minOf(this@BoxWithConstraints.maxWidth * 0.56f, this@BoxWithConstraints.maxHeight * 0.3f))
                ForceBar(hud)
                LeanGauge(hud, Modifier.fillMaxWidth().height(this@BoxWithConstraints.maxHeight * 0.2f))
                RideStats(ride, units)
                Controls(ride, locked, onPause, onStop)
            }
        }
    }
}

@Composable
private fun KeepScreenOn() {
    val window = LocalActivity.current?.window ?: return
    DisposableEffect(window) {
        window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        onDispose { window.clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON) }
    }
}

@Composable
private fun Speed(hud: HudSnapshot, units: Units, size: Dp) {
    // Sized to the screen rather than by the font setting, which could push it off the edge.
    val fontSize = with(LocalDensity.current) { size.toSp() }
    Row(Modifier.semantics(mergeDescendants = true) {}, verticalAlignment = Alignment.Bottom) {
        Text(
            units.speed(hud.speedMps.toDouble()).toString(),
            Modifier.alignByBaseline(),
            style = Figures,
            fontSize = fontSize,
            lineHeight = fontSize,
            letterSpacing = (-2).sp,
            color = if (hud.gpsOk) Signal.Ink else Signal.Muted,
        )
        Text(
            units.speedLabel,
            Modifier.alignByBaseline().padding(start = 12.dp),
            fontSize = 24.sp,
            color = Signal.Muted,
        )
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun Pills(ride: RideState.Active) {
    val hud = ride.live.hud
    FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        if (ride.isReplay) Pill("Replay", Signal.Amber)
        when (hud.motion) {
            MotionState.PAUSED -> Pill("Paused", Signal.Amber)
            MotionState.AUTO_PAUSED -> Pill("Stopped", Signal.Muted)
            MotionState.MOVING -> Unit
        }
        if (!hud.gpsOk && hud.motion != MotionState.PAUSED) Pill("No GPS", Signal.Stop)
        when (hud.calibration) {
            CalibrationState.UNCALIBRATED -> Pill("G-force: ride straight to calibrate", Signal.Muted)
            CalibrationState.CALIBRATING -> Pill("G-force: calibrating", Signal.Amber)
            CalibrationState.LOCKED -> Pill("G-force ready", Signal.Go)
        }
        if (ride.live.storageError != null) Pill("Can't save, check storage", Signal.Stop)
    }
}

@Composable
private fun Pill(text: String, color: Color) {
    Text(
        text,
        Modifier.background(color.copy(alpha = 0.16f), RoundedCornerShape(50)).padding(horizontal = 14.dp, vertical = 7.dp),
        color = color,
        style = MaterialTheme.typography.labelLarge,
    )
}

/** Braking grows to the left, acceleration to the right. Full scale is 1 G. */
@Composable
private fun ForceBar(hud: HudSnapshot) {
    val g = hud.longitudinalG
    val color = if (g < 0) Signal.Stop else Signal.Go
    val description = "${if (g < 0) "Braking" else "Accelerating"} at ${gText(abs(g).toDouble())} G"
    Column(
        Modifier.clearAndSetSemantics { contentDescription = description },
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
            Text("Brake", Modifier.alignByBaseline(), color = Signal.Muted)
            Text("${gText(abs(g).toDouble())} G", Modifier.alignByBaseline(), style = Figures, fontSize = 30.sp, color = color)
            Text("Accelerate", Modifier.alignByBaseline(), color = Signal.Muted)
        }
        Canvas(Modifier.fillMaxWidth().height(28.dp)) {
            val radius = CornerRadius(6.dp.toPx())
            drawRoundRect(Signal.Track, cornerRadius = radius)
            val middle = size.width / 2
            val length = g.coerceIn(-1f, 1f) * middle
            drawRect(color, Offset(minOf(middle, middle + length), 0f), Size(abs(length), size.height))
            drawRect(Signal.Ink, Offset(middle - 1.dp.toPx(), -4.dp.toPx()), Size(2.dp.toPx(), size.height + 8.dp.toPx()))
        }
    }
}

/** The bike seen from behind: the line tilts with it against a scale of 50 degrees each way. */
@Composable
private fun LeanGauge(hud: HudSnapshot, modifier: Modifier) {
    val lean = hud.leanDeg
    val side = if (lean.roundToInt() == 0) "" else if (lean < 0) " left" else " right"
    Box(
        modifier.clearAndSetSemantics { contentDescription = "Lean ${abs(lean).roundToInt()} degrees$side" },
        contentAlignment = Alignment.BottomCenter,
    ) {
        Canvas(Modifier.fillMaxSize()) {
            val pivot = Offset(size.width / 2, size.height)
            val radius = minOf(size.height * 0.94f, size.width / 2)
            fun at(deg: Float, r: Float): Offset {
                val a = Math.toRadians(deg.toDouble())
                return pivot + Offset((sin(a) * r).toFloat(), (-cos(a) * r).toFloat())
            }
            for (deg in -50..50 step 10) {
                val major = deg == 0
                drawLine(
                    if (major) Signal.Ink else Signal.Muted,
                    at(deg.toFloat(), radius * if (major) 0.84f else 0.9f),
                    at(deg.toFloat(), radius),
                    2.dp.toPx(),
                )
            }
            val shown = lean.coerceIn(-55f, 55f)
            drawLine(Signal.Amber, at(shown, radius * 0.5f), at(shown, radius * 0.97f), 6.dp.toPx(), StrokeCap.Round)
        }
        Row {
            Text("${abs(lean).roundToInt()}°", Modifier.alignByBaseline(), style = Figures, fontSize = 34.sp)
            Text(side.ifEmpty { " lean" }, Modifier.alignByBaseline(), color = Signal.Muted)
        }
    }
}

@Composable
private fun RideStats(ride: RideState.Active, units: Units) {
    val totals = ride.live.totals
    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(16.dp)) {
        Stat("Time", durationText(totals.elapsedMs.toLong()), Modifier.weight(1f), large = true)
        Stat(units.distanceLabel, units.distance(totals.distanceM), Modifier.weight(1f), large = true)
        Stat("Top ${units.speedLabel}", units.speed(totals.topSpeedMps.toDouble()).toString(), Modifier.weight(1f), large = true)
    }
}

@Composable
private fun Controls(
    ride: RideState.Active,
    locked: Boolean,
    onPause: (Boolean) -> Unit,
    onStop: () -> Unit,
    modifier: Modifier = Modifier,
) {
    Row(modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(12.dp)) {
        if (!ride.isReplay) {
            val paused = ride.live.hud.motion == MotionState.PAUSED
            FilledTonalButton(
                onClick = { onPause(!paused) },
                enabled = !locked,
                shape = RoundedCornerShape(18.dp),
                modifier = Modifier.weight(1f).height(72.dp),
            ) {
                Text(if (paused) "Continue" else "Pause", fontSize = 18.sp)
            }
        }
        HoldToStop(onStop, Modifier.weight(1f))
    }
}

@Composable
private fun HoldToStop(onStop: () -> Unit, modifier: Modifier) {
    val progress = remember { Animatable(0f) }
    val scope = rememberCoroutineScope()
    val haptics = LocalHapticFeedback.current
    Box(
        modifier
            .height(72.dp)
            .clip(RoundedCornerShape(18.dp))
            .background(Signal.Stop.copy(alpha = 0.18f))
            .drawBehind { drawRect(Signal.Stop, size = Size(size.width * progress.value, size.height)) }
            .semantics(mergeDescendants = true) {
                onLongClick("Stop the ride") {
                    onStop()
                    true
                }
            }
            .pointerInput(onStop) {
                detectTapGestures(
                    onPress = {
                        val fill = scope.launch {
                            progress.animateTo(1f, tween(HOLD_MS, easing = LinearEasing))
                            haptics.performHapticFeedback(HapticFeedbackType.LongPress)
                            onStop()
                        }
                        tryAwaitRelease()
                        fill.cancel()
                        scope.launch { progress.animateTo(0f) }
                    },
                )
            },
        contentAlignment = Alignment.Center,
    ) {
        Text("Hold to stop", fontSize = 18.sp, fontWeight = FontWeight.Medium, color = Signal.Ink)
    }
}
