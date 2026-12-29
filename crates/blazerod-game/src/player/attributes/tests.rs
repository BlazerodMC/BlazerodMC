use blazerod_data::MobEffect;
use blazerod_world::save::{GameType, Spawn};

use super::*;
use crate::block::cases;
use crate::effect::Instance;
use crate::player::JoinRules;

/// Random additions and removals through vanilla's `AttributeMap`: after each, for every
/// attribute of the effect, its base, its value and its modifiers.
const VANILLA: &str = include_str!("../attribute_vectors.txt");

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
