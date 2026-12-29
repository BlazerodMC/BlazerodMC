use std::collections::BTreeMap;

use blazerod_data::{Block, BlockState, properties};
use blazerod_world::save::GameType;
use blazerod_worldgen::random::LegacyRandom;

use super::*;
use crate::game::movement::tests::world_of;
use crate::game::weather::tests::land;
use crate::world_change::UPDATE_KNOWN_SHAPE;

/// Where the sapling of `saplings.txt` stands, on the stone of the flat world.
const AT: [i32; 3] = [8, -60, 8];
/// How far from it a tree is looked for, more than the widest one reaches.
const REACH: i32 = 14;

fn snapshot(game: &Game) -> BTreeMap<[i32; 3], BlockState> {
    let mut blocks = BTreeMap::new();
    for x in AT[0] - REACH..=AT[0] + REACH {
        for z in AT[2] - REACH..=AT[2] + REACH {
            // Below the sapling to the dirt under a root, above to the highest crown.
            for y in AT[1] - 6..=AT[1] + 40 {
                let state = game.chunks.block_state(x, y, z).expect("loaded");
                blocks.insert([x, y, z], state);
            }
        }
    }
    blocks
}

/// FNV-1a of the changed blocks, in the order vanilla's program wrote them.
fn digest(changed: &BTreeMap<String, u16>) -> u64 {
    let text = changed
        .iter()
        .map(|(at, state)| format!("{at},{state};"))
        .collect::<String>();
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3)
    })
}

fn set(game: &mut Game, [x, y, z]: [i32; 3], state: BlockState) {
    // Written without updates: the world is as the case says, whatever would hold in it.
    game.chunks
        .change_block([x, y, z], state, UPDATE_KNOWN_SHAPE);
}

/// `saplings.txt`: vanilla's `TreeGrower` for chosen saplings, seeds and surroundings.
#[test]
fn saplings_grow_into_the_trees_vanilla_grows() {
    let (mut game, _) = world_of(GameType::Creative, &[]);
    let empty = snapshot(&game);
    let mut differences = Vec::new();
    let lines = include_str!("saplings.txt").lines();
    for line in lines.filter(|line| !line.starts_with('#')) {
        let fields: Vec<&str> = line.split(' ').collect();
        let [state, seed, variant, count, expected] = fields[..] else {
            panic!("{line}");
        };
        let ready = BlockState::from_id(state.parse().unwrap()).expect("state");
        for (&at, &state) in &snapshot(&game) {
            if state != empty[&at] {
                set(&mut game, at, empty[&at]);
            }
        }
        let [x, y, z] = AT;
        set(&mut game, AT, ready);
        match variant {
            "plain" => {}
            "flower" => set(
                &mut game,
                [x + 2, y + 1, z - 2],
                Block::POPPY.default_state(),
            ),
            "roofed" => set(&mut game, [x, y + 3, z], Block::OBSIDIAN.default_state()),
            square => {
                let corner = square.strip_prefix("square").expect("a square");
                let corners = [(0, 0), (-1, 0), (0, -1), (-1, -1)];
                let (dx, dz) = corners[corner.parse::<usize>().unwrap()];
                for i in 0..4 {
                    set(&mut game, [x + dx + i % 2, y, z + dz + i / 2], ready);
                }
            }
        }
        let before = snapshot(&game);
        game.loot.level = LegacyRandom::new(seed.parse().unwrap());
        game.advance_sapling(AT, ready);
        let changed: BTreeMap<String, u16> = snapshot(&game)
            .into_iter()
            .filter(|(at, state)| before[at] != *state)
            .map(|([x, y, z], state)| (format!("{x},{y},{z}"), state.id()))
            .collect();
        let ours = (changed.len().to_string(), format!("{:x}", digest(&changed)));
        if ours != (count.to_owned(), expected.to_owned()) {
            differences.push(format!("{line}: ours {ours:?}"));
        }
    }
    let first: Vec<_> = differences.iter().take(12).collect();
    assert!(
        differences.is_empty(),
        "{} differences: {first:#?}",
        differences.len()
    );
}

#[test]
fn a_sapling_moves_on_with_light_one_tick_in_seven() {
    let (mut game, _) = world_of(GameType::Creative, &[]);
    let sapling = Block::OAK_SAPLING.default_state();
    set(&mut game, AT, sapling);
    let mut ready = 0;
    for seed in 0..700 {
        set(&mut game, AT, sapling);
        game.loot.level = LegacyRandom::new(seed * 7919);
        game.random_tick(AT, sapling);
        let state = game
            .chunks
            .block_state(AT[0], AT[1], AT[2])
            .expect("loaded");
        ready += i32::from(state.get(properties::STAGE) == Some(1));
    }
    assert!((60..150).contains(&ready), "{ready}");
    // In a dark chunk nothing is drawn.
    let (mut game, _) = land("minecraft:plains", true);
    set(&mut game, AT, sapling);
    let random = game.loot.level.clone();
    game.tick_sapling(AT, sapling);
    assert_eq!(format!("{random:?}"), format!("{:?}", game.loot.level));
}
