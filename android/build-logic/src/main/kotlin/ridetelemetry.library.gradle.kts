// Shared set-up for every library module: SDK levels, Hilt and unit tests.
plugins {
    id("com.android.library")
    id("com.google.devtools.ksp")
    id("com.google.dagger.hilt.android")
}

val libs = the<VersionCatalogsExtension>().named("libs")

android {
    compileSdk { version = release(37) { minorApiLevel = 1 } }
    defaultConfig.minSdk = 29
    ndkVersion = "28.2.13676358"
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
    testOptions.unitTests.isIncludeAndroidResources = true
}

// Hilt adds generated test classes to every module, including those without tests.
tasks.withType<Test>().configureEach { failOnNoDiscoveredTests = false }

dependencies {
    "implementation"(libs.findLibrary("hilt-android").get())
    "ksp"(libs.findLibrary("hilt-compiler").get())
    "implementation"(libs.findLibrary("coroutines-android").get())
    "testImplementation"(libs.findLibrary("junit").get())
    "testImplementation"(libs.findLibrary("coroutines-test").get())
}
