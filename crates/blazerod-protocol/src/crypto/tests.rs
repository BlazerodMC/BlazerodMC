//! Vectors produced by running the vanilla 26.4.1 code: server and client with the scalars `start +
//! 7 * i` (1 and 100), client `Notch`, protocol 779, authentication requested.

use super::*;

const SESSION_SALT: i64 = -1_234_567_890_123_456_789;
const SERVER_KEY: &str =
    "302a300506032b656e032100c8feca81be196cdf2cadeabf13c4903d7632dce4955aa68b6e5d9adef54e2616";
const CLIENT_KEY: &str =
    "302a300506032b656e032100a2ce93c64b85e78a62d23d888e41770269b04dc5565edd1db54030ae3781ef6e";

struct Vector {
    client_key: &'static str,
    integrity: &'static str,
    server_hash: &'static str,
    outbound_iv: &'static str,
    inbound_iv: &'static str,
    /// Bytes 0 to 47 encrypted by vanilla in each direction.
    server_to_client: &'static str,
    client_to_server: &'static str,
}

const A_TO_B: &str = "3abf6c831e7dd6a5c67ea00b78423923";
const B_TO_A: &str = "407cc014e4e10979886c3a7dc65726f9";

const CANONICAL: Vector = Vector {
    client_key: CLIENT_KEY,
    integrity: "85ae32297ff31729bce2e4a462cebcf312bf4264464f3660a9b3e41cd6bacb4f",
    server_hash: "TF46N7AVRJ5PNOUJONAKO5PN3BP7JGB3UTQMBK7S",
    outbound_iv: "72e90741a697a8c4508ede2105108086",
    inbound_iv: "8c5ef77af8933dd50d7b858680c61ba6",
    server_to_client: "dde89cb7e09366d0e66257f0fb357ac337d92170f36d755c05343ed09dab49a6c060c9f67a1d19e69bee808a6502b688",
    client_to_server: "4da75c35574c66f59311cb65bb059027e9259ba988582d43a791fe767359289c3bc0359aa83b2325a9a70e0c1e349bae",
};

/// Same point with the high bit set: same secret, but the JDK hashes the received bytes.
const HIGH_BIT: Vector = Vector {
    client_key: "302a300506032b656e032100a2ce93c64b85e78a62d23d888e41770269b04dc5565edd1db54030ae3781efee",
    integrity: "996391b359040a56a8f2bfccb1d935d4bf2c0ab4782e0be8cad8ce8762fca44b",
    server_hash: "20GO4UV6P426NCQMTKGVOME63NR3HKCARQV2HJCL",
    outbound_iv: "0c1fbac1d40ae493772ceeb00e613f70",
    inbound_iv: "7cb7276369ef913cca61b56074acce6b",
    server_to_client: "b8e4dda430a87c5831f62d05bdda5e1e868a1f1335de0999ca71621adc0c7504c86c4b98bed9e77e506d99a96cad8770",
    client_to_server: "1cfcf4b7e03ebc2ff94ee3ef2117ff7db2c2ba257fdd35a2fc358eddb6a0cb555e52d80fbece598f4f5ebcd2f2c31fe9",
};

fn hex(text: &str) -> Vec<u8> {
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap())
        .collect()
}

fn server() -> KeyExchange {
    let scalar: [u8; 32] = std::array::from_fn(|i| 1 + 7 * i as u8);
    KeyExchange::new(StaticSecret::from(scalar), 779, SESSION_SALT, true)
}

#[test]
fn matches_vanilla() {
    assert_eq!(server().public_key().as_slice(), hex(SERVER_KEY));
    for vector in [CANONICAL, HIGH_BIT] {
        let keys = server()
            .finish(&hex(vector.client_key), "Notch", &hex(vector.integrity))
            .unwrap();
        assert_eq!(keys.server_hash(), vector.server_hash);
        assert_eq!(keys.outbound.key.as_slice(), hex(A_TO_B));
        assert_eq!(keys.inbound.key.as_slice(), hex(B_TO_A));
        assert_eq!(keys.outbound.iv.as_slice(), hex(vector.outbound_iv));
        assert_eq!(keys.inbound.iv.as_slice(), hex(vector.inbound_iv));

        // Irregular splitting: the CFB8 state must carry over from one call to the next.
        let plain: Vec<u8> = (0..48).collect();
        let (mut decryptor, mut encryptor) = keys.ciphers();
        let mut sent = plain.clone();
        let mut received = hex(vector.client_to_server);
        for range in [0..0, 0..1, 1..18, 18..48] {
            encryptor.encrypt(&mut sent[range.clone()]);
            decryptor.decrypt(&mut received[range]);
        }
        assert_eq!(sent, hex(vector.server_to_client));
        assert_eq!(received, plain);
    }
}

#[test]
fn rejects_wrong_integrity() {
    let good = hex(CANONICAL.integrity);
    let mut flipped = good.clone();
    flipped[31] ^= 1;
    for integrity in [
        &flipped[..],
        &good[..31],
        &[good.as_slice(), &[0]].concat(),
        &[],
    ] {
        let result = server().finish(&hex(CLIENT_KEY), "Notch", integrity);
        assert_eq!(result.err(), Some(CryptoError::IntegrityMismatch));
    }
    let other_name = server().finish(&hex(CLIENT_KEY), "notch", &good);
    assert_eq!(other_name.err(), Some(CryptoError::IntegrityMismatch));
}

#[test]
fn rejects_invalid_and_small_order_keys() {
    let valid = hex(CLIENT_KEY);
    let mut wrong_curve = valid.clone();
    wrong_curve[8] = 0x70; // OID d'Ed25519
    let mut bad = vec![
        Vec::new(),
        valid[..43].to_vec(),
        [valid.as_slice(), &[0]].concat(),
        valid[12..].to_vec(),
        wrong_curve,
    ];
    // Small-order points, all rejected by the JDK with "Point has small order".
    let p = "ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff7f";
    for point in [
        "00".repeat(32),
        format!("01{}", "00".repeat(31)),
        "e0eb7a7c3b41b8ae1656e3faf19fc46ada098deb9c32b1fd866205165f49b800".into(),
        "5f9c95bca3508c24b1d0b1559c83ef5b04445cc4581c8e86d8224eddd09f1157".into(),
        format!("ec{p}"),
        format!("ed{p}"),
        format!("ee{p}"),
        format!("{}80", "00".repeat(31)),
    ] {
        bad.push([&X509_PREFIX[..], &hex(&point)].concat());
    }
    for key in bad {
        let result = server().finish(&key, "Notch", &[0; 32]);
        assert_eq!(result.err(), Some(CryptoError::InvalidPublicKey), "{key:?}");
    }
}

#[test]
fn rotates_after_the_period_only() {
    let public = |rotation: &KeyRotation| PublicKey::from(&rotation.secret).to_bytes();

    assert_eq!(DEFAULT_KEY_ROTATION, Duration::from_secs(60));
    let mut rotation = KeyRotation::new(DEFAULT_KEY_ROTATION).unwrap();
    let (first, start) = (public(&rotation), rotation.created);
    rotation.rotate(start + DEFAULT_KEY_ROTATION).unwrap();
    assert_eq!(public(&rotation), first);
    rotation
        .rotate(start + DEFAULT_KEY_ROTATION + Duration::from_millis(1))
        .unwrap();
    let second = public(&rotation);
    assert_ne!(second, first);
    // The period restarts from the rotation, not from the creation.
    rotation
        .rotate(start + DEFAULT_KEY_ROTATION + Duration::from_millis(2))
        .unwrap();
    assert_eq!(public(&rotation), second);

    let mut always = KeyRotation::new(Duration::ZERO).unwrap();
    let first = always.exchange(779, true).unwrap();
    let second = always.exchange(779, true).unwrap();
    assert_ne!(first.public_key(), second.public_key());
    assert_ne!(first.salt(), second.salt());
}

#[test]
fn debug_hides_secrets() {
    let keys = server()
        .finish(&hex(CLIENT_KEY), "Notch", &hex(CANONICAL.integrity))
        .unwrap();
    assert_eq!(format!("{keys:?}"), "SessionKeys(..)");
}

/// Vector provided by the PR review, replayed with the vanilla classes.
#[test]
fn matches_vanilla_without_authentication() {
    let scalar: [u8; 32] = hex("5306118d69511caa6de619efd713f09caf0d2cfb14eba0104d929e1c7d3bd514")
        .try_into()
        .unwrap();
    let exchange = KeyExchange::new(
        StaticSecret::from(scalar),
        779,
        -3_661_288_015_331_456_423,
        false,
    );
    assert_eq!(
        exchange.public_key().as_slice(),
        hex(
            "302a300506032b656e032100de6ac1a1771a208399020e7dc3e0abba11aba5b36a9549c809cf3f7494cfee30"
        )
    );
    let keys = exchange
        .finish(
            &hex("302a300506032b656e0321007f6cf1362e6bb59959717d20734bd39f7eb39ae04c70ae973d2d007e5960897f"),
            "C`]Nw&ykC.:/(#yQ",
            &hex("7b391e33a9b7457df03d7cb138a4c993e4a3be9a52895c128051366200a37a4b"),
        )
        .unwrap();
    assert_eq!(
        keys.server_hash(),
        "TU9I5241DT07RAKMP2U6I83IBDC1I74UGJAUKI82"
    );
    for (stream, key, iv) in [
        (
            &keys.inbound,
            "5c479d90ddc464533ff245114d0e70ae",
            "5950df33ed8172e32f2d3452838fd532",
        ),
        (
            &keys.outbound,
            "f7ec005a39583620bde91f6f21b1632d",
            "fce4e16f1670c62bed1fff30bac0bc31",
        ),
    ] {
        assert_eq!(stream.key.as_slice(), hex(key));
        assert_eq!(stream.iv.as_slice(), hex(iv));
    }
}

/// Batch decryption must yield the bytes of the `cfb8` crate, whatever the splitting.
#[test]
fn batched_decryption_matches_cfb8_for_any_split() {
    use cfb8::cipher::BlockModeDecrypt;

    let (key, iv) = ([7; 16], [9; 16]);
    let cipher: Vec<u8> = (0..1000u32).map(|i| (i * 167 + i / 251) as u8).collect();
    let mut expected = cipher.clone();
    let mut reference = cfb8::Decryptor::<Aes128>::new(&key.into(), &iv.into());
    reference.decrypt_blocks(Array::cast_slice_from_core_mut(
        expected.as_chunks_mut::<1>().0,
    ));

    let around_edges = [0, 1, 15, 16, 17, BATCH - 1, BATCH, BATCH + 1, 3 * BATCH + 5];
    for first in 0..around_edges.len() {
        let mut decryptor = Decryptor {
            cipher: Aes128::new(&key.into()),
            register: iv,
        };
        let mut data = cipher.clone();
        let mut rest = data.as_mut_slice();
        for size in around_edges.iter().cycle().skip(first) {
            if rest.is_empty() {
                break;
            }
            let (head, tail) = rest.split_at_mut((*size).min(rest.len()));
            decryptor.decrypt(head);
            rest = tail;
        }
        assert_eq!(data, expected, "start {first}");
    }
}

#[test]
fn exchange_carries_its_arguments() {
    let mut rotation = KeyRotation::new(DEFAULT_KEY_ROTATION).unwrap();
    let exchange = rotation.exchange(1234, false).unwrap();
    assert_eq!(exchange.protocol_version, 1234);
    assert!(!exchange.authentication_requested);
    assert_eq!(exchange.salt(), exchange.salt);
    assert_eq!(
        exchange.public_key(),
        &encode_public_key(PublicKey::from(&rotation.secret).as_bytes())
    );
}

/// `cargo test --release -p blazerod-protocol cfb8_throughput -- --ignored --nocapture`
#[test]
#[ignore = "throughput measurement"]
fn cfb8_throughput() {
    let keys = server()
        .finish(&hex(CLIENT_KEY), "Notch", &hex(CANONICAL.integrity))
        .unwrap();
    let (mut decryptor, mut encryptor) = keys.ciphers();
    let mut data = vec![0; 1 << 20];
    let mut measure = |name: &str, run: &mut dyn FnMut(&mut [u8])| {
        for size in [data.len(), 32] {
            let mut rates: Vec<f64> = (0..15)
                .map(|_| {
                    let start = Instant::now();
                    for _ in 0..8 {
                        for packet in std::hint::black_box(&mut data).chunks_mut(size) {
                            run(packet);
                        }
                    }
                    8.0 / start.elapsed().as_secs_f64()
                })
                .collect();
            rates.sort_by(f64::total_cmp);
            let (min, median, max) = (rates[0], rates[7], rates[14]);
            println!("{name}, {size} B: {median:.0} MiB/s ({min:.0} to {max:.0})");
        }
    };
    measure("encryption", &mut |data| encryptor.encrypt(data));
    measure("decryption", &mut |data| decryptor.decrypt(data));
}
