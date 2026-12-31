plugins {
    id("ridetelemetry.library")
}

android.namespace = "dev.ridetelemetry.sensors"

dependencies {
    api(projects.core.telemetryBridge)
    implementation(projects.core.common)
    implementation(libs.androidx.core)
    implementation(libs.play.location)
}
