package dev.ridetelemetry

import android.graphics.Bitmap
import androidx.compose.ui.graphics.asAndroidBitmap
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.test.captureToImage
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.isEnabled
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.onRoot
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performSemanticsAction
import dagger.hilt.android.EntryPointAccessors
import dev.ridetelemetry.ffi.RideReplay
import dev.ridetelemetry.sensors.RideState
import dev.ridetelemetry.telemetry.EventType
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import java.io.File

/** Drives the whole app, Rust library included, on this computer. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [36], qualifiers = "w411dp-h891dp-420dpi")
class AppTest {
    @get:Rule
    val ui = createAndroidComposeRule<MainActivity>()

    private val parts get() = EntryPointAccessors.fromApplication(ui.activity.applicationContext, Parts::class.java)

    private fun waitForText(text: String) = waitFor("\"$text\"") {
        ui.onAllNodesWithText(text, substring = true).fetchSemanticsNodes().isNotEmpty()
    }

    /** Lets background work and the screen take turns until [done]. */
    private fun waitFor(what: String, done: () -> Boolean) {
        // Passes as soon as it can. The limit is generous because build servers can be slow.
        repeat(2400) {
            ui.waitForIdle()
            if (done()) return
            Thread.sleep(25)
        }
        throw AssertionError("waited in vain for $what")
    }

    /** Kept for looking at; set SCREENSHOTS to a folder to get them. */
    private fun screenshot(name: String) {
        val dir = System.getenv("SCREENSHOTS") ?: return
        ui.waitForIdle()
        File(dir).mkdirs()
        File(dir, "$name.png").outputStream().use {
            ui.onRoot().captureToImage().asAndroidBitmap().compress(Bitmap.CompressFormat.PNG, 100, it)
        }
    }

    private fun skipOnboarding() {
        runBlocking { parts.settings.setOnboarded() }
        waitForText("Start ride")
    }

    @Test
    fun `onboarding explains each permission and leads to the home screen`() {
        waitForText("Your location, on this phone only")
        screenshot("onboarding")
        ui.onNodeWithText("Not now").performClick()
        waitForText("Controls on your lock screen")
        ui.onNodeWithText("Not now").performClick()
        waitForText("Keep recording with the screen off")
        ui.onNode(hasText("Continue") or hasText("Done")).performClick()
        waitForText("No rides yet")
        screenshot("home-empty")
    }

    @Test
    fun `a replayed ride ends on its detail screen with stats and events`() {
        skipOnboarding()
        parts.controller.playDemo(speed = 100)
        waitForText("Hard braking")
        screenshot("detail")
        ui.onNodeWithText("Emergency braking").performScrollTo()
        screenshot("detail-events")
        ui.onNodeWithText("Share as GPX").performScrollTo()

        val ride = parts.library.rides().single()
        assertEquals(1u, ride.totals.hardBrakes)
        assertTrue(parts.library.events(ride.id).any { it.eventType == EventType.EMERGENCY_BRAKE })

        ui.onNodeWithText("History").performClick()
        waitForText("Replay")
        screenshot("history")
        ui.onNodeWithText("Settings").performClick()
        waitForText("Keep raw logs")
        screenshot("settings")
    }

    @Test
    fun `the cockpit shows a ride in progress and stops it`() {
        skipOnboarding()
        waitFor("the rides to load") {
            ui.onAllNodes(hasText("Watch a demo ride") and isEnabled()).fetchSemanticsNodes().isNotEmpty()
        }
        ui.onNodeWithText("Watch a demo ride").performScrollTo().performClick()
        waitForText("Hold to stop")
        ui.onNodeWithText("Hold to stop").performSemanticsAction(SemanticsActions.OnLongClick)
        waitFor("the ride to end") { parts.controller.state.value !is RideState.Active }
        assertNotNull(parts.library.rides().single().endMs)
    }

    @Test
    fun `a ride cut short by a crash can be finished from the home screen`() {
        val library = parts.library
        val recorder = library.startRide(1_700_000_000_000uL, "", false)
        val replay = RideReplay.demo(1_700_000_000_000uL)
        repeat(300) { replay.step(recorder) }
        recorder.close()
        skipOnboarding()
        waitForText("Your last ride was cut short")
        screenshot("home-recovery")
        ui.onNodeWithText("Finish ride").performClick()
        waitFor("the ride to be finished") { library.unfinished() == null }
    }
}
