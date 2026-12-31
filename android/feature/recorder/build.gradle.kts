plugins {
    id("ridetelemetry.compose")
}

android.namespace = "dev.ridetelemetry.recorder"

dependencies {
    implementation(projects.core.common)
    implementation(projects.core.sensors)
    implementation(libs.androidx.core)
    implementation(libs.androidx.activity.compose)
}
