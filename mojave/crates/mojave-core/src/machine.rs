//! A machine owns one CPU, one bus, and its devices.
//!
//! `step` runs one CPU instruction, then ticks every owned device with that
//! cycle count. Port devices stay on the bus and are not ticked.

use std::cell::RefCell;
use std::rc::Rc;

use crate::{
    Bus, Cartridge, Cassette, Cpu, Device, Diskette, HostKey, Keyboard, Overlap, ScreenRegistry,
    SharedBus, SharedFramebuffer, Tty, Video,
};

/// Composite machine. `guest_cpu_clock_hz` defaults to `0`.
pub struct Machine<C: Cpu> {
    cpu: C,
    bus: SharedBus,
    devices: Vec<Rc<RefCell<dyn Device>>>,
    guest_cpu_clock_hz: u32,
    frame_hz: u32,
    screen_size: Option<(u16, u16)>,
    screen: Option<SharedFramebuffer>,
    video: Option<Rc<RefCell<dyn Video>>>,
    keyboard: Option<Rc<RefCell<dyn Keyboard>>>,
    tty: Option<Tty>,
    cassette: Option<Cassette>,
    diskette: Option<Diskette>,
    cartridge: Option<Cartridge>,
}

/// Bus mapping that forwards to the device the machine owns.
struct Mapped(Rc<RefCell<dyn Device>>);

impl Device for Mapped {
    fn read(&mut self, address: u16) -> u8 {
        self.0.borrow_mut().read(address)
    }

    fn fetch(&mut self, address: u16) -> u8 {
        self.0.borrow_mut().fetch(address)
    }

    fn write(&mut self, address: u16, value: u8) {
        self.0.borrow_mut().write(address, value);
    }

    fn load(&mut self, offset: u16, bytes: &[u8]) {
        self.0.borrow_mut().load(offset, bytes);
    }

    fn direct_pointer(&mut self, offset: usize) -> *mut u8 {
        self.0.borrow_mut().direct_pointer(offset)
    }

    fn is_read_only(&self) -> bool {
        self.0.borrow().is_read_only()
    }
}

impl<C: Cpu> Machine<C> {
    /// Own `cpu` and install this machine's bus on it.
    pub fn new(mut cpu: C) -> Self {
        let bus = Rc::new(RefCell::new(Bus::new()));
        cpu.set_bus(Rc::clone(&bus));
        Self {
            cpu,
            bus,
            devices: Vec::new(),
            guest_cpu_clock_hz: 0,
            frame_hz: 0,
            screen_size: None,
            screen: None,
            video: None,
            keyboard: None,
            tty: None,
            cassette: None,
            diskette: None,
            cartridge: None,
        }
    }

    /// The CPU this machine was constructed with.
    pub fn cpu(&self) -> &C {
        &self.cpu
    }

    /// The CPU this machine was constructed with.
    pub fn cpu_mut(&mut self) -> &mut C {
        &mut self.cpu
    }

    /// The bus shared with the CPU. Callers attach port devices here.
    pub fn bus(&self) -> SharedBus {
        Rc::clone(&self.bus)
    }

    /// Width and height of screen `main`, when this preset has a display.
    ///
    /// A display frontend requests that size. A headless run leaves [`Machine::screen`] unset.
    pub fn screen_size(&self) -> Option<(u16, u16)> {
        self.screen_size
    }

    /// Record the size a display frontend should request for screen `main`.
    pub fn set_screen_size(&mut self, width: u16, height: u16) {
        self.screen_size = Some((width, height));
    }

    /// The screen this machine requested, if it asked for one.
    pub fn screen(&self) -> Option<SharedFramebuffer> {
        self.screen.as_ref().map(Rc::clone)
    }

    /// Ask `registry` for `id`, creating that framebuffer on the first request.
    ///
    /// `None` leaves this machine without a screen and does not create one.
    /// A second request for an id that already exists keeps the first size.
    pub fn request_screen(
        &mut self,
        registry: &mut ScreenRegistry,
        id: Option<&str>,
        width: u16,
        height: u16,
    ) -> Option<SharedFramebuffer> {
        let Some(id) = id else {
            self.screen = None;
            return None;
        };
        let screen = registry.request(id, width, height);
        self.screen = Some(Rc::clone(&screen));
        Some(screen)
    }

    /// Remember `video` as the device `refresh` asks to redraw.
    pub fn set_video(&mut self, video: impl Video + 'static) {
        self.video = Some(Rc::new(RefCell::new(video)));
    }

    /// Ask the video device to redraw into the screen.
    ///
    /// A machine with no video device or no screen returns without drawing.
    pub fn refresh(&mut self) {
        let (Some(video), Some(screen)) = (self.video.clone(), self.screen.clone()) else {
            return;
        };
        let bus = Rc::clone(&self.bus);
        video.borrow_mut().refresh(&bus, &mut screen.borrow_mut());
    }

    /// Remember `keyboard` as the device that receives host keys.
    pub fn set_keyboard(&mut self, keyboard: impl Keyboard + 'static) {
        self.keyboard = Some(Rc::new(RefCell::new(keyboard)));
    }

    /// Forward a key-down. A machine with no keyboard ignores it.
    pub fn key_down(&mut self, key: u16) {
        if let Some(keyboard) = &self.keyboard {
            keyboard.borrow_mut().key_down(key);
        }
    }

    /// Forward a key-up. A machine with no keyboard ignores it.
    pub fn key_up(&mut self, key: u16) {
        if let Some(keyboard) = &self.keyboard {
            keyboard.borrow_mut().key_up(key);
        }
    }

    /// Remember the virtual TTY the host session drains.
    pub fn set_tty(&mut self, tty: Tty) {
        self.tty = Some(tty);
    }

    /// The virtual TTY installed by the preset, when it has one.
    pub fn tty(&self) -> Option<Tty> {
        self.tty.clone()
    }

    /// Remember the cassette latch the session transport drives.
    pub fn set_cassette(&mut self, tape: Cassette) {
        tape.set_guest_cpu_clock_hz(self.guest_cpu_clock_hz);
        self.cassette = Some(tape);
    }

    /// The cassette latch installed by the preset, when it has one.
    pub fn cassette(&self) -> Option<Cassette> {
        self.cassette.clone()
    }

    /// Remember the diskette image the session attaches.
    pub fn set_diskette(&mut self, disk: Diskette) {
        self.diskette = Some(disk);
    }

    /// The diskette image installed by the preset, when it has one.
    pub fn diskette(&self) -> Option<Diskette> {
        self.diskette.clone()
    }

    /// Remember the cartridge image the session attaches.
    pub fn set_cartridge(&mut self, cart: Cartridge) {
        self.cartridge = Some(cart);
    }

    /// The cartridge image installed by the preset, when it has one.
    pub fn cartridge(&self) -> Option<Cartridge> {
        self.cartridge.clone()
    }

    /// Interrupt the guest. A TTY machine gets a break on the line. A keyboard
    /// machine holds Escape, which is BREAK on the TRS-80 matrices, until
    /// [`Self::release_break`].
    pub fn raise_break(&mut self) {
        if let Some(tty) = &self.tty {
            tty.raise_break();
            return;
        }
        self.key_down(HostKey::Escape.id());
    }

    /// Release a keyboard break. A TTY break stays pending until the guest
    /// clears it.
    pub fn release_break(&mut self) {
        if self.tty.is_some() {
            return;
        }
        self.key_up(HostKey::Escape.id());
    }

    /// Forward a typed character. A machine with no keyboard ignores it.
    pub fn typed_char(&mut self, ch: char) {
        if let Some(keyboard) = &self.keyboard {
            keyboard.borrow_mut().typed_char(ch);
        }
    }

    /// Whether a host text event should call [`Self::typed_char`] for `ch`.
    pub fn accepts_text_char(&self, ch: char) -> bool {
        self.keyboard
            .as_ref()
            .is_some_and(|keyboard| keyboard.borrow().accepts_text_char(ch))
    }

    /// Stored guest clock in hertz. `0` means the host must not pace.
    pub fn guest_cpu_clock_hz(&self) -> u32 {
        self.guest_cpu_clock_hz
    }

    /// Store the guest clock. This spec does not sleep.
    pub fn set_guest_cpu_clock_hz(&mut self, hz: u32) {
        self.guest_cpu_clock_hz = hz;
        if let Some(tape) = &self.cassette {
            tape.set_guest_cpu_clock_hz(hz);
        }
    }

    /// Frames per second this preset wants. `0` leaves the frontend default.
    pub fn frame_hz(&self) -> u32 {
        self.frame_hz
    }

    /// Store the display frame rate. `0` leaves the frontend default.
    pub fn set_frame_hz(&mut self, hz: u32) {
        self.frame_hz = hz;
    }

    /// Map `device`, append it to the tick list, and own it.
    ///
    /// An overlapping range fails and the machine does not own `device`.
    pub fn attach_device(
        &mut self,
        start: u16,
        end_exclusive: u16,
        device: impl Device + 'static,
    ) -> Result<(), Overlap> {
        let shared: Rc<RefCell<dyn Device>> = Rc::new(RefCell::new(device));
        self.bus
            .borrow_mut()
            .attach_memory(start, end_exclusive, Mapped(Rc::clone(&shared)))?;
        self.devices.push(shared);
        Ok(())
    }

    /// Own `device` and tick it, without a memory mapping.
    pub fn add_owned_device(&mut self, device: impl Device + 'static) {
        self.devices.push(Rc::new(RefCell::new(device)));
    }

    /// Run one instruction, then tick every owned device with that cycle count.
    pub fn step(&mut self) -> u32 {
        self.apply_lines();
        let cycles = self.cpu.step();
        self.tick(cycles);
        cycles
    }

    /// Tick every owned device with `cycles`, without running the CPU.
    pub fn tick(&mut self, cycles: u32) {
        for device in &self.devices {
            device.borrow_mut().tick(cycles);
        }
        self.apply_lines();
    }

    /// Reset the CPU, then each owned device, in the order they were added.
    pub fn reset(&mut self) {
        self.cpu.reset();
        for device in &self.devices {
            device.borrow_mut().reset();
        }
        self.apply_lines();
    }

    fn apply_lines(&mut self) {
        let irq = self.devices.iter().any(|device| device.borrow().irq());
        let nmi = self.devices.iter().any(|device| device.borrow().nmi());
        self.cpu.set_int(irq);
        self.cpu.set_nmi(nmi);
    }
}

#[cfg(test)]
mod tests {
    use super::Machine;
    use crate::{Cpu, Device, Memory, PortDevice, SharedBus};
    use std::cell::RefCell;
    use std::rc::Rc;

    #[derive(Debug, PartialEq, Eq)]
    enum Mark {
        CpuReset,
        Reset(&'static str),
        Tick(&'static str, u32),
    }

    struct Script {
        bus: Option<SharedBus>,
        log: Rc<RefCell<Vec<Mark>>>,
        cycles: Vec<u32>,
        next: usize,
    }

    impl Cpu for Script {
        fn reset(&mut self) {
            self.log.borrow_mut().push(Mark::CpuReset);
        }

        fn step(&mut self) -> u32 {
            let cycles = self.cycles[self.next];
            self.next += 1;
            cycles
        }

        fn bus_slot(&mut self) -> &mut Option<SharedBus> {
            &mut self.bus
        }
    }

    struct Probe {
        name: &'static str,
        log: Rc<RefCell<Vec<Mark>>>,
    }

    impl Device for Probe {
        fn read(&mut self, address: u16) -> u8 {
            if address == 0 { 0x11 } else { 0 }
        }

        fn write(&mut self, _address: u16, _value: u8) {}

        fn reset(&mut self) {
            self.log.borrow_mut().push(Mark::Reset(self.name));
        }

        fn tick(&mut self, cycles: u32) {
            self.log.borrow_mut().push(Mark::Tick(self.name, cycles));
        }
    }

    struct Writer {
        bus: Option<SharedBus>,
    }

    impl Cpu for Writer {
        fn step(&mut self) -> u32 {
            let bus = self.bus_slot().clone().expect("bus installed");
            bus.borrow_mut().write(0, 0x3C);
            4
        }

        fn bus_slot(&mut self) -> &mut Option<SharedBus> {
            &mut self.bus
        }
    }

    struct PortCell(u8);

    impl PortDevice for PortCell {
        fn read_port(&mut self, _address: u16) -> u8 {
            self.0
        }

        fn write_port(&mut self, _address: u16, value: u8) {
            self.0 = value;
        }
    }

    fn script(log: Rc<RefCell<Vec<Mark>>>, cycles: Vec<u32>) -> Script {
        Script {
            bus: None,
            log,
            cycles,
            next: 0,
        }
    }

    #[test]
    fn construction_installs_the_machine_bus_and_stores_a_zero_clock() {
        let log = Rc::new(RefCell::new(Vec::new()));
        let mut machine = Machine::new(script(Rc::clone(&log), vec![4]));
        let bus = machine.bus();
        assert!(Rc::ptr_eq(
            machine.cpu_mut().bus_slot().as_ref().unwrap(),
            &bus
        ));
        assert_eq!(machine.guest_cpu_clock_hz(), 0);
        assert_eq!(machine.frame_hz(), 0);
        machine.set_guest_cpu_clock_hz(4_000_000);
        assert_eq!(machine.step(), 4);
        assert_eq!(machine.guest_cpu_clock_hz(), 4_000_000);
        assert!(log.borrow().is_empty());
    }

    #[test]
    fn step_writes_through_the_shared_bus_into_owned_memory() {
        let mut machine = Machine::new(Writer { bus: None });
        machine
            .attach_device(0x0000, 0x0010, Memory::new(0x10, false))
            .unwrap();
        machine
            .attach_device(0x0020, 0x0030, Memory::new(0x10, true))
            .unwrap();
        assert_eq!(machine.step(), 4);
        let bus = machine.bus();
        assert_eq!(bus.borrow_mut().read(0), 0x3C);
        bus.borrow_mut().write(0x0020, 0xAB);
        assert_eq!(bus.borrow_mut().read(0x0020), 0);
    }

    #[test]
    fn owned_devices_tick_and_reset_in_order_and_a_port_does_not() {
        let log = Rc::new(RefCell::new(Vec::new()));
        let mut machine = Machine::new(script(Rc::clone(&log), vec![4, 7]));
        machine
            .attach_device(
                0x0000,
                0x0010,
                Probe {
                    name: "a",
                    log: Rc::clone(&log),
                },
            )
            .unwrap();
        machine.add_owned_device(Probe {
            name: "b",
            log: Rc::clone(&log),
        });
        machine
            .attach_device(
                0x0010,
                0x0020,
                Probe {
                    name: "c",
                    log: Rc::clone(&log),
                },
            )
            .unwrap();
        machine
            .bus()
            .borrow_mut()
            .attach_port(0x0005, 0x0006, false, PortCell(0))
            .unwrap();
        machine.bus().borrow_mut().write_port(0x0005, 0x22);

        let bus = machine.bus();
        assert_eq!(bus.borrow_mut().read(0x0000), 0x11);
        assert_eq!(bus.borrow_mut().read(0x000F), 0);
        assert_eq!(bus.borrow_mut().read(0x0010), 0x11);
        assert_eq!(bus.borrow_mut().read(0x0020), 0xFF);

        assert_eq!(machine.step(), 4);
        assert_eq!(machine.step(), 7);
        assert_eq!(bus.borrow_mut().read_port(0x0005), 0x22);
        assert_eq!(
            *log.borrow(),
            vec![
                Mark::Tick("a", 4),
                Mark::Tick("b", 4),
                Mark::Tick("c", 4),
                Mark::Tick("a", 7),
                Mark::Tick("b", 7),
                Mark::Tick("c", 7),
            ]
        );

        log.borrow_mut().clear();
        machine.reset();
        assert_eq!(
            *log.borrow(),
            vec![
                Mark::CpuReset,
                Mark::Reset("a"),
                Mark::Reset("b"),
                Mark::Reset("c"),
            ]
        );
    }

    #[test]
    fn a_device_mapped_only_on_the_bus_is_not_ticked_or_reset() {
        let log = Rc::new(RefCell::new(Vec::new()));
        let mut machine = Machine::new(script(Rc::clone(&log), vec![4]));
        machine
            .bus()
            .borrow_mut()
            .attach_memory(
                0x1000,
                0x1010,
                Probe {
                    name: "bus-only",
                    log: Rc::clone(&log),
                },
            )
            .unwrap();
        machine
            .attach_device(
                0x0000,
                0x0010,
                Probe {
                    name: "owned",
                    log: Rc::clone(&log),
                },
            )
            .unwrap();
        machine.step();
        machine.reset();
        assert_eq!(
            *log.borrow(),
            vec![Mark::Tick("owned", 4), Mark::CpuReset, Mark::Reset("owned"),]
        );
    }

    #[test]
    fn an_overlapping_attach_does_not_own_the_rejected_device() {
        let log = Rc::new(RefCell::new(Vec::new()));
        let mut machine = Machine::new(script(Rc::clone(&log), vec![4]));
        machine
            .attach_device(
                0x0000,
                0x0010,
                Probe {
                    name: "kept",
                    log: Rc::clone(&log),
                },
            )
            .unwrap();
        let rejected = machine.attach_device(
            0x0008,
            0x0020,
            Probe {
                name: "rejected",
                log: Rc::clone(&log),
            },
        );
        assert!(rejected.is_err());
        assert_eq!(machine.step(), 4);
        assert_eq!(machine.bus().borrow_mut().read(0x0000), 0x11);
        assert_eq!(machine.bus().borrow_mut().read(0x0010), 0xFF);
        assert_eq!(*log.borrow(), vec![Mark::Tick("kept", 4)]);
    }

    #[test]
    fn load_writes_owned_read_only_memory_and_drops_the_tail() {
        let mut machine = Machine::new(Writer { bus: None });
        machine
            .attach_device(0x8000, 0x8004, Memory::new(4, true))
            .unwrap();
        let bus = machine.bus();
        bus.borrow_mut().load(0x8001, &[0x10, 0x20, 0x30, 0x40]);
        bus.borrow_mut().load(0x9000, &[0xFF]);
        bus.borrow_mut().write(0x8001, 0xEE);
        let mut bus = bus.borrow_mut();
        assert_eq!(bus.read(0x8000), 0);
        assert_eq!(bus.read(0x8001), 0x10);
        assert_eq!(bus.read(0x8002), 0x20);
        assert_eq!(bus.read(0x8003), 0x30);
        assert_eq!(bus.read(0x8004), 0xFF);
        assert_eq!(bus.read(0x9000), 0xFF);
    }
}
