package dev.ridetelemetry

import android.os.Build
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.annotation.DrawableRes
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Icon
import androidx.compose.material3.NavigationBar
import androidx.compose.material3.NavigationBarItem
import androidx.compose.material3.Scaffold
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.painterResource
import androidx.hilt.lifecycle.viewmodel.compose.hiltViewModel
import androidx.lifecycle.compose.LifecycleResumeEffect
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.navigation.NavGraph.Companion.findStartDestination
import androidx.navigation.NavHostController
import androidx.navigation.NavType
import androidx.navigation.compose.NavHost
import androidx.navigation.compose.composable
import androidx.navigation.compose.currentBackStackEntryAsState
import androidx.navigation.compose.rememberNavController
import androidx.navigation.navArgument
import dagger.hilt.android.AndroidEntryPoint
import dev.ridetelemetry.analytics.AnalyticsViewModel
import dev.ridetelemetry.analytics.HistoryScreen
import dev.ridetelemetry.analytics.RideDetailScreen
import dev.ridetelemetry.common.RideTheme
import dev.ridetelemetry.common.Settings
import dev.ridetelemetry.recorder.CockpitScreen
import dev.ridetelemetry.recorder.HomeScreen
import dev.ridetelemetry.recorder.LocationStep
import dev.ridetelemetry.recorder.OnboardingScreen
import dev.ridetelemetry.recorder.RecorderViewModel
import dev.ridetelemetry.recorder.batteryAdvice
import dev.ridetelemetry.recorder.canUsePreciseLocation
import dev.ridetelemetry.recorder.isBatteryUnrestricted
import dev.ridetelemetry.recorder.openBatterySettings
import dev.ridetelemetry.sensors.RideState
import dev.ridetelemetry.settings.SettingsScreen
import dev.ridetelemetry.settings.SettingsViewModel

@AndroidEntryPoint
class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val bars = SystemBarStyle.dark(android.graphics.Color.TRANSPARENT)
        enableEdgeToEdge(bars, bars)
        setContent { RideTheme { AppContent() } }
    }
}

@Composable
fun AppContent(recorder: RecorderViewModel = hiltViewModel()) {
    val settings = recorder.settings.collectAsStateWithLifecycle().value ?: return
    val ride by recorder.ride.collectAsStateWithLifecycle()
    val navigation = rememberNavController()
    val active = ride as? RideState.Active
    when {
        !settings.onboarded -> OnboardingScreen(onDone = { recorder.finishOnboarding() })
        active != null -> CockpitScreen(
            active,
            settings.units,
            onPause = { recorder.setPaused(it) },
            onStop = { recorder.stop() },
        )
        else -> Main(navigation, recorder, ride, settings)
    }
}

private enum class Tab(val route: String, val label: String, @param:DrawableRes val icon: Int) {
    RIDE("ride", "Ride", dev.ridetelemetry.sensors.R.drawable.ic_ride),
    HISTORY("history", "History", R.drawable.ic_history),
    SETTINGS("settings", "Settings", R.drawable.ic_settings),
}

@Composable
private fun Main(navigation: NavHostController, recorder: RecorderViewModel, ride: RideState, settings: Settings) {
    val snackbar = remember { SnackbarHostState() }
    Scaffold(
        bottomBar = { Tabs(navigation) },
        snackbarHost = { SnackbarHost(snackbar) },
    ) { padding ->
        NavHost(navigation, startDestination = Tab.RIDE.route, Modifier.padding(padding)) {
            composable(Tab.RIDE.route) { RideTab(recorder, ride, settings) }
            composable(Tab.HISTORY.route) {
                val vm: AnalyticsViewModel = hiltViewModel()
                val rides by vm.rides.collectAsStateWithLifecycle()
                LifecycleResumeEffect(Unit) {
                    vm.loadRides()
                    onPauseOrDispose {}
                }
                Messages(vm, snackbar)
                HistoryScreen(rides, settings.units, onOpen = { navigation.navigate("history/$it") })
            }
            composable("history/{id}", listOf(navArgument("id") { type = NavType.LongType })) { entry ->
                val id = entry.arguments!!.getLong("id")
                val vm: AnalyticsViewModel = hiltViewModel()
                val detail by vm.detail.collectAsStateWithLifecycle()
                val current by vm.settings.collectAsStateWithLifecycle()
                LaunchedEffect(id) { vm.loadDetail(id) }
                Messages(vm, snackbar)
                detail?.let { d ->
                    RideDetailScreen(
                        d,
                        current,
                        onHeight = { vm.setTraceHeight(it) },
                        onColor = { vm.setTraceColor(it) },
                        onShareGpx = { vm.shareGpx(d.ride, it) },
                        onShareCsv = { vm.shareCsv(d.ride) },
                        onSaveRawLog = { vm.saveRawLog(d.ride) },
                        onDelete = { vm.delete(id) { navigation.popBackStack() } },
                    )
                }
            }
            composable(Tab.SETTINGS.route) { SettingsTab() }
        }
    }
    LaunchedEffect(ride) {
        if (ride is RideState.Finished) {
            recorder.acknowledge()
            navigation.open(Tab.HISTORY)
            navigation.navigate("history/${ride.rideId}")
        }
    }
}

@Composable
private fun Messages(vm: AnalyticsViewModel, snackbar: SnackbarHostState) {
    val message by vm.message.collectAsStateWithLifecycle()
    LaunchedEffect(message) {
        message?.let {
            snackbar.showSnackbar(it)
            vm.messageShown()
        }
    }
}

@Composable
private fun RideTab(recorder: RecorderViewModel, ride: RideState, settings: Settings) {
    val home by recorder.home.collectAsStateWithLifecycle()
    val context = LocalContext.current
    var askLocation by remember { mutableStateOf<(() -> Unit)?>(null) }
    var unrestricted by remember { mutableStateOf(true) }
    LifecycleResumeEffect(ride) {
        recorder.refresh()
        unrestricted = context.isBatteryUnrestricted()
        onPauseOrDispose {}
    }
    // Checked every time: the rider can take the permission away whenever they like.
    fun withLocation(action: () -> Unit) {
        if (context.canUsePreciseLocation()) action() else askLocation = action
    }
    askLocation?.let { action ->
        LocationStep(onNext = {
            askLocation = null
            if (context.canUsePreciseLocation()) action()
        })
        return
    }
    HomeScreen(
        home,
        settings.units,
        error = (ride as? RideState.Failed)?.message,
        onStart = { withLocation { recorder.start() } },
        onResume = { id -> withLocation { recorder.resume(id) } },
        onFinalize = { recorder.finalize(it) },
        onDemo = { recorder.playDemo() },
        batteryAdvice = if (unrestricted) null else batteryAdvice(Build.MANUFACTURER),
        onBatterySettings = { context.openBatterySettings() },
    )
}

@Composable
private fun SettingsTab(vm: SettingsViewModel = hiltViewModel()) {
    val settings = vm.settings.collectAsStateWithLifecycle().value ?: return
    val error by vm.error.collectAsStateWithLifecycle()
    val context = LocalContext.current
    SettingsScreen(
        settings,
        error,
        batteryAdvice(Build.MANUFACTURER),
        vm.exits,
        onUnits = { vm.setUnits(it) },
        onBikeTag = { vm.setBikeTag(it) },
        onKeepRawLog = { vm.setKeepRawLog(it) },
        onReplay = { log, speed -> vm.replay(log, speed) },
        onBatterySettings = { context.openBatterySettings() },
    )
}

@Composable
private fun Tabs(navigation: NavHostController) {
    val entry by navigation.currentBackStackEntryAsState()
    val current = entry?.destination?.route
    NavigationBar {
        for (tab in Tab.entries) {
            NavigationBarItem(
                selected = current?.substringBefore('/') == tab.route,
                onClick = { navigation.open(tab) },
                icon = { Icon(painterResource(tab.icon), contentDescription = null) },
                label = { Text(tab.label) },
            )
        }
    }
}

private fun NavHostController.open(tab: Tab) = navigate(tab.route) {
    popUpTo(graph.findStartDestination().id)
    launchSingleTop = true
}
