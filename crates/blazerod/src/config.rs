//! `server.properties`, after vanilla's `DedicatedServerProperties` and `Settings`.

use std::fmt;

use crate::properties::Properties;
use crate::resource_pack::{self, ServerPack};
use blazerod_text::decimal_digit;
use blazerod_text::json::{self, Json};

/// A value vanilla throws on instead of replacing it with the default: the server does not start.
#[derive(Debug, PartialEq, Eq)]
pub struct InvalidProperty(pub &'static str);

impl std::error::Error for InvalidProperty {}

impl fmt::Display for InvalidProperty {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "invalid value for property '{}'", self.0)
    }
}

/// Constants are declared in vanilla id order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Difficulty {
    Peaceful,
    Easy,
    Normal,
    Hard,
}

impl Difficulty {
    const ALL: [Self; 4] = [Self::Peaceful, Self::Easy, Self::Normal, Self::Hard];

    pub fn name(self) -> &'static str {
        ["peaceful", "easy", "normal", "hard"][self as usize]
    }

    /// A number wraps around the ids; a name is case sensitive.
    fn parse(s: &str) -> Option<Self> {
        match parse_int(s) {
            Some(id) => Some(Self::ALL[id.rem_euclid(4) as usize]),
            None => Self::ALL.into_iter().find(|d| d.name() == s),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GameMode {
    Survival,
    Creative,
    Adventure,
    Spectator,
}

impl GameMode {
    const ALL: [Self; 4] = [
        Self::Survival,
        Self::Creative,
        Self::Adventure,
        Self::Spectator,
    ];

    pub fn name(self) -> &'static str {
        ["survival", "creative", "adventure", "spectator"][self as usize]
    }

    /// An unknown number or name is survival.
    fn parse(s: &str) -> Option<Self> {
        let found = match parse_int(s) {
            Some(id) => Self::ALL.into_iter().find(|&m| m as i32 == id),
            None => Self::ALL.into_iter().find(|m| m.name() == s),
        };
        Some(found.unwrap_or(Self::Survival))
    }
}

/// `Long.parseLong`: an optional sign, then decimal digits.
fn parse_long(s: &str) -> Option<i64> {
    let ascii: Option<String> = s
        .chars()
        .enumerate()
        .map(|(i, c)| match c {
            '+' | '-' if i == 0 => Some(c),
            _ => decimal_digit(c),
        })
        .collect();
    ascii?.parse().ok()
}

pub fn parse_int(s: &str) -> Option<i32> {
    parse_long(s)?.try_into().ok()
}

/// `WorldOptions.parseSeed`; `None` means a random seed.
fn parse_seed(s: &str) -> Option<i64> {
    let s = s.trim_matches(|c| c <= ' ');
    let hash = || {
        s.encode_utf16()
            .fold(0i32, |h, u| h.wrapping_mul(31).wrapping_add(i32::from(u)))
    };
    (!s.is_empty()).then(|| parse_long(s).unwrap_or_else(|| hash().into()))
}

/// `SecurityConfig.generateSecretKey`: 40 alphanumerics from the system's secure random source.
fn generate_secret() -> Result<String, getrandom::Error> {
    const CHARS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789";
    let mut key = String::with_capacity(40);
    while key.len() < 40 {
        let mut byte = [0];
        getrandom::fill(&mut byte)?;
        // Rejecting the top of the range keeps every character equally likely.
        if usize::from(byte[0]) < 256 - 256 % CHARS.len() {
            key.push(char::from(CHARS[usize::from(byte[0]) % CHARS.len()]));
        }
    }
    Ok(key)
}

/// `Splitter.on(',').trimResults()`.
fn split_list(s: &str) -> Vec<String> {
    s.split(',').map(|part| part.trim().to_owned()).collect()
}

/// Whether `new`, the normal form vanilla gives `old`, says all that `old` said.
pub fn keeps_value(key: &str, old: &str, new: &str) -> bool {
    let number = || parse_long(old).is_some_and(|n| parse_long(new) == Some(n));
    let named = match key {
        "difficulty" => Difficulty::parse(old).map(Difficulty::name),
        // An unknown number is survival: only the four ids say it.
        "gamemode" => parse_int(old)
            .and_then(|id| GameMode::ALL.into_iter().find(|&m| m as i32 == id))
            .map(GameMode::name),
        _ => None,
    };
    old.eq_ignore_ascii_case(new) || number() || named == Some(new)
}

/// The getters of vanilla's `Settings`: each one reads a key and writes back its normal form.
struct Loader<'a>(&'a mut Properties);

impl Loader<'_> {
    fn with<T>(
        &mut self,
        key: &str,
        parse: impl FnOnce(&str) -> Option<T>,
        serialize: impl FnOnce(&T) -> String,
        default: T,
    ) -> T {
        let value = self.0.0.get(key).and_then(|v| parse(v)).unwrap_or(default);
        self.0.0.insert(key.to_owned(), serialize(&value));
        value
    }

    fn string(&mut self, key: &str, default: &str) -> String {
        self.with(
            key,
            |s| Some(s.to_owned()),
            String::clone,
            default.to_owned(),
        )
    }

    fn bool(&mut self, key: &str, default: bool) -> bool {
        let parse = |s: &str| Some(s.eq_ignore_ascii_case("true"));
        self.with(key, parse, bool::to_string, default)
    }

    fn int(&mut self, key: &str, default: i32) -> i32 {
        self.with(key, parse_int, i32::to_string, default)
    }

    fn permission(&mut self, key: &str, default: u8) -> u8 {
        let parse = |s: &str| parse_int(s).map(|level| level.clamp(0, 4) as u8);
        self.with(key, parse, u8::to_string, default)
    }

    fn entity_broadcast_range(&mut self, key: &'static str) -> Result<i32, InvalidProperty> {
        // Unlike the other numbers, vanilla lets the parse error stop the server.
        let value = match self.0.0.get(key) {
            Some(v) => parse_int(v).ok_or(InvalidProperty(key))?.clamp(10, 1000),
            None => 100,
        };
        self.0.0.insert(key.to_owned(), value.to_string());
        Ok(value)
    }

    /// Like `GsonHelper.parse`, which stops the server on anything but an object.
    fn json_object(&mut self, key: &'static str) -> Result<Json, InvalidProperty> {
        let text = self.0.0.get(key).map_or("", String::as_str);
        let text = if text.is_empty() { "{}" } else { text };
        let value = json::parse_object(text).ok_or(InvalidProperty(key))?;
        self.0.0.insert(key.to_owned(), value.to_string());
        Ok(value)
    }

    fn legacy(&mut self, key: &str) -> Option<String> {
        self.0.0.remove(key)
    }
}

/// A password or key, which `Debug` never shows.
#[derive(PartialEq, Eq)]
pub struct Secret(pub String);

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("[redacted]")
    }
}

/// Declares each field of `Config` once, with how it is read through the `Loader` named `$p`.
macro_rules! config {
    ($p:ident => { $($field:ident: $type:ty = $read:expr,)* }) => {
        /// Every key of `server.properties`, named after it.
        // Most settings are read by features that do not exist yet.
        #[allow(dead_code)]
        #[derive(Debug)]
        pub struct Config { $(pub $field: $type),* }

        impl Config {
            /// Reads every key, then leaves `properties` as vanilla would save it: missing keys
            /// added, invalid values replaced, legacy keys removed, unknown keys untouched.
            pub fn load(properties: &mut Properties) -> Result<Self, Box<dyn std::error::Error>> {
                let mut $p = Loader(properties);
                Ok(Self { $($field: $read),* })
            }
        }
    };
}

// `rustfmt` leaves this block alone.
config!(p => {
    accepts_transfers: bool = p.bool("accepts-transfers", false),
    allow_flight: bool = p.bool("allow-flight", false),
    allowed_connection_ids: String = p.string("allowed-connection-ids", ""),
    broadcast_console_to_ops: bool = p.bool("broadcast-console-to-ops", true),
    broadcast_rcon_to_ops: bool = p.bool("broadcast-rcon-to-ops", true),
    bug_report_link: String = p.string("bug-report-link", ""),
    chat_spam_threshold_seconds: i32 = p.int("chat-spam-threshold-seconds", 10),
    command_spam_threshold_seconds: i32 = p.int("command-spam-threshold-seconds", 10),
    difficulty: Difficulty = p.with(
        "difficulty",
        Difficulty::parse,
        |d| d.name().to_owned(),
        Difficulty::Easy,
    ),
    enable_code_of_conduct: bool = p.bool("enable-code-of-conduct", false),
    enable_jmx_monitoring: bool = p.bool("enable-jmx-monitoring", false),
    enable_legacy_status: bool = p.bool("enable-legacy-status", true),
    enable_query: bool = p.bool("enable-query", false),
    enable_rcon: bool = p.bool("enable-rcon", false),
    enable_status: bool = p.bool("enable-status", true),
    enforce_secure_profile: bool = p.bool("enforce-secure-profile", true),
    enforce_whitelist: bool = p.bool("enforce-whitelist", false),
    entity_broadcast_range_percentage: i32 = p.entity_broadcast_range("entity-broadcast-range-percentage")?,
    force_gamemode: bool = p.bool("force-gamemode", false),
    function_permission_level: u8 = p.permission("function-permission-level", 2),
    gamemode: GameMode = p.with(
        "gamemode",
        GameMode::parse,
        |m| m.name().to_owned(),
        GameMode::Survival,
    ),
    generate_structures: bool = p.bool("generate-structures", true),
    generator_settings: Json = p.json_object("generator-settings")?,
    hardcore: bool = p.bool("hardcore", false),
    hide_online_players: bool = p.bool("hide-online-players", false),
    initial_disabled_packs: Vec<String> = split_list(&p.string("initial-disabled-packs", "")),
    initial_enabled_packs: Vec<String> = split_list(&p.string("initial-enabled-packs", "vanilla")),
    key_rotation_period_seconds: i32 = p.int("key-rotation-period-seconds", 60),
    level_name: String = p.string("level-name", "world"),
    level_seed: Option<i64> = parse_seed(&p.string("level-seed", "")),
    level_type: String = p.with(
        "level-type",
        |s| Some(s.to_lowercase()),
        String::clone,
        "minecraft:normal".to_owned(),
    ),
    log_ips: bool = p.bool("log-ips", true),
    management_server_allowed_origins: String = p.string("management-server-allowed-origins", ""),
    management_server_enabled: bool = p.bool("management-server-enabled", false),
    management_server_host: String = p.string("management-server-host", "localhost"),
    management_server_port: i32 = p.int("management-server-port", 0),
    management_server_secret: Secret = Secret(p.string("management-server-secret", &generate_secret()?)),
    management_server_tls_enabled: bool = p.bool("management-server-tls-enabled", true),
    management_server_tls_keystore: String = p.string("management-server-tls-keystore", ""),
    management_server_tls_keystore_password: Secret = Secret(p.string("management-server-tls-keystore-password", "")),
    max_chained_neighbor_updates: i32 = p.int("max-chained-neighbor-updates", 1_000_000),
    max_players: i32 = p.int("max-players", 20),
    max_tick_time: i64 = p.with("max-tick-time", parse_long, i64::to_string, 60_000),
    max_world_size: i32 = p.with(
        "max-world-size",
        |s| parse_int(s).map(|n| n.clamp(1, 29_999_984)),
        i32::to_string,
        29_999_984,
    ),
    motd: String = p.string("motd", "A Minecraft Server"),
    network_compression_threshold: i32 = p.int("network-compression-threshold", 256),
    online_mode: bool = p.bool("online-mode", true),
    op_permission_level: u8 = p.permission("op-permission-level", 4),
    pause_when_empty_seconds: i32 = p.int("pause-when-empty-seconds", 60),
    player_idle_timeout: i32 = p.int("player-idle-timeout", 0),
    prevent_proxy_connections: bool = p.bool("prevent-proxy-connections", false),
    query_port: i32 = p.int("query.port", 25565),
    rate_limit: i32 = p.int("rate-limit", 0),
    rcon_password: Secret = Secret(p.string("rcon.password", "")),
    rcon_port: i32 = p.int("rcon.port", 25575),
    region_file_compression: String = p.string("region-file-compression", "deflate"),
    require_resource_pack: bool = p.bool("require-resource-pack", false),
    resource_pack: String = p.string("resource-pack", ""),
    resource_pack_id: String = p.string("resource-pack-id", ""),
    resource_pack_prompt: String = p.string("resource-pack-prompt", ""),
    resource_pack_sha1: String = p.string("resource-pack-sha1", ""),
    server_ip: String = p.string("server-ip", ""),
    server_port: i32 = p.int("server-port", 25565),
    simulation_distance: i32 = p.int("simulation-distance", 10),
    spawn_protection: i32 = p.int("spawn-protection", 16),
    status_contact_details: String = p.string("status-contact-details", ""),
    status_heartbeat_interval: i32 = p.int("status-heartbeat-interval", 0),
    sync_chunk_writes: bool = p.bool("sync-chunk-writes", true),
    text_filtering_config: Secret = Secret(p.string("text-filtering-config", "")),
    text_filtering_version: i32 = p.int("text-filtering-version", 0),
    use_native_transport: bool = p.bool("use-native-transport", true),
    view_distance: i32 = p.int("view-distance", 10),
    white_list: bool = p.bool("white-list", true),
    // Not a key: what the resource pack keys above say together.
    server_pack: Option<ServerPack> = resource_pack::read(&p.0.0),
    // Ours, not vanilla's: off unless the file says so, and never added to it.
    experimental_noise_terrain: bool = p.0.0.get("experimental-noise-terrain").is_some_and(|v| v.eq_ignore_ascii_case("true")),
    // Legacy keys, removed from the file.
    announce_player_achievements: Option<bool> = p.legacy("announce-player-achievements").map(|v| v.eq_ignore_ascii_case("true")),
    resource_pack_hash: Option<String> = p.legacy("resource-pack-hash"),
});

#[cfg(test)]
mod tests {
    use super::*;

    fn load(text: &str) -> (Config, Properties) {
        let mut properties = Properties::parse(text).unwrap();
        let config = Config::load(&mut properties).unwrap();
        (config, properties)
    }

    /// What `server.jar --initSettings` writes into an empty directory, secret masked.
    const VANILLA_DEFAULTS: &str = r"
        accepts-transfers=false
        allow-flight=false
        allowed-connection-ids=
        broadcast-console-to-ops=true
        broadcast-rcon-to-ops=true
        bug-report-link=
        chat-spam-threshold-seconds=10
        command-spam-threshold-seconds=10
        difficulty=easy
        enable-code-of-conduct=false
        enable-jmx-monitoring=false
        enable-legacy-status=true
        enable-query=false
        enable-rcon=false
        enable-status=true
        enforce-secure-profile=true
        enforce-whitelist=false
        entity-broadcast-range-percentage=100
        force-gamemode=false
        function-permission-level=2
        gamemode=survival
        generate-structures=true
        generator-settings={}
        hardcore=false
        hide-online-players=false
        initial-disabled-packs=
        initial-enabled-packs=vanilla
        key-rotation-period-seconds=60
        level-name=world
        level-seed=
        level-type=minecraft\:normal
        log-ips=true
        management-server-allowed-origins=
        management-server-enabled=false
        management-server-host=localhost
        management-server-port=0
        management-server-secret=SECRET
        management-server-tls-enabled=true
        management-server-tls-keystore=
        management-server-tls-keystore-password=
        max-chained-neighbor-updates=1000000
        max-players=20
        max-tick-time=60000
        max-world-size=29999984
        motd=A Minecraft Server
        network-compression-threshold=256
        online-mode=true
        op-permission-level=4
        pause-when-empty-seconds=60
        player-idle-timeout=0
        prevent-proxy-connections=false
        query.port=25565
        rate-limit=0
        rcon.password=
        rcon.port=25575
        region-file-compression=deflate
        require-resource-pack=false
        resource-pack=
        resource-pack-id=
        resource-pack-prompt=
        resource-pack-sha1=
        server-ip=
        server-port=25565
        simulation-distance=10
        spawn-protection=16
        status-contact-details=
        status-heartbeat-interval=0
        sync-chunk-writes=true
        text-filtering-config=
        text-filtering-version=0
        use-native-transport=true
        view-distance=10
        white-list=true
    ";

    #[test]
    fn only_a_lost_value_is_not_kept() {
        for (key, old) in [
            ("online-mode", "FALSE"),
            ("level-type", "FLAT"),
            ("difficulty", "5"),
            ("difficulty", "+1"),
            ("gamemode", "1"),
            ("max-tick-time", "+007"),
        ] {
            let (_, saved) = load(&format!("{key}={old}"));
            let new = &saved.0[key];
            assert_ne!(new, old, "{key}");
            assert!(keeps_value(key, old, new), "{key}={old} -> {new}");
        }
        for (key, old) in [
            ("online-mode", "yes"),
            ("difficulty", "HARD"),
            ("gamemode", "99"),
            ("max-players", "many"),
            ("max-players", " 5"),
            ("op-permission-level", "9"),
            ("entity-broadcast-range-percentage", "5000"),
            // What follows the object, and a repeated key, are dropped.
            ("generator-settings", r#"{"lakes":true}},"biome":"a"}"#),
            ("generator-settings", r#"{"lakes":true,"lakes":false}"#),
        ] {
            let (_, saved) = load(&format!(
                "{key}={}",
                old.replace(' ', "\\ ").replace(':', "\\:")
            ));
            let new = &saved.0[key];
            assert!(!keeps_value(key, old, new), "{key}={old} -> {new}");
        }
    }

    #[test]
    fn defaults_fill_an_empty_file() {
        let (config, mut properties) = load("");
        let secret = config.management_server_secret.0;
        assert_eq!(secret.len(), 40);
        assert!(secret.bytes().all(|b| b.is_ascii_alphanumeric()));
        assert_ne!(secret, load("").0.management_server_secret.0);
        assert_eq!(properties.0["management-server-secret"], secret);

        properties
            .0
            .insert("management-server-secret".into(), "SECRET".into());
        let written = properties.serialize("", std::time::UNIX_EPOCH);
        let written: Vec<_> = written.lines().skip(2).collect();
        let expected: Vec<_> = VANILLA_DEFAULTS.lines().map(str::trim).collect();
        assert_eq!(written, expected[1..expected.len() - 1]);
    }

    #[test]
    fn the_typed_defaults_match_the_written_ones() {
        // Reading the written defaults back gives the same settings.
        let (first, properties) = load("");
        let (second, _) = load(&properties.serialize("", std::time::UNIX_EPOCH));
        assert_eq!(format!("{first:?}"), format!("{second:?}"));
    }

    #[test]
    fn debug_hides_secrets() {
        let text = "management-server-secret=hunter1\nrcon.password=hunter2\n\
                    management-server-tls-keystore-password=hunter3\ntext-filtering-config=hunter4";
        let (config, properties) = load(text);
        assert!(!format!("{config:?}{properties:?}").contains("hunter"));
    }

    #[test]
    fn invalid_values_become_defaults_and_bounds_apply() {
        let (_, p) = load(
            "server-port=25565 \nmax-players=2147483648\nview-distance=+007\nonline-mode=yes\n\
             hardcore=TrUe\nmax-world-size=0\nop-permission-level=9\n\
             function-permission-level=x\nentity-broadcast-range-percentage=-5\n\
             max-tick-time=-1\nmanagement-server-secret=\nlevel-type=FLAT\ncustom=kept",
        );
        for (key, expected) in [
            ("server-port", "25565"),
            ("max-players", "20"),
            ("view-distance", "7"),
            ("online-mode", "false"),
            ("hardcore", "true"),
            ("max-world-size", "1"),
            ("op-permission-level", "4"),
            ("function-permission-level", "2"),
            ("entity-broadcast-range-percentage", "10"),
            ("max-tick-time", "-1"),
            ("management-server-secret", ""),
            ("level-type", "flat"),
            ("custom", "kept"),
        ] {
            assert_eq!(p.0[key], expected, "{key}");
        }
    }

    #[test]
    fn difficulty_and_gamemode() {
        for (input, difficulty, gamemode) in [
            ("0", Difficulty::Peaceful, GameMode::Survival),
            ("3", Difficulty::Hard, GameMode::Spectator),
            ("5", Difficulty::Easy, GameMode::Survival),
            ("-1", Difficulty::Hard, GameMode::Survival),
            ("hard", Difficulty::Hard, GameMode::Survival),
            ("creative", Difficulty::Easy, GameMode::Creative),
            ("HARD", Difficulty::Easy, GameMode::Survival),
            ("٢", Difficulty::Normal, GameMode::Adventure),
        ] {
            let (config, _) = load(&format!("difficulty={input}\ngamemode={input}"));
            assert_eq!(
                (config.difficulty, config.gamemode),
                (difficulty, gamemode),
                "{input}"
            );
        }
    }

    #[test]
    fn initial_packs_are_lists() {
        let (config, p) = load("");
        assert_eq!(config.initial_enabled_packs, ["vanilla"]);
        assert_eq!(config.initial_disabled_packs, [""]);
        assert_eq!(p.0["initial-enabled-packs"], "vanilla");
        // Cut at the commas, each name trimmed, and written back as it was.
        let (config, p) =
            load("initial-enabled-packs=vanilla, file/a.zip ,\ninitial-disabled-packs= b ");
        assert_eq!(config.initial_enabled_packs, ["vanilla", "file/a.zip", ""]);
        assert_eq!(config.initial_disabled_packs, ["b"]);
        assert_eq!(p.0["initial-enabled-packs"], "vanilla, file/a.zip ,");
    }

    #[test]
    fn legacy_keys_are_removed() {
        let (config, p) = load("announce-player-achievements=true\nresource-pack-hash=abc");
        assert_eq!(config.announce_player_achievements, Some(true));
        assert_eq!(config.resource_pack_hash.as_deref(), Some("abc"));
        // Read for the pack before it is removed, the booleans as they are written back.
        let (config, _) =
            load("resource-pack=a\nresource-pack-hash=abc\nrequire-resource-pack=TRUE");
        let pack = config.server_pack.unwrap();
        assert_eq!((pack.hash.as_str(), pack.required), ("abc", true));
        assert!(!p.0.contains_key("announce-player-achievements"));
        assert!(!p.0.contains_key("resource-pack-hash"));
    }

    #[test]
    fn generator_settings_are_compacted() {
        let (config, p) = load("generator-settings={ \"a\" : 1E5 }");
        assert_eq!(p.0["generator-settings"], r#"{"a":1E5}"#);
        assert_eq!(config.generator_settings.to_string(), r#"{"a":1E5}"#);
        assert_eq!(load("generator-settings=").1.0["generator-settings"], "{}");
    }

    #[test]
    fn values_vanilla_throws_on() {
        for text in [
            "entity-broadcast-range-percentage=",
            "entity-broadcast-range-percentage=x",
            "generator-settings=[1]",
        ] {
            let mut properties = Properties::parse(text).unwrap();
            assert!(Config::load(&mut properties).is_err(), "{text}");
        }
    }

    #[test]
    fn seeds() {
        assert_eq!(parse_seed("  "), None);
        assert_eq!(parse_seed(" -42 "), Some(-42));
        // "abc".hashCode()
        assert_eq!(parse_seed("abc"), Some(96354));
    }
}
