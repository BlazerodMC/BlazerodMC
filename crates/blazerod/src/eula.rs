//! `eula.txt`, after vanilla's `net.minecraft.server.Eula`.

use std::path::Path;

use crate::properties::Properties;

const COMMENT: &str = "By changing the setting below to TRUE you are indicating your agreement \
                       to our EULA (https://aka.ms/MinecraftEULA).";

/// Whether the file says `eula=true`. `content` is what `properties::read` found at `path`:
/// a missing or invalid file is replaced by `eula=false`, after a copy of an invalid one.
pub fn agreed(path: &Path, content: Option<Vec<u8>>) -> bool {
    let loaded = content
        .as_deref()
        .and_then(|bytes| Properties::parse_latin1(bytes).ok());
    if let Some(properties) = loaded {
        let value = properties.0.get("eula");
        return value.is_some_and(|v| v.eq_ignore_ascii_case("true"));
    }
    log::warn!("Failed to load {}", path.display());
    let mut defaults = Properties::default();
    defaults.0.insert("eula".to_owned(), "false".to_owned());
    let stored = match content {
        None => defaults.store(path, COMMENT),
        Some(_) => defaults.store_keeping_copy(path, COMMENT).map(|copy| {
            log::warn!("A copy of the invalid file is kept in {}", copy.display());
        }),
    };
    if let Err(error) = stored {
        log::warn!("Failed to save {}: {error}", path.display());
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    fn agreed_at(path: &Path) -> bool {
        agreed(path, crate::properties::read(path).unwrap())
    }

    #[test]
    fn only_true_agrees_and_only_unreadable_files_are_replaced() {
        let dir = crate::test_dir("eula");
        let path = dir.join("eula.txt");
        assert!(!agreed_at(&path));
        let created = std::fs::read_to_string(&path).unwrap();
        assert!(created.starts_with("#By changing"));
        assert!(created.contains("eula=false"));

        for (content, expected) in [
            ("eula=TRUE", true),
            ("eula=true ", false),
            ("eula=yes", false),
            ("other=1", false),
        ] {
            std::fs::write(&path, content).unwrap();
            assert_eq!(agreed_at(&path), expected, "{content:?}");
            assert_eq!(std::fs::read_to_string(&path).unwrap(), content);
        }

        std::fs::write(&path, r"eula=\u").unwrap();
        assert!(!agreed_at(&path));
        assert!(
            std::fs::read_to_string(&path)
                .unwrap()
                .contains("eula=false")
        );
        let copies: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|path| path.to_string_lossy().contains("eula.txt_corrupted_"))
            .collect();
        assert_eq!(copies.len(), 1);
        assert_eq!(std::fs::read_to_string(&copies[0]).unwrap(), r"eula=\u");
        std::fs::remove_dir_all(dir).unwrap();
    }
}
