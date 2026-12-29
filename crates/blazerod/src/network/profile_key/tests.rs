use blazerod_protocol::play::entity::ChatSession;
use blazerod_protocol::{Decode, Reader};

use super::*;

/// The offline UUID of Notch, whom the vectors are signed for.
const NOTCH: u128 = 0xb50a_d385_829d_3141_a216_7e7d_7539_ba7f;

/// The key of the services, then three chat sessions they signed: keys made and signed by a
/// Java program outside the repository, which vanilla's `createValidated` accepted, and
/// encoded by vanilla's `RemoteChatSession.Data.STREAM_CODEC`.
const VECTORS: &str = include_str!("../../../tests/chat_sessions.txt");

fn bytes(name: &str) -> Vec<u8> {
    let line = VECTORS.lines().find_map(|line| line.strip_prefix(name));
    let hex = line.expect("a known vector").trim().as_bytes();
    let byte = |pair: &[u8]| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap();
    hex.chunks(2).map(byte).collect()
}

#[test]
fn only_the_key_the_services_signed_for_the_player_is_accepted() {
    let services = [bytes("services")];
    for name in ["late", "early", "past"] {
        let bytes = bytes(name);
        let session = ChatSession::decode(&mut Reader::new(&bytes)).unwrap();
        let key = ChatKey {
            session_id: session.session_id.0,
            expires_at: session.expires_at,
            public_key: session.public_key.0.to_vec(),
            key_signature: session.key_signature.0.to_vec(),
        };
        assert!(signed(&services, NOTCH, &key), "{name}");
        assert!(!signed(&services, NOTCH + 1, &key), "another player");
        let mut moved = key.clone();
        moved.expires_at += 1;
        assert!(!signed(&services, NOTCH, &moved), "another expiry");
        let mut changed = key.clone();
        *changed.public_key.last_mut().unwrap() ^= 1;
        assert!(!signed(&services, NOTCH, &changed), "another key");
        assert!(!signed(&[], NOTCH, &key), "no key of the services");
    }
}
