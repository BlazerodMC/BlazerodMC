use std::net::Ipv4Addr;

use super::*;
use crate::network::offline_uuid;
use crate::properties::Properties;
use crate::scratch::Scratch;
use crate::test_dir;

const UUID: &str = "b50ad385-829d-3141-a216-7e7d7539ba7f";
const NOTCH: u128 = 0xb50a_d385_829d_3141_a216_7e7d_7539_ba7f;
const IP: IpAddr = IpAddr::V4(Ipv4Addr::new(127, 0, 0, 1));

fn load(dir: &Path, properties: &str) -> Result<Lists, String> {
    let config = Config::load(&mut Properties::parse(properties).unwrap()).unwrap();
    Lists::load(dir, &config)
}

/// A server directory holding these files.
fn directory(name: &str, files: &[(&str, &str)]) -> Scratch {
    let dir = test_dir(name);
    for (file, content) in files {
        std::fs::write(dir.join(file), content).unwrap();
    }
    dir
}

fn entry(fields: &str) -> String {
    format!(r#"[{{"uuid":"{UUID}","name":"Notch"{fields}}}]"#)
}

fn key(refusal: Option<Text>) -> String {
    refusal.map_or_else(String::new, |text| text.to_json())
}

#[test]
fn the_checks_come_in_the_order_of_vanilla() {
    let ban = entry("");
    let ip = r#"[{"ip":"127.0.0.1","reason":"spam"}]"#;
    let mut files = vec![
        ("banned-players.json", ban.as_str()),
        ("banned-ips.json", ip),
    ];
    let refused = |name: &str, files: &[(&str, &str)], online| {
        let dir = directory(name, files);
        let lists = load(&dir, "max-players=1").unwrap();
        let refusal = key(lists.refusal(NOTCH, IP, online));
        std::fs::remove_dir_all(dir).unwrap();
        refusal
    };
    let banned = r#"{"translate":"multiplayer.disconnect.banned.reason","with":[{"translate":"multiplayer.disconnect.banned.reason.default"}]}"#;
    assert_eq!(refused("lists-ban", &files, 1), banned);
    files.remove(0);
    // The whitelist is on by default.
    let unlisted = r#"{"translate":"multiplayer.disconnect.not_whitelisted"}"#;
    assert_eq!(refused("lists-white", &files, 1), unlisted);
    let listed = entry("");
    files.push(("whitelist.json", &listed));
    let by_ip = r#"{"translate":"multiplayer.disconnect.banned_ip.reason","with":["spam"]}"#;
    assert_eq!(refused("lists-ip", &files, 1), by_ip);
    files.remove(0);
    let full = r#"{"translate":"multiplayer.disconnect.server_full"}"#;
    assert_eq!(refused("lists-full", &files, 1), full);
    assert_eq!(refused("lists-room", &files, 0), "");
}

#[test]
fn operators_pass_the_whitelist_and_maybe_the_limit() {
    for (bypasses, passes) in [
        ("true", true),
        ("\"TRUE\"", true),
        ("false", false),
        ("1", false),
    ] {
        let ops = entry(&format!(r#","level":4,"bypassesPlayerLimit":{bypasses}"#));
        let dir = directory("lists-ops", &[("ops.json", &ops)]);
        let lists = load(&dir, "max-players=0").unwrap();
        assert_eq!(lists.refusal(NOTCH, IP, 0).is_none(), passes, "{bypasses}");
        std::fs::remove_dir_all(dir).unwrap();
    }
}

#[test]
fn a_ban_lasts_until_its_date() {
    for (expires, held) in [
        ("forever", true),
        ("2000-01-01 00:00:00 +0000", false),
        ("2999-01-01 00:00:00 +0100", true),
        // Not as vanilla writes it: kept for ever.
        ("2000-01-01", true),
        ("2000-1-01 00:00:00 +0000", true),
    ] {
        let ban = entry(&format!(r#","expires":"{expires}""#));
        let dir = directory("lists-expiry", &[("banned-players.json", &ban)]);
        let lists = load(&dir, "white-list=false").unwrap();
        let refusal = key(lists.refusal(NOTCH, IP, 0));
        assert_eq!(!refusal.is_empty(), held, "{expires}");
        let dated = refusal.contains("banned.expiration");
        assert_eq!(dated, expires.starts_with("2999"), "{refusal}");
        std::fs::remove_dir_all(dir).unwrap();
    }
}

#[test]
fn absent_lists_are_created_and_others_are_never_written() {
    let written = " [ ] ";
    let dir = directory(
        "lists-files",
        &[("ops.json", written), ("whitelist.json", "")],
    );
    load(&dir, "").unwrap();
    for (file, content) in [
        ("banned-players.json", "[]"),
        ("banned-ips.json", "[]"),
        ("ops.json", written),
        ("whitelist.json", ""),
    ] {
        assert_eq!(std::fs::read_to_string(dir.join(file)).unwrap(), content);
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn what_cannot_be_applied_stops_the_start_and_is_kept() {
    let bad_uuid = r#"[{"uuid":"1-1-1-1-1","name":"a"}]"#;
    let no_name = format!(r#"[{{"uuid":"{UUID}"}}]"#);
    let no_ip = r#"[{"reason":"x"}]"#;
    let bad_reason = entry(r#","reason":null"#);
    for (file, content) in [
        ("banned-players.json", "[{"),
        ("banned-players.json", "{}"),
        ("banned-players.json", "[1]"),
        ("banned-players.json", bad_uuid),
        ("banned-players.json", &no_name),
        ("banned-players.json", &bad_reason),
        ("banned-ips.json", no_ip),
        ("whitelist.json", "nonsense"),
        ("ops.json", bad_uuid),
        ("banned-players.txt", "Notch"),
    ] {
        let dir = directory("lists-bad", &[(file, content)]);
        let error = load(&dir, "").expect_err(content);
        assert!(error.contains(file), "{error}");
        assert_eq!(std::fs::read_to_string(dir.join(file)).unwrap(), content);
        std::fs::remove_dir_all(dir).unwrap();
    }
    // Not a file that can be read.
    let dir = test_dir("lists-unreadable");
    std::fs::create_dir(dir.join("banned-players.json")).unwrap();
    assert!(load(&dir, "").is_err());
    std::fs::remove_dir_all(dir).unwrap();
}

/// A dual stack socket gives an IPv4 address in an IPv6 one.
#[test]
fn a_ban_of_an_address_holds_however_it_arrives() {
    let bans = r#"[{"ip":"127.0.0.1"},{"ip":"::1"}]"#;
    let dir = directory("lists-mapped", &[("banned-ips.json", bans)]);
    let lists = load(&dir, "white-list=false").unwrap();
    for ip in ["127.0.0.1", "::ffff:127.0.0.1", "::1"] {
        assert!(
            lists.refusal(NOTCH, ip.parse().unwrap(), 0).is_some(),
            "{ip}"
        );
    }
    assert!(lists.refusal(NOTCH, "::2".parse().unwrap(), 0).is_none());
    std::fs::remove_dir_all(dir).unwrap();
}

/// Vanilla compares text, and applies no ban of an IPv6 address at all.
#[test]
fn only_the_canonical_writing_of_an_address_can_match() {
    for (ip, matches) in [
        ("127.0.0.1", true),
        ("2001:db8::1", true),
        ("2001:DB8::1", false),
        ("2001:db8:0:0:0:0:0:1", false),
        ("::ffff:127.0.0.1", false),
        ("[::1]", false),
        ("localhost", false),
    ] {
        assert_eq!(is_address(ip), matches, "{ip}");
    }
}

#[test]
fn only_the_listed_players_are_operators() {
    let ops = entry(r#","level":4"#);
    let dir = directory("lists-op", &[("ops.json", &ops)]);
    let lists = load(&dir, "").unwrap();
    assert_eq!(lists.operators(), HashMap::from([(NOTCH, 4)]));
    std::fs::remove_dir_all(dir).unwrap();
}

/// `ServerOpListEntry`: absent is level 0, and `PermissionLevel.byId` clamps.
#[test]
fn an_operator_has_the_level_written_clamped_or_none() {
    let cases = [
        ("", 0),
        (r#","level":2"#, 2),
        (r#","level":7"#, 4),
        (r#","level":-1"#, 0),
    ];
    for (i, (fields, level)) in cases.into_iter().enumerate() {
        let ops = entry(fields);
        let dir = directory(&format!("lists-level-{i}"), &[("ops.json", &ops)]);
        let lists = load(&dir, "").unwrap();
        assert_eq!(
            lists.operators(),
            HashMap::from([(NOTCH, level)]),
            "{fields}"
        );
        std::fs::remove_dir_all(dir).unwrap();
    }
}

/// The names given to vanilla's classes, in the order they were added.
const NAMES: [&str; 14] = [
    "Notch",
    "jeb_",
    "a'=<>&\"\\",
    "Dinnerbone",
    "Grumm",
    "p5",
    "p6",
    "p7",
    "p8",
    "p9",
    "p10",
    "p11",
    "p12",
    "p13",
];

/// `ServerOpList`, `UserWhiteList` and `CachedUserNameToIdResolver` of 26.4.1, given these
/// players by a program calling them, wrote these files.
#[test]
fn the_files_are_those_vanilla_writes() {
    let dir = directory("lists-written", &[]);
    let mut lists = load(&dir, "op-permission-level=4\nonline-mode=false").unwrap();
    let id = |name: &str| offline_uuid(name).0;
    for name in NAMES {
        lists.list(id(name), name);
    }
    // The levels and the bypass cannot be given by a command: read them from a file.
    let entry = |name: &str, level: u8, bypasses: bool| {
        let name_json = Value::from(name);
        let uuid = hyphenated(id(name));
        format!(
            r#"{{"uuid":"{uuid}","name":{name_json},"level":{level},"bypassesPlayerLimit":{bypasses}}}"#
        )
    };
    let ops = [
        entry("Notch", 4, false),
        entry("jeb_", 3, true),
        entry(NAMES[2], 2, false),
    ];
    std::fs::write(dir.join("ops.json"), format!("[{}]", ops.join(","))).unwrap();
    let ordered = [
        "p9",
        "p10",
        "p8",
        "Notch",
        "jeb_",
        "p13",
        NAMES[2],
        "Dinnerbone",
        "p12",
        "p11",
        "p7",
        "p6",
        "Grumm",
        "p5",
    ];
    assert_eq!(lists.listed_names(), ordered);
    drop(lists);
    let written = |file: &str| std::fs::read_to_string(dir.join(file)).unwrap();
    let pair = |name: &str| {
        let escaped = match name == NAMES[2] {
            true => r#"a\u0027\u003d\u003c\u003e\u0026\"\\"#,
            false => name,
        };
        let uuid = hyphenated(id(name));
        format!("    \"uuid\": \"{uuid}\",\n    \"name\": \"{escaped}\"")
    };
    let objects: Vec<_> = ordered
        .iter()
        .map(|n| format!("  {{\n{}\n  }}", pair(n)))
        .collect();
    assert_eq!(
        written("whitelist.json"),
        format!("[\n{}\n]", objects.join(",\n"))
    );

    let mut lists = load(&dir, "online-mode=false").unwrap();
    // A change writes the whole file again, as it was.
    lists.op(id("p5"), "p5");
    lists.deop(id("p5"));
    drop(lists);
    let op = |name: &str, level: u8, bypasses: bool| {
        format!(
            "  {{\n{},\n    \"level\": {level},\n    \"bypassesPlayerLimit\": {bypasses}\n  }}",
            pair(name)
        )
    };
    let ops = [
        op("Notch", 4, false),
        op("jeb_", 3, true),
        op(NAMES[2], 2, false),
    ];
    assert_eq!(written("ops.json"), format!("[\n{}\n]", ops.join(",\n")));

    let mut lists = load(&dir, "online-mode=false").unwrap();
    lists.joined(id("Notch"), "Notch", IP);
    lists.joined(id(NAMES[2]), NAMES[2], IP);
    drop(lists);
    let cache = written("usercache.json");
    let expires = &cache[cache.find("expiresOn").unwrap() + 12..][..25];
    let date = chrono::DateTime::parse_from_str(expires, DATE_FORMAT).unwrap();
    let days = (date - chrono::Local::now().fixed_offset()).num_days();
    assert!((27..=31).contains(&days), "{expires}");
    let expected = format!(
        r#"[{{"uuid":"{}","name":"a\u0027\u003d\u003c\u003e\u0026\"\\","expiresOn":"{expires}"}},{{"uuid":"{}","name":"Notch","expiresOn":"#,
        hyphenated(id(NAMES[2])),
        hyphenated(id("Notch")),
    );
    assert!(cache.starts_with(&expected), "{cache}");
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn what_is_not_understood_is_not_erased() {
    let extra = entry(r#","since":{"year":2020},"level":2"#);
    let dir = directory(
        "lists-kept",
        &[
            ("whitelist.json", &extra),
            ("usercache.json", "not json"),
            ("server.properties", "custom=1\nwhite-list=false"),
        ],
    );
    let mut lists = load(&dir, "online-mode=false\nwhite-list=false").unwrap();
    lists.list(1, "one");
    lists.joined(1, "one", IP);
    lists.set_using_whitelist(true);
    lists.reload_whitelist();
    assert_eq!(lists.listed_names().len(), 2);
    // Broken by hand: the list is kept and the file is not written over.
    std::fs::write(dir.join("whitelist.json"), "[{").unwrap();
    lists.reload_whitelist();
    assert_eq!(lists.listed_names().len(), 2);
    lists.list(2, "two");
    drop(lists);
    let written = |file: &str| std::fs::read_to_string(dir.join(file)).unwrap();
    assert_eq!(written("whitelist.json"), "[{");
    assert_eq!(written("usercache.json"), "not json");
    let settings = Properties::parse(&written("server.properties")).unwrap();
    assert_eq!(settings.0["white-list"], "true");
    assert_eq!(settings.0["custom"], "1");

    std::fs::write(dir.join("whitelist.json"), &extra).unwrap();
    let mut lists = load(&dir, "online-mode=false").unwrap();
    lists.list(1, "one");
    drop(lists);
    let kept = written("whitelist.json");
    let entries: Vec<Entry> = serde_json::from_str(&kept).unwrap();
    let old = entries.iter().find(|e| e["name"] == "Notch").unwrap();
    assert_eq!(
        (&old["since"]["year"], &old["level"]),
        (&2020.into(), &2.into())
    );
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_name_is_that_of_who_was_seen_else_its_offline_one() {
    let cache =
        |expires: &str| format!(r#"[{{"uuid":"{UUID}","name":"Notch","expiresOn":"{expires}"}}]"#);
    let fresh = cache("2999-01-01 00:00:00 +0000");
    let dir = directory("lists-cache", &[("usercache.json", &fresh)]);
    let mut lists = load(&dir, "online-mode=false").unwrap();
    assert_eq!(lists.profile("nOTCH"), Some((NOTCH, "Notch".to_owned())));
    let alex = (offline_uuid("Alex").0, "Alex".to_owned());
    assert_eq!(lists.profile("Alex"), Some(alex));
    std::fs::write(
        dir.join("usercache.json"),
        cache("2000-01-01 00:00:00 +0000"),
    )
    .unwrap();
    // Online, without the services nobody else is anybody.
    let mut lists = load(&dir, "online-mode=true").unwrap();
    assert_eq!(lists.profile("Notch"), None);
    assert_eq!(lists.profile("Alex"), None);
    std::fs::remove_dir_all(dir).unwrap();
}

/// What `UserBanList` and `IpBanList` of 26.4.1, given these entries, wrote.
#[test]
fn the_ban_files_are_those_vanilla_writes() {
    let dir = directory("lists-bans", &[]);
    let date = "2026-12-29 10:00:00 +0100";
    let id = |name: &str| offline_uuid(name).0;
    let user = |name: &str, reason: Option<&str>| {
        let reason = reason.map_or_else(String::new, |r| format!(r#","reason":"{r}""#));
        format!(
            r#"{{"uuid":"{}","name":"{name}","created":"{date}","source":"Server","expires":"forever"{reason}}}"#,
            hyphenated(id(name))
        )
    };
    let ip = |ip: &str, reason: Option<&str>| {
        let reason = reason.map_or_else(String::new, |r| format!(r#","reason":"{r}""#));
        format!(r#"{{"ip":"{ip}","created":"{date}","source":"Rcon","expires":"forever"{reason}}}"#)
    };
    let odd = "a <reason> & 'more'";
    let bans = [
        user("Notch", None),
        user("jeb_", Some(odd)),
        user("Grumm", None),
    ];
    let ips = [
        "10.0.0.1",
        "127.0.0.1",
        "192.168.1.20",
        "8.8.8.8",
        "1.2.3.4",
    ];
    let ips = ips.map(|a| ip(a, (!a.starts_with('1')).then_some("spam")));
    std::fs::write(
        dir.join("banned-players.json"),
        format!("[{}]", bans.join(",")),
    )
    .unwrap();
    std::fs::write(dir.join("banned-ips.json"), format!("[{}]", ips.join(","))).unwrap();
    let mut lists = load(&dir, "").unwrap();
    // A change writes the whole file.
    lists.ban(1, "one", "Server", None);
    lists.pardon(1);
    lists.ban_ip("9.9.9.9", "Server", None);
    lists.pardon_ip("9.9.9.9");
    drop(lists);
    let object = |fields: &[(&str, &str)]| {
        let lines: Vec<_> = fields
            .iter()
            .map(|(key, value)| format!("    \"{key}\": \"{value}\""))
            .collect();
        format!("  {{\n{}\n  }}", lines.join(",\n"))
    };
    let player = |name: &str, reason: Option<&str>| {
        let uuid = hyphenated(id(name));
        let mut fields = vec![
            ("uuid", uuid.as_str()),
            ("name", name),
            ("created", date),
            ("source", "Server"),
            ("expires", "forever"),
        ];
        fields.extend(reason.map(|r| ("reason", r)));
        object(&fields)
    };
    let escaped = r"a \u003creason\u003e \u0026 \u0027more\u0027";
    let expected = [
        player("Grumm", None),
        player("Notch", None),
        player("jeb_", Some(escaped)),
    ];
    let written = |file: &str| std::fs::read_to_string(dir.join(file)).unwrap();
    assert_eq!(
        written("banned-players.json"),
        format!("[\n{}\n]", expected.join(",\n"))
    );
    let address = |ip: &str, reason: Option<&str>| {
        let mut fields = vec![
            ("ip", ip),
            ("created", date),
            ("source", "Rcon"),
            ("expires", "forever"),
        ];
        fields.extend(reason.map(|r| ("reason", r)));
        object(&fields)
    };
    let expected = [
        address("8.8.8.8", Some("spam")),
        address("192.168.1.20", None),
        address("1.2.3.4", None),
        address("10.0.0.1", None),
        address("127.0.0.1", None),
    ];
    assert_eq!(
        written("banned-ips.json"),
        format!("[\n{}\n]", expected.join(",\n"))
    );
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn an_expired_ban_is_no_ban_and_what_cannot_be_read_is_kept() {
    let ban = entry(r#","created":"yesterday","expires":"2000-01-01 00:00:00 +0000","note":1"#);
    let soon = r#"[{"ip":"1.2.3.4","expires":"soon"}]"#;
    let dir = directory(
        "lists-expired",
        &[("banned-players.json", &ban), ("banned-ips.json", soon)],
    );
    let mut lists = load(&dir, "").unwrap();
    assert!(!lists.banned(NOTCH) && lists.bans().is_empty());
    assert!(lists.ip_banned("1.2.3.4"));
    lists.ban(2, "two", "Server", None);
    lists.ban_ip("9.9.9.9", "Server", None);
    drop(lists);
    let written = |file: &str| std::fs::read_to_string(dir.join(file)).unwrap();
    let players = written("banned-players.json");
    for kept in [r#""created": "yesterday""#, r#""note": 1"#] {
        assert!(players.contains(kept), "{players}");
    }
    assert!(written("banned-ips.json").contains(r#""expires": "soon""#));
    std::fs::remove_dir_all(dir).unwrap();
}

/// Offline, a command finds a listed player in any case, and two players whose names differ
/// only by it apart.
#[test]
fn offline_a_listed_name_is_found_in_any_case() {
    let dir = directory("lists-case", &[]);
    let mut lists = load(&dir, "online-mode=false\n").unwrap();
    let find = |lists: &mut Lists, name: &str| lists.profile(name).unwrap();
    let notch = find(&mut lists, "Notch");
    assert_eq!(notch, (offline_uuid("Notch").0, "Notch".to_owned()));
    lists.op(notch.0, &notch.1);
    // `deop notch` and `op NOTCH` speak of the same operator.
    for name in ["notch", "NOTCH"] {
        assert_eq!(find(&mut lists, name), notch, "{name}");
    }
    let steve = find(&mut lists, "Steve");
    lists.list(steve.0, &steve.1);
    assert_eq!(find(&mut lists, "steve"), steve);

    // Another player, `steve`, comes: each name is that of its own.
    let other = offline_uuid("steve").0;
    lists.joined(other, "steve", IP);
    assert_eq!(find(&mut lists, "Steve"), steve);
    assert_eq!(find(&mut lists, "steve").0, other);
    lists.list(other, "steve");
    assert_eq!(find(&mut lists, "Steve"), steve);
    lists.joined(steve.0, "Steve", IP);
    assert_eq!(find(&mut lists, "steve").0, other);
    // Seen and listed nowhere.
    for name in ["alex", "Alex"] {
        lists.joined(offline_uuid(name).0, name, IP);
    }
    for name in ["alex", "Alex"] {
        assert_eq!(find(&mut lists, name).0, offline_uuid(name).0, "{name}");
    }
    drop(lists);

    // The lists alone, without anyone seen.
    std::fs::remove_file(dir.join("usercache.json")).unwrap();
    let mut lists = load(&dir, "online-mode=false\n").unwrap();
    assert_eq!(find(&mut lists, "Steve"), steve);
    assert_eq!(find(&mut lists, "steve").0, other);
    assert_eq!(find(&mut lists, "nOtCh"), notch);
    // `pardon` finds who is only in the bans.
    let banned = offline_uuid("Bad").0;
    lists.ban(banned, "Bad", "Server", None);
    assert_eq!(find(&mut lists, "bad"), (banned, "Bad".to_owned()));
    // The ban is written before the directory goes.
    drop(lists);
    std::fs::remove_dir_all(dir).unwrap();
}
