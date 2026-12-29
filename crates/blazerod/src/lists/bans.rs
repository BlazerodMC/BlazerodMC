//! The entries of `banned-players.json` and `banned-ips.json` (`BanListEntry`).

use std::time::SystemTime;

use blazerod_game::game::access::Banned;
use chrono::{DateTime, FixedOffset, Local};
use serde_json::Value;

use super::{DATE_FORMAT, Entry, text};

pub struct Ban {
    /// As written, like `expires`: what cannot be read is kept, where vanilla puts the
    /// present and `forever`.
    created: String,
    pub source: String,
    expires_written: String,
    /// `None` for ever.
    pub expires: Option<DateTime<FixedOffset>>,
    pub reason: Option<String>,
    /// What the server does not read, written back as it was: vanilla drops it.
    extra: Entry,
}

/// The fields of an entry which [`Ban`] reads.
const FIELDS: [&str; 4] = ["created", "source", "expires", "reason"];

fn now() -> String {
    Local::now().format(DATE_FORMAT).to_string()
}

impl Ban {
    pub fn new(source: &str, reason: Option<&str>) -> Self {
        Self {
            created: now(),
            source: source.to_owned(),
            expires_written: "forever".to_owned(),
            expires: None,
            reason: reason.map(str::to_owned),
            extra: Entry::new(),
        }
    }

    /// A date which cannot be read is for ever, as in vanilla, which also reads other ways
    /// of writing one. `key` are the fields which name who is banned.
    pub fn read(entry: &Entry, key: &[&str]) -> Result<Self, String> {
        let written = text(entry, "expires")?;
        let expires = written.as_deref().and_then(|written| {
            let date = DateTime::parse_from_str(written, DATE_FORMAT).ok();
            let exact = date.filter(|d| d.format(DATE_FORMAT).to_string() == written);
            if exact.is_none() && written != "forever" {
                log::warn!("Cannot read the date \"{written}\": the ban has no end");
            }
            exact
        });
        let mut extra = entry.clone();
        for field in FIELDS.iter().chain(key) {
            extra.remove(*field);
        }
        Ok(Self {
            created: text(entry, "created")?.unwrap_or_else(now),
            source: text(entry, "source")?.unwrap_or_else(|| "(Unknown)".to_owned()),
            expires_written: written.unwrap_or_else(|| "forever".to_owned()),
            expires,
            reason: text(entry, "reason")?,
            extra,
        })
    }

    /// An expired ban counts for nothing.
    pub fn active(&self) -> bool {
        let now = DateTime::<chrono::Utc>::from(SystemTime::now());
        self.expires.is_none_or(|expires| expires >= now)
    }

    /// `serialize`, after the fields naming who is banned.
    pub fn fields(&self, mut key: Vec<(String, Value)>) -> Vec<(String, Value)> {
        let mut add = |name: &str, value: &str| key.push((name.to_owned(), value.into()));
        add("created", &self.created);
        add("source", &self.source);
        add("expires", &self.expires_written);
        if let Some(reason) = &self.reason {
            add("reason", reason);
        }
        key.extend(self.extra.clone());
        key
    }

    pub fn listed_as(&self, name: String) -> Banned {
        Banned {
            name,
            source: self.source.clone(),
            reason: self.reason.clone(),
        }
    }
}
