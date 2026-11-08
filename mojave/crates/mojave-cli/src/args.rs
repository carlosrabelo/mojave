//! Command line of the `mojave-tty` binary.
//!
//! `--help` prints usage and exits 0. Anything else unrecognized prints that
//! usage on stderr and exits non-zero. An id missing from the registry is an
//! error.

use std::io::Write;

use mojave_core::Tty;
use mojave_session::{LoadAt, Loads, Registry, Roms, parse_load_bin, resolve_load_at, run_loaded};

const USAGE: &str = "\
Usage: mojave-tty [--machine ID] [--load-bin PATH[@ADDR]] [--dump-reg] [--dump-mem START END] [--list-machines] [--help]

--machine ID            Preset id. Required to run.
--load-bin PATH[@ADDR]  Load a file at a hex address. Repeatable.
--dump-reg              Print the register snapshot after the run.
--dump-mem START END    Print bytes in the half-open hex range.
--list-machines         Print each builtin preset id and exit.
--help                  Print this usage and exit.
";

struct Options {
    machine: Option<String>,
    loads: Vec<String>,
    dump_reg: bool,
    dump_mem: Option<(u16, u16)>,
}

/// Parse `args` and validate them. Returns the process exit code.
pub fn run(
    args: impl IntoIterator<Item = impl AsRef<str>>,
    stdout: &mut impl Write,
    stderr: &mut impl Write,
) -> i32 {
    let args: Vec<String> = args
        .into_iter()
        .map(|arg| arg.as_ref().to_string())
        .collect();
    if args.iter().any(|arg| arg == "--help") {
        return if write!(stdout, "{USAGE}").is_ok() {
            0
        } else {
            1
        };
    }
    if args.iter().any(|arg| arg == "--list-machines") {
        return list_machines(stdout);
    }
    let Some(options) = parse(&args) else {
        let _ = write!(stderr, "{USAGE}");
        return 1;
    };
    if let Err(err) = check_loads(options.machine.as_deref(), &options.loads) {
        let _ = writeln!(stderr, "{err}");
        return 1;
    }
    let Some(id) = options.machine.as_deref() else {
        let _ = writeln!(stderr, "machine is required");
        return 1;
    };
    let registry = Registry::builtin();
    let Some(contract) = registry.lookup(id).copied() else {
        let _ = writeln!(stderr, "unknown machine '{id}'");
        return 1;
    };
    let roms = match Roms::from_process() {
        Ok(roms) => roms,
        Err(err) => {
            let _ = writeln!(stderr, "{err}");
            return 1;
        }
    };
    let specs: Vec<&str> = options.loads.iter().map(String::as_str).collect();
    let loads = Loads {
        args: &specs,
        roms: &roms,
        contract: &contract,
    };
    let mut machine = contract.machine();
    machine.set_guest_cpu_clock_hz(contract.guest_cpu_clock_hz);
    let tty = machine.tty().unwrap_or_else(Tty::new);
    let stdin = std::io::stdin();
    if let Err(err) = run_loaded(&mut machine, &loads, &tty, 0, &stdin, stdout) {
        let _ = writeln!(stderr, "{err}");
        return 1;
    }
    let _accepted = (options.dump_reg, options.dump_mem);
    0
}

fn list_machines(stdout: &mut impl Write) -> i32 {
    for id in Registry::builtin().ids() {
        if writeln!(stdout, "{id}").is_err() {
            return 1;
        }
    }
    0
}

fn parse(args: &[String]) -> Option<Options> {
    let mut machine = None;
    let mut loads = Vec::new();
    let mut dump_reg = false;
    let mut dump_mem = None;
    let mut index = 0;
    while index < args.len() {
        let arg = args[index].as_str();
        index += 1;
        match arg {
            "--machine" => machine = Some(args.get(index)?.clone()),
            "--load-bin" => loads.push(args.get(index)?.clone()),
            "--dump-reg" => {
                dump_reg = true;
                continue;
            }
            "--dump-mem" => {
                let start = parse_hex(args.get(index)?)?;
                let end = parse_hex(args.get(index + 1)?)?;
                if end < start {
                    return None;
                }
                dump_mem = Some((start, end));
                index += 2;
                continue;
            }
            _ => return None,
        }
        index += 1;
    }
    Some(Options {
        machine,
        loads,
        dump_reg,
        dump_mem,
    })
}

fn parse_hex(text: &str) -> Option<u16> {
    let digits = text
        .strip_prefix("0x")
        .or_else(|| text.strip_prefix("0X"))
        .unwrap_or(text);
    if digits.is_empty() {
        return None;
    }
    u16::from_str_radix(digits, 16).ok()
}

fn check_loads(machine: Option<&str>, loads: &[String]) -> Result<(), String> {
    let roms = Roms::from_process().map_err(|err| err.to_string())?;
    let registry = Registry::builtin();
    let contract = machine.and_then(|id| registry.lookup(id));
    for spec in loads {
        let load = parse_load_bin(spec).map_err(|err| err.to_string())?;
        if !matches!(load.at, LoadAt::Address(_))
            && let Some(contract) = contract
        {
            resolve_load_at(load.at, Some(contract)).map_err(|err| err.to_string())?;
        }
        let path = roms.expand(&load.path);
        std::fs::File::open(&path)
            .map_err(|err| format!("failed to read {}: {err}", path.display()))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{USAGE, run};

    fn invoke(args: &[&str]) -> (i32, String, String) {
        let mut stdout = Vec::new();
        let mut stderr = Vec::new();
        let status = run(args, &mut stdout, &mut stderr);
        (
            status,
            String::from_utf8(stdout).unwrap(),
            String::from_utf8(stderr).unwrap(),
        )
    }

    #[test]
    fn help_prints_usage_and_exits_0() {
        let (status, stdout, stderr) = invoke(&["--help"]);
        assert_eq!(status, 0);
        assert_eq!(stdout, USAGE);
        assert!(stderr.is_empty());
        let (status, stdout, stderr) = invoke(&["--nope", "--help"]);
        assert_eq!(status, 0);
        assert_eq!(stdout, USAGE);
        assert!(stderr.is_empty());
    }

    #[test]
    fn an_unknown_argument_prints_usage_on_stderr() {
        let (status, stdout, stderr) = invoke(&["--nope"]);
        assert_eq!(status, 1);
        assert!(stdout.is_empty());
        assert_eq!(stderr, USAGE);
        let (status, _, stderr) = invoke(&["--dump-mem", "30", "10"]);
        assert_eq!(status, 1);
        assert_eq!(stderr, USAGE);
        let (status, _, stderr) = invoke(&["--load-bin"]);
        assert_eq!(status, 1);
        assert_eq!(stderr, USAGE);
    }

    #[test]
    fn list_machines_prints_each_builtin_id_and_exits_0() {
        let (status, stdout, stderr) = invoke(&["--list-machines"]);
        assert_eq!(status, 0);
        assert!(stderr.is_empty());
        let lines: Vec<&str> = stdout.lines().collect();
        assert!(lines.contains(&"z80"));
        assert!(lines.contains(&"trs80m1l1"));
        assert!(lines.contains(&"msx1"));
        assert_eq!(lines.len(), mojave_session::Registry::builtin().ids().count());
    }

    #[test]
    fn an_unknown_machine_exits_non_zero() {
        let (status, stdout, stderr) = invoke(&["--machine", "nope"]);
        assert_eq!(status, 1);
        assert!(stdout.is_empty());
        assert_eq!(stderr, "unknown machine 'nope'\n");
        let (status, _, stderr) = invoke(&["--machine", "missing"]);
        assert_eq!(status, 1);
        assert_eq!(stderr, "unknown machine 'missing'\n");
        let (status, _, stderr) = invoke(&[] as &[&str]);
        assert_eq!(status, 1);
        assert_eq!(stderr, "machine is required\n");
    }

    #[test]
    fn a_missing_file_exits_non_zero_and_a_present_file_reaches_the_machine_check() {
        let (status, _, stderr) = invoke(&["--load-bin", "/no/such/mojave-load.bin@1000"]);
        assert_eq!(status, 1);
        assert!(stderr.contains("/no/such/mojave-load.bin"));
        assert!(!stderr.contains("unknown machine"));

        let path = std::env::temp_dir().join(format!("mojave-cli-{}", std::process::id()));
        std::fs::write(&path, [0x00]).unwrap();
        let arg = format!("{}@10", path.display());
        let (status, _, stderr) =
            invoke(&["--load-bin", &arg, "--dump-reg", "--dump-mem", "0", "20"]);
        let _removed = std::fs::remove_file(&path);
        assert_eq!(status, 1);
        assert_eq!(stderr, "machine is required\n");
    }
}
