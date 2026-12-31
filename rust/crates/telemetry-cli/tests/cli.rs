use std::process::{Command, Output};

fn cli(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_telemetry-cli"))
        .args(args)
        .output()
        .unwrap()
}

#[test]
fn analyzes_a_generated_ride_and_honours_threshold_overrides() {
    let dir = std::env::temp_dir().join(format!("ride-telemetry-cli-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("demo.csv");
    let file = file.to_str().unwrap();
    assert!(cli(&["synth", file]).status.success());

    let out = String::from_utf8(cli(&["analyze", file]).stdout).unwrap();
    assert!(out.contains("Hard brakes        1"), "{out}");
    assert!(out.contains("Emergency brakes   1"), "{out}");

    let out = String::from_utf8(
        cli(&[
            "analyze",
            file,
            "--hard-brake-g",
            "0.9",
            "--emergency-brake-g",
            "0.95",
        ])
        .stdout,
    )
    .unwrap();
    assert!(out.contains("Hard brakes        0"), "{out}");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn explains_a_wrong_file() {
    let out = cli(&["analyze", concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml")]);
    assert!(!out.status.success());
    assert!(
        String::from_utf8(out.stderr)
            .unwrap()
            .contains("not a raw ride log")
    );
}
