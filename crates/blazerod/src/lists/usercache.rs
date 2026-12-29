//! `usercache.json` (`CachedUserNameToIdResolver`): who has been seen, by name, the most
//! recent first.

use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use blazerod_world::save::hyphenated;
use chrono::{DateTime, FixedOffset, Local, Months};
use serde_json::Value;

use super::{DATE_FORMAT, Entry, user};
use crate::lists::files::html_safe;

/// `GAMEPROFILES_MRU_LIMIT`.
const LIMIT: usize = 1000;

struct Seen {
    uuid: u128,
    name: String,
    expires: DateTime<FixedOffset>,
}

pub struct UserCache {
    path: PathBuf,
    seen: Vec<Seen>,
    /// A file which was not understood is not written over.
    writable: bool,
}

impl UserCache {
    pub fn load(dir: &Path) -> Self {
        let path = dir.join("usercache.json");
        let read = match std::fs::read_to_string(&path) {
            Ok(content) if content.trim().is_empty() => Ok(Vec::new()),
            Ok(content) => serde_json::from_str::<Vec<Entry>>(&content).map_err(|e| e.to_string()),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(Vec::new()),
            Err(error) => Err(error.to_string()),
        };
        let writable = read.is_ok();
        let entries = read.unwrap_or_else(|error| {
            let path = path.display();
            log::warn!("Failed to load profile cache {path}: {error}. It is left as it is");
            Vec::new()
        });
        // `readGameProfile`: what lacks a field or a date is skipped.
        let seen = |entry: &Entry| {
            let name = entry.get("name")?.as_str()?.to_owned();
            let expires = entry.get("expiresOn")?.as_str()?;
            Some(Seen {
                uuid: user(entry).ok()?,
                name,
                expires: DateTime::parse_from_str(expires, DATE_FORMAT).ok()?,
            })
        };
        Self {
            seen: entries.iter().filter_map(seen).collect(),
            path,
            writable,
        }
    }

    /// The profile of this name, else of this name in another case, if it was seen less
    /// than a month ago.
    pub fn get(&mut self, name: &str) -> Option<(u128, String)> {
        let now = Local::now();
        self.seen.retain(|seen| seen.expires > now);
        let exact = self.seen.iter().position(|s| s.name == name);
        let lower = name.to_lowercase();
        let other = || {
            self.seen
                .iter()
                .position(|s| s.name.to_lowercase() == lower)
        };
        let at = exact.or_else(other)?;
        self.seen[..=at].rotate_right(1);
        Some((self.seen[0].uuid, self.seen[0].name.clone()))
    }

    /// Puts a profile first, for a month, and returns the file to write.
    pub fn add(&mut self, uuid: u128, name: &str) -> Option<(PathBuf, String)> {
        let now = Local::now().fixed_offset();
        let expires = now.checked_add_months(Months::new(1)).unwrap_or(now);
        self.seen.retain(|seen| seen.uuid != uuid);
        let name = name.to_owned();
        self.seen.insert(
            0,
            Seen {
                uuid,
                name,
                expires,
            },
        );
        self.seen.truncate(LIMIT);
        self.writable.then(|| (self.path.clone(), self.render()))
    }

    /// Compact, as Gson writes it.
    fn render(&self) -> String {
        let entry = |seen: &Seen| {
            let expires = seen.expires.format(DATE_FORMAT).to_string();
            format!(
                r#"{{"uuid":"{}","name":{},"expiresOn":{}}}"#,
                hyphenated(seen.uuid),
                Value::from(seen.name.as_str()),
                Value::from(expires),
            )
        };
        let entries: Vec<String> = self.seen.iter().map(entry).collect();
        html_safe(&format!("[{}]", entries.join(",")))
    }
}
