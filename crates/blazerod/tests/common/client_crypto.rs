//! The client's side of the login encryption, as `SessionKeyExchange` on side B.

use aes::Aes128;
use blazerod_protocol::PROTOCOL_VERSION;
use cfb8::cipher::KeyIvInit;
use hkdf::Hkdf;
use hmac::{Hmac, KeyInit, Mac};
use sha2::Sha256;
use x25519_dalek::{PublicKey, StaticSecret};

pub const X509: &[u8] = b"\x30\x2a\x30\x05\x06\x03\x2b\x65\x6e\x03\x21\x00";

/// What vanilla's client computes from `key`: `SessionKeyExchange` on side B.
pub struct Secrets {
    pub public_key: [u8; 44],
    pub integrity: [u8; 32],
    pub server_hash: String,
    pub encryptor: cfb8::Encryptor<Aes128>,
    pub decryptor: cfb8::Decryptor<Aes128>,
}

fn hmac(key: &[u8], parts: &[&[u8]]) -> [u8; 32] {
    let mut mac = <Hmac<Sha256> as KeyInit>::new_from_slice(key).unwrap();
    parts.iter().for_each(|part| mac.update(part));
    mac.finalize().into_bytes().into()
}

pub fn secrets(name: &str, salt: i64, server_key: &[u8]) -> Secrets {
    let secret = StaticSecret::from([7; 32]);
    let mut public_key = [0; 44];
    public_key[..12].copy_from_slice(X509);
    public_key[12..].copy_from_slice(PublicKey::from(&secret).as_bytes());
    let point: [u8; 32] = server_key[12..].try_into().unwrap();
    let shared = secret.diffie_hellman(&PublicKey::from(point));
    let mut full_salt = salt.to_be_bytes().to_vec();
    for part in [
        3195254534265565831u64,
        8302438179253405948,
        6794457759077931664,
    ] {
        full_salt.extend(part.to_be_bytes());
    }
    let hkdf = Hkdf::<Sha256>::new(Some(&full_salt), shared.as_bytes());
    let expand = |info: String, length: usize| {
        let mut out = vec![0; length];
        hkdf.expand(info.as_bytes(), &mut out).unwrap();
        out
    };
    let auth = format!("a=server;b={name}");
    let connection = format!("{auth};protocol={PROTOCOL_VERSION}");
    let integrity = hmac(
        &expand(format!("verify;{auth}"), 32),
        &[
            &PROTOCOL_VERSION.to_be_bytes(),
            b"+",
            &salt.to_be_bytes(),
            b"+",
            &[1],
            b"+server+",
            server_key,
            b"+",
            name.as_bytes(),
            b"+",
            &public_key,
        ],
    );
    let digest = hmac(
        &expand(format!("authenticate;{auth}"), 32),
        &[server_key, b"+", &public_key],
    );
    // 25 bytes in base 32, hexadecimal alphabet.
    let mut hash = String::new();
    for chunk in digest[..25].chunks(5) {
        let bits = chunk.iter().fold(0u64, |n, &b| n << 8 | u64::from(b));
        for i in (0..8).rev() {
            let digit = (bits >> (5 * i) & 31) as u32;
            hash.push(char::from_digit(digit, 32).unwrap().to_ascii_uppercase());
        }
    }
    // `java.util.Random` of `Arrays.hashCode`, the server to client IV drawn first.
    let seed = integrity.iter().fold(1i32, |h, &b| {
        h.wrapping_mul(31).wrapping_add((b as i8).into())
    });
    let mut state = (seed as u64 ^ 0x5_DEEC_E66D) & ((1 << 48) - 1);
    let mut iv = || {
        let mut iv = Vec::new();
        for _ in 0..4 {
            state = (state.wrapping_mul(0x5_DEEC_E66D) + 0xB) & ((1 << 48) - 1);
            iv.extend(((state >> 16) as u32).to_le_bytes());
        }
        <[u8; 16]>::try_from(iv).unwrap()
    };
    let (from_server, to_server) = (iv(), iv());
    let key = |label: &str| -> [u8; 16] {
        expand(format!("{label};{connection}"), 16)
            .try_into()
            .unwrap()
    };
    Secrets {
        public_key,
        integrity,
        server_hash: hash,
        encryptor: KeyIvInit::new(&key("b_to_a").into(), &to_server.into()),
        decryptor: KeyIvInit::new(&key("a_to_b").into(), &from_server.into()),
    }
}
