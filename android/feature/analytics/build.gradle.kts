plugins {
    id("ridetelemetry.compose")
}

android.namespace = "dev.ridetelemetry.analytics"

dependencies {
    implementation(projects.core.common)
    implementation(projects.core.sensors)
    implementation(libs.androidx.core)
    implementation(libs.androidx.activity.compose)
}
