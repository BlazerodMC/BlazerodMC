//! The address of an `open_url` click (`ExtraCodecs.UNTRUSTED_URI`). The client rejects the whole
//! packet carrying one that `java.net.URI` does not accept.

/// An `http` or `https` URI that Java accepts: the RFC 2396 grammar, with the IPv6 addresses and
/// visible Unicode it adds to it.
pub fn is_web_uri(url: &str) -> bool {
    let Some((scheme, rest)) = url.split_once(':') else {
        return false;
    };
    if !scheme.eq_ignore_ascii_case("http") && !scheme.eq_ignore_ascii_case("https") {
        return false;
    }
    let (rest, fragment) = match rest.split_once('#') {
        Some((rest, fragment)) => (rest, Some(fragment)),
        None => (rest, None),
    };
    const URIC: &str = ";/?:@&=+$,[]";
    if rest.is_empty() || !fragment.is_none_or(|f| legal(f, URIC)) {
        return false;
    }
    if !rest.starts_with('/') {
        return legal(rest, URIC);
    }
    let (path, query) = match rest.split_once('?') {
        Some((path, query)) => (path, Some(query)),
        None => (rest, None),
    };
    if !query.is_none_or(|q| legal(q, URIC)) {
        return false;
    }
    let Some(hierarchy) = path.strip_prefix("//") else {
        return legal(path, ";/:@&=+$,");
    };
    let (authority, path) = hierarchy.split_at(hierarchy.find('/').unwrap_or(hierarchy.len()));
    // An empty authority requires a path, a query or a fragment.
    if authority.is_empty() && path.is_empty() && query.is_none() && fragment.is_none() {
        return false;
    }
    legal(path, ";/:@&=+$,") && valid_authority(authority)
}

/// Brackets only surround an IPv6 address, with its optional zone.
fn valid_authority(authority: &str) -> bool {
    let chars = ";:@&=+$,";
    if !authority.contains(['[', ']']) {
        return legal(authority, chars);
    }
    let (user, host) = authority.split_once('@').unwrap_or(("", authority));
    let Some((address, port)) = host.strip_prefix('[').and_then(|h| h.split_once(']')) else {
        return false;
    };
    let (address, zone) = address.split_once('%').unwrap_or((address, "0"));
    // A port that does not fit in an `int` is rejected.
    let port_read = |port: &str| {
        port.bytes().all(|b| b.is_ascii_digit()) && (port.is_empty() || port.parse::<i32>().is_ok())
    };
    legal(user, ";:&=+$,")
        && ipv6(address)
        && !zone.is_empty()
        && zone
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_.".contains(&b))
        && (port.is_empty() || port.strip_prefix(':').is_some_and(port_read))
}

/// Java reads the IPv4 part in decimal, leading zeros included, which Rust rejects.
fn ipv6(address: &str) -> bool {
    let start = address.rfind(':').map_or(0, |colon| colon + 1);
    let (head, tail) = address.split_at(start);
    let tail = if tail.contains('.') {
        let part = |part: &str| {
            let digits = part.bytes().all(|b| b.is_ascii_digit());
            // At most three digits, or more as long as they are zeros.
            let value = part.parse::<u8>().ok().filter(|_| digits);
            value.map(|value| value.to_string())
        };
        let parts: Option<Vec<_>> = tail.split('.').map(part).collect();
        match parts {
            Some(parts) => parts.join("."),
            None => return false,
        }
    } else {
        tail.to_owned()
    };
    format!("{head}{tail}")
        .parse::<std::net::Ipv6Addr>()
        .is_ok()
}

/// Unreserved characters, `extra`, `%XX` escapes and visible Unicode.
fn legal(part: &str, extra: &str) -> bool {
    let mut chars = part.chars();
    while let Some(c) = chars.next() {
        let ok = match c {
            '%' => (0..2).all(|_| chars.next().is_some_and(|h| h.is_ascii_hexdigit())),
            _ if c.is_ascii() => {
                c.is_ascii_alphanumeric() || "-_.!~*'()".contains(c) || extra.contains(c)
            }
            _ => !c.is_whitespace() && !c.is_control(),
        };
        if !ok {
            return false;
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::is_web_uri;

    // Verdicts of 26.4.1's `Util.parseAndValidateUntrustedUri`.
    #[test]
    fn accepts_and_refuses_like_java() {
        for url in [
            "http:a",
            "HTTPS://a",
            "http:///",
            "http://#f",
            "http://?q",
            "http://user@host:80/p?q=[1]#f",
            "https://example.com/a%20b",
            "http://[::1]:25/",
            "http://u@[fe80::1%eth0]/",
            "http://é.fr/é",
            "http://a_b:x/",
            "http://[::]:2147483647",
            "http://[::]:",
            "http://[::01.2.3.4]/",
            "http://[::ffff:001.002.003.004]/",
            "http://a:99999999999",
        ] {
            assert!(is_web_uri(url), "{url}");
        }
        for url in [
            "",
            "a",
            "ftp://a",
            "http:",
            "http://",
            "http:#f",
            "http://a#b#c",
            "http://[x]",
            "http://[::1",
            "http://a]",
            "http://a/]",
            "https://a/p[1].zip",
            "http://a b",
            "http://a/%z1",
            "http://a/%",
            "http://a/\\",
            "http://a/{",
            "http://[::]:2147483648",
            "http://a/\u{a0}",
            "http://a/\u{3000}",
            "http://a/\u{80}",
            "http://a?{",
            "http://[::1%]",
            "http://[::ffff:256.2.3.4]/",
        ] {
            assert!(!is_web_uri(url), "{url}");
        }
    }
}
