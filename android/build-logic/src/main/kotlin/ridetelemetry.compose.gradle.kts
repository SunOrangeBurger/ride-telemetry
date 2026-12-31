// A library module with Compose UI.
plugins {
    id("ridetelemetry.library")
    id("org.jetbrains.kotlin.plugin.compose")
}

val libs = the<VersionCatalogsExtension>().named("libs")

android.buildFeatures.compose = true

dependencies {
    "implementation"(platform(libs.findLibrary("compose-bom").get()))
    "implementation"(libs.findLibrary("compose-material3").get())
    "implementation"(libs.findLibrary("compose-ui").get())
    "implementation"(libs.findLibrary("androidx-lifecycle-compose").get())
    "implementation"(libs.findLibrary("androidx-lifecycle-viewmodel").get())
    "implementation"(libs.findLibrary("androidx-hilt-viewmodel").get())
}
