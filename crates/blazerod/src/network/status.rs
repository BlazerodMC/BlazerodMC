//! What the status exchange answers: `MinecraftServer.buildServerStatus` and
//! `loadStatusIcon`. The tick rebuilds it when the players change, and every 5 seconds.

use std::io;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use blazerod_protocol::crypto::KeyRotation;
use blazerod_protocol::play;
use blazerod_protocol::play::clientbound::ServerData;
use blazerod_protocol::status::{
    Clientbound, PlayerSample, Players, ServerStatus, StatusResponse, Version,
};
use blazerod_protocol::{ByteArray, Encode, McString, PROTOCOL_VERSION, RawNbt, VERSION_NAME};
use blazerod_text::Text;
use tokio::sync::watch;

use super::configuration::{Content, codes_of_conduct};
use super::connection::{disconnect_reason, frame};
use super::room::Room;
use super::session::Sessions;
use crate::bridge::Gate;
use crate::config::Config;
use crate::tick::Host;
use tokio::time::Instant;

/// What `online-mode=true` needs of a login.
pub struct Online {
    /// `MinecraftServer.connectionPeerFactory`.
    pub keys: Mutex<KeyRotation>,
    pub sessions: Arc<Sessions>,
    /// `prevent-proxy-connections`.
    pub prevent_proxy: bool,
}

impl Online {
    pub fn new(sessions: Sessions, rotation_seconds: i32, prevent_proxy: bool) -> io::Result<Self> {
        // Vanilla multiplies in a `long`, and a period of zero or less renews every time.
        let millis = (i64::from(rotation_seconds) * 1000).max(0);
        let keys = KeyRotation::new(Duration::from_millis(millis.unsigned_abs()))
            .map_err(io::Error::other)?;
        Ok(Self {
            keys: Mutex::new(keys),
            sessions: Arc::new(sessions),
            prevent_proxy,
        })
    }
}

/// What the status says of the players, and the response ready to be sent.
pub struct Status {
    pub online: usize,
    /// Framed, empty when it is too long to be sent.
    pub response: Arc<[u8]>,
}

/// What every connection shares: the status, what the handshake and the login read of the
/// settings, and the way into the game.
pub struct ServerList {
    /// `None` with `enable-status=false`. Only the tick writes it.
    pub status: watch::Sender<Option<Status>>,
    /// What the status is built from, and `server_data` with it.
    template: ServerStatus,
    pub gate: Gate,
    /// Whether to answer clients older than 1.7.
    pub legacy: bool,
    pub motd: String,
    pub max_players: i32,
    pub accepts_transfers: bool,
    pub allowed_connection_ids: String,
    /// `None` with `online-mode=false`.
    pub online: Option<Online>,
    /// Mojang's services: who joined, in online mode, and the keys of profile keys.
    pub sessions: Arc<Sessions>,
    /// `None` when `network-compression-threshold` is negative.
    pub compression: Option<usize>,
    pub log_ips: bool,
    /// `rate-limit`, 0 or less for none.
    pub rate_limit: i32,
    /// What the configuration state sends to everyone.
    pub configuration: Content,
    /// The origin of the keep alive ids.
    pub started: Instant,
    /// What the connections not yet in the game keep of their unfinished frames.
    pub room: Room,
}

impl ServerList {
    pub fn new(
        host: &impl Host,
        config: &Config,
        dir: &Path,
        world_icon: &Path,
        gate: Gate,
    ) -> io::Result<Self> {
        let template = ServerStatus {
            description: config.motd.clone(),
            players: Some(Players {
                max: config.max_players,
                online: 0,
                sample: Vec::new(),
            }),
            version: Some(Version {
                name: VERSION_NAME.to_owned(),
                protocol: PROTOCOL_VERSION,
            }),
            favicon: load_icon(host, dir, world_icon),
            // The tick says so once the keys of the services are read.
            enforces_secure_chat: false,
            contact: Some(config.status_contact_details.clone()).filter(|c| !c.is_empty()),
        };
        let status = config.enable_status.then(|| Status {
            online: 0,
            response: response(&template),
        });
        let compression = usize::try_from(config.network_compression_threshold).ok();
        let conduct = if config.enable_code_of_conduct {
            codes_of_conduct(dir)?
        } else {
            Vec::new()
        };
        let online = config
            .online_mode
            .then(|| {
                Online::new(
                    Sessions::new(),
                    config.key_rotation_period_seconds,
                    config.prevent_proxy_connections,
                )
            })
            .transpose()?;
        Ok(Self {
            status: watch::Sender::new(status),
            template,
            gate,
            legacy: config.enable_status && config.enable_legacy_status,
            motd: config.motd.clone(),
            max_players: config.max_players,
            accepts_transfers: config.accepts_transfers,
            allowed_connection_ids: config.allowed_connection_ids.clone(),
            sessions: online.as_ref().map_or_else(
                || Arc::new(Sessions::new()),
                |online| online.sessions.clone(),
            ),
            online,
            compression,
            log_ips: config.log_ips,
            rate_limit: config.rate_limit,
            configuration: Content::new(
                compression,
                &config.bug_report_link,
                &conduct,
                config.server_pack.as_ref(),
            )?,
            started: Instant::now(),
            room: Room::default(),
        })
    }

    /// Nothing behind it: no status, no terrain.
    #[cfg(test)]
    pub fn for_test() -> Self {
        Self {
            status: watch::Sender::new(None),
            template: ServerStatus::default(),
            gate: Gate::Closed("No world in this test."),
            legacy: false,
            motd: String::new(),
            max_players: 20,
            accepts_transfers: false,
            allowed_connection_ids: String::new(),
            online: None,
            sessions: Arc::new(Sessions::at("http://127.0.0.1:9/".to_owned())),
            compression: None,
            log_ips: false,
            rate_limit: 0,
            configuration: Content::new(None, "", &[], None).unwrap(),
            started: Instant::now(),
            room: Room::default(),
        }
    }

    /// Builds the status again (`buildPlayerStatus`).
    pub fn publish(&self, online: usize, sample: Vec<PlayerSample>, enforces_secure_chat: bool) {
        if self.status.borrow().is_none() {
            return;
        }
        let mut status = self.template.clone();
        status.enforces_secure_chat = enforces_secure_chat;
        if let Some(players) = &mut status.players {
            players.online = i32::try_from(online).unwrap_or(i32::MAX);
            players.sample = sample;
        }
        let response = response(&status);
        self.status.send_replace(Some(Status { online, response }));
    }

    /// The body of `server_data` (`ServerPlayer.sendServerStatus`).
    pub fn server_data(&self) -> Option<Arc<[u8]>> {
        // `Component.nullToEmpty`.
        let motd = disconnect_reason(&Text::literal(self.template.description.clone()))?;
        let packet = play::Clientbound::ServerData(ServerData {
            motd: RawNbt(&motd),
            icon: self.template.favicon.as_deref().map(ByteArray),
        });
        let mut body = Vec::new();
        packet.encode(&mut body).ok()?;
        Some(body.into())
    }
}

fn response(status: &ServerStatus) -> Arc<[u8]> {
    let json = McString(status.to_json().into());
    let response = Clientbound::StatusResponse(StatusResponse { json });
    frame(&response, None).unwrap_or_default().into()
}

/// `server-icon.png`, or else the world's `icon.png`, if it is a 64 by 64 PNG.
fn load_icon(host: &impl Host, dir: &Path, world_icon: &Path) -> Option<Vec<u8>> {
    let path = [dir.join("server-icon.png"), world_icon.to_owned()]
        .into_iter()
        .find(|path| path.is_file())?;
    let icon = std::fs::read(path)
        .map_err(|error| error.to_string())
        .and_then(|bytes| match png_size(&bytes) {
            Some((64, 64)) => Ok(bytes),
            Some((width, height)) => Err(format!(
                "Invalid world icon size [{width}, {height}], but expected [64, 64]"
            )),
            None => Err("Bad PNG header".to_owned()),
        });
    icon.map_err(|error| host.error(&format!("Couldn't load server icon: {error}")))
        .ok()
}

/// The width and height, with the header checks of `PngInfo.fromStream`.
fn png_size(png: &[u8]) -> Option<(u32, u32)> {
    let header = png.strip_prefix(b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR")?;
    let (width, header) = header.split_first_chunk()?;
    let (height, header) = header.split_first_chunk()?;
    let &[bit_depth, color_type, ..] = header else {
        return None;
    };
    (matches!(bit_depth, 1 | 2 | 4 | 8 | 16) && matches!(color_type, 0 | 2 | 3 | 4 | 6))
        .then(|| (u32::from_be_bytes(*width), u32::from_be_bytes(*height)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_rotation_period_of_the_settings_is_that_of_the_keys() {
        for (settings, seconds) in [
            ("", 60),
            ("key-rotation-period-seconds=120", 120),
            ("key-rotation-period-seconds=0", 0),
        ] {
            let mut properties = crate::properties::Properties::parse(settings).unwrap();
            let config = Config::load(&mut properties).unwrap();
            let dir = std::env::temp_dir();
            let host = crate::tick::System::new();
            let gate = Gate::Closed("No world in this test.");
            let icon = dir.join("no-icon.png");
            let list = ServerList::new(&host, &config, &dir, &icon, gate).unwrap();
            let mut keys = list.online.as_ref().unwrap().keys.lock().unwrap();
            // The pair was made just before.
            let start = std::time::Instant::now();
            let mut key_after = |age| {
                let now = start + Duration::from_secs(age);
                *keys.exchange_at(now, 1, true).unwrap().public_key()
            };
            let first = key_after(0);
            if seconds == 0 {
                assert_ne!(key_after(0), first);
            } else {
                assert_eq!(key_after(seconds - 1), first, "{settings}");
                assert_ne!(key_after(seconds + 1), first, "{settings}");
            }
        }
    }

    /// `key-rotation-period-seconds` times 1000 in a Java `long`: whether two exchanges in a
    /// row use the same pair of keys.
    #[test]
    fn a_period_of_zero_or_less_renews_the_keys_every_time() {
        for (seconds, kept) in [
            (60, true),
            (1, true),
            (0, false),
            (-1, false),
            (i32::MIN, false),
            // Past what an `int` of milliseconds holds.
            (2_147_484, true),
            (3_000_000, true),
            (i32::MAX, true),
        ] {
            let online = Online::new(Sessions::new(), seconds, false).unwrap();
            let mut keys = online.keys.lock().unwrap();
            let key = |keys: &mut KeyRotation| *keys.exchange(1, true).unwrap().public_key();
            assert_eq!(key(&mut keys) == key(&mut keys), kept, "{seconds}");
        }
    }

    #[test]
    fn png_headers_are_checked_on_depth_and_color() {
        let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR\0\0\0\x40\0\0\0\x40\x08\x06".to_vec();
        for depth in 0..=255 {
            png[24] = depth;
            let size = [1, 2, 4, 8, 16].contains(&depth).then_some((64, 64));
            assert_eq!(super::png_size(&png), size, "depth {depth}");
        }
        png[24] = 8;
        for color in 0..=255 {
            png[25] = color;
            let size = [0, 2, 3, 4, 6].contains(&color).then_some((64, 64));
            assert_eq!(super::png_size(&png), size, "color {color}");
        }
        assert_eq!(super::png_size(&png[..25]), None);
    }
}
