use blazerod_data::MobEffect;
use blazerod_world::save::{GameType, Spawn};

use super::*;
use crate::block::cases;
use crate::effect::Instance;
use crate::player::JoinRules;
use crate::player::WALKED;

/// Random additions and removals through vanilla's `AttributeMap`: after each, for every
/// attribute of the effect, its base, its value and its modifiers.
const VANILLA: &str = include_str!("../attribute_vectors.txt");

/// An entry of the attribute `name`, with its modifiers: identifier and amount.
fn told(name: &str, base: f64, modifiers: &[(&str, f64)]) -> Tag {
    let modifiers = modifiers.iter().map(|&(id, amount)| {
        let mut tag = Compound::new();
        tag.insert("id", Tag::String(id.into()));
        tag.insert("amount", Tag::Double(amount));
        tag.insert("operation", Tag::String("add_value".into()));
        Tag::Compound(tag)
    });
    let mut entry = Compound::new();
    entry.insert("id", Tag::String(name.into()));
    entry.insert("base", Tag::Double(base));
    entry.insert("modifiers", Tag::List(modifiers.collect()));
    Tag::Compound(entry)
}

/// `AttributeMap.apply`: of the entries of an attribute the last gives the base, the modifiers of
/// all add up, and the last of an identifier replaces those before.
#[test]
fn repeated_entries_and_identifiers_are_read_as_in_vanilla() {
    let list = Tag::List(vec![
        told("max_health", 30.0, &[("a", 1.0), ("b", 2.0), ("a", 3.0)]),
        told("minecraft:armor", 1.0, &[]),
        told("minecraft:max_health", 40.0, &[("c", 4.0), ("b", 5.0)]),
    ]);
    let kept = |synced: &Synced| {
        let modifiers = synced.1.iter();
        let modifiers = modifiers.map(|m| (m.0.as_str().to_owned(), m.2));
        (synced.0, modifiers.collect::<Vec<_>>())
    };
    let of = |id: &str, amount| (format!("minecraft:{id}"), amount);
    let health = (40.0, vec![of("a", 3.0), of("c", 4.0), of("b", 5.0)]);
    let max_health = index_of("minecraft:max_health");
    let all = every_entry(Some(&list));
    let places: Vec<_> = all.iter().map(|(which, _)| *which).collect();
    assert_eq!(places, [max_health, index_of("minecraft:armor")]);
    assert_eq!(kept(&all[0].1), health);
    let one = entry(Some(&list), "minecraft:max_health", 20.0);
    assert_eq!(kept(&one), health);
}

/// A long list is walked once, whatever it repeats: for one attribute as for all of them.
#[test]
fn a_long_list_is_walked_once() {
    let entry_of = told("max_health", 30.0, &[("a", 1.0)]);
    let list = Tag::List(vec![entry_of; 3000]);
    let walked = |read: &dyn Fn()| {
        WALKED.with(|walked| walked.set(0));
        read();
        WALKED.with(std::cell::Cell::get)
    };
    let all = || assert_eq!(every_entry(Some(&list))[0].1.1.len(), 1);
    assert_eq!(walked(&all), 3000);
    let mut player = player();
    let mut file = Compound::new();
    file.insert("attributes", list.clone());
    player.file = Arc::new(file);
    let synced = || assert!(player.synced_attributes().count() > 20);
    assert_eq!(walked(&synced), 3000);
}

thread_local! {
    static COMPARED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// A modifier identifier which counts how often it is compared.
struct Counted(u32);

impl Hash for Counted {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.0.hash(state);
    }
}

impl PartialEq for Counted {
    fn eq(&self, other: &Self) -> bool {
        COMPARED.with(|compared| compared.set(compared.get() + 1));
        self.0 == other.0
    }
}

impl Eq for Counted {}

/// Finding the repeated identifiers does not compare each modifier with all the others.
#[test]
fn repeated_identifiers_are_found_without_comparing_all_pairs() {
    let mut modifiers: Vec<_> = (0..4000).map(|i| (Counted(i % 2000), 0, i)).collect();
    keep_last(&mut modifiers);
    assert!(modifiers.iter().map(|m| m.2).eq(2000..4000));
    let compared = COMPARED.with(std::cell::Cell::get);
    assert!((2000..=4000).contains(&compared), "{compared}");
}

fn player() -> Player {
    let spawn = Spawn::default();
    let rules = JoinRules {
        default_game_mode: GameType::Survival,
        forced_game_mode: None,
        dimensions: &[],
        spawn: &spawn,
        random_yaw: 0.0,
    };
    Player::join(None, &rules, |_, _| [0.5, 0.0, 0.5]).unwrap()
}

/// The bounds of those which `Player` does not hold.
fn range(name: &str) -> (f64, f64) {
    match name {
        "movement_speed" | "attack_speed" => (0.0, 1024.0),
        "attack_damage" | "max_absorption" => (0.0, 2048.0),
        "max_health" => (1.0, 1024.0),
        "waypoint_transmit_range" => (0.0, 6.0e7),
        _ => (-1024.0, 1024.0),
    }
}

#[test]
fn effects_change_attributes_as_vanilla_does() {
    let mut held = player();
    let mut checked = 0;
    for line in VANILLA.lines() {
        if line == "seq" {
            held = player();
            continue;
        }
        let mut cells = line.split('|');
        let (step, effect) = cells.next().unwrap().split_at(1);
        let mut effect = effect.split(' ');
        let name = effect.next().unwrap();
        let effect_kind = MobEffect::from_name(&format!("minecraft:{name}")).unwrap();
        held.effects.remove(effect_kind);
        if step == "+" {
            let amplifier = effect.next().unwrap().parse().unwrap();
            held.effects.add(effect_kind, Instance::new(100, amplifier));
        }
        held.refresh_modifiers(effect_kind);
        for cell in cells {
            let mut words = cell.split(' ');
            let name = words.next().unwrap();
            let base: f64 = words.next().unwrap().parse().unwrap();
            let value: f64 = words.next().unwrap().parse().unwrap();
            let mut wanted: Vec<_> = words.map(str::to_owned).collect();
            wanted.sort();
            let full = format!("minecraft:{name}");
            let list = held.file.get("attributes");
            let (ours, modifiers) = entry(list, &full, -1.0);
            assert_eq!(ours, base, "{line}");
            let mut modifiers: Vec<_> = modifiers
                .iter()
                .map(|(id, operation, amount)| {
                    let id = id.as_str().trim_start_matches("minecraft:");
                    format!("{id},{amount:?},{}", OPERATIONS[*operation])
                })
                .collect();
            modifiers.sort();
            assert_eq!(modifiers, wanted, "{line}");
            let (min, max) = range(name);
            assert_eq!(attribute(list, &full, (base, min, max)), value, "{line}");
            checked += 1;
        }
    }
    assert!(checked > 150, "{checked}");
}

#[test]
fn a_value_of_minus_zero_is_the_bound_of_zero() {
    // -5 of armor, then all of it taken: `Math.clamp` of vanilla gives +0.0, of -2.0 to 1.0 -0.0.
    let entry = vec![
        (Identifier::parse("a").unwrap(), 0, -5.0),
        (Identifier::parse("b").unwrap(), 2, -1.0),
    ];
    let zero = calculate((0.0, entry.clone()), (0.0, 0.0, 30.0));
    assert_eq!(zero.to_bits(), 0.0_f64.to_bits());
    let kept = calculate((0.0, entry), (0.0, -2.0, 1.0));
    assert_eq!(kept.to_bits(), (-0.0_f64).to_bits());
}

/// Values drawn around the bounds, signed zeros, infinities and NaN included, and up to seven
/// modifiers of any operation: the results to the bit, pinned by their digests.
#[test]
fn the_value_of_drawn_modifiers_is_the_same_to_the_bit() {
    let lines: Vec<String> = drawn(20_000)
        .into_iter()
        .map(|(synced, range)| format!("{:016x}", calculate(synced, range).to_bits()))
        .collect();
    let digests = [
        0x71149d32155ff0e8,
        0x872eec48986b9c78,
        0xcf25fb4e946703ba,
        0x23de310ce35de813,
        0xd8327bc2d6813b14,
    ];
    cases::check("attribute_values", &lines, 4000, &digests);
}

fn drawn(count: usize) -> Vec<(Synced, Range)> {
    const AMOUNTS: [f64; 16] = [
        0.0,
        -0.0,
        1.0,
        -1.0,
        0.1,
        0.2,
        -0.15,
        0.3,
        3.0,
        -5.0,
        1024.0,
        1e-17,
        1e300,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NAN,
    ];
    const BOUNDS: [(f64, f64); 5] = [
        (0.0, 30.0),
        (-2.0, 1.0),
        (1.0, 1024.0),
        (-1024.0, 1024.0),
        (0.0625, 16.0),
    ];
    let mut state = 26_u64;
    let mut draw = move |below: usize| {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1);
        (state >> 33) as usize % below
    };
    // The last three amounts are rare, or most results would be NaN.
    let amount = move |draw: &mut dyn FnMut(usize) -> usize| {
        let rare = draw(40) == 0;
        let of = if rare { AMOUNTS.len() } else { 12 };
        AMOUNTS[draw(of)]
    };
    let id = Identifier::parse("a").unwrap();
    (0..count)
        .map(|_| {
            let base = amount(&mut draw);
            let modifiers = (0..draw(8))
                .map(|_| (id.clone(), draw(3), amount(&mut draw)))
                .collect();
            let (min, max) = BOUNDS[draw(BOUNDS.len())];
            ((base, modifiers), (0.0, min, max))
        })
        .collect()
}

/// Of more modifiers than `MOST_SENT`, a client is told the last ones, and all are applied.
#[test]
fn a_client_is_told_a_bounded_number_of_modifiers() {
    let ids: Vec<String> = (0..MOST_SENT + 10).map(|i| format!("m{i}")).collect();
    let modifiers: Vec<_> = ids.iter().map(|id| (id.as_str(), 0.5)).collect();
    let mut file = Compound::new();
    let list = Tag::List(vec![told("max_health", 1.0, &modifiers)]);
    file.insert("attributes", list);
    let mut player = player();
    player.file = Arc::new(file);
    let which = index_of("minecraft:max_health");
    assert_eq!(player.value(which), 518.0);
    let mut synced = crate::entity_data::Attributes::new(0.1, true);
    synced.refresh(&player);
    let all = synced.all();
    let mut health = all.iter().filter(|a| !a.modifiers.0.is_empty());
    let told = &health.next().unwrap().modifiers.0;
    assert_eq!(told.len(), MOST_SENT);
    assert_eq!(told[0].id.as_str(), "minecraft:m10");
}

/// The values kept are those of the file, when it is read as when they are computed again.
#[test]
fn the_oxygen_bonus_and_the_burning_time_are_those_of_the_file() {
    let list = vec![
        told("oxygen_bonus", 5.0, &[]),
        told("burning_time", 0.5, &[("a", 0.25)]),
    ];
    let mut file = Compound::new();
    file.insert("attributes", Tag::List(list));
    let spawn = Spawn::default();
    let rules = JoinRules {
        default_game_mode: GameType::Survival,
        forced_game_mode: None,
        dimensions: &[],
        spawn: &spawn,
        random_yaw: 0.0,
    };
    let mut player = Player::join(Some(file), &rules, |_, _| [0.5, 0.0, 0.5]).unwrap();
    assert_eq!((player.oxygen_bonus, player.burning_time), (5.0, 0.75));
    (player.oxygen_bonus, player.burning_time) = (0.0, 0.0);
    player.recompute_attributes();
    assert_eq!((player.oxygen_bonus, player.burning_time), (5.0, 0.75));
}

/// The respawned entity has not the modifiers of the dead one: the two values it keeps are
/// computed without them.
#[test]
fn a_respawn_computes_the_oxygen_bonus_and_the_burning_time_again() {
    let mut player = player();
    let list = vec![
        told("oxygen_bonus", 5.0, &[("a", 2.0)]),
        told("burning_time", 0.5, &[("a", 0.25)]),
    ];
    let mut file = Compound::new();
    file.insert("attributes", Tag::List(list));
    player.file = Arc::new(file);
    player.recompute_attributes();
    assert_eq!((player.oxygen_bonus, player.burning_time), (7.0, 0.75));
    player.reborn();
    assert_eq!((player.oxygen_bonus, player.burning_time), (5.0, 0.5));
}
