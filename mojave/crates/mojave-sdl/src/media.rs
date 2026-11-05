//! SDL calls the session media API. It does not open the image itself.

use std::path::Path;

use mojave_session::{MediaApi, MediaError};

/// Attach `path` to `slot` through the session media API.
pub fn attach_image(media: &mut impl MediaApi, slot: &str, path: &Path) -> Result<(), MediaError> {
    media.attach(slot, path)
}

/// Eject the image in `slot` through the session media API.
pub fn eject_image(media: &mut impl MediaApi, slot: &str) -> Result<(), MediaError> {
    media.eject(slot)
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use mojave_session::{MediaApi, MediaError, SlotKind, SlotState};

    use super::{attach_image, eject_image};

    #[derive(Default)]
    struct RecordingMedia {
        attaches: Vec<(String, PathBuf)>,
        ejects: Vec<String>,
    }

    impl MediaApi for RecordingMedia {
        fn attach(&mut self, slot: &str, path: &Path) -> Result<(), MediaError> {
            self.attaches.push((slot.to_string(), path.to_path_buf()));
            Ok(())
        }

        fn eject(&mut self, slot: &str) -> Result<(), MediaError> {
            self.ejects.push(slot.to_string());
            Ok(())
        }

        fn slot_state(&self, slot: &str) -> Result<SlotState, MediaError> {
            Ok(SlotState {
                name: slot.to_string(),
                kind: SlotKind::Cassette,
                path: None,
            })
        }
    }

    #[test]
    fn attach_and_eject_pass_the_slot_and_path_to_the_session() {
        let mut media = RecordingMedia::default();
        let path = PathBuf::from("/tmp/demo.mjcs");
        attach_image(&mut media, "cassette", &path).unwrap();
        eject_image(&mut media, "cassette").unwrap();
        assert_eq!(
            media.attaches,
            vec![("cassette".to_string(), PathBuf::from("/tmp/demo.mjcs"))]
        );
        assert_eq!(media.ejects, vec!["cassette".to_string()]);
    }
}
