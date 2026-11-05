//! Attach and eject for cassette, diskette, and cartridge slots.
//!
//! The session opens the host file. Frontends call these functions and do not
//! read the path themselves. Cassette play, pause, rewind, and record drive the
//! machine's cassette latch.

use std::path::{Path, PathBuf};

use mojave_core::devices::trs80m3::IMAGE_LEN;
use mojave_core::{Cartridge, Cassette, Diskette};

/// Kind of removable slot a preset may own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SlotKind {
    Cassette,
    Diskette,
    Cartridge,
}

/// One slot on a preset: fixed name and kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SlotDesc {
    pub name: &'static str,
    pub kind: SlotKind,
}

/// Name, kind, and bound path for one slot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SlotState {
    pub name: String,
    pub kind: SlotKind,
    pub path: Option<PathBuf>,
}

/// A media attach, eject, or probe that could not complete.
#[derive(Debug)]
pub enum MediaError {
    /// No slot with that name on this machine.
    UnknownSlot(String),
    /// The path could not be read.
    File {
        path: PathBuf,
        source: std::io::Error,
    },
    /// The extension is not accepted for this slot kind.
    UnsupportedContainer(String),
    /// The bytes are not a valid image for the chosen container.
    InvalidImage(String),
    /// A cassette control could not run.
    Cassette(&'static str),
    /// The iNES mapper number is not implemented.
    UnsupportedMapper,
}

impl std::fmt::Display for MediaError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::UnknownSlot(slot) => write!(f, "unknown media slot '{slot}'"),
            Self::File { path, source } => {
                write!(f, "failed to read {}: {source}", path.display())
            }
            Self::UnsupportedContainer(ext) => {
                write!(f, "unsupported media container '{ext}'")
            }
            Self::InvalidImage(container) => write!(f, "invalid {container} image"),
            Self::Cassette(message) => write!(f, "{message}"),
            Self::UnsupportedMapper => write!(f, "unsupported mapper"),
        }
    }
}

impl std::error::Error for MediaError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::File { source, .. } => Some(source),
            Self::UnknownSlot(_)
            | Self::UnsupportedContainer(_)
            | Self::InvalidImage(_)
            | Self::Cassette(_)
            | Self::UnsupportedMapper => None,
        }
    }
}

/// Session entry points SDL and Qt call. A test double records the same calls.
pub trait MediaApi {
    /// Read `path` and bind those bytes to `slot`.
    fn attach(&mut self, slot: &str, path: &Path) -> Result<(), MediaError>;

    /// Drop the image in `slot`. An empty known slot succeeds.
    fn eject(&mut self, slot: &str) -> Result<(), MediaError>;

    /// Name, kind, and bound path for `slot`.
    fn slot_state(&self, slot: &str) -> Result<SlotState, MediaError>;
}

const CASSETTE: SlotDesc = SlotDesc {
    name: "cassette",
    kind: SlotKind::Cassette,
};

const DISKETTE: SlotDesc = SlotDesc {
    name: "diskette",
    kind: SlotKind::Diskette,
};

const CARTRIDGE: SlotDesc = SlotDesc {
    name: "cartridge",
    kind: SlotKind::Cartridge,
};

/// Slots the preset named `id` owns.
pub fn slots_for(id: &str) -> &'static [SlotDesc] {
    match id {
        "trs80m1l1" | "trs80m1l2" | "zx80" | "zx81" | "zxspectrum" => &[CASSETTE],
        "trs80m3" | "c64" => &[CASSETTE, DISKETTE],
        "nes" | "sms" => &[CARTRIDGE],
        "msx1" => &[CASSETTE, CARTRIDGE],
        _ => &[],
    }
}

/// Cartridge slot descriptor used by machines that name one.
pub const fn cartridge_slot() -> SlotDesc {
    CARTRIDGE
}

struct BoundSlot {
    desc: SlotDesc,
    path: Option<PathBuf>,
    bytes: Option<Vec<u8>>,
}

/// Bound images for every slot on one running preset.
pub struct Media {
    preset_id: Option<String>,
    slots: Vec<BoundSlot>,
    cassette: Option<Cassette>,
    diskette: Option<Diskette>,
    cartridge: Option<Cartridge>,
}

impl Media {
    /// Empty media: every attach and eject names an unknown slot.
    pub fn empty() -> Self {
        Self {
            preset_id: None,
            slots: Vec::new(),
            cassette: None,
            diskette: None,
            cartridge: None,
        }
    }

    /// Slots for the preset id in `contract_id`.
    pub fn for_preset(contract_id: &str) -> Self {
        let mut media = Self::with_slots(slots_for(contract_id));
        media.preset_id = Some(contract_id.to_string());
        media
    }

    /// Media owning exactly `slots`. Used by machines that add a cartridge later.
    pub fn with_slots(slots: &[SlotDesc]) -> Self {
        Self {
            preset_id: None,
            slots: slots
                .iter()
                .copied()
                .map(|desc| BoundSlot {
                    desc,
                    path: None,
                    bytes: None,
                })
                .collect(),
            cassette: None,
            diskette: None,
            cartridge: None,
        }
    }

    /// Bind the machine's cassette latch. Attach and the transport controls use it.
    pub fn set_cassette(&mut self, tape: Cassette) {
        self.cassette = Some(tape);
    }

    /// Bind the machine's diskette image. Attach and eject drive it.
    pub fn set_diskette(&mut self, disk: Diskette) {
        self.diskette = Some(disk);
    }

    /// Bind the machine's cartridge image. Attach and eject map it.
    pub fn set_cartridge(&mut self, cart: Cartridge) {
        self.cartridge = Some(cart);
    }

    /// Bound image bytes for `slot`, when present.
    pub fn bytes(&self, slot: &str) -> Option<&[u8]> {
        self.slots
            .iter()
            .find(|bound| bound.desc.name == slot)
            .and_then(|bound| bound.bytes.as_deref())
    }

    /// Play the cassette slot.
    pub fn play(&mut self) -> Result<(), MediaError> {
        self.require_cassette_slot()?;
        let tape = self
            .cassette
            .as_ref()
            .ok_or(MediaError::Cassette("cassette slot is empty"))?;
        if !tape.attached() {
            return Err(MediaError::Cassette("cassette slot is empty"));
        }
        tape.play().map_err(cassette_err)
    }

    /// Pause the cassette slot. Ends an active recording.
    pub fn pause(&mut self) -> Result<(), MediaError> {
        self.require_cassette_slot()?;
        let tape = self
            .cassette
            .as_ref()
            .ok_or(MediaError::Cassette("cassette slot is empty"))?;
        if !tape.attached() {
            return Err(MediaError::Cassette("cassette slot is empty"));
        }
        tape.pause().map_err(cassette_err)?;
        if let Some(bytes) = tape.image_bytes() {
            let bound = self.slot_mut("cassette")?;
            bound.bytes = Some(bytes);
        }
        Ok(())
    }

    /// Rewind the cassette slot to the start.
    pub fn rewind(&mut self) -> Result<(), MediaError> {
        self.require_cassette_slot()?;
        let tape = self
            .cassette
            .as_ref()
            .ok_or(MediaError::Cassette("cassette slot is empty"))?;
        if !tape.attached() {
            return Err(MediaError::Cassette("cassette slot is empty"));
        }
        tape.rewind().map_err(cassette_err)
    }

    /// Start recording into a new cassette image at `sample_rate_hz`.
    pub fn record(&mut self, sample_rate_hz: u32) -> Result<(), MediaError> {
        self.require_cassette_slot()?;
        let tape = self
            .cassette
            .clone()
            .ok_or(MediaError::Cassette("no cassette on this machine"))?;
        tape.record(sample_rate_hz).map_err(cassette_err)?;
        let bytes = tape.image_bytes();
        let bound = self.slot_mut("cassette")?;
        bound.path = None;
        bound.bytes = bytes;
        Ok(())
    }

    fn require_cassette_slot(&self) -> Result<(), MediaError> {
        self.slot("cassette")?;
        Ok(())
    }

    fn slot_mut(&mut self, slot: &str) -> Result<&mut BoundSlot, MediaError> {
        self.slots
            .iter_mut()
            .find(|bound| bound.desc.name == slot)
            .ok_or_else(|| MediaError::UnknownSlot(slot.to_string()))
    }

    fn slot(&self, slot: &str) -> Result<&BoundSlot, MediaError> {
        self.slots
            .iter()
            .find(|bound| bound.desc.name == slot)
            .ok_or_else(|| MediaError::UnknownSlot(slot.to_string()))
    }
}

fn cassette_err(message: &str) -> MediaError {
    MediaError::Cassette(match message {
        "empty" => "cassette slot is empty",
        "recording" => "cassette is recording",
        "rate" => "cassette sample rate must be greater than 0",
        _ => "cassette transport error",
    })
}

impl MediaApi for Media {
    fn attach(&mut self, slot: &str, path: &Path) -> Result<(), MediaError> {
        let kind = self.slot(slot)?.desc.kind;
        let bytes = std::fs::read(path).map_err(|source| MediaError::File {
            path: path.to_path_buf(),
            source,
        })?;
        validate(kind, path, &bytes, self.preset_id.as_deref())?;
        if kind == SlotKind::Cassette
            && let Some(tape) = &self.cassette
        {
            tape.load_image(&bytes)
                .map_err(|_| MediaError::InvalidImage("cassette".into()))?;
        }
        if kind == SlotKind::Diskette
            && let Some(disk) = &self.diskette
        {
            disk.attach(bytes.clone());
        }
        if kind == SlotKind::Cartridge
            && let Some(cart) = &self.cartridge
        {
            cart.attach(bytes.clone());
        }
        let bound = self.slot_mut(slot)?;
        bound.path = Some(path.to_path_buf());
        bound.bytes = Some(bytes);
        Ok(())
    }

    fn eject(&mut self, slot: &str) -> Result<(), MediaError> {
        let kind = self.slot(slot)?.desc.kind;
        if kind == SlotKind::Cassette
            && let Some(tape) = &self.cassette
        {
            tape.eject();
        }
        if kind == SlotKind::Diskette
            && let Some(disk) = &self.diskette
        {
            disk.eject();
        }
        if kind == SlotKind::Cartridge
            && let Some(cart) = &self.cartridge
        {
            cart.eject();
        }
        let bound = self.slot_mut(slot)?;
        bound.path = None;
        bound.bytes = None;
        Ok(())
    }

    fn slot_state(&self, slot: &str) -> Result<SlotState, MediaError> {
        let bound = self.slot(slot)?;
        Ok(SlotState {
            name: bound.desc.name.to_string(),
            kind: bound.desc.kind,
            path: bound.path.clone(),
        })
    }
}

fn validate(
    kind: SlotKind,
    path: &Path,
    bytes: &[u8],
    preset_id: Option<&str>,
) -> Result<(), MediaError> {
    match kind {
        SlotKind::Cassette => validate_cassette(bytes),
        SlotKind::Diskette => validate_diskette(path, bytes),
        SlotKind::Cartridge => validate_cartridge(path, bytes, preset_id),
    }
}

fn extension(path: &Path) -> String {
    path.extension()
        .and_then(|ext| ext.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
}

fn validate_cassette(bytes: &[u8]) -> Result<(), MediaError> {
    const HEADER: usize = 16;
    if bytes.len() < HEADER {
        return Err(MediaError::InvalidImage("cassette".into()));
    }
    if &bytes[0..4] != b"MJCS" || bytes[4] != 1 || bytes[5..8] != [0, 0, 0] {
        return Err(MediaError::InvalidImage("cassette".into()));
    }
    let sample_count = u32::from_le_bytes(bytes[8..12].try_into().expect("4 bytes"));
    let sample_rate = u32::from_le_bytes(bytes[12..16].try_into().expect("4 bytes"));
    if sample_rate == 0 {
        return Err(MediaError::InvalidImage("cassette".into()));
    }
    let payload = (sample_count as usize).div_ceil(8);
    if bytes.len() < HEADER + payload {
        return Err(MediaError::InvalidImage("cassette".into()));
    }
    Ok(())
}

fn validate_diskette(path: &Path, bytes: &[u8]) -> Result<(), MediaError> {
    match extension(path).as_str() {
        "dsk" => {
            if bytes.len() != IMAGE_LEN {
                return Err(MediaError::InvalidImage("dsk".into()));
            }
            Ok(())
        }
        "d64" => {
            if bytes.len() != 174_848 && bytes.len() != 196_608 {
                return Err(MediaError::InvalidImage("d64".into()));
            }
            Ok(())
        }
        ext => Err(MediaError::UnsupportedContainer(ext.into())),
    }
}

fn validate_cartridge(
    path: &Path,
    bytes: &[u8],
    preset_id: Option<&str>,
) -> Result<(), MediaError> {
    match extension(path).as_str() {
        "nes" => validate_ines(bytes),
        "rom" => {
            if bytes.is_empty() {
                return Err(MediaError::InvalidImage("rom".into()));
            }
            if preset_id == Some("sms") && bytes.len() != 32_768 && bytes.len() != 49_152 {
                return Err(MediaError::InvalidImage("rom".into()));
            }
            if preset_id == Some("msx1") {
                let ok_len = bytes.len() == 8_192 || bytes.len() == 16_384 || bytes.len() == 32_768;
                if !ok_len || bytes.len() < 2 || bytes[0] != 0x41 || bytes[1] != 0x42 {
                    return Err(MediaError::InvalidImage("rom".into()));
                }
            }
            Ok(())
        }
        ext => Err(MediaError::UnsupportedContainer(ext.into())),
    }
}

fn validate_ines(bytes: &[u8]) -> Result<(), MediaError> {
    if bytes.len() < 16 || &bytes[0..4] != b"NES\x1a" {
        return Err(MediaError::InvalidImage("nes".into()));
    }
    let mapper = (bytes[7] & 0xF0) | (bytes[6] >> 4);
    if mapper != 0 {
        return Err(MediaError::UnsupportedMapper);
    }
    if bytes[4] != 1 && bytes[4] != 2 {
        return Err(MediaError::InvalidImage("nes".into()));
    }
    if bytes[5] > 1 {
        return Err(MediaError::InvalidImage("nes".into()));
    }
    if bytes[6] & 0x0C != 0 {
        return Err(MediaError::InvalidImage("nes".into()));
    }
    let prg = usize::from(bytes[4]).saturating_mul(16_384);
    let chr = usize::from(bytes[5]).saturating_mul(8_192);
    if bytes.len() < 16 + prg + chr {
        return Err(MediaError::InvalidImage("nes".into()));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::{IMAGE_LEN, Media, MediaApi, MediaError, SlotKind, cartridge_slot, slots_for};

    struct TempFile(PathBuf);

    impl TempFile {
        fn new(name: &str, bytes: &[u8]) -> Self {
            let path = std::env::temp_dir().join(format!(
                "mojave-media-{}-{}-{}",
                name,
                std::process::id(),
                bytes.len()
            ));
            std::fs::write(&path, bytes).unwrap();
            Self(path)
        }
    }

    impl Drop for TempFile {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }

    fn cassette_bytes(sample_count: u32, sample_rate: u32, payload: &[u8]) -> Vec<u8> {
        let mut bytes = Vec::new();
        bytes.extend_from_slice(b"MJCS");
        bytes.push(1);
        bytes.extend_from_slice(&[0, 0, 0]);
        bytes.extend_from_slice(&sample_count.to_le_bytes());
        bytes.extend_from_slice(&sample_rate.to_le_bytes());
        bytes.extend_from_slice(payload);
        bytes
    }

    #[test]
    fn builtin_presets_publish_the_documented_slots() {
        assert!(slots_for("z80").is_empty());
        assert_eq!(slots_for("zx80"), slots_for("zx81"));
        assert_eq!(slots_for("zx80"), slots_for("zxspectrum"));
        assert_eq!(slots_for("zx80")[0].name, "cassette");
        assert_eq!(slots_for("zx80")[0].kind, SlotKind::Cassette);
        assert_eq!(slots_for("trs80m3").len(), 2);
        assert_eq!(slots_for("trs80m3")[1].name, "diskette");
        assert_eq!(slots_for("c64"), slots_for("trs80m3"));
        assert_eq!(slots_for("nes").len(), 1);
        assert_eq!(slots_for("nes")[0].name, "cartridge");
        assert_eq!(slots_for("nes")[0].kind, SlotKind::Cartridge);
        assert_eq!(slots_for("sms"), slots_for("nes"));
        assert_eq!(slots_for("msx1").len(), 2);
        assert_eq!(slots_for("msx1")[0].name, "cassette");
        assert_eq!(slots_for("msx1")[1].name, "cartridge");
    }

    #[test]
    fn a_non_zero_ines_mapper_is_rejected() {
        let mut bytes = vec![0; 16 + 16_384];
        bytes[0..4].copy_from_slice(b"NES\x1a");
        bytes[4] = 1;
        bytes[5] = 0;
        bytes[6] = 0x10; // mapper 1
        let path =
            std::env::temp_dir().join(format!("mojave-media-mapper-{}.nes", std::process::id()));
        std::fs::write(&path, &bytes).unwrap();
        let mut media = Media::for_preset("nes");
        let err = media.attach("cartridge", &path).unwrap_err();
        assert_eq!(err.to_string(), "unsupported mapper");
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn attach_then_eject_clears_the_bound_path_and_bytes() {
        let image = TempFile::new("tape", &cassette_bytes(8, 1000, &[0b1010_0000]));
        let mut media = Media::for_preset("zx80");
        media.attach("cassette", &image.0).unwrap();
        let state = media.slot_state("cassette").unwrap();
        assert_eq!(state.kind, SlotKind::Cassette);
        assert_eq!(state.path.as_ref(), Some(&image.0));
        assert!(media.bytes("cassette").is_some());

        media.eject("cassette").unwrap();
        let state = media.slot_state("cassette").unwrap();
        assert!(state.path.is_none());
        assert!(media.bytes("cassette").is_none());
        media.eject("cassette").unwrap();
    }

    #[test]
    fn a_failed_open_leaves_the_previous_image() {
        let image = TempFile::new("keep", &cassette_bytes(0, 1000, &[]));
        let mut media = Media::for_preset("trs80m1l1");
        media.attach("cassette", &image.0).unwrap();
        let err = media
            .attach("cassette", PathBuf::from("/no/such/cassette").as_path())
            .unwrap_err();
        assert!(matches!(err, MediaError::File { .. }));
        assert_eq!(
            media.slot_state("cassette").unwrap().path.as_ref(),
            Some(&image.0)
        );
    }

    #[test]
    fn an_unknown_slot_and_a_bad_diskette_are_rejected() {
        let mut media = Media::for_preset("trs80m3");
        let err = media.attach("cartridge", PathBuf::from("x.rom").as_path());
        assert_eq!(
            err.unwrap_err().to_string(),
            "unknown media slot 'cartridge'"
        );

        let no_ext = TempFile::new("short", &[0u8; 10]);
        let err = media.attach("diskette", &no_ext.0).unwrap_err();
        assert_eq!(err.to_string(), "unsupported media container ''");

        let path =
            std::env::temp_dir().join(format!("mojave-media-bad-{}.dsk", std::process::id()));
        std::fs::write(&path, [0u8; 10]).unwrap();
        let err = media.attach("diskette", &path).unwrap_err();
        let _ = std::fs::remove_file(&path);
        assert_eq!(err.to_string(), "invalid dsk image");
    }

    #[test]
    fn a_valid_dsk_attaches_on_the_model_iii_diskette_slot() {
        let path = std::env::temp_dir().join(format!("mojave-media-ok-{}.dsk", std::process::id()));
        std::fs::write(&path, vec![0u8; IMAGE_LEN]).unwrap();
        let mut media = Media::for_preset("trs80m3");
        media.attach("diskette", &path).unwrap();
        assert_eq!(media.bytes("diskette").unwrap().len(), IMAGE_LEN);
        media.eject("diskette").unwrap();
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn a_cartridge_attach_maps_at_the_contract_address_and_eject_floats() {
        use mojave_core::{Cartridge, CartridgeMap, Cpu, Machine, Z80};

        use crate::{AddressRange, Contract};

        let path =
            std::env::temp_dir().join(format!("mojave-media-cart-{}.rom", std::process::id()));
        std::fs::write(&path, [0xC3, 0x00, 0x80]).unwrap();

        let cart = Cartridge::new();
        let map = CartridgeMap::new(cart.clone());
        let mut machine = Machine::new(Box::new(Z80::new()) as Box<dyn Cpu>);
        machine
            .attach_device(0x8000, 0x8004, map)
            .expect("cartridge window");
        machine.set_cartridge(cart);

        let contract = Contract {
            id: "cart-fixture",
            guest_cpu_clock_hz: 1,
            default_load: 0x8000,
            rom: None,
            ram: None,
            cartridge: Some(AddressRange {
                start: 0x8000,
                end_exclusive: 0x8004,
            }),
            factory: || panic!("unused"),
        };
        assert_eq!(
            contract.load_alias("cartridge"),
            Some(AddressRange {
                start: 0x8000,
                end_exclusive: 0x8004,
            })
        );

        let mut media = Media::with_slots(&[cartridge_slot()]);
        media.set_cartridge(machine.cartridge().unwrap());
        media.attach("cartridge", &path).unwrap();
        let bus = machine.bus();
        assert_eq!(bus.borrow_mut().read(0x8000), 0xC3);
        media.eject("cartridge").unwrap();
        assert_eq!(bus.borrow_mut().read(0x8000), 0xFF);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn builtin_presets_reject_a_cartridge_slot() {
        for id in ["z80", "trs80m3", "zx80", "zx81"] {
            let mut media = Media::for_preset(id);
            let err = media
                .attach("cartridge", PathBuf::from("x.rom").as_path())
                .unwrap_err();
            assert_eq!(err.to_string(), "unknown media slot 'cartridge'");
        }
    }

    #[test]
    fn an_attached_model_iii_diskette_reads_through_37ef() {
        use crate::Registry;

        let path =
            std::env::temp_dir().join(format!("mojave-media-fdc-{}.dsk", std::process::id()));
        let mut image = vec![0u8; IMAGE_LEN];
        image[0] = 0xDE;
        image[1] = 0xAD;
        std::fs::write(&path, &image).unwrap();
        let contract = Registry::builtin().lookup("trs80m3").copied().unwrap();
        let machine = contract.machine();
        let mut media = Media::for_preset("trs80m3");
        media.set_diskette(machine.diskette().unwrap());
        media.attach("diskette", &path).unwrap();
        let bus = machine.bus();
        bus.borrow_mut().write(0x37ED, 0);
        bus.borrow_mut().write(0x37EE, 1);
        bus.borrow_mut().write(0x37EC, 0x80);
        assert_eq!(bus.borrow_mut().read(0x37EF), 0xDE);
        assert_eq!(bus.borrow_mut().read(0x37EF), 0xAD);
        media.eject("diskette").unwrap();
        assert_eq!(bus.borrow_mut().read(0x37EC) & 0x80, 0x80);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn play_pause_rewind_feeds_ear_bits_in_order() {
        use crate::Registry;

        let image = TempFile::new("bits", &cassette_bytes(4, 1, &[0b1010_0000]));
        let contract = Registry::builtin().lookup("zx80").copied().unwrap();
        let mut machine = contract.machine();
        machine.set_guest_cpu_clock_hz(1);
        let mut media = Media::for_preset("zx80");
        media.set_cassette(machine.cassette().unwrap());
        media.attach("cassette", &image.0).unwrap();
        assert!(machine.cassette().unwrap().ear());
        media.play().unwrap();
        machine.tick(1);
        assert!(machine.cassette().unwrap().ear());
        machine.tick(1);
        assert!(!machine.cassette().unwrap().ear());
        media.pause().unwrap();
        machine.tick(5);
        assert!(!machine.cassette().unwrap().ear());
        media.rewind().unwrap();
        assert_eq!(machine.cassette().unwrap().position(), 0);
        media.eject("cassette").unwrap();
        assert!(machine.cassette().unwrap().ear());
    }
}
