//! `mojave.ini` in the working directory, or the file named by `MOJAVE_INI`.
//!
//! The `[roms]` section maps an alias to a filesystem path. Other sections are ignored.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::LoadError;

/// Aliases from a `[roms]` section. A missing file yields an empty map.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Roms {
    aliases: HashMap<String, PathBuf>,
}

impl Roms {
    /// No aliases. Every `--load-bin` path is literal.
    pub fn empty() -> Self {
        Self {
            aliases: HashMap::new(),
        }
    }

    /// `MOJAVE_INI` when it is set, otherwise `mojave.ini` in the working directory.
    ///
    /// A missing working-directory file is an empty map. A set `MOJAVE_INI` that
    /// cannot be read is an error.
    pub fn from_process() -> Result<Self, LoadError> {
        let explicit = std::env::var_os("MOJAVE_INI").map(PathBuf::from);
        Self::open(explicit.as_deref(), &in_working_directory())
    }

    /// Read `explicit` when present, otherwise `working` when that file exists.
    pub fn open(explicit: Option<&Path>, working: &Path) -> Result<Self, LoadError> {
        if let Some(path) = explicit {
            return Self::read(path);
        }
        if working.is_file() {
            return Self::read(working);
        }
        Ok(Self::empty())
    }

    /// Parse `text`. Only the `[roms]` section contributes aliases.
    pub fn parse(text: &str) -> Self {
        let mut aliases = HashMap::new();
        let mut in_roms = false;
        for raw in text.lines() {
            let line = raw.trim();
            if line.is_empty() || line.starts_with(';') || line.starts_with('#') {
                continue;
            }
            if let Some(section) = line.strip_prefix('[') {
                in_roms = section
                    .strip_suffix(']')
                    .is_some_and(|name| name.trim() == "roms");
                continue;
            }
            if !in_roms {
                continue;
            }
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            let key = key.trim();
            if key.is_empty() {
                continue;
            }
            aliases.insert(key.to_string(), home_path(value.trim()));
        }
        Self { aliases }
    }

    /// The alias target when `path` is a whole key, otherwise `path` itself.
    pub fn expand(&self, path: &Path) -> PathBuf {
        path.to_str()
            .and_then(|token| self.aliases.get(token))
            .cloned()
            .unwrap_or_else(|| path.to_path_buf())
    }

    fn read(path: &Path) -> Result<Self, LoadError> {
        let text = std::fs::read_to_string(path).map_err(|source| LoadError::File {
            path: path.to_path_buf(),
            source,
        })?;
        Ok(Self::parse(&text))
    }
}

fn home_path(value: &str) -> PathBuf {
    if value == "~" {
        return std::env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(value));
    }
    let Some(rest) = value.strip_prefix("~/") else {
        return PathBuf::from(value);
    };
    match std::env::var_os("HOME") {
        Some(home) => PathBuf::from(home).join(rest),
        None => PathBuf::from(value),
    }
}

fn in_working_directory() -> PathBuf {
    std::env::current_dir()
        .map(|dir| dir.join("mojave.ini"))
        .unwrap_or_else(|_| PathBuf::from("mojave.ini"))
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::{Path, PathBuf};

    use super::Roms;
    use crate::LoadError;

    #[test]
    fn only_the_roms_section_maps_aliases() {
        let roms = Roms::parse(
            "\
            screen=/nope\n\
            \n\
            ; comment\n\
            # comment\n\
            [video]\n\
            screen=/still-nope\n\
            [ roms ]\n\
            cart = /first\n\
            cart=/second\n\
            blank=\n\
            ",
        );
        assert_eq!(roms.expand(Path::new("cart")), PathBuf::from("/second"));
        assert_eq!(roms.expand(Path::new("screen")), PathBuf::from("screen"));
        assert_eq!(roms.expand(Path::new("blank")), PathBuf::from(""));
        let home = PathBuf::from(std::env::var_os("HOME").unwrap());
        let roms = Roms::parse("[roms]\ncart=~/roms/a.bin\nhere=~\nkept=~user/a\n");
        assert_eq!(roms.expand(Path::new("cart")), home.join("roms/a.bin"));
        assert_eq!(roms.expand(Path::new("here")), home);
        assert_eq!(roms.expand(Path::new("kept")), PathBuf::from("~user/a"));
    }

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(name: &str) -> Self {
            let path =
                std::env::temp_dir().join(format!("mojave-ini-{name}-{}", std::process::id()));
            fs::create_dir_all(&path).unwrap();
            Self(path)
        }

        fn write(&self, name: &str, text: &str) -> PathBuf {
            let path = self.0.join(name);
            fs::write(&path, text).unwrap();
            path
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _removed = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn mojave_ini_in_the_working_directory_fills_aliases_until_the_env_path_is_set() {
        let dir = TempDir::new("working");
        let working = dir.write("mojave.ini", "[roms]\ncart=/from-working\n");
        let explicit = dir.write("other.ini", "[roms]\ncart=/from-env\n");
        let missing = dir.0.join("absent.ini");
        assert_eq!(
            super::in_working_directory(),
            std::env::current_dir().unwrap().join("mojave.ini")
        );

        let from_working = Roms::open(None, &working).unwrap();
        assert_eq!(
            from_working.expand(Path::new("cart")),
            PathBuf::from("/from-working")
        );
        assert_eq!(
            Roms::open(None, &missing)
                .unwrap()
                .expand(Path::new("cart")),
            PathBuf::from("cart")
        );

        let from_env = Roms::open(Some(&explicit), &working).unwrap();
        assert_eq!(
            from_env.expand(Path::new("cart")),
            PathBuf::from("/from-env")
        );
        assert!(matches!(
            Roms::open(Some(&missing), &working),
            Err(LoadError::File { .. })
        ));
    }
}
