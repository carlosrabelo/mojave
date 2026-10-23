//! `--load-bin PATH` and `--load-bin PATH@ADDR`.
//!
//! `ADDR` is a hex guest address. A path that matches a `[roms]` alias expands
//! before the file is opened. Bytes past the targeted device are dropped.

use std::path::PathBuf;

use mojave_core::Bus;

use crate::Roms;

/// One `--load-bin` argument. `address` is absent when the argument has no `@`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadBin {
    pub path: PathBuf,
    pub address: Option<u16>,
}

/// A `--load-bin` argument or file that cannot be applied.
#[derive(Debug)]
pub enum LoadError {
    /// The text after `@` is not a 16-bit hex address.
    Address(String),
    /// The argument has a path and no `@ADDR`.
    MissingAddress,
    /// The file could not be read.
    File {
        path: PathBuf,
        source: std::io::Error,
    },
}

impl std::fmt::Display for LoadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Address(text) => write!(f, "invalid load address '{text}'"),
            Self::MissingAddress => write!(f, "load address is missing"),
            Self::File { path, source } => {
                write!(f, "failed to read {}: {source}", path.display())
            }
        }
    }
}

impl std::error::Error for LoadError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::File { source, .. } => Some(source),
            Self::Address(_) | Self::MissingAddress => None,
        }
    }
}

/// Split `PATH` or `PATH@ADDR` on the last `@`.
pub fn parse_load_bin(arg: &str) -> Result<LoadBin, LoadError> {
    let Some((path, address)) = arg.rsplit_once('@') else {
        return Ok(LoadBin {
            path: PathBuf::from(arg),
            address: None,
        });
    };
    Ok(LoadBin {
        path: PathBuf::from(path),
        address: Some(parse_hex_address(address)?),
    })
}

/// Read each argument and install it. A bad address or a missing file installs nothing.
///
/// Paths expand through the `[roms]` aliases of the process config.
pub fn apply_load_bins(bus: &mut Bus, args: &[&str]) -> Result<(), LoadError> {
    apply_load_bins_with(bus, args, &Roms::from_process()?)
}

/// Read each argument and install it, expanding paths through `roms`.
pub fn apply_load_bins_with(bus: &mut Bus, args: &[&str], roms: &Roms) -> Result<(), LoadError> {
    let mut images = Vec::with_capacity(args.len());
    for arg in args {
        let load = parse_load_bin(arg)?;
        let Some(address) = load.address else {
            return Err(LoadError::MissingAddress);
        };
        let path = roms.expand(&load.path);
        let bytes = std::fs::read(&path).map_err(|source| LoadError::File { path, source })?;
        images.push((address, bytes));
    }
    for (address, bytes) in &images {
        bus.load(*address, bytes);
    }
    Ok(())
}

fn parse_hex_address(text: &str) -> Result<u16, LoadError> {
    let digits = text
        .strip_prefix("0x")
        .or_else(|| text.strip_prefix("0X"))
        .unwrap_or(text);
    if digits.is_empty() {
        return Err(LoadError::Address(text.to_string()));
    }
    u16::from_str_radix(digits, 16).map_err(|_| LoadError::Address(text.to_string()))
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::PathBuf;

    use mojave_core::{Bus, Memory};

    use super::{LoadError, apply_load_bins, apply_load_bins_with, parse_load_bin};
    use crate::Roms;

    #[test]
    fn parse_splits_a_hex_address_on_the_last_at() {
        let load = parse_load_bin("dir/a@b@0x1A").unwrap();
        assert_eq!(load.path, PathBuf::from("dir/a@b"));
        assert_eq!(load.address, Some(0x001A));
        assert_eq!(parse_load_bin("rom.bin").unwrap().address, None);
        assert!(parse_load_bin("rom.bin@rom").is_err());
        assert!(parse_load_bin("rom.bin@").is_err());
        assert!(parse_load_bin("rom.bin@10000").is_err());
    }

    struct TempFile(PathBuf);

    impl TempFile {
        fn new(name: &str, bytes: &[u8]) -> Self {
            let path = std::env::temp_dir().join(format!("mojave-{name}-{}", std::process::id()));
            fs::write(&path, bytes).unwrap();
            Self(path)
        }

        fn arg(&self, address: &str) -> String {
            format!("{}@{address}", self.0.display())
        }
    }

    impl Drop for TempFile {
        fn drop(&mut self) {
            let _removed = fs::remove_file(&self.0);
        }
    }

    fn rom() -> Bus {
        let mut bus = Bus::new();
        bus.attach_memory(0x2000, 0x2008, Memory::new(8, true))
            .unwrap();
        bus
    }

    #[test]
    fn two_loads_land_in_order_and_the_tail_is_dropped() {
        let first = TempFile::new(
            "first",
            &[0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88, 0x99],
        );
        let second = TempFile::new("second", &[0xAA, 0xBB, 0xCC]);
        let first_arg = first.arg("2000");
        let second_arg = second.arg("2006");
        let mut bus = rom();
        apply_load_bins(&mut bus, &[&first_arg, &second_arg]).unwrap();
        bus.write(0x2000, 0xEE);
        assert_eq!(bus.read(0x2000), 0x11);
        assert_eq!(bus.read(0x2001), 0x22);
        assert_eq!(bus.read(0x2002), 0x33);
        assert_eq!(bus.read(0x2003), 0x44);
        assert_eq!(bus.read(0x2004), 0x55);
        assert_eq!(bus.read(0x2005), 0x66);
        assert_eq!(bus.read(0x2006), 0xAA);
        assert_eq!(bus.read(0x2007), 0xBB);
    }

    #[test]
    fn a_missing_file_or_a_bad_address_installs_nothing() {
        let kept = TempFile::new("kept", &[0x42]);
        let kept_arg = kept.arg("2000");
        let missing = kept.arg("zz");
        let mut bus = rom();
        assert!(matches!(
            apply_load_bins(&mut bus, &[&kept_arg, &missing]),
            Err(LoadError::Address(_))
        ));
        assert!(matches!(
            apply_load_bins(&mut bus, &["rom.bin"]),
            Err(LoadError::MissingAddress)
        ));
        let absent = format!("{}@2000", kept.0.with_extension("missing").display());
        assert!(matches!(
            apply_load_bins(&mut bus, &[&absent, &kept_arg]),
            Err(LoadError::File { .. })
        ));
        assert_eq!(bus.read(0x2000), 0);
    }

    #[test]
    fn a_roms_alias_expands_before_the_file_is_opened() {
        let image = TempFile::new("alias", &[0x5A]);
        let literal = TempFile::new("literal", &[0x17]);
        let roms = Roms::parse(&format!("[roms]\ncart={}\n", image.0.display()));
        let literal_arg = literal.arg("2001");
        let mut bus = rom();
        apply_load_bins_with(&mut bus, &["cart@2000", &literal_arg], &roms).unwrap();
        assert_eq!(bus.read(0x2000), 0x5A);
        assert_eq!(bus.read(0x2001), 0x17);
        assert_eq!(
            roms.expand(std::path::Path::new("unknown")),
            PathBuf::from("unknown")
        );
    }
}
