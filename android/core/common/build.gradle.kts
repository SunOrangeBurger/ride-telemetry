plugins {
    id("ridetelemetry.compose")
}

android.namespace = "dev.ridetelemetry.common"

dependencies {
    implementation(libs.androidx.datastore)
}
