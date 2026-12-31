# Where this version differs from the original spec

| Spec | Built | Why |
|---|---|---|
| Room database | SQLite, in Rust | Your choice |
| Map | 2.5D trace with no map | Your choice |
| Forward direction fixed to the earth | Fixed to the phone | An earth-fixed direction is wrong after the first corner |
| Lean from the phone's tilt | Lean from speed and turn rate | In a corner, tilt and cornering force cannot be told apart |
| Compass used for attitude | No compass | Engines and steel frames disturb it |
| `panic = abort` | `panic = unwind` | Lets the app catch an error in Rust and keep the ride, instead of closing |
| One-tap battery exemption | Opens the battery settings list | Google Play restricts the one-tap prompt |
| Rust library up to 1 MB | About 1.8 MB | It now includes SQLite |

Raw sensor logs are on by default (about 15 MB an hour) so that later features have data
to learn from. They stay on the phone and can be turned off in Settings.

## Not built yet

- Home screen widget
- Charts of speed and G force over a ride (the trace has a slider with readouts instead)
- Filters in the ride history
- Baseline profile, a permanent signing key and a Play Store listing

## Known limits

- Never tried on a real phone or a real ride. The thresholds for braking, launches,
  corners and rough road come from simulated rides.
- Acceleration times are measured only once the app has worked out which way is forward.
- 32-bit phones are not supported.
