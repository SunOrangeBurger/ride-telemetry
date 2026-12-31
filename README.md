# TeleTrace

An Android app that records motorcycle and bicycle rides: speed, acceleration, braking,
cornering forces, distance and time, and a 2.5D trace of the path ridden. Everything stays
on the phone. There is no account and no server.

The name is a working title. It is set in `android/gradle.properties`, together with the
application ID, and appears nowhere else in the code.

## How it is built

Rust does the work; Kotlin does what only Android can.

| Part | What it does |
| --- | --- |
| `rust/crates/telemetry-core` | Signal processing: calibration, filters, GPS and motion fusion, events, splits, score, GPX and CSV |
| `rust/crates/ride-store` | SQLite storage, recording with crash recovery, raw sensor logs, replay |
| `rust/crates/telemetry-ffi` | The Kotlin interface, generated with UniFFI |
| `rust/crates/telemetry-cli` | Replays raw logs on a laptop to tune the thresholds |
| `android/core` | The recording service, GPS and sensors, settings |
| `android/feature`, `android/app` | Screens, in Jetpack Compose |

The sensors deliver in batches, and five times a second a batch crosses into Rust. Progress
is saved every five seconds.

## Building

You need JDK 21, the Android SDK with NDK 28.2.13676358, stable Rust and `cargo-ndk`:

```sh
rustup target add aarch64-linux-android x86_64-linux-android
cargo install cargo-ndk

cd android
./gradlew installDebug        # builds the Rust library and its bindings as well
./gradlew testDebugUnitTest   # runs the app's tests against the real Rust library
```

## Tuning against real rides

The detection thresholds come from the product spec and have only been tested on simulated
rides. To tune them, record a ride with raw logs on (Settings), save the log to Downloads
from the ride's page, copy it to a computer, and replay it:

```sh
cd rust
cargo run -- analyze ride-raw.csv
cargo run -- analyze ride-raw.csv --hard-brake-g 0.40 --brake-min-ms 300
cargo run -- synth demo.csv   # a simulated ride, if you have none yet
```

Defaults are in `TelemetryConfig` in `rust/crates/telemetry-core/src/types.rs`. A log
contains exact locations, so remove or shift them before adding one to the repository.

## Choices worth knowing

- **The forward axis is stored relative to the phone.** Relative to the Earth it would be
  wrong after the first corner.
- **Lean and cornering force come from speed and turn rate.** In a steady corner the
  phone's own gravity estimate leans with the bike, so its accelerometer hides the force.
- **Attitude comes from the gyroscope and accelerometer, not the compass.** Engines and
  steel frames disturb the compass.
- **The Rust library unwinds on panic.** With `panic = "abort"`, any bug in Rust would
  close the app in mid-ride; unwinding turns it into an exception.
- **Hiding the start and end of a shared ride cuts by distance from home.** Cutting by
  distance ridden would still show home when a ride loops back past it.
- **Rides are left out of cloud backup**, since they are location history.

Planned work is listed in [docs/future-features.md](docs/future-features.md).

## Credits

Created and directed by [SunOrangeBurger](https://github.com/SunOrangeBurger). Code written with Claude.
