//! The command line of vanilla's `net.minecraft.server.Main`, with `joptsimple`'s syntax:
//! one or two dashes, unambiguous abbreviations, `--name=value`, clusters of one-letter names.

use std::collections::BTreeMap;

use crate::config::parse_int;

/// Option names and whether they take a value.
const OPTIONS: [(&str, bool); 15] = [
    ("nogui", false),
    ("initSettings", false),
    ("demo", false),
    ("bonusChest", false),
    ("forceUpgrade", false),
    ("eraseCache", false),
    ("recreateRegionFiles", false),
    ("safeMode", false),
    ("help", false),
    ("universe", true),
    ("world", true),
    ("port", true),
    ("serverId", true),
    ("jfrProfile", false),
    ("pidFile", true),
];

pub const HELP: &str = "Options:
  --initSettings      Initializes 'server.properties' and 'eula.txt', then quits
  --help              Prints this help
  --pidFile <path>    Writes the process id to a file
  --nogui             No window (there is none anyway)
  --port <port>       Listens on this port instead of 'server-port'
  --serverId <id>     Names the server in its crash reports
  --universe <dir>    Holds the worlds, instead of the working directory
  --world <name>      Opens or creates this world instead of 'level-name'
Recognized but not supported yet:
  --demo --bonusChest --forceUpgrade --eraseCache --recreateRegionFiles --safeMode --jfrProfile";

/// The options given, each with the values it received.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Args(BTreeMap<&'static str, Vec<String>>);

impl Args {
    pub fn parse(args: impl IntoIterator<Item = String>) -> Result<Self, String> {
        let mut parsed = Self::default();
        let mut args = args.into_iter();
        while let Some(arg) = args.next() {
            if arg == "--" {
                break;
            }
            let (long, body) = match arg.strip_prefix("--") {
                Some(body) => (true, body),
                None => match arg.strip_prefix('-') {
                    Some(body) if !body.is_empty() => (false, body),
                    // Vanilla ignores other words, "nogui" included.
                    _ => continue,
                },
            };
            let (name, attached) = match body.split_once('=') {
                Some((name, value)) => (name, Some(value)),
                None => (body, None),
            };
            if let Some(option) = find(name) {
                parsed.add(option, attached, &mut args)?;
            } else if long || body.is_empty() {
                return Err(format!("{name} is not a recognized option"));
            } else {
                for (i, c) in body.char_indices() {
                    let letter = &body[i..i + c.len_utf8()];
                    let option = find(letter)
                        .ok_or_else(|| format!("{letter} is not a recognized option"))?;
                    let rest = &body[i + c.len_utf8()..];
                    if option.1 {
                        let rest = rest.strip_prefix('=').unwrap_or(rest);
                        let rest = (!rest.is_empty()).then_some(rest);
                        parsed.add(option, rest, &mut args)?;
                        break;
                    }
                    parsed.add(option, None, &mut args)?;
                }
            }
        }
        Ok(parsed)
    }

    fn add(
        &mut self,
        (name, takes_value): (&'static str, bool),
        attached: Option<&str>,
        rest: &mut impl Iterator<Item = String>,
    ) -> Result<(), String> {
        let values = self.0.entry(name).or_default();
        if takes_value {
            let value = attached.map(str::to_owned).or_else(|| rest.next());
            values.push(value.ok_or_else(|| format!("Option {name} requires an argument"))?);
        }
        Ok(())
    }

    pub fn has(&self, name: &str) -> bool {
        self.0.contains_key(name)
    }

    /// Like `OptionSet.valueOf`, an option given twice is an error only once its value is read.
    pub fn value(&self, name: &str) -> Result<Option<&str>, String> {
        match self.0.get(name).map(Vec::as_slice) {
            Some([_, _, ..]) => Err(format!("Found multiple arguments for option {name}")),
            values => Ok(values.and_then(|v| v.first()).map(String::as_str)),
        }
    }

    /// The port of `--port`. As in vanilla, a negative one leaves `server-port` in charge.
    pub fn port(&self) -> Result<Option<i32>, String> {
        let port = self.value("port")?.map(|port| {
            parse_int(port).ok_or_else(|| format!("Cannot parse argument '{port}' of option port"))
        });
        Ok(port.transpose()?.filter(|&port| port >= 0))
    }

    /// Checks the values vanilla reads after the EULA.
    pub fn check_values(&self) -> Result<(), String> {
        for name in ["universe", "world", "serverId"] {
            self.value(name)?;
        }
        self.port().map(drop)
    }

    /// The options given that change nothing yet.
    pub fn unsupported(&self) -> impl Iterator<Item = &'static str> {
        let supported = [
            "nogui",
            "initSettings",
            "help",
            "pidFile",
            "port",
            "serverId",
            "universe",
            "world",
        ];
        self.0
            .keys()
            .copied()
            .filter(move |n| !supported.contains(n))
    }
}

/// An exact name, or else the only name starting with `name`.
fn find(name: &str) -> Option<(&'static str, bool)> {
    let exact = OPTIONS.iter().find(|o| o.0 == name);
    let mut prefixed = OPTIONS.iter().filter(|o| o.0.starts_with(name));
    let unique = match (prefixed.next(), prefixed.next()) {
        (only, None) if !name.is_empty() => only,
        _ => None,
    };
    exact.or(unique).copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Result<Args, String> {
        Args::parse(args.iter().map(|&a| a.to_owned()))
    }

    fn names(args: &[&str]) -> Vec<&'static str> {
        parse(args).unwrap().0.into_keys().collect()
    }

    #[test]
    fn every_option_is_recognized_with_its_value() {
        for (name, takes_value) in OPTIONS {
            let args = parse(&[&format!("--{name}"), "v"]).unwrap();
            assert_eq!(args.value(name), Ok(takes_value.then_some("v")), "{name}");
        }
    }

    // Expectations observed with joptsimple 5.0.4.
    #[test]
    fn joptsimple_syntax() {
        assert_eq!(names(&["-nogui"]), ["nogui"]);
        assert_eq!(names(&["--init"]), ["initSettings"]);
        assert_eq!(names(&["-dh"]), ["demo", "help"]);
        assert_eq!(names(&["--nogui=1", "nogui", "-", "x"]), ["nogui"]);
        assert_eq!(names(&["--", "--demo"]), [""; 0]);
        for (args, universe) in [
            (&["--universe=a"][..], "a"),
            (&["-ua"], "a"),
            (&["-univ=a"], "a"),
            (&["--universe", "--"], "--"),
            (&["--universe", "-nogui"], "-nogui"),
            (&["--universe="], ""),
        ] {
            let args = parse(args).unwrap();
            assert_eq!(args.value("universe"), Ok(Some(universe)));
        }
        for bad in [
            &["--unknown"][..],
            &["-x"],
            &["-?"],
            &["---demo"],
            &["--=x"],
            &["-="],
            &["--p"],
            &["-s"],
            &["--NOGUI"],
            &["--universe"],
        ] {
            assert!(parse(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn values_are_checked_when_read() {
        for bad in [
            &["--port", "x"][..],
            &["--port", " 5"],
            &["--world", "a", "--world", "b"],
        ] {
            assert!(parse(bad).unwrap().check_values().is_err(), "{bad:?}");
        }
        let args = parse(&["--port", "+5", "--nogui", "--demo"]).unwrap();
        assert_eq!(args.check_values(), Ok(()));
        assert_eq!(args.unsupported().collect::<Vec<_>>(), ["demo"]);
        assert_eq!(args.port(), Ok(Some(5)));
        let args = parse(&["--universe", "u", "--world", "w"]).unwrap();
        assert_eq!(args.unsupported().count(), 0);
        assert_eq!(parse(&["--port=-2"]).unwrap().port(), Ok(None));
    }
}
