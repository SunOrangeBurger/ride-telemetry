package dev.ridetelemetry.sensors

import android.app.ApplicationExitInfo
import org.junit.Assert.assertEquals
import org.junit.Test

class AppExitsTest {
    @Test
    fun `says in plain words why the app closed and keeps the phone's own reason`() {
        assertEquals(
            "The phone killed the app (code 2/9)",
            exitText(ApplicationExitInfo.REASON_SIGNALED, 9, null),
        )
        assertEquals(
            "The phone closed the app (code 13/0, oplus clear)",
            exitText(ApplicationExitInfo.REASON_OTHER, 0, "oplus clear"),
        )
    }
}
