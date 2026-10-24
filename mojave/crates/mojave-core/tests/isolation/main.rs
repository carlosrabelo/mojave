//! Runs the isolation guard against fixture files.
//!
//! The repository scan skips this directory. Each test points the guard at
//! one fixture.

use std::path::PathBuf;
use std::process::Command;

fn script() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../.make/isolation.sh")
}

fn fixture(relative: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/isolation/fixtures")
        .join(relative)
}

fn run(args: &[PathBuf]) -> (bool, String) {
    let output = Command::new(script())
        .args(args)
        .output()
        .expect("isolation guard");
    let mut text = String::from_utf8_lossy(&output.stdout).into_owned();
    text.push_str(&String::from_utf8_lossy(&output.stderr));
    (output.status.success(), text)
}

#[test]
fn trs80m3_naming_trs80m1_is_a_violation() {
    let (ok, text) = run(&[fixture("trs80m3_names_trs80m1/machines/trs80m3/lib.rs")]);
    assert!(!ok, "{text}");
    assert!(text.contains("ISOLATION VIOLATION"), "{text}");
}

#[test]
fn trs80m1l2_naming_trs80m1_passes() {
    let (ok, text) = run(&[fixture("trs80m1l2_names_trs80m1/machines/trs80m1l2/lib.rs")]);
    assert!(ok, "{text}");
    assert!(!text.contains("ISOLATION VIOLATION"), "{text}");
}

#[test]
fn trs80m1l1_naming_the_generic_layer_passes() {
    let (ok, text) = run(&[fixture("trs80m1l1_names_generic/machines/trs80m1l1/lib.rs")]);
    assert!(ok, "{text}");
    assert!(!text.contains("ISOLATION VIOLATION"), "{text}");
}

#[test]
fn c64_naming_vic_ii_passes() {
    let (ok, text) = run(&[fixture("c64_names_vic_ii/machines/c64/lib.rs")]);
    assert!(ok, "{text}");
    assert!(!text.contains("ISOLATION VIOLATION"), "{text}");
}

#[test]
fn zx80_naming_zx81_is_a_violation() {
    let (ok, text) = run(&[fixture("zx80_names_zx81/machines/zx80/lib.rs")]);
    assert!(!ok, "{text}");
    assert!(text.contains("ISOLATION VIOLATION"), "{text}");
}

#[test]
fn zx81_naming_zx80_is_a_violation() {
    let (ok, text) = run(&[fixture("zx81_names_zx80/machines/zx81/lib.rs")]);
    assert!(!ok, "{text}");
    assert!(text.contains("ISOLATION VIOLATION"), "{text}");
}

#[test]
fn an_empty_tree_exits_clean() {
    let dir = std::env::temp_dir().join(format!("mojave-isolation-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp dir");
    let (ok, text) = run(std::slice::from_ref(&dir));
    let _ = std::fs::remove_dir_all(&dir);
    assert!(ok, "{text}");
    assert!(!text.contains("ISOLATION VIOLATION"), "{text}");
}

#[test]
fn the_repository_scan_exits_clean() {
    let (ok, text) = run(&[]);
    assert!(ok, "{text}");
    assert!(!text.contains("ISOLATION VIOLATION"), "{text}");
}
