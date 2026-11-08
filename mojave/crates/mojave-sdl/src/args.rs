//! Command line of the `mojave-sdl` binary.

use std::io::Write;

use mojave_core::framebuffer::{DEFAULT_HEIGHT, DEFAULT_WIDTH};
use mojave_core::{Cpu, Machine, ScreenRegistry};
use mojave_session::{Media, Registry, Roms, apply_load_bins_for};

use crate::present::{Limit, Shown, show};

const USAGE: &str = "\
Usage: mojave-sdl [--vsd] [--scale N] [--machine ID] [--load-bin PATH[@ADDR]] [--list-machines] [--help]

--vsd                  Draw snow on screen main. Does not build a machine.
--scale N              Integer window scale. Default 2. Below 1 is an error.
--machine ID           Preset id. Requests screen main and runs frames.
--load-bin PATH[@ADDR] Load a file at a hex address. Repeatable.
--list-machines        Print each registry preset id and exit.
--help                 Print this usage and exit.
";

const DEFAULT_SCALE: u32 = 2;

struct Options {
    vsd: bool,
    scale: u32,
    machine: Option<String>,
    loads: Vec<String>,
}

pub fn run(
    args: impl IntoIterator<Item = impl AsRef<str>>,
    stdout: &mut impl Write,
    stderr: &mut impl Write,
) -> i32 {
    run_session(
        args,
        &Registry::builtin(),
        Limit::UntilClose,
        None,
        stdout,
        stderr,
    )
    .0
}

pub(crate) fn run_session(
    args: impl IntoIterator<Item = impl AsRef<str>>,
    registry: &Registry,
    limit: Limit,
    video_driver: Option<&str>,
    stdout: &mut impl Write,
    stderr: &mut impl Write,
) -> (i32, Option<Shown>) {
    let args: Vec<String> = args
        .into_iter()
        .map(|arg| arg.as_ref().to_string())
        .collect();
    if args.iter().any(|arg| arg == "--help") {
        return if write!(stdout, "{USAGE}").is_ok() {
            (0, None)
        } else {
            (1, None)
        };
    }
    if args.iter().any(|arg| arg == "--list-machines") {
        return (list_machines(registry, stdout), None);
    }
    let Some(options) = parse(&args) else {
        let _ = write!(stderr, "{USAGE}");
        return (1, None);
    };
    if !options.loads.is_empty() && options.machine.is_none() {
        let _ = write!(stderr, "{USAGE}");
        return (1, None);
    }
    if options.vsd {
        return show_snow(options.scale, limit, video_driver, stderr);
    }
    let Some(id) = options.machine.as_deref() else {
        let _ = write!(stderr, "{USAGE}");
        return (1, None);
    };
    let Some(contract) = registry.lookup(id).copied() else {
        let _ = writeln!(stderr, "unknown machine '{id}'");
        return (1, None);
    };
    let mut machine = contract.machine();
    machine.set_guest_cpu_clock_hz(contract.guest_cpu_clock_hz);
    // Bound images for this preset. Transport tasks feed devices from here.
    let mut media = Media::for_preset(contract.id);
    if let Some(tape) = machine.cassette() {
        media.set_cassette(tape);
    }
    if let Some(disk) = machine.diskette() {
        media.set_diskette(disk);
    }
    if let Some(cart) = machine.cartridge() {
        media.set_cartridge(cart);
    }
    let _media = media;
    let specs: Vec<&str> = options.loads.iter().map(String::as_str).collect();
    let roms = match Roms::from_process() {
        Ok(roms) => roms,
        Err(err) => {
            let _ = writeln!(stderr, "{err}");
            return (1, None);
        }
    };
    if let Err(err) = apply_load_bins_for(&mut machine.bus().borrow_mut(), &specs, &roms, &contract)
    {
        let _ = writeln!(stderr, "{err}");
        return (1, None);
    }
    machine.reset();
    let mut screens = ScreenRegistry::new();
    let (width, height) = machine
        .screen_size()
        .unwrap_or((DEFAULT_WIDTH, DEFAULT_HEIGHT));
    let Some(screen) = machine.request_screen(&mut screens, Some("main"), width, height) else {
        let _ = writeln!(stderr, "screen main was not created");
        return (1, None);
    };
    finish(
        show(
            screen,
            Some(&mut machine),
            options.scale,
            limit,
            video_driver,
        ),
        stderr,
    )
}

fn show_snow(
    scale: u32,
    limit: Limit,
    video_driver: Option<&str>,
    stderr: &mut impl Write,
) -> (i32, Option<Shown>) {
    let mut screens = ScreenRegistry::new();
    let screen = screens.request("main", DEFAULT_WIDTH, DEFAULT_HEIGHT);
    screen.borrow_mut().fill_snow();
    let machine: Option<&mut Machine<Box<dyn Cpu>>> = None;
    finish(show(screen, machine, scale, limit, video_driver), stderr)
}

fn finish(shown: Result<Shown, String>, stderr: &mut impl Write) -> (i32, Option<Shown>) {
    match shown {
        Ok(shown) => (0, Some(shown)),
        Err(err) => {
            let _ = writeln!(stderr, "{err}");
            (1, None)
        }
    }
}

fn list_machines(registry: &Registry, stdout: &mut impl Write) -> i32 {
    for id in registry.ids() {
        if writeln!(stdout, "{id}").is_err() {
            return 1;
        }
    }
    0
}

fn parse(args: &[String]) -> Option<Options> {
    let mut vsd = false;
    let mut scale = None;
    let mut machine = None;
    let mut loads = Vec::new();
    let mut index = 0;
    while index < args.len() {
        let arg = args[index].as_str();
        index += 1;
        match arg {
            "--vsd" => {
                vsd = true;
                continue;
            }
            "--scale" => {
                let parsed = parse_scale(args.get(index)?)?;
                scale = Some(parsed);
            }
            "--machine" => machine = Some(args.get(index)?.clone()),
            "--load-bin" => loads.push(args.get(index)?.clone()),
            _ => return None,
        }
        index += 1;
    }
    Some(Options {
        vsd,
        scale: scale.unwrap_or(DEFAULT_SCALE),
        machine,
        loads,
    })
}

fn parse_scale(text: &str) -> Option<u32> {
    let value = text.parse::<i64>().ok()?;
    if value < 1 {
        return None;
    }
    u32::try_from(value).ok()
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
        let (status, stdout, stderr) = invoke(&["--scale", "--help"]);
        assert_eq!(status, 0);
        assert_eq!(stdout, USAGE);
        assert!(stderr.is_empty());
    }

    #[test]
    fn list_machines_prints_each_registry_id_and_exits_0() {
        let (status, stdout, stderr) = invoke(&["--list-machines"]);
        assert_eq!(status, 0);
        assert!(stderr.is_empty());
        let lines: Vec<&str> = stdout.lines().collect();
        assert!(lines.contains(&"z80"));
        assert!(lines.contains(&"trs80m1l1"));
        assert_eq!(
            lines.len(),
            mojave_session::Registry::builtin().ids().count()
        );
    }

    #[test]
    fn a_scale_below_1_or_a_missing_mode_is_an_error() {
        let (status, stdout, stderr) = invoke(&["--vsd", "--scale", "0"]);
        assert_eq!(status, 1);
        assert!(stdout.is_empty());
        assert_eq!(stderr, USAGE);
        let (status, _, stderr) = invoke(&["--scale", "-2", "--vsd"]);
        assert_eq!(status, 1);
        assert_eq!(stderr, USAGE);
        let (status, _, stderr) = invoke(&[] as &[&str]);
        assert_eq!(status, 1);
        assert_eq!(stderr, USAGE);
        let (status, _, stderr) = invoke(&["--machine", "missing"]);
        assert_eq!(status, 1);
        assert_eq!(stderr, "unknown machine 'missing'\n");
        let (status, _, stderr) =
            invoke(&["--machine", "trs80m1l1", "--load-bin", "/no/such/file"]);
        assert_eq!(status, 1);
        assert!(stderr.contains("failed to read /no/such/file"));
        let (status, _, stderr) = invoke(&["--load-bin", "trs80m1l1"]);
        assert_eq!(status, 1);
        assert_eq!(stderr, USAGE);
        let (status, _, stderr) = invoke(&["--vsd", "--load-bin", "trs80m1l1"]);
        assert_eq!(status, 1);
        assert_eq!(stderr, USAGE);
    }
}
