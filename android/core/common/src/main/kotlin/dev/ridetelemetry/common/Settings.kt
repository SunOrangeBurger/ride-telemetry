package dev.ridetelemetry.common

import android.content.Context
import androidx.datastore.core.DataStore
import androidx.datastore.preferences.core.PreferenceDataStoreFactory
import androidx.datastore.preferences.core.Preferences
import androidx.datastore.preferences.core.booleanPreferencesKey
import androidx.datastore.preferences.core.edit
import androidx.datastore.preferences.core.stringPreferencesKey
import androidx.datastore.preferences.preferencesDataStoreFile
import dagger.hilt.android.qualifiers.ApplicationContext
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.map
import javax.inject.Inject
import javax.inject.Singleton

/** What the path trace can show, as its height or its colour. */
enum class TraceMetric(val label: String) {
    ELEVATION("Elevation"),
    SPEED("Speed"),
    BRAKING("Braking"),
    CORNERING("Cornering"),
    NONE("Flat"),
}

data class Settings(
    val units: Units = Units.METRIC,
    val bikeTag: String = "",
    /**
     * On by default: detection thresholds still need tuning against real rides, and later
     * learning features need full-rate data. Takes about 15 MB per hour.
     */
    val keepRawLog: Boolean = true,
    val traceHeight: TraceMetric = TraceMetric.ELEVATION,
    val traceColor: TraceMetric = TraceMetric.SPEED,
    val onboarded: Boolean = false,
)

@Singleton
class SettingsRepository @Inject constructor(@ApplicationContext context: Context) {
    private val store: DataStore<Preferences> =
        PreferenceDataStoreFactory.create { context.preferencesDataStoreFile("settings") }

    val settings: Flow<Settings> = store.data.map { p ->
        val default = Settings()
        Settings(
            units = enumOr(p[UNITS], default.units),
            bikeTag = p[BIKE_TAG] ?: default.bikeTag,
            keepRawLog = p[RAW_LOG] ?: default.keepRawLog,
            traceHeight = enumOr(p[TRACE_HEIGHT], default.traceHeight),
            traceColor = enumOr(p[TRACE_COLOR], default.traceColor),
            onboarded = p[ONBOARDED] ?: default.onboarded,
        )
    }

    suspend fun setUnits(units: Units) = set(UNITS, units.name)
    suspend fun setBikeTag(tag: String) = set(BIKE_TAG, tag)
    suspend fun setKeepRawLog(keep: Boolean) = set(RAW_LOG, keep)
    suspend fun setTraceHeight(metric: TraceMetric) = set(TRACE_HEIGHT, metric.name)
    suspend fun setTraceColor(metric: TraceMetric) = set(TRACE_COLOR, metric.name)
    suspend fun setOnboarded() = set(ONBOARDED, true)

    private suspend fun <T> set(key: Preferences.Key<T>, value: T) {
        store.edit { it[key] = value }
    }

    private companion object {
        val UNITS = stringPreferencesKey("units")
        val BIKE_TAG = stringPreferencesKey("bike_tag")
        val RAW_LOG = booleanPreferencesKey("raw_log")
        val TRACE_HEIGHT = stringPreferencesKey("trace_height")
        val TRACE_COLOR = stringPreferencesKey("trace_color")
        val ONBOARDED = booleanPreferencesKey("onboarded")
    }
}

/** An unknown name can come from a newer version of the app, so it falls back. */
private inline fun <reified T : Enum<T>> enumOr(name: String?, default: T): T =
    enumValues<T>().firstOrNull { it.name == name } ?: default
