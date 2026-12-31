plugins {
    id("ridetelemetry.application")
}

android {
    namespace = "dev.ridetelemetry"
    compileSdk { version = release(37) { minorApiLevel = 1 } }
    ndkVersion = "28.2.13676358"

    defaultConfig {
        // The name and ID are set in gradle.properties. The ID is permanent once published.
        applicationId = providers.gradleProperty("app.id").get()
        resValue("string", "app_name", providers.gradleProperty("app.name").get())
        minSdk = 29
        targetSdk = 36
        versionCode = 1
        versionName = "0.1.0"
        ndk.abiFilters += listOf("arm64-v8a", "x86_64")
    }
    buildTypes {
        release {
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"), "proguard-rules.pro")
        }
    }
    buildFeatures {
        compose = true
        resValues = true
    }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
    testOptions.unitTests {
        isIncludeAndroidResources = true
        all {
            // Tests run the real Rust library, built for this computer.
            it.dependsOn(":core:telemetry-bridge:generateBindings")
            it.systemProperty("jna.library.path", rootDir.resolve("../rust/target/debug").path)
            it.systemProperty("robolectric.graphicsMode", "NATIVE")
        }
    }
}

dependencies {
    implementation(projects.core.common)
    implementation(projects.core.sensors)
    implementation(projects.feature.analytics)
    implementation(projects.feature.recorder)
    implementation(projects.feature.settings)

    implementation(platform(libs.compose.bom))
    implementation(libs.compose.material3)
    implementation(libs.compose.ui)
    implementation(libs.androidx.core)
    implementation(libs.androidx.activity.compose)
    implementation(libs.androidx.navigation)
    implementation(libs.androidx.lifecycle.compose)
    implementation(libs.androidx.hilt.viewmodel)
    implementation(libs.hilt.android)
    ksp(libs.hilt.compiler)

    testImplementation(libs.junit)
    testImplementation(libs.robolectric)
    testImplementation(libs.androidx.test.core)
    testImplementation(libs.coroutines.test)
    testImplementation(platform(libs.compose.bom))
    testImplementation(libs.compose.ui.test)
    testRuntimeOnly(libs.jna)
    debugImplementation(libs.compose.ui.test.manifest)
}
