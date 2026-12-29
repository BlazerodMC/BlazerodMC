//! `java.util.Date.toString()` in the local time zone, as `Properties.store` writes it.
//!
//! Java takes day and month names in English and the zone name from its own `Locale.US`
//! data, which neither Windows nor the system `tzdata` holds: `cargo xtask vanilla` asks
//! the installed Java for them. Its other zones, and those it does not know, are written
//! `GMT+05:45`, or `GMT` at offset zero.
//! So is a named zone at an offset neither of its names stands for: the offset and the zone
//! can come from different sources, and the name must never contradict the time.

use std::time::SystemTime;

use chrono::{DateTime, FixedOffset, Local, Offset, TimeZone, Utc};

pub(super) fn java_date(time: SystemTime) -> String {
    let (zone, utc, offset) = here(time);
    let name = zone_name(&zone, offset);
    let local = utc.with_timezone(&offset);
    format!(
        "{} {name} {}",
        local.format("%a %b %d %H:%M:%S"),
        local.format("%Y")
    )
}

/// `yyyy-MM-dd 'at' HH:mm:ss z`, as `PlayerList` writes the end of a ban.
pub(crate) fn java_ban_date(time: SystemTime) -> String {
    let (zone, utc, offset) = here(time);
    ban_date(&zone, utc, offset)
}

/// With `Locale.ROOT`, `z` is not the abbreviation of `Date.toString`: a few zones of
/// Java 25 have a name, the others are written from their offset.
fn ban_date(zone: &str, utc: DateTime<Utc>, offset: FixedOffset) -> String {
    let minutes = offset.local_minus_utc() / 60;
    let name = match (zone, minutes) {
        (
            "Etc/UCT" | "Etc/UTC" | "Etc/Universal" | "Etc/Zulu" | "UCT" | "UTC" | "Universal"
            | "Zulu",
            _,
        ) => "UTC".to_owned(),
        ("America/Indiana/Indianapolis", -300) => "EST".to_owned(),
        ("America/Indiana/Indianapolis", -240) => "EDT".to_owned(),
        ("Europe/Kyiv" | "Asia/Famagusta", 120) => "EET".to_owned(),
        ("Europe/Kyiv" | "Asia/Famagusta", 180) => "EEST".to_owned(),
        ("Europe/Kirov", 180) => "MSK".to_owned(),
        // Where summer time became the standard one, Java adds its hour a second time.
        ("America/Rainy_River" | "America/Winnipeg" | "Canada/Central", -300)
        | (
            "America/Edmonton" | "America/Inuvik" | "America/Yellowknife" | "Canada/Mountain",
            -360,
        )
        | ("America/Vancouver" | "Canada/Pacific", -420) => from_offset((minutes + 60) * 60),
        _ => from_offset(minutes * 60),
    };
    let local = utc.with_timezone(&offset);
    format!("{} {name}", local.format("%Y-%m-%d at %H:%M:%S"))
}

/// `GMT`, or `GMT±hh:mm`.
fn from_offset(seconds: i32) -> String {
    if seconds == 0 {
        return "GMT".to_owned();
    }
    let sign = if seconds < 0 { '-' } else { '+' };
    let minutes = seconds.unsigned_abs() / 60;
    format!("GMT{sign}{:02}:{:02}", minutes / 60, minutes % 60)
}

/// The local zone, its ID empty if unknown, `time` and its offset there.
fn here(time: SystemTime) -> (String, DateTime<Utc>, FixedOffset) {
    let utc = DateTime::<Utc>::from(time);
    // Offset zero, so UTC, when the zone of the system cannot be read.
    let offset = Local.offset_from_utc_datetime(&utc.naive_utc()).fix();
    let tz = std::env::var_os("TZ").filter(|_| cfg!(unix));
    let tz = tz.as_deref().map(|tz| tz.to_string_lossy());
    let zone = zone_id(tz.as_deref(), || iana_time_zone::get_timezone().ok());
    (zone.unwrap_or_default(), utc, offset)
}

/// The zone to name: on Unix `TZ` comes first, empty or not, as for `chrono`, which takes
/// an empty one as UTC where Java ignores it. For a zone the system lacks, `chrono` takes
/// the offset of another one, and `format` only uses a name that fits it.
fn zone_id(tz: Option<&str>, system: impl FnOnce() -> Option<String>) -> Option<String> {
    let Some(tz) = tz else {
        return system();
    };
    let tz = tz.strip_prefix(':').unwrap_or(tz);
    Some(tz.strip_prefix("posix/").unwrap_or(tz).to_owned())
}

fn zone_name(zone: &str, offset: FixedOffset) -> String {
    let seconds = offset.local_minus_utc();
    let named = NAMED.binary_search_by_key(&zone, |&(id, ..)| id);
    let name = named.ok().and_then(|at| {
        let (_, standard, summer, minutes) = NAMED[at];
        // How far ahead of the standard offset the summer name stands.
        let ahead = match zone {
            "Antarctica/Troll" => 120,
            _ if standard == summer => 0,
            _ => 60,
        };
        if seconds == minutes * 60 {
            Some(standard)
        } else {
            (seconds == (minutes + ahead) * 60).then_some(summer)
        }
    });
    match name {
        Some(name) => name.to_owned(),
        None => from_offset(seconds),
    }
}

// `NAMED`: ID, standard name, summer name and standard offset in minutes of the zones that the
// Java of `cargo xtask vanilla` names, sorted by ID.
include!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../data/generated/run cargo xtask vanilla/zones.rs"
));

#[cfg(test)]
mod tests {
    use super::*;

    /// Zone, seconds since the epoch, offset and `Date.toString()`, all from JDK 25.
    #[rustfmt::skip]
    #[test]
    fn same_as_java() {
        let vectors = [
            ("Europe/Paris", 1774745999, 3600, "Sun Mar 29 01:59:59 CET 2026"),
            ("Europe/Paris", 1774746000, 7200, "Sun Mar 29 03:00:00 CEST 2026"),
            ("Europe/Paris", 1792889999, 7200, "Sun Oct 25 02:59:59 CEST 2026"),
            ("Europe/Paris", 1792890000, 3600, "Sun Oct 25 02:00:00 CET 2026"),
            ("Europe/Dublin", 1782907200, 3600, "Wed Jul 01 13:00:00 IST 2026"),
            ("Europe/Dublin", 1796126400, 0, "Tue Dec 01 12:00:00 GMT 2026"),
            ("America/New_York", 1772953200, -14400, "Sun Mar 08 03:00:00 EDT 2026"),
            ("America/St_Johns", 1767225600, -12600, "Wed Dec 31 20:30:00 NST 2025"),
            ("Australia/Sydney", 1798747200, 39600, "Fri Jan 01 07:00:00 AEDT 2027"),
            ("Antarctica/Troll", 1782864000, 7200, "Wed Jul 01 02:00:00 GMT 2026"),
            ("Asia/Kathmandu", 1782864000, 20700, "Wed Jul 01 05:45:00 GMT+05:45 2026"),
            ("America/Sao_Paulo", 1782864000, -10800, "Tue Jun 30 21:00:00 GMT-03:00 2026"),
            ("America/Scoresbysund", 1782864000, -3600, "Tue Jun 30 23:00:00 GMT-01:00 2026"),
            ("Pacific/Chatham", 1767225600, 49500, "Thu Jan 01 13:45:00 GMT+13:45 2026"),
            ("Etc/UTC", 951825599, 0, "Tue Feb 29 11:59:59 UTC 2000"),
            ("GMT", 0, 0, "Thu Jan 01 00:00:00 GMT 1970"),
            ("Africa/Windhoek", 1800014400, 7200, "Fri Jan 15 14:00:00 CAT 2027"),
            ("Pacific/Auckland", 1798761600, 46800, "Fri Jan 01 13:00:00 NZDT 2027"),
            // Not from Java: the offset is not one the zone's names stand for, in any
            // `tzdata`, whether or not it has their summer time as standard.
            ("America/Vancouver", 1800014400, -32400, "Fri Jan 15 03:00:00 GMT-09:00 2027"),
            ("America/Winnipeg", 1800014400, -25200, "Fri Jan 15 05:00:00 GMT-07:00 2027"),
            ("America/Edmonton", 1800014400, -28800, "Fri Jan 15 04:00:00 GMT-08:00 2027"),
            ("US/Pacific", 1800014400, 0, "Fri Jan 15 12:00:00 GMT 2027"),
            ("Europe/Paris", 1800014400, 0, "Fri Jan 15 12:00:00 GMT 2027"),
            ("Africa/Maputo", 1800014400, 10800, "Fri Jan 15 15:00:00 GMT+03:00 2027"),
        ];
        for (zone, seconds, offset, expected) in vectors {
            let utc = DateTime::from_timestamp(seconds, 0).unwrap();
            let offset = FixedOffset::east_opt(offset).unwrap();
            assert_eq!(written(zone, utc, offset), expected, "{zone}");
        }
    }

    fn written(zone: &str, utc: DateTime<Utc>, offset: FixedOffset) -> String {
        let local = utc.with_timezone(&offset);
        let name = zone_name(zone, offset);
        format!(
            "{} {name} {}",
            local.format("%a %b %d %H:%M:%S"),
            local.format("%Y")
        )
    }

    /// What `SimpleDateFormat("yyyy-MM-dd 'at' HH:mm:ss z", Locale.ROOT)` of Java 25.0.5
    /// writes.
    #[test]
    fn the_end_of_a_ban_is_written_as_java_writes_it() {
        const WINTER: i64 = 1_800_014_400;
        const SUMMER: i64 = 1_815_739_200;
        for (zone, seconds, offset, expected) in [
            (
                "Europe/Paris",
                WINTER,
                3600,
                "2027-01-15 at 13:00:00 GMT+01:00",
            ),
            (
                "Europe/Paris",
                SUMMER,
                7200,
                "2027-07-16 at 14:00:00 GMT+02:00",
            ),
            ("UTC", WINTER, 0, "2027-01-15 at 12:00:00 UTC"),
            ("Etc/UTC", SUMMER, 0, "2027-07-16 at 12:00:00 UTC"),
            (
                "America/New_York",
                WINTER,
                -18000,
                "2027-01-15 at 07:00:00 GMT-05:00",
            ),
            (
                "America/New_York",
                SUMMER,
                -14400,
                "2027-07-16 at 08:00:00 GMT-04:00",
            ),
            (
                "Asia/Kolkata",
                WINTER,
                19800,
                "2027-01-15 at 17:30:00 GMT+05:30",
            ),
            (
                "America/Sao_Paulo",
                WINTER,
                -10800,
                "2027-01-15 at 09:00:00 GMT-03:00",
            ),
            ("Europe/London", WINTER, 0, "2027-01-15 at 12:00:00 GMT"),
            (
                "America/St_Johns",
                SUMMER,
                -9000,
                "2027-07-16 at 09:30:00 GMT-02:30",
            ),
            ("Europe/Kyiv", SUMMER, 10800, "2027-07-16 at 15:00:00 EEST"),
            ("Europe/Kirov", WINTER, 10800, "2027-01-15 at 15:00:00 MSK"),
            (
                "America/Indiana/Indianapolis",
                WINTER,
                -18000,
                "2027-01-15 at 07:00:00 EST",
            ),
            (
                "America/Vancouver",
                WINTER,
                -25200,
                "2027-01-15 at 05:00:00 GMT-06:00",
            ),
            (
                "America/Winnipeg",
                SUMMER,
                -18000,
                "2027-07-16 at 07:00:00 GMT-04:00",
            ),
            (
                "America/Edmonton",
                WINTER,
                -21600,
                "2027-01-15 at 06:00:00 GMT-05:00",
            ),
        ] {
            let utc = DateTime::from_timestamp(seconds, 0).unwrap();
            let offset = FixedOffset::east_opt(offset).unwrap();
            assert_eq!(ban_date(zone, utc, offset), expected, "{zone}");
        }
    }

    #[test]
    fn unknown_zone_is_written_from_its_offset() {
        let at = |offset| {
            written(
                "",
                DateTime::UNIX_EPOCH,
                FixedOffset::east_opt(offset).unwrap(),
            )
        };
        assert_eq!(at(0), "Thu Jan 01 00:00:00 GMT 1970");
        assert_eq!(at(-34_200), "Wed Dec 31 14:30:00 GMT-09:30 1969");
    }

    #[test]
    fn tz_names_the_zone_before_the_system() {
        let system = || Some("Asia/Tokyo".to_owned());
        assert_eq!(zone_id(None, system).as_deref(), Some("Asia/Tokyo"));
        assert_eq!(zone_id(None, || None), None);
        for (tz, expected) in [
            ("Europe/Paris", "Europe/Paris"),
            (":Europe/Paris", "Europe/Paris"),
            (":posix/Europe/Paris", "Europe/Paris"),
            ("", ""),
        ] {
            assert_eq!(zone_id(Some(tz), system).as_deref(), Some(expected));
        }
    }

    /// Runs itself again with `TZ` set, which `chrono` only follows on Unix.
    #[cfg(unix)]
    #[test]
    fn stored_date_is_in_the_zone_of_tz() {
        const CHILD: &str = "BLAZEROD_DATE_CHILD";
        // 2027-01-15 12:00 UTC.
        let time = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_800_014_400);
        if std::env::var_os(CHILD).is_some() {
            let properties = crate::properties::Properties::default();
            let text = properties.serialize("", time);
            std::io::Write::write_all(&mut std::io::stdout(), text.as_bytes()).unwrap();
            return;
        }
        let name = "properties::date::tests::stored_date_is_in_the_zone_of_tz";
        for (tz, expected) in [
            ("Europe/Paris", "#Fri Jan 15 13:00:00 CET 2027"),
            (":Asia/Kathmandu", "#Fri Jan 15 17:45:00 GMT+05:45 2027"),
            ("", "#Fri Jan 15 12:00:00 GMT 2027"),
        ] {
            let child = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", name, "--nocapture"])
                .envs([(CHILD, "1"), ("TZ", tz)])
                .output()
                .unwrap();
            let printed = String::from_utf8_lossy(&child.stdout);
            assert!(
                printed.lines().any(|line| line == expected),
                "{tz:?}: {printed}"
            );
        }
    }
}
