//! JSON content of the status (`network/protocol/status/ServerStatus`), for writing.
//!
//! The field order and the omitted values are those of the vanilla codecs, the escapes those of
//! Gson without HTML escaping.

use serde_json::Value;

use crate::Uuid;

/// Response to the status request.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ServerStatus {
    /// `motd` as plain text.
    pub description: String,
    pub players: Option<Players>,
    pub version: Option<Version>,
    /// Bytes of the PNG.
    pub favicon: Option<Vec<u8>>,
    pub enforces_secure_chat: bool,
    pub contact: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Players {
    pub max: i32,
    pub online: i32,
    pub sample: Vec<PlayerSample>,
}

/// Player shown on hover (`server/players/NameAndId`).
#[derive(Debug, Clone, PartialEq)]
pub struct PlayerSample {
    pub id: Uuid,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Version {
    pub name: String,
    pub protocol: i32,
}

/// Quoted JSON string.
fn string(text: &str) -> String {
    // Gson also escapes these two separators.
    let json = Value::from(text).to_string();
    json.replace('\u{2028}', "\\u2028")
        .replace('\u{2029}', "\\u2029")
}

/// Standard base64 with padding, like `java.util.Base64.getEncoder`.
fn base64(data: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let mut bytes = [0; 4];
        bytes[1..=chunk.len()].copy_from_slice(chunk);
        let bits = u32::from_be_bytes(bytes);
        for i in 0..4 {
            let digit = ALPHABET[(bits >> (18 - 6 * i) & 63) as usize];
            out.push(if i <= chunk.len() { digit.into() } else { '=' });
        }
    }
    out
}

impl Players {
    fn to_json(&self) -> String {
        let mut json = format!(r#"{{"max":{},"online":{}"#, self.max, self.online);
        if !self.sample.is_empty() {
            let player = |player: &PlayerSample| {
                let hex = format!("{:032x}", player.id.0);
                let (a, rest) = hex.split_at(8);
                let (b, rest) = rest.split_at(4);
                let (c, rest) = rest.split_at(4);
                let (d, e) = rest.split_at(4);
                let name = string(&player.name);
                format!(r#"{{"id":"{a}-{b}-{c}-{d}-{e}","name":{name}}}"#)
            };
            let sample: Vec<String> = self.sample.iter().map(player).collect();
            json += &format!(r#","sample":[{}]"#, sample.join(","));
        }
        json + "}"
    }
}

impl ServerStatus {
    /// The text vanilla sends for this status.
    pub fn to_json(&self) -> String {
        let mut fields = Vec::new();
        if !self.description.is_empty() {
            fields.push(format!(r#""description":{}"#, string(&self.description)));
        }
        if let Some(players) = &self.players {
            fields.push(format!(r#""players":{}"#, players.to_json()));
        }
        if let Some(Version { name, protocol }) = &self.version {
            let name = string(name);
            fields.push(format!(
                r#""version":{{"name":{name},"protocol":{protocol}}}"#
            ));
        }
        if let Some(icon) = &self.favicon {
            let data = base64(icon);
            fields.push(format!(r#""favicon":"data:image/png;base64,{data}""#));
        }
        if self.enforces_secure_chat {
            fields.push(r#""enforcesSecureChat":true"#.to_owned());
        }
        if let Some(contact) = &self.contact {
            fields.push(format!(r#""contact":{}"#, string(contact)));
        }
        format!("{{{}}}", fields.join(","))
    }
}
