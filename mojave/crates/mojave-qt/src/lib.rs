//! Qt shell for screen `main`.
//!
//! The window opens on snow. A registry id replaces that snow with the machine.

use std::io::Write;
use std::path::Path;

use mojave_core::framebuffer::{DEFAULT_HEIGHT, DEFAULT_WIDTH};
use mojave_core::{Cpu, HostKey, Machine, ScreenRegistry, SharedFramebuffer};
use mojave_session::{
    Clock, Contract, DEFAULT_FRAME_HZ, Media, Registry, Roms, apply_load_bins_for,
    install_host_signals, step_for_frame, take_host_break, take_host_quit,
};

mod media;

pub use media::{attach_image, eject_image};

#[allow(dead_code)]
#[cxx::bridge(namespace = "mojave_qt")]
mod ffi {
    struct FitRect {
        x: u32,
        y: u32,
        width: u32,
        height: u32,
    }

    extern "Rust" {
        type Host;

        fn width(self: &Host) -> u32;
        fn height(self: &Host) -> u32;
        fn pixels(self: &Host) -> Vec<u8>;
        fn machine_ids(self: &Host) -> Vec<String>;
        fn running(self: &Host) -> bool;
        fn key_down(self: &mut Host, key: u16);
        fn key_up(self: &mut Host, key: u16);
        fn typed_char(self: &mut Host, ch: u32);
        fn reset(self: &mut Host);
        fn tty_break(self: &mut Host);
        fn release_break(self: &mut Host);
        fn host_quit(self: &Host) -> bool;
        fn start_machine(self: &mut Host, id: &str) -> bool;
        fn frame(self: &mut Host);
        fn host_key_from_qt(code: u32) -> u16;
        fn fit_framebuffer(src_w: u32, src_h: u32, dst_w: u32, dst_h: u32) -> FitRect;
    }

    unsafe extern "C++" {
        include!("shell.h");

        type Shell;

        fn open_shell(host: Box<Host>, offscreen: bool) -> UniquePtr<Shell>;
        fn present(self: Pin<&mut Shell>);
        fn widget_visible(self: &Shell) -> bool;
        fn widget_width(self: &Shell) -> u32;
        fn widget_height(self: &Shell) -> u32;
        fn widget_pixel(self: &Shell, x: u32, y: u32) -> u32;
        fn resize_widget(self: Pin<&mut Shell>, width: u32, height: u32);
        fn press_key(self: Pin<&mut Shell>, key: u16, text: &str);
        fn release_key(self: Pin<&mut Shell>, key: u16);
        fn press_f12(self: Pin<&mut Shell>);
        fn choose_reset(self: Pin<&mut Shell>) -> bool;
        fn select_machine(self: Pin<&mut Shell>, id: &str) -> bool;
        fn tick(self: Pin<&mut Shell>);
        fn exec(self: Pin<&mut Shell>);
    }
}

/// Largest rectangle that fits `src` inside `dst` without changing aspect ratio.
fn fit_framebuffer(src_w: u32, src_h: u32, dst_w: u32, dst_h: u32) -> ffi::FitRect {
    if src_w == 0 || src_h == 0 || dst_w == 0 || dst_h == 0 {
        return ffi::FitRect {
            x: 0,
            y: 0,
            width: 0,
            height: 0,
        };
    }
    let src_w = u64::from(src_w);
    let src_h = u64::from(src_h);
    let dst_w = u64::from(dst_w);
    let dst_h = u64::from(dst_h);
    let (width, height) = if dst_w.saturating_mul(src_h) <= dst_h.saturating_mul(src_w) {
        (dst_w, dst_w * src_h / src_w)
    } else {
        (dst_h * src_w / src_h, dst_h)
    };
    ffi::FitRect {
        x: u32::try_from((dst_w - width) / 2).unwrap_or(0),
        y: u32::try_from((dst_h - height) / 2).unwrap_or(0),
        width: u32::try_from(width).unwrap_or(0),
        height: u32::try_from(height).unwrap_or(0),
    }
}

const USAGE: &str = "\
Usage: mojave-qt [--machine ID] [--load-bin PATH[@ADDR]] [--list-machines] [--help]

--machine ID           Start this preset. Otherwise the window shows snow.
--load-bin PATH[@ADDR] Load a file at a hex address. Repeatable.
--list-machines        Print each registry preset id and exit.
--help                 Print this usage and exit.
";

struct Host {
    screens: ScreenRegistry,
    screen: SharedFramebuffer,
    machine: Option<Machine<Box<dyn Cpu>>>,
    media: Media,
    clock: Clock,
    ids: Vec<String>,
    registry: Registry,
}

impl Host {
    fn open(registry: Registry) -> Self {
        let mut screens = ScreenRegistry::new();
        let screen = screens.request("main", DEFAULT_WIDTH, DEFAULT_HEIGHT);
        screen.borrow_mut().fill_snow();
        let ids = registry.ids().map(str::to_string).collect();
        install_host_signals();
        Self {
            screens,
            screen,
            machine: None,
            media: Media::empty(),
            clock: Clock::new(0),
            ids,
            registry,
        }
    }

    fn width(&self) -> u32 {
        u32::from(self.screen.borrow().width())
    }

    fn height(&self) -> u32 {
        u32::from(self.screen.borrow().height())
    }

    fn pixels(&self) -> Vec<u8> {
        let frame = self.screen.borrow();
        let mut bytes =
            Vec::with_capacity(usize::from(frame.width()) * usize::from(frame.height()) * 4);
        for y in 0..frame.height() {
            for x in 0..frame.width() {
                bytes.extend_from_slice(&rgba(frame.get_pixel(x, y)));
            }
        }
        bytes
    }

    fn machine_ids(&self) -> Vec<String> {
        self.ids.clone()
    }

    fn running(&self) -> bool {
        self.machine.is_some()
    }

    fn key_down(&mut self, key: u16) {
        if let Some(machine) = &mut self.machine {
            machine.key_down(key);
        }
    }

    fn key_up(&mut self, key: u16) {
        if let Some(machine) = &mut self.machine {
            machine.key_up(key);
        }
    }

    fn reset(&mut self) {
        if let Some(machine) = &mut self.machine {
            machine.reset();
        }
    }

    fn tty_break(&mut self) {
        if let Some(machine) = &mut self.machine {
            machine.raise_break();
        }
    }

    fn release_break(&mut self) {
        if let Some(machine) = &mut self.machine {
            machine.release_break();
        }
    }

    fn host_quit(&self) -> bool {
        take_host_quit()
    }

    fn typed_char(&mut self, ch: u32) {
        let Some(ch) = char::from_u32(ch) else {
            return;
        };
        let Some(machine) = &mut self.machine else {
            return;
        };
        if machine.accepts_text_char(ch) {
            machine.typed_char(ch);
        }
    }

    fn start_machine(&mut self, id: &str) -> bool {
        let Some(contract) = self.registry.lookup(id).copied() else {
            return false;
        };
        self.install(contract);
        true
    }

    fn install(&mut self, contract: Contract) {
        let mut machine = contract.machine();
        machine.set_guest_cpu_clock_hz(contract.guest_cpu_clock_hz);
        let (width, height) = machine
            .screen_size()
            .unwrap_or((DEFAULT_WIDTH, DEFAULT_HEIGHT));
        let mut screens = ScreenRegistry::new();
        let Some(screen) = machine.request_screen(&mut screens, Some("main"), width, height) else {
            return;
        };
        self.screens = screens;
        self.screen = screen;
        self.clock = Clock::new(contract.guest_cpu_clock_hz);
        self.clock.reset();
        self.media = Media::for_preset(contract.id);
        if let Some(tape) = machine.cassette() {
            self.media.set_cassette(tape);
        }
        if let Some(disk) = machine.diskette() {
            self.media.set_diskette(disk);
        }
        if let Some(cart) = machine.cartridge() {
            self.media.set_cartridge(cart);
        }
        self.machine = Some(machine);
    }

    #[cfg_attr(not(test), allow(dead_code))]
    fn attach_media(&mut self, slot: &str, path: &Path) -> Result<(), mojave_session::MediaError> {
        attach_image(&mut self.media, slot, path)
    }

    #[cfg_attr(not(test), allow(dead_code))]
    fn eject_media(&mut self, slot: &str) -> Result<(), mojave_session::MediaError> {
        eject_image(&mut self.media, slot)
    }

    fn load_bins(
        &mut self,
        specs: &[&str],
        roms: &Roms,
        contract: &Contract,
    ) -> Result<(), mojave_session::LoadError> {
        let Some(machine) = &mut self.machine else {
            return Ok(());
        };
        apply_load_bins_for(&mut machine.bus().borrow_mut(), specs, roms, contract)
    }

    fn frame(&mut self) {
        if let Some(machine) = &mut self.machine {
            let pulse = take_host_break();
            if pulse {
                machine.raise_break();
            }
            let frame_hz = match machine.frame_hz() {
                0 => DEFAULT_FRAME_HZ,
                hz => hz,
            };
            step_for_frame(machine, &mut self.clock, frame_hz, || false);
            if pulse {
                machine.release_break();
            }
        }
    }
}

const NO_HOST_KEY: u16 = 0xFFFF;

fn host_key_from_qt(code: u32) -> u16 {
    qt_host_key(code).map(HostKey::id).unwrap_or(NO_HOST_KEY)
}

fn qt_host_key(code: u32) -> Option<HostKey> {
    if (0x41..=0x5A).contains(&code) {
        return HostKey::from_id(HostKey::A.id() + (code - 0x41) as u16);
    }
    if (0x30..=0x39).contains(&code) {
        return HostKey::from_id(HostKey::Digit0.id() + (code - 0x30) as u16);
    }
    Some(match code {
        // Shifted US symbols still name the physical key, matching SDL scancodes.
        0x21 | 0x23 | 0x24 | 0x25 | 0x5E | 0x26 | 0x28 | 0x29 | 0x40 => {
            return shifted_digit(code);
        }
        0x3A | 0x3B | 0x00C7 => HostKey::Semicolon,
        0x2C | 0x3C => HostKey::Comma,
        0x2D | 0x5F => HostKey::Minus,
        0x2E | 0x3E => HostKey::Period,
        0x2F | 0x3F => HostKey::Slash,
        0x20 => HostKey::Space,
        0x60 | 0x7E => HostKey::At,
        0x27 | 0x22 => HostKey::Quote,
        0x3D => HostKey::Equals,
        0x2B => HostKey::Plus,
        0x2A => HostKey::Asterisk,
        0x0100_0000 | 0x0100_0008 => HostKey::Escape,
        0x0100_0003 => HostKey::Backspace,
        0x0100_0004 | 0x0100_0005 => HostKey::Enter,
        0x0100_0007 | 0x0100_000B | 0x0100_0010 => HostKey::Clear,
        0x0100_0012 => HostKey::Left,
        0x0100_0013 => HostKey::Up,
        0x0100_0014 => HostKey::Right,
        0x0100_0015 => HostKey::Down,
        0x0100_0020 => HostKey::Shift,
        0x0100_0021 => HostKey::Control,
        0x0100_0024 => HostKey::CapsLock,
        0x0100_0030 => HostKey::F1,
        0x0100_0031 => HostKey::F2,
        0x0100_0032 => HostKey::F3,
        _ => return None,
    })
}

fn shifted_digit(code: u32) -> Option<HostKey> {
    Some(match code {
        0x21 => HostKey::Digit1,
        0x40 => HostKey::Digit2,
        0x23 => HostKey::Digit3,
        0x24 => HostKey::Digit4,
        0x25 => HostKey::Digit5,
        0x5E => HostKey::Digit6,
        0x26 => HostKey::Digit7,
        0x28 => HostKey::Digit9,
        0x29 => HostKey::Digit0,
        _ => return None,
    })
}

fn rgba(color: u32) -> [u8; 4] {
    [
        u8::try_from(color & 0xFF).unwrap_or(0),
        u8::try_from((color >> 8) & 0xFF).unwrap_or(0),
        u8::try_from((color >> 16) & 0xFF).unwrap_or(0),
        u8::try_from((color >> 24) & 0xFF).unwrap_or(0),
    ]
}

struct Options {
    machine: Option<String>,
    loads: Vec<String>,
}

/// Parse `args` and open the shell. Returns the process exit code.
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
    let registry = Registry::builtin();
    if args.iter().any(|arg| arg == "--list-machines") {
        return list_machines(&registry, stdout);
    }
    let Some(options) = parse(&args) else {
        let _ = write!(stderr, "{USAGE}");
        return 1;
    };
    if !options.loads.is_empty() && options.machine.is_none() {
        let _ = write!(stderr, "{USAGE}");
        return 1;
    }
    let contract = if let Some(id) = options.machine.as_deref() {
        let Some(contract) = registry.lookup(id).copied() else {
            let _ = writeln!(stderr, "unknown machine '{id}'");
            return 1;
        };
        Some(contract)
    } else {
        None
    };
    let mut host = Host::open(registry);
    if let Some(contract) = contract {
        host.install(contract);
        let roms = match Roms::from_process() {
            Ok(roms) => roms,
            Err(err) => {
                let _ = writeln!(stderr, "{err}");
                return 1;
            }
        };
        let specs: Vec<&str> = options.loads.iter().map(String::as_str).collect();
        if let Err(err) = host.load_bins(&specs, &roms, &contract) {
            let _ = writeln!(stderr, "{err}");
            return 1;
        }
        host.reset();
    }
    let mut shell = ffi::open_shell(Box::new(host), false);
    if shell.is_null() {
        let _ = writeln!(stderr, "failed to open the Qt window");
        return 1;
    }
    shell.pin_mut().exec();
    0
}

#[cfg(test)]
pub(crate) fn open_offscreen(registry: Registry) -> cxx::UniquePtr<ffi::Shell> {
    ffi::open_shell(Box::new(Host::open(registry)), true)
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
    let mut machine = None;
    let mut loads = Vec::new();
    let mut index = 0;
    while index < args.len() {
        let arg = args[index].as_str();
        index += 1;
        match arg {
            "--machine" => machine = Some(args.get(index)?.clone()),
            "--load-bin" => loads.push(args.get(index)?.clone()),
            _ => return None,
        }
        index += 1;
    }
    Some(Options { machine, loads })
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::sync::{Mutex, MutexGuard};

    use mojave_core::framebuffer::{DEFAULT_HEIGHT, DEFAULT_WIDTH};
    use mojave_core::{Cpu, Framebuffer, Keyboard, Machine, SharedBus, Video};
    use mojave_session::{Contract, Registry, Roms};

    use super::{Host, USAGE, open_offscreen, run};

    struct Idle {
        bus: Option<SharedBus>,
    }

    impl Cpu for Idle {
        fn reset(&mut self) {
            RESETS.with(|resets| resets.set(resets.get() + 1));
        }

        fn step(&mut self) -> u32 {
            1
        }

        fn halted(&self) -> bool {
            true
        }

        fn bus_slot(&mut self) -> &mut Option<SharedBus> {
            &mut self.bus
        }
    }

    thread_local! {
        static EDGES: RefCell<Vec<Edge>> = const { RefCell::new(Vec::new()) };
        static RESETS: Cell<u32> = const { Cell::new(0) };
    }

    #[derive(Clone, Debug, PartialEq, Eq)]
    enum Edge {
        Down(u16),
        Up(u16),
        Char(char),
    }

    struct Log;

    impl Keyboard for Log {
        fn key_down(&mut self, key: u16) {
            EDGES.with(|edges| edges.borrow_mut().push(Edge::Down(key)));
        }

        fn key_up(&mut self, key: u16) {
            EDGES.with(|edges| edges.borrow_mut().push(Edge::Up(key)));
        }

        fn typed_char(&mut self, ch: char) {
            EDGES.with(|edges| edges.borrow_mut().push(Edge::Char(ch)));
        }
    }

    struct Painter;

    impl Video for Painter {
        fn refresh(&mut self, _bus: &mojave_core::SharedBus, screen: &mut Framebuffer) {
            screen.set_pixel(0, 0, 0xFF00_00AA);
        }
    }

    fn factory() -> Machine<Box<dyn Cpu>> {
        let mut machine = Machine::new(Box::new(Idle { bus: None }) as Box<dyn Cpu>);
        machine.set_keyboard(Log);
        machine.set_video(Painter);
        machine
    }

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
    fn help_prints_usage_and_an_unknown_machine_is_an_error() {
        let (status, stdout, stderr) = invoke(&["--help"]);
        assert_eq!(status, 0);
        assert_eq!(stdout, USAGE);
        assert!(stderr.is_empty());
        let (status, _, stderr) = invoke(&["--machine", "missing"]);
        assert_eq!(status, 1);
        assert_eq!(stderr, "unknown machine 'missing'\n");
        let (status, _, stderr) = invoke(&["--load-bin", "trs80m1l1"]);
        assert_eq!(status, 1);
        assert_eq!(stderr, USAGE);
        let (status, _, stderr) =
            invoke(&["--machine", "trs80m1l1", "--load-bin", "/no/such/file"]);
        assert_eq!(status, 1);
        assert!(stderr.contains("failed to read /no/such/file"));
    }

    #[test]
    fn list_machines_prints_each_registry_id_and_exits_0() {
        let (status, stdout, stderr) = invoke(&["--list-machines"]);
        assert_eq!(status, 0);
        assert!(stderr.is_empty());
        let lines: Vec<&str> = stdout.lines().collect();
        assert!(lines.contains(&"z80"));
        assert!(lines.contains(&"trs80m1l1"));
        assert_eq!(lines.len(), Registry::builtin().ids().count());
    }

    #[test]
    fn load_bin_writes_bytes_before_the_window_opens() {
        let dir = std::env::temp_dir();
        let path = dir.join(format!("mojave-qt-load-{}", std::process::id()));
        std::fs::write(&path, [0xAA, 0xBB]).unwrap();
        let contract = Registry::builtin().lookup("trs80m1l1").copied().unwrap();
        let mut host = Host::open(Registry::builtin());
        host.install(contract);
        let arg = path.display().to_string();
        host.load_bins(&[arg.as_str()], &Roms::empty(), &contract)
            .unwrap();
        let bus = host.machine.as_ref().unwrap().bus();
        let mut bus = bus.borrow_mut();
        assert_eq!(bus.read(0x0000), 0xAA);
        assert_eq!(bus.read(0x0001), 0xBB);
        let _removed = std::fs::remove_file(path);
    }

    #[test]
    fn attach_then_eject_goes_through_the_session_media_api() {
        use mojave_session::MediaApi;

        let path = std::env::temp_dir().join(format!("mojave-qt-tape-{}", std::process::id()));
        let mut bytes = Vec::new();
        bytes.extend_from_slice(b"MJCS");
        bytes.push(1);
        bytes.extend_from_slice(&[0, 0, 0]);
        bytes.extend_from_slice(&0u32.to_le_bytes());
        bytes.extend_from_slice(&1000u32.to_le_bytes());
        std::fs::write(&path, &bytes).unwrap();
        let contract = Registry::builtin().lookup("zx80").copied().unwrap();
        let mut host = Host::open(Registry::builtin());
        host.install(contract);
        host.attach_media("cassette", &path).unwrap();
        assert_eq!(
            host.media.slot_state("cassette").unwrap().path.as_ref(),
            Some(&path)
        );
        host.eject_media("cassette").unwrap();
        assert!(host.media.slot_state("cassette").unwrap().path.is_none());
        let _ = std::fs::remove_file(path);
    }

    fn one_window() -> MutexGuard<'static, ()> {
        static WINDOW: Mutex<()> = Mutex::new(());
        WINDOW.lock().unwrap_or_else(|poison| poison.into_inner())
    }

    #[test]
    fn the_screen_is_visible_with_snow_before_a_machine_starts() {
        let _window = one_window();
        EDGES.with(|edges| edges.borrow_mut().clear());
        let contract = Contract {
            id: "fixture",
            guest_cpu_clock_hz: 0,
            default_load: 0,
            rom: None,
            ram: None,
            cartridge: None,
            factory,
        };
        let mut shell = open_offscreen(Registry::new(vec![contract]));
        assert!(!shell.is_null());
        shell.pin_mut().present();
        let mut snow = Framebuffer::new(DEFAULT_WIDTH, DEFAULT_HEIGHT);
        snow.fill_snow();
        assert!(shell.widget_visible());
        assert_eq!(
            (shell.widget_width(), shell.widget_height()),
            (u32::from(DEFAULT_WIDTH), u32::from(DEFAULT_HEIGHT))
        );
        assert_eq!(shell.widget_pixel(0, 0), snow.get_pixel(0, 0));
        assert_eq!(shell.widget_pixel(1, 0), snow.get_pixel(1, 0));

        assert!(shell.pin_mut().select_machine("fixture"));
        shell.pin_mut().tick();
        assert_eq!(shell.widget_pixel(0, 0), 0xFF00_00AA);

        shell.pin_mut().press_key(0x41, "A");
        shell.pin_mut().release_key(0x41);
        let edges = EDGES.with(|edges| edges.borrow().clone());
        assert_eq!(
            edges,
            vec![
                Edge::Down(mojave_core::HostKey::A.id()),
                Edge::Up(mojave_core::HostKey::A.id())
            ]
        );

        EDGES.with(|edges| edges.borrow_mut().clear());
        shell.pin_mut().press_key(0x40, "@");
        shell.pin_mut().release_key(0x40);
        shell.pin_mut().press_key(0x60, "`");
        shell.pin_mut().release_key(0x60);
        let edges = EDGES.with(|edges| edges.borrow().clone());
        assert_eq!(
            edges,
            vec![
                Edge::Down(mojave_core::HostKey::Digit2.id()),
                Edge::Up(mojave_core::HostKey::Digit2.id()),
                Edge::Down(mojave_core::HostKey::At.id()),
                Edge::Up(mojave_core::HostKey::At.id())
            ]
        );
    }

    #[test]
    fn qt_keys_match_sdl_physical_keys() {
        use mojave_core::HostKey;

        assert_eq!(super::host_key_from_qt(0x41), HostKey::A.id());
        assert_eq!(super::host_key_from_qt(0x32), HostKey::Digit2.id());
        assert_eq!(super::host_key_from_qt(0x40), HostKey::Digit2.id());
        assert_eq!(super::host_key_from_qt(0x21), HostKey::Digit1.id());
        assert_eq!(super::host_key_from_qt(0x3A), HostKey::Semicolon.id());
        assert_eq!(super::host_key_from_qt(0x3B), HostKey::Semicolon.id());
        assert_eq!(super::host_key_from_qt(0x00C7), HostKey::Semicolon.id());
        assert_eq!(super::host_key_from_qt(0x60), HostKey::At.id());
        assert_eq!(super::host_key_from_qt(0x7E), HostKey::At.id());
        assert_eq!(super::host_key_from_qt(0x0100_0004), HostKey::Enter.id());
        assert_eq!(super::host_key_from_qt(0x0100_0020), HostKey::Shift.id());
        assert_eq!(super::host_key_from_qt(0x0100_0021), HostKey::Control.id());
        assert_eq!(super::host_key_from_qt(0x0100_0024), HostKey::CapsLock.id());
        assert_eq!(super::host_key_from_qt(0x0100_0030), HostKey::F1.id());
        assert_eq!(super::host_key_from_qt(0x0100_0031), HostKey::F2.id());
        assert_eq!(super::host_key_from_qt(0x0100_0032), HostKey::F3.id());
    }

    #[test]
    fn a_zx80_z_clears_bit_1_on_port_fe() {
        let mut host = Host::open(Registry::builtin());
        assert!(host.start_machine("zx80"));
        host.key_down(super::host_key_from_qt(0x5A));
        let bus = host.machine.as_ref().unwrap().bus();
        assert_eq!(bus.borrow_mut().read_port(0xFEFE), 0xFD);
        host.key_up(super::host_key_from_qt(0x5A));
        assert_eq!(bus.borrow_mut().read_port(0xFEFE), 0xFF);
    }

    #[test]
    fn a_zx81_z_clears_bit_1_on_port_fe() {
        let mut host = Host::open(Registry::builtin());
        assert!(host.start_machine("zx81"));
        host.key_down(super::host_key_from_qt(0x5A));
        let bus = host.machine.as_ref().unwrap().bus();
        assert_eq!(bus.borrow_mut().read_port(0xFEFE), 0xFD);
        host.key_up(super::host_key_from_qt(0x5A));
        assert_eq!(bus.borrow_mut().read_port(0xFEFE), 0xFF);
    }

    #[test]
    fn a_typed_quote_does_not_press_a_zx81_key() {
        let mut host = Host::open(Registry::builtin());
        assert!(host.start_machine("zx81"));
        host.typed_char(u32::from('a'));
        host.typed_char(u32::from('"'));
        host.typed_char(u32::from(';'));
        let bus = host.machine.as_ref().unwrap().bus();
        assert_eq!(bus.borrow_mut().read_port(0xFEFE), 0xFF);
        assert_eq!(bus.borrow_mut().read_port(0xDFFE), 0xFF);
    }

    #[test]
    fn a_zxspectrum_z_clears_bit_1_on_port_fe() {
        let mut host = Host::open(Registry::builtin());
        assert!(host.start_machine("zxspectrum"));
        host.key_down(super::host_key_from_qt(0x5A));
        let bus = host.machine.as_ref().unwrap().bus();
        assert_eq!(bus.borrow_mut().read_port(0xFEFE), 0xFD);
        host.key_up(super::host_key_from_qt(0x5A));
        assert_eq!(bus.borrow_mut().read_port(0xFEFE), 0xFF);
    }

    #[test]
    fn a_typed_quote_does_not_press_a_zxspectrum_key() {
        let mut host = Host::open(Registry::builtin());
        assert!(host.start_machine("zxspectrum"));
        host.typed_char(u32::from('a'));
        host.typed_char(u32::from('"'));
        host.typed_char(u32::from('p'));
        let bus = host.machine.as_ref().unwrap().bus();
        assert_eq!(bus.borrow_mut().read_port(0xFEFE), 0xFF);
        assert_eq!(bus.borrow_mut().read_port(0xDFFE), 0xFF);
        assert_eq!(bus.borrow_mut().read_port(0x7FFE), 0xFF);
    }

    #[test]
    fn f12_and_the_machine_menu_reset_without_a_key_edge() {
        let _window = one_window();
        EDGES.with(|edges| edges.borrow_mut().clear());
        RESETS.with(|resets| resets.set(0));
        let contract = Contract {
            id: "fixture",
            guest_cpu_clock_hz: 0,
            default_load: 0,
            rom: None,
            ram: None,
            cartridge: None,
            factory,
        };
        let mut shell = open_offscreen(Registry::new(vec![contract]));
        assert!(!shell.is_null());
        shell.pin_mut().present();
        shell.pin_mut().press_f12();
        assert!(shell.pin_mut().choose_reset());
        assert_eq!(RESETS.with(|resets| resets.get()), 0);

        assert!(shell.pin_mut().select_machine("fixture"));
        shell.pin_mut().press_f12();
        assert!(shell.pin_mut().choose_reset());
        assert!(EDGES.with(|edges| edges.borrow().is_empty()));
        assert_eq!(RESETS.with(|resets| resets.get()), 2);
    }

    #[test]
    fn fit_framebuffer_keeps_the_aspect_ratio() {
        let same = super::fit_framebuffer(256, 192, 256, 192);
        assert_eq!((same.x, same.y, same.width, same.height), (0, 0, 256, 192));
        let double = super::fit_framebuffer(256, 192, 512, 384);
        assert_eq!(
            (double.x, double.y, double.width, double.height),
            (0, 0, 512, 384)
        );
        let wide = super::fit_framebuffer(256, 192, 512, 192);
        assert_eq!(
            (wide.x, wide.y, wide.width, wide.height),
            (128, 0, 256, 192)
        );
        let tall = super::fit_framebuffer(384, 192, 384, 384);
        assert_eq!((tall.x, tall.y, tall.width, tall.height), (0, 96, 384, 192));
    }

    #[test]
    fn the_screen_scales_to_the_widget_without_changing_aspect() {
        let _window = one_window();
        let contract = Contract {
            id: "fixture",
            guest_cpu_clock_hz: 0,
            default_load: 0,
            rom: None,
            ram: None,
            cartridge: None,
            factory,
        };
        let mut shell = open_offscreen(Registry::new(vec![contract]));
        assert!(!shell.is_null());
        shell.pin_mut().present();
        let mut snow = Framebuffer::new(DEFAULT_WIDTH, DEFAULT_HEIGHT);
        snow.fill_snow();

        shell.pin_mut().resize_widget(512, 384);
        assert_eq!((shell.widget_width(), shell.widget_height()), (512, 384));
        assert_eq!(shell.widget_pixel(0, 0), snow.get_pixel(0, 0));
        assert_eq!(shell.widget_pixel(1, 0), snow.get_pixel(0, 0));
        assert_eq!(shell.widget_pixel(2, 0), snow.get_pixel(1, 0));

        shell.pin_mut().resize_widget(512, 192);
        assert_eq!((shell.widget_width(), shell.widget_height()), (512, 192));
        assert_eq!(shell.widget_pixel(0, 0), 0xFF00_0000);
        assert_eq!(shell.widget_pixel(128, 0), snow.get_pixel(0, 0));
        assert_eq!(shell.widget_pixel(129, 0), snow.get_pixel(1, 0));
    }

    fn level_i_with_a() -> Machine<Box<dyn Cpu>> {
        let machine = mojave_core::machines::trs80m1l1::machine();
        machine.bus().borrow_mut().write(0x3C00, 0x41);
        machine
    }

    fn level_ii_with_a() -> Machine<Box<dyn Cpu>> {
        let machine = mojave_core::machines::trs80m1l2::machine();
        machine.bus().borrow_mut().write(0x3C00, 0x41);
        machine
    }

    #[test]
    fn the_level_i_frame_is_384_by_192_and_paints_a() {
        let _window = one_window();
        let contract = Contract {
            id: "fixture",
            guest_cpu_clock_hz: 0,
            default_load: 0,
            rom: None,
            ram: None,
            cartridge: None,
            factory: level_i_with_a,
        };
        let mut shell = open_offscreen(Registry::new(vec![contract]));
        assert!(!shell.is_null());
        shell.pin_mut().present();
        assert!(shell.pin_mut().select_machine("fixture"));
        assert_eq!((shell.widget_width(), shell.widget_height()), (384, 192));
        shell.pin_mut().tick();
        assert_eq!(shell.widget_pixel(3, 1), 0xFFFF_FFFF);
        assert_eq!(shell.widget_pixel(0, 1), 0xFF00_0000);
    }

    #[test]
    fn the_level_ii_frame_is_384_by_192_and_paints_a() {
        let _window = one_window();
        let contract = Contract {
            id: "fixture",
            guest_cpu_clock_hz: 0,
            default_load: 0,
            rom: None,
            ram: None,
            cartridge: None,
            factory: level_ii_with_a,
        };
        let mut shell = open_offscreen(Registry::new(vec![contract]));
        assert!(!shell.is_null());
        shell.pin_mut().present();
        assert!(shell.pin_mut().select_machine("fixture"));
        assert_eq!((shell.widget_width(), shell.widget_height()), (384, 192));
        shell.pin_mut().tick();
        assert_eq!(shell.widget_pixel(3, 1), 0xFFFF_FFFF);
        assert_eq!(shell.widget_pixel(0, 1), 0xFF00_0000);
    }

    fn model_iii_with_a() -> Machine<Box<dyn Cpu>> {
        let machine = mojave_core::machines::trs80m3::machine();
        machine.bus().borrow_mut().write(0x3C00, 0x41);
        machine
    }

    #[test]
    fn the_model_iii_frame_is_512_by_192_and_paints_a() {
        let _window = one_window();
        let contract = Contract {
            id: "fixture",
            guest_cpu_clock_hz: 0,
            default_load: 0,
            rom: None,
            ram: None,
            cartridge: None,
            factory: model_iii_with_a,
        };
        let mut shell = open_offscreen(Registry::new(vec![contract]));
        assert!(!shell.is_null());
        shell.pin_mut().present();
        assert!(shell.pin_mut().select_machine("fixture"));
        assert_eq!((shell.widget_width(), shell.widget_height()), (512, 192));
        shell.pin_mut().tick();
        assert_eq!(shell.widget_pixel(3, 1), 0xFFFF_FFFF);
        assert_eq!(shell.widget_pixel(0, 1), 0xFF00_0000);
    }

    fn zx80_with_glyph_29() -> Machine<Box<dyn Cpu>> {
        let machine = mojave_core::machines::zx80::machine();
        let bus = machine.bus();
        {
            let mut bus = bus.borrow_mut();
            bus.load(0x0EE8, &[0x00, 0x10, 0, 0, 0, 0, 0, 0]);
            bus.write(0x400C, 0x10);
            bus.write(0x400D, 0x40);
            bus.load(0x4010, &[0x76, 29, 0x76]);
        }
        machine
    }

    #[test]
    fn the_zx80_frame_is_256_by_192_and_paints_a_glyph() {
        let _window = one_window();
        let contract = Contract {
            id: "fixture",
            guest_cpu_clock_hz: 0,
            default_load: 0,
            rom: None,
            ram: None,
            cartridge: None,
            factory: zx80_with_glyph_29,
        };
        let mut shell = open_offscreen(Registry::new(vec![contract]));
        assert!(!shell.is_null());
        shell.pin_mut().present();
        assert!(shell.pin_mut().select_machine("fixture"));
        assert_eq!((shell.widget_width(), shell.widget_height()), (256, 192));
        shell.pin_mut().tick();
        assert_eq!(shell.widget_pixel(3, 1), 0xFFFF_FFFF);
        assert_eq!(shell.widget_pixel(0, 0), 0xFF00_0000);
    }

    fn zx81_with_glyph_29() -> Machine<Box<dyn Cpu>> {
        let machine = mojave_core::machines::zx81::machine();
        let bus = machine.bus();
        {
            let mut bus = bus.borrow_mut();
            bus.load(0x1EE8, &[0x00, 0x10, 0, 0, 0, 0, 0, 0]);
            bus.write(0x400C, 0x10);
            bus.write(0x400D, 0x40);
            bus.load(0x4010, &[0x76, 29, 0x76]);
            bus.write_port(0x00FE, 0x00);
        }
        machine
    }

    #[test]
    fn the_zx81_frame_is_256_by_192_and_paints_a_glyph() {
        let _window = one_window();
        let contract = Contract {
            id: "fixture",
            guest_cpu_clock_hz: 0,
            default_load: 0,
            rom: None,
            ram: None,
            cartridge: None,
            factory: zx81_with_glyph_29,
        };
        let mut shell = open_offscreen(Registry::new(vec![contract]));
        assert!(!shell.is_null());
        shell.pin_mut().present();
        assert!(shell.pin_mut().select_machine("fixture"));
        assert_eq!((shell.widget_width(), shell.widget_height()), (256, 192));
        shell.pin_mut().tick();
        assert_eq!(shell.widget_pixel(3, 1), 0xFFFF_FFFF);
        assert_eq!(shell.widget_pixel(0, 0), 0xFF00_0000);
    }

    fn zxspectrum_with_solid_cell() -> Machine<Box<dyn Cpu>> {
        let machine = mojave_core::machines::zxspectrum::machine();
        let bus = machine.bus();
        {
            let mut bus = bus.borrow_mut();
            for y in 0..8u16 {
                let addr = 0x4000 + ((y & 0x07) << 8);
                bus.write(addr, 0xFF);
            }
            bus.write(0x5800, 0x47);
        }
        machine
    }

    #[test]
    fn the_zxspectrum_frame_is_352_by_296_and_paints_a_cell() {
        let _window = one_window();
        let contract = Contract {
            id: "fixture",
            guest_cpu_clock_hz: 0,
            default_load: 0,
            rom: None,
            ram: None,
            cartridge: None,
            factory: zxspectrum_with_solid_cell,
        };
        let mut shell = open_offscreen(Registry::new(vec![contract]));
        assert!(!shell.is_null());
        shell.pin_mut().present();
        assert!(shell.pin_mut().select_machine("fixture"));
        assert_eq!((shell.widget_width(), shell.widget_height()), (352, 296));
        shell.pin_mut().tick();
        assert_eq!(shell.widget_pixel(48, 48), 0xFFFF_FFFF);
        assert_eq!(shell.widget_pixel(0, 0), 0xFF00_0000);
    }
}
