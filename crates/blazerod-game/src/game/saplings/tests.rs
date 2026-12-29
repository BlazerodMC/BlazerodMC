use std::collections::BTreeMap;

use blazerod_data::{Block, BlockState, properties};
use blazerod_nbt::Tag;
use blazerod_world::light::SectionLight;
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
    for seed in 0..100 {
        set(&mut game, AT, sapling);
        game.loot.level = LegacyRandom::new(seed * 7919);
        let drawn = game.loot.level.clone().next_int_bounded(7);
        game.random_tick(AT, sapling);
        let state = game
            .chunks
            .block_state(AT[0], AT[1], AT[2])
            .expect("loaded");
        let moved = state.get(properties::STAGE) == Some(1);
        assert_eq!(moved, drawn == 0, "seed {seed}");
        ready += i32::from(moved);
    }
    assert!(ready > 0);
    // In a dark chunk nothing is drawn.
    let (mut game, _) = land("minecraft:plains", true);
    set(&mut game, AT, sapling);
    let random = game.loot.level.clone();
    game.tick_sapling(AT, sapling);
    assert_eq!(format!("{random:?}"), format!("{:?}", game.loot.level));
}

/// Unlike crops and bamboo, saplings wait for the day or for a lamp.
#[test]
fn a_sapling_in_the_open_does_not_grow_at_night() {
    let (mut game, _) = world_of(GameType::Creative, &[]);
    let sapling = Block::OAK_SAPLING.default_state();
    set(&mut game, AT, sapling);
    let drawn = |game: &mut Game, time| {
        game.set_day_time(time);
        let before = format!("{:?}", game.loot.level);
        game.tick_sapling(AT, sapling);
        before != format!("{:?}", game.loot.level)
    };
    assert!(drawn(&mut game, 6_000));
    assert!(!drawn(&mut game, 18_000));
    // The light of the sky passes from 9 to 8 in the evening.
    let falls = (11_867..13_670).find(|&time| !drawn(&mut game, time));
    assert_eq!(falls, Some(13_015));

    let pos = ChunkPos { x: 0, z: 0 };
    let mut lit = (**game.chunks.get(pos).expect("loaded")).clone();
    Arc::make_mut(&mut lit.light).block[1] = SectionLight::Uniform(14);
    game.chunks.lit(pos, Ok(Arc::new(lit)), true, false);
    assert!(drawn(&mut game, 18_000));
}

#[test]
fn a_flower_counts_two_blocks_to_the_sides_and_one_up_or_down() {
    let (mut game, _) = world_of(GameType::Creative, &[]);
    let [x, y, z] = AT;
    let near = [([2, 0, 2], true), ([-2, 1, -2], true), ([0, -1, 2], true)];
    let far = [([3, 0, 0], false), ([0, 0, -3], false), ([0, 2, 0], false)];
    for ([dx, dy, dz], counts) in near.into_iter().chain(far) {
        let at = [x + dx, y + dy, z + dz];
        let before = game.chunks.block_state(at[0], at[1], at[2]);
        set(&mut game, at, Block::POPPY.default_state());
        assert_eq!(game.flowers_near(AT), counts, "{dx} {dy} {dz}");
        set(&mut game, at, before.expect("loaded"));
    }
}

#[test]
fn of_two_squares_the_one_to_the_south_east_is_taken() {
    let (mut game, _) = world_of(GameType::Creative, &[]);
    let [x, y, z] = AT;
    let sapling = Block::SPRUCE_SAPLING.default_state();
    for dx in -1..=1 {
        for dz in -1..=1 {
            set(&mut game, [x + dx, y, z + dz], sapling);
        }
    }
    let corner = |game: &Game| game.square_of_saplings(AT, sapling.block());
    assert_eq!(corner(&game), Some([x, y, z]));
    // Then the one to the north east, then to the south west.
    set(&mut game, [x + 1, y, z + 1], Block::AIR.default_state());
    assert_eq!(corner(&game), Some([x, y, z - 1]));
    set(&mut game, [x + 1, y, z - 1], Block::AIR.default_state());
    assert_eq!(corner(&game), Some([x - 1, y, z]));
}

#[test]
fn a_tree_keeps_the_bees_of_its_nest() {
    let (mut game, _) = world_of(GameType::Creative, &[]);
    let [x, y, z] = AT;
    let sapling = Block::BIRCH_SAPLING.default_state();
    let sapling = sapling.set(properties::STAGE, 1).expect("a stage");
    set(&mut game, [x + 2, y, z], Block::POPPY.default_state());
    let empty = snapshot(&game);
    // One tree in twenty has a nest.
    for seed in 0..400 {
        set(&mut game, AT, sapling);
        game.loot.level = LegacyRandom::new(seed);
        game.advance_sapling(AT, sapling);
        let grown = snapshot(&game);
        let nest = grown.iter().find(|(_, s)| s.block() == Block::BEE_NEST);
        if let Some((&nest, _)) = nest {
            let entity = game.chunks.block_entity(nest).expect("a block entity");
            let bees = entity.get("bees").expect("bees");
            assert!(matches!(bees, Tag::List(bees) if bees.len() >= 2));
            return;
        }
        for (&at, &state) in &grown {
            if state != empty[&at] {
                set(&mut game, at, empty[&at]);
            }
        }
    }
    panic!("no nest");
}

#[test]
fn a_sapling_next_to_a_chunk_not_loaded_stays() {
    let (mut game, _) = world_of(GameType::Creative, &[]);
    let [_, y, z] = AT;
    let loaded = |game: &Game, x| game.chunks.block_state(x, y, z).is_some();
    let last = (0..)
        .map(|chunk| chunk * 16 + 15)
        .find(|&x| !loaded(&game, x + 1));
    let at = [last.expect("an edge"), y, z];
    let sapling = Block::OAK_SAPLING.default_state();
    let sapling = sapling.set(properties::STAGE, 1).expect("a stage");
    set(&mut game, at, sapling);
    game.advance_sapling(at, sapling);
    assert_eq!(game.chunks.block_state(at[0], y, z), Some(sapling));
}
