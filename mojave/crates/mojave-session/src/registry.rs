//! Preset contracts. Builtin entries appear as each preset is registered.

use mojave_core::{Cpu, Machine};

/// Half-open guest address range. `end_exclusive` is the first address outside it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AddressRange {
    pub start: u16,
    pub end_exclusive: u16,
}

/// One preset: identity, clock, load address, optional `rom`, `ram`, and
/// cartridge ranges, and a machine factory.
#[derive(Clone, Copy)]
pub struct Contract {
    pub id: &'static str,
    pub guest_cpu_clock_hz: u32,
    pub default_load: u16,
    pub rom: Option<AddressRange>,
    pub ram: Option<AddressRange>,
    /// Guest window a cartridge slot maps into, when the preset has one.
    pub cartridge: Option<AddressRange>,
    pub factory: fn() -> Machine<Box<dyn Cpu>>,
}

impl Contract {
    /// Build the machine this contract describes.
    pub fn machine(&self) -> Machine<Box<dyn Cpu>> {
        (self.factory)()
    }

    /// Address range for the load alias `rom`, `ram`, or `cartridge`.
    pub fn load_alias(&self, name: &str) -> Option<AddressRange> {
        match name {
            "rom" => self.rom,
            "ram" => self.ram,
            "cartridge" => self.cartridge,
            _ => None,
        }
    }
}

/// Contracts known to this build. Lookup returns the first id match.
pub struct Registry {
    contracts: Vec<Contract>,
}

impl Registry {
    /// Registry holding `contracts` in lookup order.
    pub fn new(contracts: Vec<Contract>) -> Self {
        Self { contracts }
    }

    /// Presets registered so far.
    pub fn builtin() -> Self {
        Self::new(vec![
            crate::presets::z80(),
            crate::presets::m6502(),
            crate::presets::m6507(),
            crate::presets::trs80m1l1(),
            crate::presets::trs80m1l2(),
            crate::presets::trs80m3(),
            crate::presets::zx80(),
            crate::presets::zx81(),
            crate::presets::zxspectrum(),
            crate::presets::c64(),
            crate::presets::nes(),
            crate::presets::sms(),
            crate::presets::msx1(),
        ])
    }

    /// The contract whose id is `id`.
    pub fn lookup(&self, id: &str) -> Option<&Contract> {
        self.contracts.iter().find(|contract| contract.id == id)
    }

    /// Preset ids in lookup order.
    pub fn ids(&self) -> impl Iterator<Item = &'static str> + '_ {
        self.contracts.iter().map(|contract| contract.id)
    }
}

#[cfg(test)]
mod tests {
    use mojave_core::{Cpu, Machine, SharedBus};

    use super::{AddressRange, Contract, Registry};

    struct Idle {
        bus: Option<SharedBus>,
    }

    impl Cpu for Idle {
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

    fn factory() -> Machine<Box<dyn Cpu>> {
        Machine::new(Box::new(Idle { bus: None }))
    }

    fn fixture() -> Contract {
        Contract {
            id: "fixture",
            guest_cpu_clock_hz: 123,
            default_load: 0x8000,
            rom: Some(AddressRange {
                start: 0x0000,
                end_exclusive: 0x2000,
            }),
            ram: Some(AddressRange {
                start: 0x4000,
                end_exclusive: 0x8000,
            }),
            cartridge: None,
            factory,
        }
    }

    #[test]
    fn the_builtin_registry_lists_the_basic_presets_and_trs80m1l1() {
        let registry = Registry::builtin();
        assert!(registry.lookup("z80").is_some());
        assert!(registry.lookup("m6502").is_some());
        assert!(registry.lookup("m6507").is_some());
        assert!(registry.lookup("trs80m1l1").is_some());
        assert!(registry.lookup("trs80m1l2").is_some());
        assert!(registry.lookup("trs80m3").is_some());
        assert!(registry.lookup("zx80").is_some());
        assert!(registry.lookup("zx81").is_some());
        assert!(registry.lookup("zxspectrum").is_some());
    }

    #[test]
    fn lookup_returns_the_clock_the_load_address_and_the_rom_and_ram_ranges() {
        let registry = Registry::new(vec![fixture()]);
        let contract = registry.lookup("fixture").unwrap();
        assert_eq!(contract.guest_cpu_clock_hz, 123);
        assert_eq!(contract.default_load, 0x8000);
        assert_eq!(
            contract.load_alias("rom"),
            Some(AddressRange {
                start: 0x0000,
                end_exclusive: 0x2000,
            })
        );
        assert_eq!(
            contract.load_alias("ram"),
            Some(AddressRange {
                start: 0x4000,
                end_exclusive: 0x8000,
            })
        );
        assert!(contract.load_alias("cartridge").is_none());
        assert!(contract.cartridge.is_none());
        assert!(contract.machine().cpu().halted());
        assert!(registry.lookup("z80").is_none());
    }
}
