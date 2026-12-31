pluginManagement {
    includeBuild("build-logic")
    repositories {
        google()
        mavenCentral()
        gradlePluginPortal()
    }
}

dependencyResolutionManagement {
    repositoriesMode = RepositoriesMode.FAIL_ON_PROJECT_REPOS
    repositories {
        google()
        mavenCentral()
    }
}

enableFeaturePreview("TYPESAFE_PROJECT_ACCESSORS")

rootProject.name = "ride-telemetry"

include(
    ":app",
    ":core:common",
    ":core:sensors",
    ":core:telemetry-bridge",
    ":feature:analytics",
    ":feature:recorder",
    ":feature:settings",
)
