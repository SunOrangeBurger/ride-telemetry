//! Generates the Kotlin bindings. An example rather than a binary, so that a plain
//! `cargo run` in this workspace still means `telemetry-cli`.
fn main() {
    uniffi::uniffi_bindgen_main()
}
