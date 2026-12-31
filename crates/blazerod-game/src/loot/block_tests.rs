//! `block_vectors.txt` comes from the classes of vanilla 26.4.1, called by a small
//! Java program without a server: `Block.getDrops` for a player and for `dropResources`,
//! `onExplosionHit` for an explosion, all drawing from the same `RandomSequences`, one break after
//! another. A `world` line starts again from no sequence: seed, salt, include the world seed,
//! include the sequence name. A break line: block state, cause, tool item, enchantments, bits of
//! the radius, source entity, block above, block below, stacks, seed of the level generator,
//! experience, the `nextLong` of that generator. A `saved` line is a sequence as vanilla encodes it
//! at the end.

use std::collections::BTreeMap;
use std::sync::LazyLock;

use blazerod_data::{Block, BlockState, Item};
use blazerod_nbt::{Compound, Tag};
use blazerod_worldgen::random::{LegacyRandom, RandomSource};

use super::*;
use crate::block::cases;

static TABLES: LazyLock<LootTables> = LazyLock::new(LootTables::vanilla);

fn number(text: &str) -> i64 {
    text.parse().unwrap()
}

fn state(text: &str) -> Option<BlockState> {
    (text != "-").then(|| BlockState::from_id(number(text) as u16).unwrap())
}

fn sequences(salt: i32, include_world_seed: bool, include_sequence_id: bool) -> RandomSequences {
    let mut data = Compound::new();
    data.insert("salt", Tag::Int(salt));
    data.insert("include_world_seed", Tag::Byte(include_world_seed.into()));
    data.insert("include_sequence_id", Tag::Byte(include_sequence_id.into()));
    data.insert("sequences", Tag::Compound(Compound::new()));
    RandomSequences::load(&Tag::Compound(data)).unwrap()
}

/// The words of each sequence, by name.
fn saved(sequences: &mut RandomSequences) -> BTreeMap<String, Vec<i64>> {
    let Tag::Compound(data) = sequences.save() else {
        panic!("compound");
    };
    let Some(Tag::Compound(all)) = data.get("sequences") else {
        panic!("sequences");
    };
    all.iter()
        .map(|(name, sequence)| {
            let Tag::Compound(sequence) = sequence else {
                panic!("sequence");
            };
            let Some(Tag::LongArray(words)) = sequence.get("source") else {
                panic!("source");
            };
            (name.to_string_lossy(), words.clone())
        })
        .collect()
}

/// The number of breaks that match, and of those refused for their block entity.
fn check(vectors: &str) -> (usize, usize) {
    let (mut matched, mut refused) = (0, 0);
    let mut world = (0, sequences(0, true, true));
    let mut expected = BTreeMap::new();
    let finish = |world: &mut (i64, RandomSequences), expected: &mut BTreeMap<String, Vec<i64>>| {
        assert_eq!(saved(&mut world.1), std::mem::take(expected));
    };
    for line in vectors.lines() {
        let fields: Vec<&str> = line.split(' ').collect();
        if let ["world", seed, salt, include_world_seed, include_id] = fields[..] {
            finish(&mut world, &mut expected);
            let salt = number(salt) as i32;
            let made = sequences(salt, include_world_seed == "1", include_id == "1");
            world = (number(seed), made);
            continue;
        }
        if let ["saved", name, low, high] = fields[..] {
            expected.insert(name.to_owned(), vec![number(low), number(high)]);
            continue;
        }
        let [
            block_state,
            cause,
            tool,
            enchantments,
            radius,
            entity,
            above,
            below,
            drops,
            level_seed,
            experience,
            after,
        ] = fields[..]
        else {
            panic!("{line}");
        };
        let enchantments: Vec<(String, i32)> = enchantments
            .split(',')
            .filter_map(|e| e.split_once(':'))
            .map(|(id, level)| (format!("minecraft:{id}"), number(level) as i32))
            .collect();
        let enchantments: Vec<(&str, i32)> = enchantments
            .iter()
            .map(|(id, level)| (id.as_str(), *level))
            .collect();
        let tool = Tool {
            item: Item::from_id(number(tool) as u16).unwrap(),
            enchantments: &enchantments,
        };
        let cause = match cause {
            "0" | "1" => Cause::Player(tool),
            "2" => Cause::Explosion {
                radius: (radius != "-").then(|| f32::from_bits(number(radius) as u32)),
                entity: entity == "1",
                by_player: false,
                creative: false,
                carried: false,
            },
            _ => Cause::World,
        };
        let state_broken = state(block_state).unwrap();
        let broken = Broken {
            state: state_broken,
            cause,
            correct_tool: correct_for_drops(state_broken, tool.item),
            above: state(above),
            below: state(below),
        };
        let mut level = LegacyRandom::new(number(level_seed));
        match TABLES.block_drops(&broken, &mut world.1, world.0, &mut level) {
            Ok(given) => {
                let stacks: Vec<String> = given
                    .stacks
                    .iter()
                    .map(|d| format!("{}:{}", d.item.id(), d.count))
                    .collect();
                let wanted: Vec<&str> = drops.split(',').filter(|&d| d != "-").collect();
                assert_eq!(stacks, wanted, "{line}");
                assert_eq!(i64::from(given.experience), number(experience), "{line}");
                assert_eq!(level.next_long(), number(after), "level draws: {line}");
                matched += 1;
            }
            Err(Refusal::BlockEntity) => refused += 1,
            Err(other) => panic!("{other:?}: {line}"),
        }
    }
    finish(&mut world, &mut expected);
    (matched, refused)
}

#[test]
fn block_drops_match_vanilla_break_after_break() {
    let (matched, refused) = check(include_str!("block_vectors.txt"));
    assert!(matched > 2500, "{matched}");
    assert_eq!(matched + refused, 4800);
}

/// `BLAZEROD_BLOCK_VECTORS=<file> cargo test -p blazerod-game --release -- --ignored loot`.
#[test]
#[ignore = "large draw, generated outside the repository"]
fn a_large_draw_of_block_drops_matches_vanilla() {
    let path = std::env::var("BLAZEROD_BLOCK_VECTORS").expect("BLAZEROD_BLOCK_VECTORS");
    let (matched, refused) = check(&std::fs::read_to_string(path).unwrap());
    println!("{matched} matched, {refused} refused");
}

/// The blocks needing a tool that each item is correct for in vanilla 26.4.1, pinned by their
/// digests. A line is an item and those blocks.
#[test]
fn every_item_is_correct_for_the_same_blocks_as_in_vanilla() {
    let needing: Vec<Block> = (0..)
        .map_while(Block::from_id)
        .filter(|b| b.default_state().requires_tool())
        .collect();
    let mut lines = Vec::new();
    for item in (0..).map_while(Item::from_id) {
        let ours: Vec<String> = needing
            .iter()
            .filter(|b| correct_for_drops(b.default_state(), item))
            .map(|b| b.id().to_string())
            .collect();
        if !ours.is_empty() {
            lines.push(format!("{} {}", item.id(), ours.join(",")));
        }
    }
    for (item, block, correct) in [
        ("wooden_pickaxe", "stone", true),
        ("wooden_pickaxe", "raw_gold_block", false),
        ("stone_pickaxe", "raw_copper_block", true),
        ("iron_pickaxe", "raw_gold_block", true),
        ("iron_pickaxe", "obsidian", false),
        ("diamond_pickaxe", "obsidian", true),
        ("wooden_shovel", "snow", true),
        ("wooden_axe", "stone", false),
        ("shears", "cobweb", true),
        ("stick", "cobweb", false),
    ] {
        let block = Block::from_name(&format!("minecraft:{block}")).unwrap();
        let tool = Item::from_name(&format!("minecraft:{item}")).unwrap();
        let ours = correct_for_drops(block.default_state(), tool);
        assert_eq!(ours, correct, "{item} on {}", block.name());
    }
    cases::check(
        "harvest",
        &lines,
        5,
        &[
            0xf5766fc498415cfd,
            0x8a3f3183e59b8c06,
            0xe9f0e8c9b953c0fa,
            0x78a2f7954f441256,
            0xf18bd8da500d7e18,
        ],
    );
}

fn broken(block: &str, cause: Cause<'static>) -> Broken<'static> {
    Broken {
        state: Block::from_name(block).unwrap().default_state(),
        cause,
        correct_tool: true,
        above: None,
        below: None,
    }
}

fn give(block: &str, cause: Cause<'static>) -> Result<BlockDrops, Refusal> {
    let broken = broken(block, cause);
    let mut level = LegacyRandom::new(1);
    TABLES.block_drops(&broken, &mut RandomSequences::default(), 1, &mut level)
}

const DIAMOND_PICKAXE: &str = "minecraft:diamond_pickaxe";

fn player() -> Cause<'static> {
    Cause::Player(Tool {
        item: Item::from_name(DIAMOND_PICKAXE).unwrap(),
        enchantments: &[],
    })
}

#[test]
fn a_block_entity_is_only_needed_to_say_what_a_moving_piston_is() {
    let piston = give("minecraft:moving_piston", player());
    assert_eq!(piston, Err(Refusal::BlockEntity));
    let chest = give("minecraft:chest", player()).unwrap();
    let copied = 1
        << super::COPIED
            .iter()
            .position(|&c| c == "minecraft:custom_name")
            .unwrap();
    assert_eq!(chest.stacks[0].copied, copied);
    // A cracked pot drops its sherds, which its block entity has, and not itself.
    let pot = Block::from_name("minecraft:decorated_pot").unwrap();
    let cracked = pot
        .states()
        .find(|s| s.properties().any(|p| p == ("cracked", "true")))
        .unwrap();
    let mut sherds = broken("minecraft:decorated_pot", Cause::World);
    sherds.state = cracked;
    let mut level = LegacyRandom::new(1);
    assert_eq!(
        TABLES.block_drops(&sherds, &mut RandomSequences::default(), 1, &mut level),
        Ok(BlockDrops::default())
    );
    // Without silk touch, nothing is copied.
    let nothing = BlockDrops::default();
    assert_eq!(give("minecraft:bee_nest", player()), Ok(nothing));
}

#[test]
fn every_block_with_a_block_entity_but_the_moving_piston_gives_its_drops() {
    let blocks = (0..).map_while(Block::from_id);
    let with_entity: Vec<Block> = blocks
        .filter(|b| b.default_state().block_entity())
        .collect();
    let refused = with_entity
        .iter()
        .filter(|b| give(b.name(), player()).is_err());
    let refused: Vec<&str> = refused.map(|b| b.name()).collect();
    assert_eq!(refused, ["minecraft:moving_piston"]);
}

#[test]
fn an_explosion_gives_experience_only_behind_a_player_and_nothing_from_tnt() {
    let explosion = |by_player| Cause::Explosion {
        radius: None,
        entity: true,
        by_player,
        creative: false,
        carried: false,
    };
    let ore = "minecraft:diamond_ore";
    assert_eq!(give(ore, explosion(false)).unwrap().experience, 0);
    let given = give(ore, explosion(true)).unwrap();
    assert!((3..=7).contains(&given.experience), "{given:?}");
    assert_eq!(given.stacks.len(), 1);
    assert_eq!(
        give("minecraft:tnt", explosion(true)),
        Ok(BlockDrops::default())
    );
    assert_eq!(give("minecraft:tnt", player()).unwrap().stacks.len(), 1);
}

#[test]
fn a_spawner_gives_experience_whatever_the_enchantment() {
    let silk = Cause::Player(Tool {
        item: Item::from_name(DIAMOND_PICKAXE).unwrap(),
        enchantments: &[("minecraft:silk_touch", 1)],
    });
    let given = give("minecraft:spawner", silk).unwrap();
    assert!((15..=43).contains(&given.experience), "{given:?}");
    assert_eq!(give("minecraft:diamond_ore", silk).unwrap().experience, 0);
}

#[test]
fn saved_sequences_go_on_where_they_stopped() {
    let mut sequences = RandomSequences::default();
    assert!(!sequences.dirty());
    let first = sequences.get("minecraft:blocks/stone", 42).next_long();
    assert!(sequences.dirty());
    let data = sequences.save();
    assert!(!sequences.dirty());
    let mut loaded = RandomSequences::load(&data).unwrap();
    let next = sequences.get("minecraft:blocks/stone", 42).next_long();
    // The world seed only counts when the sequence is created.
    let again = loaded.get("minecraft:blocks/stone", 7).next_long();
    assert_eq!(again, next);
    assert_ne!(again, first);
    // The two flags are true when absent.
    let mut bare = Compound::new();
    bare.insert("salt", Tag::Int(0));
    bare.insert("sequences", Tag::Compound(Compound::new()));
    let mut bare = RandomSequences::load(&Tag::Compound(bare)).unwrap();
    let drawn = bare.get("minecraft:blocks/stone", 42).next_long();
    assert_eq!(drawn, first);
    // Vanilla's codecs take any number for the salt and the flags.
    let mut other = Compound::new();
    other.insert("salt", Tag::Byte(0));
    other.insert("include_world_seed", Tag::Int(0));
    other.insert("sequences", Tag::Compound(Compound::new()));
    let mut other = RandomSequences::load(&Tag::Compound(other)).unwrap();
    let unseeded = other.get("minecraft:blocks/stone", 42).next_long();
    assert_ne!(unseeded, first);
    assert!(RandomSequences::load(&Tag::Compound(Compound::new())).is_none());
    assert!(RandomSequences::load(&Tag::Int(0)).is_none());
}

#[test]
fn a_natural_creaking_heart_gives_experience_to_a_player() {
    let heart = Block::from_name("minecraft:creaking_heart").unwrap();
    let explosion = |by_player, creative| Cause::Explosion {
        radius: None,
        entity: true,
        by_player,
        creative,
        carried: false,
    };
    for (natural, cause, awarded) in [
        ("true", player(), true),
        ("true", Cause::Player(empty_hand_tool()), true),
        ("true", explosion(true, false), true),
        ("true", explosion(true, true), false),
        ("true", explosion(false, false), false),
        ("true", Cause::World, false),
        ("false", player(), false),
    ] {
        let mut broken = broken("minecraft:creaking_heart", cause);
        broken.state = heart
            .states()
            .find(|s| s.properties().any(|p| p == ("natural", natural)))
            .unwrap();
        for seed in 0..64 {
            let mut level = LegacyRandom::new(seed);
            let mut sequences = RandomSequences::default();
            let given = TABLES.block_drops(&broken, &mut sequences, 1, &mut level);
            let mut expected = LegacyRandom::new(seed);
            let experience = match awarded {
                true => 20 + expected.next_int_bounded(5),
                false => 0,
            };
            assert_eq!(given.unwrap().experience, experience, "{natural} {cause:?}");
            assert_eq!(level.next_long(), expected.next_long(), "{cause:?}");
        }
    }
}

fn empty_hand_tool() -> Tool<'static> {
    Tool {
        item: Item::AIR,
        enchantments: &[],
    }
}

/// A player mining the lower half of a tall plant: vanilla rolls while the upper half is there.
#[test]
fn a_tall_plant_drops_only_while_its_other_half_is_there() {
    let shears = Cause::Player(Tool {
        item: Item::from_name("minecraft:shears").unwrap(),
        enchantments: &[],
    });
    for (plant, piece) in [
        ("minecraft:tall_grass", "minecraft:short_grass"),
        ("minecraft:large_fern", "minecraft:fern"),
    ] {
        let block = Block::from_name(plant).unwrap();
        let half = |half| {
            let mut states = block.states();
            states.find(|s| s.properties().any(|p| p == ("half", half)))
        };
        let mut broken = broken(plant, shears);
        broken.state = half("lower").unwrap();
        for (above, count) in [(half("upper"), 2), (Some(Block::AIR.default_state()), 0)] {
            broken.above = above;
            let mut level = LegacyRandom::new(1);
            let mut sequences = RandomSequences::default();
            let given = TABLES.block_drops(&broken, &mut sequences, 1, &mut level);
            let given: Vec<_> = given.unwrap().stacks;
            let total: i32 = given.iter().map(|drop| drop.count).sum();
            assert_eq!(total, count, "{plant}");
            let piece = Item::from_name(piece).unwrap();
            assert!(given.iter().all(|drop| drop.item == piece), "{given:?}");
        }
    }
}
