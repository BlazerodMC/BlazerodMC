//! The settings which the user changed and which change nothing here: each is said once, at the
//! start.

use crate::config::Config;

/// One warning per such setting of `server.properties`.
pub fn settings(config: &Config) -> Vec<String> {
    let c = config;
    // Whether the value was changed, the key, and why it changes nothing.
    let settings: [(bool, &str, &str); 10] = [
        (c.enforce_whitelist, "enforce-whitelist", NOT_YET),
        (c.op_permission_level != 4, "op-permission-level", NOT_YET),
        (
            c.function_permission_level != 2,
            "function-permission-level",
            NOT_YET,
        ),
        (
            c.max_world_size != 29_999_984,
            "max-world-size",
            "is only partly supported: no block changes past the border, but players may cross it unharmed",
        ),
        (
            c.management_server_enabled,
            "management-server-enabled",
            "starts nothing: the management server does not exist yet",
        ),
        (
            !c.text_filtering_config.0.is_empty(),
            "text-filtering-config",
            NOT_YET,
        ),
        (
            c.announce_player_achievements == Some(false),
            "announce-player-achievements",
            NOT_YET,
        ),
        (c.enable_jmx_monitoring, "enable-jmx-monitoring", NEVER),
        (!c.use_native_transport, "use-native-transport", NEVER),
        (
            c.status_heartbeat_interval > 0,
            "status-heartbeat-interval",
            NOT_YET,
        ),
    ];
    let changed = settings.into_iter().filter(|setting| setting.0);
    changed
        .map(|(_, key, why)| format!("server.properties: `{key}` {why}"))
        .collect()
}

const NOT_YET: &str = "is not supported yet and has no effect";
/// A feature of the Java runtime (`docs/ARCHITECTURE.md`).
const NEVER: &str = "has no effect in BlazerodMC";

#[cfg(test)]
mod tests {
    use super::*;
    use crate::properties::Properties;

    fn warnings(text: &str) -> Vec<String> {
        let mut properties = Properties::parse(text).unwrap();
        settings(&Config::load(&mut properties).unwrap())
    }

    #[test]
    fn only_a_changed_setting_without_effect_is_said() {
        assert_eq!(warnings(""), [""; 0]);
        // Settings which work are not named, whatever their value.
        assert_eq!(
            warnings("max-players=3\nwhite-list=false\nhardcore=true\nspawn-protection=5"),
            [""; 0]
        );
        // Nor those which ask for what is done already.
        let asked = "announce-player-achievements=true\nstatus-heartbeat-interval=-5";
        assert_eq!(warnings(asked), [""; 0]);
        for (line, key) in [
            ("enforce-whitelist=true", "enforce-whitelist"),
            ("op-permission-level=2", "op-permission-level"),
            ("function-permission-level=4", "function-permission-level"),
            ("max-world-size=1000", "max-world-size"),
            (
                "management-server-enabled=true",
                "management-server-enabled",
            ),
            ("text-filtering-config=a", "text-filtering-config"),
            (
                "announce-player-achievements=false",
                "announce-player-achievements",
            ),
            ("enable-jmx-monitoring=true", "enable-jmx-monitoring"),
            ("use-native-transport=false", "use-native-transport"),
            ("status-heartbeat-interval=5", "status-heartbeat-interval"),
        ] {
            let found = warnings(line);
            assert!(
                found.len() == 1 && found[0].contains(&format!("`{key}`")),
                "{line}: {found:?}"
            );
        }
    }
}
