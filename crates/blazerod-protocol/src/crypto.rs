//! Login cryptography: X25519 exchange, HKDF derivation, AES-128/CFB8 encryption.
//!
//! Vanilla: `util/crypto/SessionKeyExchange`, `SessionKeys`, `StreamCryptoUtils`,
//! `SessionCommonInfo` and `PublicPeerInfo`. The server is side A, named `server`.

use std::fmt;
use std::time::{Duration, Instant};

use aes::Aes128;
use cfb8::cipher::{Array, BlockCipherEncrypt, BlockModeEncrypt, KeyIvInit};
use hkdf::Hkdf;
use hmac::{Hmac, KeyInit, Mac};
use sha2::Sha256;
use x25519_dalek::{PublicKey, StaticSecret};
use zeroize::Zeroizing;

/// Size of an X25519 public key in X.509 format (`SubjectPublicKeyInfo`).
pub const PUBLIC_KEY_LENGTH: usize = 44;
/// Default value of `key-rotation-period-seconds`.
pub const DEFAULT_KEY_ROTATION: Duration = Duration::from_secs(60);
/// `serverName` of `ClientboundKeyPacket`.
pub const SERVER_NAME: &str = "server";

/// DER header of an X25519 key, as written by `PublicKey.getEncoded` in Java.
const X509_PREFIX: [u8; 12] = [
    0x30, 0x2a, 0x30, 0x05, 0x06, 0x03, 0x2b, 0x65, 0x6e, 0x03, 0x21, 0x00,
];
/// Fixed salt of `SessionKeyExchange.SALT`, concatenated after the session salt.
const SALT: [u64; 3] = [
    3_195_254_534_265_565_831,
    8_302_438_179_253_405_948,
    6_794_457_759_077_931_664,
];
const SEPARATOR: &[u8] = b"+";
/// Bytes decrypted per pass.
const BATCH: usize = 64;

/// Exchange rejected. The connection must be closed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CryptoError {
    /// Malformed or small-order public key.
    InvalidPublicKey,
    /// The client's integrity digest does not match.
    IntegrityMismatch,
    /// The system random generator failed.
    Random,
}

impl fmt::Display for CryptoError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "key exchange rejected: {self:?}")
    }
}

impl std::error::Error for CryptoError {}

fn random<const N: usize>() -> Result<[u8; N], CryptoError> {
    let mut bytes = [0; N];
    getrandom::fill(&mut bytes).map_err(|_| CryptoError::Random)?;
    Ok(bytes)
}

/// Whether `key` has the only encoding [`KeyExchange::finish`] reads. Its point may still
/// be refused there.
pub fn is_public_key(key: &[u8]) -> bool {
    key.len() == PUBLIC_KEY_LENGTH && key.starts_with(&X509_PREFIX)
}

fn encode_public_key(key: &[u8; 32]) -> [u8; PUBLIC_KEY_LENGTH] {
    let mut encoded = [0; PUBLIC_KEY_LENGTH];
    encoded[..12].copy_from_slice(&X509_PREFIX);
    encoded[12..].copy_from_slice(key);
    encoded
}

/// Server key pair, shared between connections and rotated periodically
/// (`SessionKeyExchange.ServerSideFactory`).
pub struct KeyRotation {
    period: Duration,
    secret: StaticSecret,
    created: Instant,
}

impl KeyRotation {
    /// A zero period yields a new pair at each exchange.
    pub fn new(period: Duration) -> Result<Self, CryptoError> {
        Ok(Self {
            period,
            secret: StaticSecret::from(random()?),
            created: Instant::now(),
        })
    }

    /// Prepares the exchange of a connection, with a fresh salt.
    pub fn exchange(
        &mut self,
        protocol_version: i32,
        authentication_requested: bool,
    ) -> Result<KeyExchange, CryptoError> {
        self.exchange_at(Instant::now(), protocol_version, authentication_requested)
    }

    /// [`Self::exchange`] at the time `now`.
    pub fn exchange_at(
        &mut self,
        now: Instant,
        protocol_version: i32,
        authentication_requested: bool,
    ) -> Result<KeyExchange, CryptoError> {
        self.rotate(now)?;
        // Vanilla draws this salt from a non-cryptographic generator; the client only sees some
        // arbitrary long.
        Ok(KeyExchange::new(
            self.secret.clone(),
            protocol_version,
            i64::from_be_bytes(random()?),
            authentication_requested,
        ))
    }

    fn rotate(&mut self, now: Instant) -> Result<(), CryptoError> {
        // Vanilla compares whole milliseconds, with a strict inequality.
        let age = now.saturating_duration_since(self.created);
        if self.period.is_zero() || age.as_millis() > self.period.as_millis() {
            self.secret = StaticSecret::from(random()?);
            self.created = now;
        }
        Ok(())
    }
}

/// Exchange waiting for a client's response.
pub struct KeyExchange {
    secret: StaticSecret,
    public_key: [u8; PUBLIC_KEY_LENGTH],
    protocol_version: i32,
    salt: i64,
    authentication_requested: bool,
}

impl KeyExchange {
    fn new(
        secret: StaticSecret,
        protocol_version: i32,
        salt: i64,
        authentication_requested: bool,
    ) -> Self {
        let public_key = encode_public_key(PublicKey::from(&secret).as_bytes());
        Self {
            secret,
            public_key,
            protocol_version,
            salt,
            authentication_requested,
        }
    }

    /// Public key to send, encoded in X.509.
    pub fn public_key(&self) -> &[u8; PUBLIC_KEY_LENGTH] {
        &self.public_key
    }

    /// Session salt to send (big-endian long in the packet).
    pub fn salt(&self) -> i64 {
        self.salt
    }

    /// Processes the client's response: X.509 public key and integrity digest.
    ///
    /// Only the canonical 44-byte DER encoding is accepted, the one the official client sends. The
    /// JDK also tolerates BER variants of the same header.
    pub fn finish(
        self,
        client_key: &[u8],
        client_name: &str,
        client_integrity: &[u8],
    ) -> Result<SessionKeys, CryptoError> {
        let client_key: [u8; PUBLIC_KEY_LENGTH] = client_key
            .try_into()
            .map_err(|_| CryptoError::InvalidPublicKey)?;
        let point: [u8; 32] = client_key
            .strip_prefix(&X509_PREFIX)
            .and_then(|point| point.try_into().ok())
            .ok_or(CryptoError::InvalidPublicKey)?;
        let shared = self.secret.diffie_hellman(&PublicKey::from(point));
        // `XDHKeyAgreement` rejects a zero secret (small-order point).
        if !shared.was_contributory() {
            return Err(CryptoError::InvalidPublicKey);
        }

        let mut salt = [0; 32];
        salt[..8].copy_from_slice(&self.salt.to_be_bytes());
        for (chunk, part) in salt[8..].as_chunks_mut::<8>().0.iter_mut().zip(SALT) {
            *chunk = part.to_be_bytes();
        }
        let hkdf = Hkdf::<Sha256>::new(Some(&salt), shared.as_bytes());
        let auth_params = format!("a={SERVER_NAME};b={client_name}");
        let connection_params = format!("{auth_params};protocol={}", self.protocol_version);

        // Integrity is verified before deriving anything else.
        let mut integrity = mac(&expand(&hkdf, "verify", &auth_params));
        integrity.update(&self.protocol_version.to_be_bytes());
        integrity.update(SEPARATOR);
        integrity.update(&self.salt.to_be_bytes());
        integrity.update(SEPARATOR);
        integrity.update(&[if self.authentication_requested { 1 } else { 2 }]);
        // The client key is hashed as received, like `getEncoded` in Java.
        for (name, key) in [(SERVER_NAME, &self.public_key), (client_name, &client_key)] {
            integrity.update(SEPARATOR);
            integrity.update(name.as_bytes());
            integrity.update(SEPARATOR);
            integrity.update(key);
        }
        // `verify_slice` compares in constant time and rejects any other length.
        integrity
            .clone()
            .verify_slice(client_integrity)
            .map_err(|_| CryptoError::IntegrityMismatch)?;

        let mut auth = mac(&expand(&hkdf, "authenticate", &auth_params));
        auth.update(&self.public_key);
        auth.update(SEPARATOR);
        auth.update(&client_key);

        // `IVGenerator`: the server-to-client direction is drawn first.
        let mut random = JavaRandom::from_seed_bytes(&integrity.finalize().into_bytes());
        let outbound_iv = random.next_iv();
        let inbound_iv = random.next_iv();
        Ok(SessionKeys {
            server_hash: base32_hex(&auth.finalize().into_bytes()),
            inbound: StreamKey {
                key: expand(&hkdf, "b_to_a", &connection_params),
                iv: inbound_iv,
            },
            outbound: StreamKey {
                key: expand(&hkdf, "a_to_b", &connection_params),
                iv: outbound_iv,
            },
        })
    }
}

fn expand<const N: usize>(hkdf: &Hkdf<Sha256>, label: &str, params: &str) -> Zeroizing<[u8; N]> {
    const { assert!(N <= 255 * 32) };
    let mut out = Zeroizing::new([0; N]);
    // Cannot fail: HKDF-SHA256 provides up to 255 * 32 bytes.
    let info = [label.as_bytes(), b";", params.as_bytes()];
    let _ = hkdf.expand_multi_info(&info, out.as_mut_slice());
    out
}

fn mac(key: &[u8; 32]) -> Hmac<Sha256> {
    let mut block = Array::<u8, _>::default();
    // An HMAC key shorter than a block is padded with zeros.
    block[..32].copy_from_slice(key);
    <Hmac<Sha256> as KeyInit>::new(&block)
}

/// The first 25 bytes in base 32, hexadecimal alphabet (Apache Commons `Base32`).
fn base32_hex(digest: &[u8]) -> String {
    const ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHIJKLMNOPQRSTUV";
    let mut out = String::with_capacity(40);
    for chunk in digest[..25].as_chunks::<5>().0 {
        let bits = chunk.iter().fold(0u64, |n, &b| n << 8 | u64::from(b));
        for shift in (0..8).rev() {
            out.push(char::from(ALPHABET[(bits >> (5 * shift)) as usize & 31]));
        }
    }
    out
}

/// `java.util.Random` initialized with `Arrays.hashCode(seed)`.
struct JavaRandom(u64);

impl JavaRandom {
    const MULTIPLIER: u64 = 0x5_DEEC_E66D;
    const MASK: u64 = (1 << 48) - 1;

    fn from_seed_bytes(seed: &[u8]) -> Self {
        let hash = seed.iter().fold(1i32, |hash, &byte| {
            hash.wrapping_mul(31)
                .wrapping_add(i32::from(byte.cast_signed()))
        });
        Self((i64::from(hash).cast_unsigned() ^ Self::MULTIPLIER) & Self::MASK)
    }

    /// `nextBytes` over 16 bytes: four `nextInt`, little-endian.
    fn next_iv(&mut self) -> [u8; 16] {
        let mut iv = [0; 16];
        for chunk in iv.as_chunks_mut::<4>().0 {
            self.0 = self.0.wrapping_mul(Self::MULTIPLIER).wrapping_add(0xB) & Self::MASK;
            *chunk = ((self.0 >> 16) as u32).to_le_bytes();
        }
        iv
    }
}

/// Key and IV of one direction of the connection.
struct StreamKey {
    key: Zeroizing<[u8; 16]>,
    iv: [u8; 16],
}

/// Result of a verified exchange.
pub struct SessionKeys {
    server_hash: String,
    /// Client to server.
    inbound: StreamKey,
    /// Server to client.
    outbound: StreamKey,
}

impl SessionKeys {
    /// `serverId` to pass to `hasJoined` on the Mojang session server.
    pub fn server_hash(&self) -> &str {
        &self.server_hash
    }

    /// Ciphers of the connection: incoming (decrypts) then outgoing (encrypts).
    ///
    /// Consumes the keys: the same key/IV stream cannot be obtained twice.
    ///
    /// ```compile_fail,E0382
    /// fn replay(keys: blazerod_protocol::crypto::SessionKeys) {
    ///     let _ = keys.ciphers();
    ///     let _ = keys.ciphers();
    /// }
    /// ```
    pub fn ciphers(self) -> (Decryptor, Encryptor) {
        let (inbound, outbound) = (&self.inbound, &self.outbound);
        let decryptor = Decryptor {
            cipher: Aes128::new(&(*inbound.key).into()),
            register: inbound.iv,
        };
        let encryptor = KeyIvInit::new(&(*outbound.key).into(), &outbound.iv.into());
        (decryptor, Encryptor(encryptor))
    }
}

impl fmt::Debug for SessionKeys {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SessionKeys(..)")
    }
}

/// AES-128/CFB8 encryptor of a stream: the state carries over from one call to the next.
pub struct Encryptor(cfb8::Encryptor<Aes128>);

impl Encryptor {
    /// Encrypts `data` in place.
    pub fn encrypt(&mut self, data: &mut [u8]) {
        let blocks = Array::cast_slice_from_core_mut(data.as_chunks_mut::<1>().0);
        self.0.encrypt_blocks(blocks);
    }
}

/// AES-128/CFB8 decryptor of a stream.
///
/// Written over the AES of the `aes` crate: the input of each block is made of the 16 previous
/// encrypted bytes, all known, so the blocks of a batch are processed in parallel.
pub struct Decryptor {
    cipher: Aes128,
    /// The last 16 encrypted bytes (the IV at the start).
    register: [u8; 16],
}

impl Decryptor {
    /// Decrypts `data` in place.
    pub fn decrypt(&mut self, data: &mut [u8]) {
        for chunk in data.chunks_mut(BATCH) {
            let mut window = [0; 16 + BATCH];
            window[..16].copy_from_slice(&self.register);
            window[16..16 + chunk.len()].copy_from_slice(chunk);
            self.register
                .copy_from_slice(&window[chunk.len()..16 + chunk.len()]);

            let mut blocks = [Array::from([0; 16]); BATCH];
            let blocks = &mut blocks[..chunk.len()];
            for (block, input) in blocks.iter_mut().zip(window.array_windows::<16>()) {
                *block = Array::from(*input);
            }
            self.cipher.encrypt_blocks(blocks);
            for (byte, block) in chunk.iter_mut().zip(blocks) {
                *byte ^= block[0];
            }
        }
    }
}

#[cfg(test)]
mod tests;
