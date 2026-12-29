//! What the owner of the server writes for the configuration state: the bug report link
//! and the codes of conduct, as `DedicatedServer` reads them.

use std::fs;
use std::io;
use std::path::Path;

const FOLDER: &str = "codeofconduct";

/// `readCodeOfConducts`: each `<language>.txt` of the folder, in the order it lists them.
/// Any failure stops the start of the server.
pub fn codes_of_conduct(dir: &Path) -> io::Result<Vec<(String, String)>> {
    let folder = dir.join(FOLDER);
    // A link to a folder does not count.
    if !fs::symlink_metadata(&folder).is_ok_and(|metadata| metadata.is_dir()) {
        return Err(io::Error::other(format!(
            "Code of Conduct folder does not exist: {FOLDER}"
        )));
    }
    let real = fs::canonicalize(&folder)?;
    let mut codes: Vec<(String, String)> = Vec::new();
    for entry in fs::read_dir(&folder)? {
        let path = entry?.path();
        let file = path.file_name().unwrap_or_default().to_string_lossy();
        let Some(language) = file.strip_suffix(".txt") else {
            continue;
        };
        let failed = |why: String| {
            io::Error::other(format!("Failed to read Code of Conduct file {file}{why}"))
        };
        if fs::canonicalize(&path)?.parent() != Some(&real) {
            return Err(failed(
                " because it links to a file outside the allowed directory".to_owned(),
            ));
        }
        let text = fs::read_to_string(&path).map_err(|error| failed(format!(": {error}")))?;
        let language = language.to_lowercase();
        if codes.iter().any(|(other, _)| *other == language) {
            return Err(failed(format!(": two files for {language}")));
        }
        codes.push((language, strip_colors(&lines(&text))));
    }
    Ok(codes)
}

/// The lines of `Files.readAllLines`, joined with `\n`.
fn lines(text: &str) -> String {
    let mut text = text.replace("\r\n", "\n").replace('\r', "\n");
    if text.ends_with('\n') {
        text.pop();
    }
    text
}

/// `StringUtil.stripColor`.
fn strip_colors(text: &str) -> String {
    let mut parts = text.split('§');
    let mut stripped = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        let mut letters = part.chars();
        match letters.next() {
            Some('0'..='9' | 'a'..='f' | 'A'..='F' | 'k'..='o' | 'K'..='O' | 'r' | 'R') => {
                stripped.push_str(letters.as_str());
            }
            _ => {
                stripped.push('§');
                stripped.push_str(part);
            }
        }
    }
    stripped
}

/// `Util.parseAndValidateUntrustedUri`: a `java.net.URI` whose scheme is `http` or `https`.
pub fn is_web_link(link: &str) -> bool {
    let Some((scheme, rest)) = link.split_once(':') else {
        return false;
    };
    if !scheme.eq_ignore_ascii_case("http") && !scheme.eq_ignore_ascii_case("https") {
        return false;
    }
    let (rest, fragment) = match rest.split_once('#') {
        Some((rest, fragment)) => (rest, Some(fragment)),
        None => (rest, None),
    };
    if rest.is_empty() || !fragment.is_none_or(|text| legal(text, QUERY)) {
        return false;
    }
    if !rest.starts_with('/') {
        return legal(rest, QUERY);
    }
    let (path, query) = match rest.split_once('?') {
        Some((path, query)) => (path, Some(query)),
        None => (rest, None),
    };
    if !query.is_none_or(|text| legal(text, QUERY)) {
        return false;
    }
    let Some(hierarchy) = path.strip_prefix("//") else {
        return legal(path, PATH);
    };
    let (authority, path) = hierarchy.split_at(hierarchy.find('/').unwrap_or(hierarchy.len()));
    if authority.is_empty() {
        // Allowed only when something follows.
        (!path.is_empty() || query.is_some() || fragment.is_some()) && legal(path, PATH)
    } else {
        is_authority(authority) && legal(path, PATH)
    }
}

/// The reserved characters `java.net.URI` allows in each part, besides the unreserved ones.
const QUERY: &str = ";/?:@&=+$,[]";
const PATH: &str = ";/:@&=+$,";
const REGISTRY_NAME: &str = "$,;:@&=+";
const USER: &str = ";:&=+$,";

/// Whether `text` is made of unreserved characters, escapes, other non ASCII characters and
/// those of `reserved`.
fn legal(text: &str, reserved: &str) -> bool {
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        let ok = match c {
            '%' => (0..2).all(|_| chars.next().is_some_and(|c| c.is_ascii_hexdigit())),
            c if c.is_ascii() => {
                c.is_ascii_alphanumeric() || "-_.!~*'()".contains(c) || reserved.contains(c)
            }
            // Neither a space nor a control character, for Java.
            c => !c.is_whitespace() && !c.is_control(),
        };
        if !ok {
            return false;
        }
    }
    true
}

/// A registry name, or else a server with an IPv6 literal, the only place for brackets.
fn is_authority(authority: &str) -> bool {
    if legal(authority, REGISTRY_NAME) {
        return true;
    }
    let (user, host) = authority.split_once('@').unwrap_or(("", authority));
    let Some((address, port)) = host.strip_prefix('[').and_then(|h| h.split_once(']')) else {
        return false;
    };
    let (address, scope) = match address.split_once('%') {
        Some((address, scope)) => (address, Some(scope)),
        None => (address, None),
    };
    let scope_ok = |scope: &str| {
        !scope.is_empty()
            && scope
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"_.".contains(&b))
    };
    let port_ok = match port.strip_prefix(':') {
        Some(digits) => {
            digits.bytes().all(|b| b.is_ascii_digit())
                && (digits.is_empty() || digits.parse::<i32>().is_ok())
        }
        None => port.is_empty(),
    };
    legal(user, USER)
        && plain_ipv4(address).parse::<std::net::Ipv6Addr>().is_ok()
        && scope.is_none_or(scope_ok)
        && port_ok
}

/// Java reads leading zeros in the IPv4 address ending an IPv6 one, which Rust refuses.
fn plain_ipv4(address: &str) -> std::borrow::Cow<'_, str> {
    let Some((start, end)) = address
        .rsplit_once(':')
        .filter(|(_, end)| end.contains('.'))
    else {
        return address.into();
    };
    let parts = end.split('.').map(|part| {
        let plain = part.trim_start_matches('0');
        if plain.is_empty() && !part.is_empty() {
            "0"
        } else {
            plain
        }
    });
    format!("{start}:{}", parts.collect::<Vec<_>>().join(".")).into()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each verdict is the one of `Util.parseAndValidateUntrustedUri` of the 26.4.1 jar.
    #[test]
    fn links_are_checked_as_java_does() {
        for link in [
            "http://example.com",
            "HTTPS://user@example.com:80/a/b?c=[d]#e",
            "http:opaque",
            "http:///path",
            "http://?q",
            "http://#f",
            "http://[::1]:25565/",
            "http://[::01.2.3.4]/",
            "http://[::ffff:000.0.00.010]/",
            "http://u@[fe80::1%eth0]:/",
            "http://a_b:x/%20é",
        ] {
            assert!(is_web_link(link), "{link}");
        }
        for link in [
            "",
            "example.com",
            "ftp://example.com",
            "http:",
            "http:#f",
            "http://",
            "http://a b",
            "http://a/%2",
            "http://a/%zz",
            "http://a/[",
            "http://a/#b#c",
            "http://[::1",
            "http://[1.2.3.4]/",
            "http://[::1..2.3]/",
            "http://[::0256.0.0.1]/",
            "http://[::1]x",
            "http://[::1%]",
            "http://a[b]/",
            "http://a/\u{a0}",
            "http://a/{}",
            "http://a\\b",
        ] {
            assert!(!is_web_link(link), "{link}");
        }
    }

    #[test]
    fn codes_of_conduct_lose_their_colors_and_line_ends() {
        assert_eq!(lines("a\r\nb\rc\n\n"), "a\nb\nc\n");
        assert_eq!(lines(""), "");
        assert_eq!(strip_colors("§cr§Lé§§a§x§"), "ré§§x§");
    }

    /// Symbolic links and names differing by their case only need a Unix file system.
    #[cfg(unix)]
    #[test]
    fn links_out_of_the_folder_and_repeated_languages_are_refused() {
        use std::os::unix::fs::symlink;

        let dir = std::env::temp_dir().join(format!("blazerod-{}-conduct", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join(FOLDER)).unwrap();
        fs::write(dir.join("secret"), "secret").unwrap();
        let file = dir.join(FOLDER).join("en_us.txt");
        let refused = || codes_of_conduct(&dir).unwrap_err().to_string();

        symlink(dir.join("secret"), &file).unwrap();
        assert!(refused().contains("outside the allowed directory"));

        fs::remove_file(&file).unwrap();
        fs::write(&file, "a").unwrap();
        symlink(&file, dir.join(FOLDER).join("fr_fr.txt")).unwrap();
        assert_eq!(codes_of_conduct(&dir).unwrap().len(), 2);

        // Not on macOS, whose file system ignores the case.
        if cfg!(target_os = "linux") {
            fs::write(dir.join(FOLDER).join("EN_US.txt"), "b").unwrap();
            assert!(refused().contains("two files for en_us"));
        }

        fs::rename(dir.join(FOLDER), dir.join("moved")).unwrap();
        symlink(dir.join("moved"), dir.join(FOLDER)).unwrap();
        assert!(refused().contains("folder does not exist"));
        fs::remove_dir_all(&dir).unwrap();
    }
}
