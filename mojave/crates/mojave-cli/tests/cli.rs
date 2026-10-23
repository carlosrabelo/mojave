use std::process::Command;

fn mojave() -> Command {
    Command::new(env!("CARGO_BIN_EXE_mojave"))
}

#[test]
fn help_exits_0() {
    let output = mojave().arg("--help").output().unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(stdout.contains("Usage: mojave"));
    assert!(output.stderr.is_empty());
}

#[test]
fn an_unknown_argument_exits_non_zero_with_usage_on_stderr() {
    let output = mojave().arg("--nope").output().unwrap();
    assert!(!output.status.success());
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(stderr.contains("Usage: mojave"));
    assert!(output.stdout.is_empty());
}

#[test]
fn an_unknown_machine_and_a_missing_file_exit_non_zero() {
    let machine = mojave().args(["--machine", "nope"]).output().unwrap();
    assert!(!machine.status.success());
    let stderr = String::from_utf8(machine.stderr).unwrap();
    assert!(stderr.contains("unknown machine 'nope'"));

    let missing = mojave()
        .args(["--load-bin", "/no/such/mojave-load.bin@1000"])
        .output()
        .unwrap();
    assert!(!missing.status.success());
    let stderr = String::from_utf8(missing.stderr).unwrap();
    assert!(stderr.contains("/no/such/mojave-load.bin"));
}
