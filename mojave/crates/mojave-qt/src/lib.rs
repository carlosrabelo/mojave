//! Qt shell for screen `main`.
//!
//! The window opens on snow. A registry id replaces that snow with the machine.

use std::io::Write;

use mojave_core::framebuffer::{DEFAULT_HEIGHT, DEFAULT_WIDTH};
use mojave_core::{Cpu, HostKey, Machine, ScreenRegistry, SharedFramebuffer};
use mojave_session::{Clock, Contract, DEFAULT_FRAME_HZ, Registry, step_for_frame};

#[allow(dead_code)]
#[cxx::bridge(namespace = "mojave_qt")]
mod ffi {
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
        fn start_machine(self: &mut Host, id: &str) -> bool;
        fn frame(self: &mut Host);
        fn host_key_from_qt(code: u32) -> u16;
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
        fn press_key(self: Pin<&mut Shell>, key: u16, text: &str);
        fn release_key(self: Pin<&mut Shell>, key: u16);
        fn press_f12(self: Pin<&mut Shell>);
        fn choose_reset(self: Pin<&mut Shell>) -> bool;
        fn select_machine(self: Pin<&mut Shell>, id: &str) -> bool;
        fn tick(self: Pin<&mut Shell>);
        fn exec(self: Pin<&mut Shell>);
    }
}

const USAGE: &str = "\
Usage: mojave-qt [--machine ID] [--help]

--machine ID    Start this preset. Otherwise the window shows snow.
--help          Print this usage and exit.
";

struct Host {
    screens: ScreenRegistry,
    screen: SharedFramebuffer,
    machine: Option<Machine<Box<dyn Cpu>>>,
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
        Self {
            screens,
            screen,
            machine: None,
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

    fn typed_char(&mut self, ch: u32) {
        let Some(ch) = char::from_u32(ch) else {
            return;
        };
        if let Some(machine) = &mut self.machine {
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
        self.machine = Some(machine);
    }

    fn frame(&mut self) {
        if let Some(machine) = &mut self.machine {
            step_for_frame(machine, &mut self.clock, DEFAULT_FRAME_HZ, || false);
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
        0x40 => HostKey::At,
        0x3A => HostKey::Colon,
        0x3B => HostKey::Semicolon,
        0x2C => HostKey::Comma,
        0x2D => HostKey::Minus,
        0x2E => HostKey::Period,
        0x2F => HostKey::Slash,
        0x20 => HostKey::Space,
        0x60 => HostKey::At,
        0x0100_0000 | 0x0100_0008 => HostKey::Escape,
        0x0100_0003 => HostKey::Backspace,
        0x0100_0004 | 0x0100_0005 => HostKey::Enter,
        0x0100_0007 | 0x0100_000B | 0x0100_0010 => HostKey::Clear,
        0x0100_0012 => HostKey::Left,
        0x0100_0013 => HostKey::Up,
        0x0100_0014 => HostKey::Right,
        0x0100_0015 => HostKey::Down,
        0x0100_0020 => HostKey::Shift,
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
    let Some(options) = parse(&args) else {
        let _ = write!(stderr, "{USAGE}");
        return 1;
    };
    let registry = Registry::builtin();
    if let Some(id) = options.machine.as_deref()
        && registry.lookup(id).is_none()
    {
        let _ = writeln!(stderr, "unknown machine '{id}'");
        return 1;
    }
    let mut host = Host::open(registry);
    if let Some(id) = options.machine.as_deref() {
        host.start_machine(id);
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

fn parse(args: &[String]) -> Option<Options> {
    let mut machine = None;
    let mut index = 0;
    while index < args.len() {
        let arg = args[index].as_str();
        index += 1;
        match arg {
            "--machine" => machine = Some(args.get(index)?.clone()),
            _ => return None,
        }
        index += 1;
    }
    Some(Options { machine })
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::sync::{Mutex, MutexGuard};

    use mojave_core::framebuffer::{DEFAULT_HEIGHT, DEFAULT_WIDTH};
    use mojave_core::{Cpu, Framebuffer, Keyboard, Machine, SharedBus, Video};
    use mojave_session::{Contract, Registry};

    use super::{USAGE, open_offscreen, run};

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

    fn level_i_with_a() -> Machine<Box<dyn Cpu>> {
        let machine = mojave_core::machines::trs80m1l1::machine();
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
}
