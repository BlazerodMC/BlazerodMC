//! The server's resource pack: what `server.properties` says of it, as
//! `DedicatedServerProperties.getServerPackInfo` reads it. The URL is only passed on to the
//! clients: the server never contacts it.

#[cfg(test)]
mod tests;

use std::collections::BTreeMap;

use blazerod_protocol::Uuid;
use blazerod_text::{Text, java_uuid};
use md5::{Digest, Md5};

use crate::network::hyphenated;

#[derive(Debug, Clone)]
pub struct ServerPack {
    pub id: Uuid,
    pub url: String,
    pub hash: String,
    pub required: bool,
    pub prompt: Option<Text>,
}

/// The pack described by the keys of `server.properties`, warning about what is wrong with
/// it. `None` without a URL, or with an identifier which is not a UUID.
pub fn read(keys: &BTreeMap<String, String>) -> Option<ServerPack> {
    let value = |key: &str| keys.get(key).map_or("", String::as_str);
    let url = value("resource-pack");
    if url.is_empty() {
        return None;
    }
    let (sha1, old) = (value("resource-pack-sha1"), value("resource-pack-hash"));
    if !old.is_empty() {
        log::warn!(
            "{}",
            if sha1.is_empty() {
                "resource-pack-hash is deprecated. Please use resource-pack-sha1 instead."
            } else {
                "resource-pack-hash is deprecated and found along side resource-pack-sha1. \
                 resource-pack-hash will be ignored."
            }
        );
    }
    let hash = if sha1.is_empty() { old } else { sha1 };
    if hash.is_empty() {
        log::warn!(
            "You specified a resource pack without providing a sha1 hash. Pack will be updated \
             on the client only if you change the name of the pack."
        );
    } else if hash.len() != 40 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
        log::warn!("Invalid sha1 for resource-pack-sha1");
    }
    // Read, and warned about, even when the identifier then discards the pack.
    let prompt = read_prompt(value("resource-pack-prompt"));
    let id = value("resource-pack-id");
    let id = if id.is_empty() {
        let id = name_uuid(url.as_bytes());
        log::warn!(
            "resource-pack-id missing, using default of {}",
            hyphenated(id)
        );
        id
    } else {
        let Some(id) = java_uuid(id) else {
            log::warn!("Failed to parse '{id}' into UUID");
            return None;
        };
        id
    };
    Some(ServerPack {
        id,
        url: url.to_owned(),
        hash: hash.to_owned(),
        required: value("require-resource-pack") == "true",
        prompt,
    })
}

/// `DedicatedServerProperties.parseResourcePackPrompt`: what can be read of the component is
/// shown, and what cannot is warned about.
fn read_prompt(prompt: &str) -> Option<Text> {
    if prompt.is_empty() {
        return None;
    }
    let (text, error) = Text::from_json(prompt);
    if let Some(error) = error {
        log::warn!("Failed to parse resource pack prompt '{prompt}': {error}");
    }
    text
}

/// `UUID.nameUUIDFromBytes`.
pub fn name_uuid(name: &[u8]) -> Uuid {
    let mut hash: [u8; 16] = Md5::digest(name).into();
    hash[6] = hash[6] & 0x0f | 0x30;
    hash[8] = hash[8] & 0x3f | 0x80;
    Uuid(u128::from_be_bytes(hash))
}
