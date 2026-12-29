use super::*;
use aws_lc_rs::rand::SystemRandom;
use aws_lc_rs::rsa::KeyPair;
use aws_lc_rs::signature::RSA_PKCS1_SHA256;

/// Signatures of vanilla's `SignedMessageChain.Encoder`, which its decoder accepted, made
/// by a Java program with keys of its own.
const VECTORS: &str = include_str!("../../../tests/signed_chain.txt");

fn hex(text: &str) -> Vec<u8> {
    let pair = |i| u8::from_str_radix(&text[i..i + 2], 16).unwrap();
    (0..text.len()).step_by(2).map(pair).collect()
}

struct Message {
    timestamp: i64,
    salt: i64,
    last_seen: Vec<Signature>,
    content: String,
    signature: Signature,
}

impl Message {
    fn sent(&self) -> Sent<'_> {
        Sent {
            signature: Some(&self.signature),
            content: &self.content,
            timestamp: self.timestamp,
            salt: self.salt,
            last_seen: &self.last_seen,
        }
    }
}

/// The chain of Notch's session and the three messages signed in it.
fn chain() -> (Chain, Vec<Message>) {
    let session = VECTORS
        .lines()
        .find_map(|line| line.strip_prefix("session Notch "))
        .map(hex)
        .unwrap();
    // `RemoteChatSession.Data`: the session, the expiry, the key and its signature, the two
    // last after their length on two bytes of `VarInt`.
    let length = usize::from(session[24] & 0x7f) | usize::from(session[25]) << 7;
    let key = ChatKey {
        session_id: u128::from_be_bytes(session[..16].try_into().unwrap()),
        expires_at: i64::from_be_bytes(session[16..24].try_into().unwrap()),
        public_key: session[26..26 + length].to_vec(),
        key_signature: Vec::new(),
    };
    let messages = VECTORS.lines().filter_map(|l| l.strip_prefix("message "));
    let message = |line: &str| {
        let fields: Vec<&str> = line.split(' ').collect();
        let [timestamp, salt, seen, content, signature] = fields[..] else {
            panic!("{line}");
        };
        let seen = seen.split(',').filter(|&fill| fill != "-");
        Message {
            timestamp: timestamp.parse().unwrap(),
            salt: salt.parse().unwrap(),
            last_seen: seen.map(|fill| [fill.parse().unwrap(); 256]).collect(),
            content: String::from_utf8(hex(content)).unwrap(),
            signature: hex(signature).try_into().unwrap(),
        }
    };
    let chain = Chain::new(0x069a_79f4_44e9_4726_a5be_fca9_0e38_aaf5, &key);
    (chain, messages.map(message).collect())
}

/// When the messages of the vectors were written.
const NOW: i64 = 1_735_689_600_000;

#[test]
fn the_chain_vanilla_signs_is_read_in_order() {
    let (mut chain, messages) = chain();
    assert_eq!(messages.len(), 3);
    for (i, message) in messages.iter().enumerate() {
        let read = chain.unpack(&message.sent(), NOW).unwrap();
        let fields = (read.index, read.timestamp, read.salt, read.expired);
        assert_eq!(fields, (i as i32, message.timestamp, message.salt, false));
    }
}

#[test]
fn a_late_message_is_read_and_marked_expired() {
    let (mut chain, messages) = chain();
    let late = messages[0].timestamp + EXPIRES_AFTER + 1;
    assert!(chain.unpack(&messages[0].sent(), late).unwrap().expired);
}

#[test]
fn a_broken_chain_reads_nothing_more() {
    let invalid = Err("chat.disabled.invalid_signature");
    let broken = Err("chat.disabled.chain_broken");
    let read = |chain: &mut Chain, message: &Message| {
        chain.unpack(&message.sent(), NOW).map(|read| read.index)
    };
    // Out of its place, which its signature covers.
    let (mut chain_, messages) = chain();
    assert_eq!(read(&mut chain_, &messages[1]), invalid);
    // Even what was signed for this place.
    assert_eq!(read(&mut chain_, &messages[0]), broken);
    // Another player's key, or another session.
    for change in [
        |c: &mut Chain| c.sender += 1,
        |c: &mut Chain| c.session += 1,
    ] {
        let (mut chain_, messages) = chain();
        change(&mut chain_);
        assert_eq!(read(&mut chain_, &messages[0]), invalid);
    }
    // Older than the one before.
    let (mut chain_, messages) = chain();
    assert_eq!(read(&mut chain_, &messages[0]), Ok(0));
    chain_.last_timestamp = messages[1].timestamp + 1;
    let order = Err("chat.disabled.out_of_order_chat");
    assert_eq!(read(&mut chain_, &messages[1]), order);
    assert_eq!(read(&mut chain_, &messages[1]), broken);
}

#[test]
fn what_fails_before_the_signature_leaves_the_chain_whole() {
    let (mut chain, messages) = chain();
    let mut unsigned = messages[0].sent();
    unsigned.signature = None;
    let missing = chain.unpack(&unsigned, NOW).map(|_| ());
    assert_eq!(missing, Err("chat.disabled.missingProfileKey"));
    let after = chain.expires_at + 1;
    let expired = chain.unpack(&messages[0].sent(), after).map(|_| ());
    assert_eq!(expired, Err("chat.disabled.expiredProfileKey"));
    assert!(chain.unpack(&messages[0].sent(), NOW).is_ok());
}

#[test]
fn the_chain_ends_after_its_last_index() {
    let (mut chain, _) = chain();
    chain.index = Some(i32::MAX);
    let private = VECTORS
        .lines()
        .find_map(|line| line.strip_prefix("private Notch "));
    let key = KeyPair::from_pkcs8(&hex(private.unwrap())).unwrap();
    let payload = SignedMessage {
        sender: chain.sender,
        session: chain.session,
        index: i32::MAX,
        salt: 7,
        timestamp: NOW,
        content: "last",
        last_seen: &[],
    }
    .payload();
    let mut signature = [0; 256];
    let random = SystemRandom::new();
    key.sign(&RSA_PKCS1_SHA256, &random, &payload, &mut signature)
        .unwrap();
    let last = Sent {
        signature: Some(&signature),
        content: "last",
        timestamp: NOW,
        salt: 7,
        last_seen: &[],
    };
    assert_eq!(chain.unpack(&last, NOW).unwrap().index, i32::MAX);
    let after = chain.unpack(&last, NOW).map(|_| ());
    assert_eq!(after, Err("chat.disabled.chain_broken"));
}
