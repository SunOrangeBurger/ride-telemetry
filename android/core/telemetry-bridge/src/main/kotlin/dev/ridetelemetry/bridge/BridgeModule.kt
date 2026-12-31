package dev.ridetelemetry.bridge

import android.content.Context
import dagger.Module
import dagger.Provides
import dagger.hilt.InstallIn
import dagger.hilt.android.qualifiers.ApplicationContext
import dagger.hilt.components.SingletonComponent
import dev.ridetelemetry.ffi.RideLibrary
import javax.inject.Singleton

@Module
@InstallIn(SingletonComponent::class)
object BridgeModule {
    /** Opening the library loads the Rust code and the database, so ask for it off the main thread. */
    @Provides
    @Singleton
    fun rideLibrary(@ApplicationContext context: Context): RideLibrary =
        RideLibrary.open(context.filesDir.resolve("rides").path)
}
