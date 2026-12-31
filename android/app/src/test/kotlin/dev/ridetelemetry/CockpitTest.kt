package dev.ridetelemetry

import android.graphics.Bitmap
import androidx.compose.ui.graphics.asAndroidBitmap
import androidx.compose.ui.test.assertIsEnabled
import androidx.compose.ui.test.assertIsNotEnabled
import androidx.compose.ui.test.captureToImage
import androidx.compose.ui.test.junit4.v2.createComposeRule
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.onRoot
import dev.ridetelemetry.common.RideTheme
import dev.ridetelemetry.common.Units
import dev.ridetelemetry.ffi.RideLibrary
import dev.ridetelemetry.ffi.RideReplay
import dev.ridetelemetry.recorder.CockpitScreen
import dev.ridetelemetry.sensors.RideState
import dev.ridetelemetry.store.LiveState
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import java.io.File

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [36], application = android.app.Application::class, qualifiers = "w411dp-h891dp-420dpi")
class CockpitTest {
    @get:Rule
    val ui = createComposeRule()

    @get:Rule
    val folder = TemporaryFolder()

    /** The demo ride after [seconds]. */
    private fun rideAt(seconds: Int): LiveState {
        val replay = RideReplay.demo(1_700_000_000_000uL)
        val recorder = RideLibrary.open(folder.root.path).startReplay(replay)
        repeat(seconds * 5) { replay.step(recorder) }
        return recorder.live()
    }

    private fun show(live: LiveState, name: String) {
        ui.setContent {
            RideTheme { CockpitScreen(RideState.Active(live, isReplay = false), Units.METRIC, {}, {}) }
        }
        val dir = System.getenv("SCREENSHOTS") ?: return
        File(dir).mkdirs()
        File(dir, "$name.png").outputStream().use {
            ui.onRoot().captureToImage().asAndroidBitmap().compress(Bitmap.CompressFormat.PNG, 100, it)
        }
    }

    @Test
    fun `pause is locked while riding`() {
        show(rideAt(121), "cockpit")
        ui.onNodeWithText("Pause").assertIsNotEnabled()
    }

    @Test
    fun `pause is available when stopped`() {
        show(rideAt(2), "cockpit-stopped")
        ui.onNodeWithText("Pause").assertIsEnabled()
    }

    @Test
    @Config(qualifiers = "w891dp-h411dp-land-420dpi")
    fun `fits a phone mounted sideways`() {
        show(rideAt(133), "cockpit-landscape")
        ui.onNodeWithText("Hold to stop").assertIsEnabled()
    }

    @Test
    @Config(qualifiers = "w360dp-h640dp-320dpi", fontScale = 1.3f)
    fun `fits a small phone with large text`() {
        show(rideAt(42), "cockpit-small")
        ui.onNodeWithText("Hold to stop").assertIsEnabled()
    }
}
