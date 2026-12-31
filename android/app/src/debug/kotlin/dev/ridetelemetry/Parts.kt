package dev.ridetelemetry

import dagger.hilt.EntryPoint
import dagger.hilt.InstallIn
import dagger.hilt.components.SingletonComponent
import dev.ridetelemetry.common.SettingsRepository
import dev.ridetelemetry.ffi.RideLibrary
import dev.ridetelemetry.sensors.RideController

/** Lets tests reach into the running app. Debug builds only. */
@EntryPoint
@InstallIn(SingletonComponent::class)
interface Parts {
    val library: RideLibrary
    val controller: RideController
    val settings: SettingsRepository
}
