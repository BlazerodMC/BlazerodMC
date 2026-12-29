use super::*;

/// Written by a Java program which calls vanilla's `PlayerChatMessage.updateSignature`, and
/// plays vanilla's `LastSeenMessagesTracker` against its `LastSeenMessagesValidator`.
const VECTORS: &str = include_str!("../../tests/signed_chat.txt");

fn hex(text: &str) -> Vec<u8> {
    let pair = |i| u8::from_str_radix(&text[i..i + 2], 16).unwrap();
    (0..text.len()).step_by(2).map(pair).collect()
}

/// Each signature of the vectors is one byte, repeated.
fn signatures(fills: &str) -> Vec<Signature> {
    let fills = fills.split(',').filter(|&fill| fill != "-");
    fills.map(|fill| [fill.parse().unwrap(); 256]).collect()
}

#[test]
fn the_payload_is_the_one_vanilla_signs() {
    let cases = VECTORS.lines().filter_map(|l| l.strip_prefix("payload "));
    for case in cases {
        let fields: Vec<&str> = case.split(' ').collect();
        let [index, salt, timestamp, seen, content, expected] = fields[..] else {
            panic!("{case}");
        };
        let content = String::from_utf8(hex(content)).unwrap();
        let message = SignedMessage {
            sender: 0x0102_0304_0506_0708_090a_0b0c_0d0e_0f10,
            session: 0xffff_ffff_ffff_fffe_0000_0000_0000_0003,
            index: index.parse().unwrap(),
            salt: salt.parse().unwrap(),
            timestamp: timestamp.parse().unwrap(),
            content: &content,
            last_seen: &signatures(seen),
        };
        assert_eq!(message.payload(), hex(expected), "{case}");
    }
}

#[test]
fn the_window_accepts_and_refuses_what_vanillas_does() {
    let mut window = LastSeen::default();
    let (mut updates, mut zeros) = (0, 0);
    for line in VECTORS.lines() {
        let fields: Vec<&str> = line.split(' ').collect();
        match fields[..] {
            ["new"] => window = LastSeen::default(),
            ["add", fill] => window.add_pending(&signatures(fill)[0]),
            ["offset", offset, "ok"] => assert!(window.advance(offset.parse().unwrap())),
            ["tracked", count] => assert_eq!(window.tracked(), count.parse::<usize>().unwrap()),
            ["update", offset, bits, sum, result] => {
                let bits = hex(bits).try_into().unwrap();
                let offset = offset.parse().unwrap();
                let seen = window.apply(offset, bits, sum.parse().unwrap());
                let expected = (result != "refused").then(|| signatures(result));
                assert_eq!(seen, expected, "{line}");
                updates += 1;
            }
            ["zero", last, sum] => {
                let mut signature = [0; 256];
                (signature[0], signature[255]) = (200, last.parse().unwrap());
                assert_eq!(checksum(&[signature]), sum.parse::<u8>().unwrap());
                zeros += 1;
            }
            _ => assert_eq!(fields[0], "payload", "{line}"),
        }
    }
    assert!(updates > 40 && zeros == 1, "{updates} {zeros}");
}
