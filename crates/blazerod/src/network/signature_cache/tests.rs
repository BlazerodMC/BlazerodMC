use blazerod_protocol::play::clientbound::PlayerChat;
use blazerod_protocol::{List, McString, RawNbt, Uuid, VarInt};

use super::*;
use crate::network::connection::frame_body;

/// The ids vanilla's `MessageSignatureCache` gives to 400 messages, each naming some of
/// those before it, made by a Java program calling it. A line is a message: the numbers of
/// those seen, then the id of each, -1 for one sent in full.
const VECTORS: &str = include_str!("vectors.txt");

/// The signature of the message `number`.
fn signature(number: usize) -> Signature {
    let mut signature = [0; 256];
    signature[..2].copy_from_slice(&u16::try_from(number).unwrap().to_be_bytes());
    signature
}

#[test]
fn ids_are_those_of_vanillas_cache() {
    let mut cache = SignatureCache::default();
    let mut messages = 0;
    for (number, line) in VECTORS.lines().enumerate() {
        let (seen, ids) = line.split_once(' ').unwrap();
        let numbers = |list: &str| -> Vec<i32> {
            let some = list.split(',').filter(|&n| n != "_");
            some.map(|n| n.parse().unwrap()).collect()
        };
        let seen: Vec<_> = numbers(seen)
            .into_iter()
            .map(|n| signature(usize::try_from(n).unwrap()))
            .collect();
        let packed: Vec<_> = seen
            .iter()
            .map(|s| cache.pack(s).map_or(-1, i32::from))
            .collect();
        assert_eq!(packed, numbers(ids), "message {number}");
        cache.push(&seen, &signature(number));
        assert!(cache.0.len() <= CAPACITY);
        messages += 1;
    }
    assert_eq!((messages, cache.0.len()), (400, CAPACITY));
}

/// A `player_chat` signed `signature`, naming `seen` in full.
fn body(number: usize, name: &[u8], seen: &[Signature], signature: Signature) -> Vec<u8> {
    let full = |&signature| PackedSignature::Full(Box::new(signature));
    let chat = PlayerChat {
        global_index: VarInt(i32::try_from(number).unwrap()),
        sender: Uuid(7),
        index: VarInt(1),
        signature: Some(signature),
        content: McString("has anyone seen my iron?".into()),
        timestamp: 1_800_000_000_000,
        salt: 7,
        last_seen: List(seen.iter().map(full).collect()),
        unsigned_content: None,
        filter_mask: VarInt(0),
        chat_type: VarInt(1),
        name: RawNbt(name),
        target_name: None,
    };
    let mut body = Vec::new();
    Clientbound::PlayerChat(chat).encode(&mut body).unwrap();
    body
}

/// The client caches a message even when none of what it names was in its cache.
#[test]
fn what_is_sent_in_full_is_cached_too() {
    let name = name();
    let mut cache = SignatureCache::default();
    cache.push(&[], &signature(0));
    // Names only what the client has not, then the same again.
    for (number, ids) in [(1, [None, None]), (2, [Some(2), Some(1)])] {
        let seen = [signature(10), signature(11)];
        let sent = body(number, &name, &seen, signature(number));
        let compacted = cache.compact(&sent, &signature(number)).unwrap();
        let Ok(Clientbound::PlayerChat(chat)) = Clientbound::decode(&compacted) else {
            panic!("not a player message");
        };
        let packed = chat.last_seen.0.iter().map(|entry| match entry {
            PackedSignature::Full(_) => None,
            PackedSignature::Cached(id) => Some(*id),
        });
        assert_eq!(packed.collect::<Vec<_>>(), ids, "message {number}");
    }
}

/// The numbers of the messages whose signatures the cache holds, by place.
fn places(cache: &SignatureCache) -> Vec<usize> {
    let number = |s: &Signature| usize::from(u16::from_be_bytes([s[0], s[1]]));
    cache.0.iter().map(number).collect()
}

fn push(cache: &mut SignatureCache, seen: &[usize], number: usize) {
    let seen: Vec<_> = seen.iter().map(|&n| signature(n)).collect();
    cache.push(&seen, &signature(number));
}

#[test]
fn the_message_comes_first_then_what_it_had_seen_latest_first() {
    let mut cache = SignatureCache::default();
    push(&mut cache, &[1, 2, 3], 4);
    assert_eq!(places(&cache), [4, 3, 2, 1]);
    push(&mut cache, &[2], 5);
    assert_eq!(places(&cache), [5, 2, 4, 3, 1]);
}

/// What is named twice is cached twice, and an old copy leaves its place only for one which
/// comes in.
#[test]
fn repeats_take_as_many_places_as_they_come_in() {
    let mut cache = SignatureCache::default();
    push(&mut cache, &[1, 1, 1], 2);
    assert_eq!(places(&cache), [2, 1, 1, 1]);
    // One entry comes in: of the three copies of 1, one leaves.
    push(&mut cache, &[], 1);
    assert_eq!(places(&cache), [1, 2, 1, 1]);
    // Two entries, both 5, none old.
    push(&mut cache, &[5], 5);
    assert_eq!(places(&cache), [5, 5, 1, 2, 1, 1]);
    // Two entries: the two first old copies of them leave, the others stay.
    push(&mut cache, &[1], 2);
    assert_eq!(places(&cache), [2, 1, 5, 5, 1, 1]);
}

#[test]
fn a_full_cache_drops_what_is_pushed_off_its_end() {
    let mut cache = SignatureCache::default();
    for number in 0..CAPACITY {
        push(&mut cache, &[], number);
    }
    let older = |from: usize, to: usize| (to..from).rev();
    push(&mut cache, &[], 200);
    let expected: Vec<usize> = [200].into_iter().chain(older(CAPACITY, 1)).collect();
    assert_eq!(places(&cache), expected);
    // The oldest one seen again stays, the two after it fall; 0, gone, comes back.
    push(&mut cache, &[0, 1], 201);
    let expected: Vec<usize> = [201, 1, 0, 200]
        .into_iter()
        .chain(older(CAPACITY, 4))
        .collect();
    assert_eq!(places(&cache), expected);
    // More come in than the cache holds.
    let many: Vec<usize> = (300..300 + CAPACITY + 5).collect();
    push(&mut cache, &many, 500);
    let expected: Vec<usize> = [500]
        .into_iter()
        .chain(older(300 + CAPACITY + 5, 300 + 6))
        .collect();
    assert_eq!(places(&cache), expected);
}

/// Bytes which do not compress, as those of a signature.
fn noise(seed: &mut u64) -> Signature {
    let mut signature = [0; 256];
    for chunk in signature.chunks_mut(8) {
        *seed ^= *seed << 13;
        *seed ^= *seed >> 7;
        *seed ^= *seed << 17;
        chunk.copy_from_slice(&seed.to_le_bytes());
    }
    signature
}

/// A named component as a player's: text, insertion, click and hover.
fn name() -> Vec<u8> {
    fn string(out: &mut Vec<u8>, key: &str, value: &str) {
        out.push(8);
        for text in [key, value] {
            out.extend(u16::try_from(text.len()).unwrap().to_be_bytes());
            out.extend(text.as_bytes());
        }
    }
    fn compound(out: &mut Vec<u8>, key: &str) {
        out.push(10);
        out.extend(u16::try_from(key.len()).unwrap().to_be_bytes());
        out.extend(key.as_bytes());
    }
    let mut out = vec![10];
    string(&mut out, "text", "Notch");
    string(&mut out, "insertion", "Notch");
    compound(&mut out, "click_event");
    string(&mut out, "action", "suggest_command");
    string(&mut out, "command", "/tell Notch ");
    out.push(0);
    compound(&mut out, "hover_event");
    string(&mut out, "action", "show_entity");
    string(&mut out, "id", "minecraft:player");
    string(&mut out, "uuid", "069a79f4-44e9-4726-a5be-fca90e38aaf5");
    string(&mut out, "name", "Notch");
    out.extend([0, 0]);
    out
}

/// What each recipient of a message costs, sent in full as before the cache, then through
/// it. `cargo test --release -p blazerod --bin blazerod cost_of_compaction -- --ignored
/// --nocapture`.
#[test]
#[ignore = "a measure"]
#[allow(clippy::print_stdout, reason = "the measures are its result")]
fn cost_of_compaction() {
    const MESSAGES: usize = 10_000;
    let name = name();
    for (case, seen_count, cached) in [
        ("20 seen, all cached", 20, true),
        ("20 seen, none cached", 20, false),
        ("nothing seen", 0, false),
    ] {
        let mut seed = 0x9e37_79b9_7f4a_7c15;
        let mut sent: Vec<_> = (0..seen_count).map(|_| noise(&mut seed)).collect();
        let mut cache = SignatureCache::default();
        cache.push(&sent, &noise(&mut seed));
        let messages: Vec<_> = (0..MESSAGES)
            .map(|number| {
                let seen: Vec<_> = if cached {
                    sent[sent.len() - seen_count..].to_vec()
                } else {
                    (0..seen_count).map(|_| noise(&mut seed)).collect()
                };
                let signature = noise(&mut seed);
                sent.push(signature);
                (body(number, &name, &seen, signature), signature)
            })
            .collect();
        let mut out = Vec::new();
        let mut run = |compact: bool, mut cache: SignatureCache| {
            let (mut bytes, start) = (0, std::time::Instant::now());
            for (body, signature) in &messages {
                let body = match compact {
                    true => cache.compact(body, signature).unwrap(),
                    false => Cow::Borrowed(&body[..]),
                };
                out.clear();
                frame_body(&body, Some(256), &mut out).unwrap();
                bytes += out.len();
            }
            let micros = start.elapsed().as_secs_f64() * 1e6 / MESSAGES as f64;
            (micros, bytes / MESSAGES)
        };
        // Before and after in turn, nine times: the median and the range of each.
        let mut times = [Vec::new(), Vec::new()];
        let mut sizes = [0, 0];
        for _ in 0..9 {
            for (side, compact) in [false, true].into_iter().enumerate() {
                let (micros, size) = run(compact, SignatureCache(cache.0.clone()));
                times[side].push(micros);
                sizes[side] = size;
            }
        }
        for (side, label) in ["before", "after"].into_iter().enumerate() {
            times[side].sort_by(f64::total_cmp);
            println!(
                "{case}, {label}: {:.1} µs ({:.1} to {:.1}), {} B",
                times[side][4], times[side][0], times[side][8], sizes[side]
            );
        }
    }
}
