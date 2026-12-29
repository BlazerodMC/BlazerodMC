//! Furnaces in the world.

use blazerod_data::{Block, properties};
use blazerod_nbt::{Compound, Tag};
use blazerod_world::ChunkPos;
use blazerod_world::save::GameType;

use crate::chunk_levels::BLOCK_TICKING_LEVEL;
use crate::collision::BlockView;
use crate::furnace::Furnace;
use crate::game::Game;
use crate::game::breaking::tests::dig;
use crate::game::movement::tests::{FLOOR, packets, world};
use crate::world_change::UPDATE_ALL;

pub(super) const AT: [i32; 3] = [2, FLOOR as i32, 0];
const HOME: ChunkPos = ChunkPos { x: 0, z: 0 };

pub(super) fn items(stacks: &[(i8, &str, i32)]) -> Tag {
    let entry = |&(slot, name, count): &(i8, &str, i32)| {
        let mut entry = Compound::new();
        entry.insert("Slot", Tag::Byte(slot));
        entry.insert("id", Tag::String(name.into()));
        entry.insert("count", Tag::Int(count));
        Tag::Compound(entry)
    };
    Tag::List(stacks.iter().map(entry).collect())
}

/// A game with a furnace at `at` which holds `stacks`.
fn furnace(at: [i32; 3], stacks: &[(i8, &str, i32)]) -> (Game, i32) {
    let (mut game, id) = world(GameType::Creative, &[]);
    put(&mut game, at, stacks);
    packets(&mut game, id);
    (game, id)
}

fn put(game: &mut Game, at: [i32; 3], stacks: &[(i8, &str, i32)]) {
    let state = Block::FURNACE.default_state();
    assert!(game.chunks.change_block(at, state, UPDATE_ALL));
    let mut fields = Compound::new();
    fields.insert("Items", items(stacks));
    // As `setItem` of an ingredient would.
    fields.insert("cooking_total_time", Tag::Int(200));
    game.chunks.fill_container(at, fields);
}

pub(super) fn ticks(game: &mut Game, count: usize) {
    for _ in 0..count {
        game.tick();
    }
}

fn lit(game: &Game, at: [i32; 3]) -> bool {
    let state = game.chunks.block_state(at[0], at[1], at[2]).unwrap();
    state.get(properties::LIT).unwrap()
}

/// The counters as the chunk would be written.
pub(super) fn counters(game: &mut Game, at: [i32; 3]) -> Furnace {
    game.chunks.sync_containers(ChunkPos {
        x: at[0] >> 4,
        z: at[2] >> 4,
    });
    Furnace::read(game.chunks.block_entity(at).unwrap())
}

pub(super) fn holds(game: &mut Game, at: [i32; 3]) -> Vec<(&'static str, i32)> {
    let slots = game.chunks.container(at).unwrap().iter();
    slots
        .map(|slot| match slot {
            crate::inventory::Slot::Stack(stack) => (stack.kind.item.name(), stack.count),
            _ => ("", 0),
        })
        .collect()
}

#[test]
fn a_furnace_smelts_where_it_stands() {
    let stacks = [(0, "minecraft:raw_iron", 2), (1, "minecraft:stick", 3)];
    let (mut game, _) = furnace(AT, &stacks);
    game.chunks.get(HOME).unwrap().mark_saved();
    ticks(&mut game, 1);
    // Lighting is a change to be saved.
    assert!(game.chunks.get(HOME).unwrap().is_unsaved());
    assert!(lit(&game, AT));
    let state = game.chunks.block_state(AT[0], AT[1], AT[2]).unwrap();
    assert_eq!(state.light_emission(), 13);
    ticks(&mut game, 198);
    game.chunks.get(HOME).unwrap().mark_saved();
    ticks(&mut game, 2);
    // So is what it smelts, while the block stays as it is.
    assert!(game.chunks.get(HOME).unwrap().is_unsaved());
    assert_eq!(
        holds(&mut game, AT),
        [
            ("minecraft:raw_iron", 1),
            ("", 0),
            ("minecraft:iron_ingot", 1)
        ]
    );
    ticks(&mut game, 100);
    assert!(!lit(&game, AT));
}

/// A new furnace has its counters in its entry, as `saveAdditional` writes them.
#[test]
fn a_furnace_is_kept_with_all_its_fields() {
    let (mut game, _) = world(GameType::Creative, &[]);
    let state = Block::FURNACE.default_state();
    assert!(game.chunks.change_block(AT, state, UPDATE_ALL));
    let entity = game.chunks.block_entity(AT).unwrap().clone();
    for key in [
        "cooking_time_spent",
        "cooking_total_time",
        "lit_time_remaining",
        "lit_total_time",
        "speed_multiplier",
        "RecipesUsed",
        "Items",
    ] {
        assert!(entity.get(key).is_some(), "{key}");
    }
    assert_eq!(
        entity.get("id"),
        Some(&Tag::String("minecraft:furnace".into()))
    );
    assert_eq!(Furnace::read(&entity), Furnace::default());
}

#[test]
fn a_lit_furnace_goes_on_after_its_chunk_comes_back() {
    let stacks = [(0, "minecraft:raw_iron", 3), (1, "minecraft:coal", 1)];
    let (mut game, _) = furnace(AT, &stacks);
    let mut entity = game.chunks.block_entity(AT).unwrap().clone();
    entity.insert("CustomName", Tag::String("Smelter".into()));
    entity.insert("lock", Tag::Compound(Compound::new()));
    game.chunks.keep_block_entity(AT, entity);
    ticks(&mut game, 250);
    let before = counters(&mut game, AT);
    assert_eq!(
        (before.lit_time_remaining, before.cooking_time_spent),
        (1351, 50)
    );
    let used = "minecraft:iron_ingot_from_smelting_raw_iron";
    assert_eq!(before.recipes_used.get(used), Some(&1));

    game.chunks.want(HOME, false);
    let chunk = game.chunks.take_unloaded().pop().unwrap();
    assert!(chunk.is_unsaved());
    game.chunks.want(HOME, true);
    game.chunks.insert(HOME, Ok(chunk));
    ticks(&mut game, 1);
    let after = counters(&mut game, AT);
    assert_eq!(
        (after.lit_time_remaining, after.cooking_time_spent),
        (1350, 51)
    );
    assert_eq!(after.recipes_used, before.recipes_used);
    let entity = game.chunks.block_entity(AT).unwrap();
    assert_eq!(
        entity.get("CustomName"),
        Some(&Tag::String("Smelter".into()))
    );
    assert!(entity.get("lock").is_some());
}

/// The last entry of a position is the block entity, and ticks once.
#[test]
fn a_furnace_listed_twice_is_one() {
    let (mut game, _) = furnace(AT, &[(0, "minecraft:raw_iron", 1)]);
    let mut entity = game.chunks.block_entity(AT).unwrap().clone();
    entity.insert("lit_time_remaining", Tag::Int(50));
    game.chunks.keep_block_entity(AT, entity);
    game.chunks.want(HOME, false);
    let chunk = game.chunks.take_unloaded().pop().unwrap();
    game.chunks.want(HOME, true);
    game.chunks.insert(HOME, Ok(chunk));
    ticks(&mut game, 1);
    assert_eq!(counters(&mut game, AT).lit_time_remaining, 49);
}

#[test]
fn a_furnace_waits_where_blocks_do_not_tick() {
    let (mut game, _) = world(GameType::Creative, &[]);
    let at = (0..64)
        .map(|chunk| [chunk * 16 + 2, FLOOR as i32, 0])
        .find(|at| {
            let chunk = ChunkPos {
                x: at[0] >> 4,
                z: 0,
            };
            let levels = game.tickets.levels(chunk);
            let ticks = levels.loading.max(levels.simulation) <= BLOCK_TICKING_LEVEL;
            game.chunks.get(chunk).is_some() && !ticks
        })
        .expect("a loaded chunk which does not tick");
    let stacks = [(0, "minecraft:raw_iron", 1), (1, "minecraft:coal", 1)];
    put(&mut game, at, &stacks);
    ticks(&mut game, 3);
    assert!(!lit(&game, at));
    let counted = counters(&mut game, at);
    assert_eq!(
        (counted.lit_time_remaining, counted.cooking_time_spent),
        (0, 0)
    );
}

/// `Item.getCraftingRemainder` with no slot to go to.
#[test]
fn the_bucket_of_one_lava_bucket_of_two_drops() {
    let stacks = [
        (0, "minecraft:cobblestone", 1),
        (1, "minecraft:lava_bucket", 2),
    ];
    let (mut game, _) = furnace(AT, &stacks);
    ticks(&mut game, 1);
    let dropped: Vec<_> = game
        .items()
        .iter()
        .map(|item| (item.stack.kind.item.name(), item.stack.count))
        .collect();
    assert_eq!(dropped, [("minecraft:bucket", 1)]);
}

#[test]
fn a_broken_furnace_lets_out_what_it_holds_and_ticks_no_more() {
    let stacks = [(0, "minecraft:raw_iron", 2), (1, "minecraft:coal", 1)];
    let (mut game, id) = furnace(AT, &stacks);
    ticks(&mut game, 1);
    let position = blazerod_protocol::BlockPos {
        x: AT[0],
        y: AT[1],
        z: AT[2],
    };
    let start = blazerod_protocol::play::serverbound::PlayerActionKind::StartDestroyBlock;
    dig(&mut game, id, start, position, 1);
    let mut out: Vec<_> = game
        .items()
        .iter()
        .map(|item| (item.stack.kind.item.name(), item.stack.count))
        .collect();
    out.sort_unstable();
    out.dedup_by(|next, kept| {
        let same = next.0 == kept.0;
        kept.1 += if same { next.1 } else { 0 };
        same
    });
    assert_eq!(out, [("minecraft:raw_iron", 2)]);
    ticks(&mut game, 2);
    assert!(game.chunks.block_entity(AT).is_none());
    assert!(game.chunks.container(AT).is_none());
}

/// Each entry is written where it is: the furnaces of a chunk are written in one pass.
#[test]
fn writing_furnaces_leaves_their_entries_in_place() {
    let stacks = [(0, "minecraft:raw_iron", 1), (1, "minecraft:coal", 1)];
    let (mut game, _) = furnace(AT, &stacks);
    let beside = [AT[0] + 1, AT[1], AT[2]];
    put(&mut game, beside, &[]);
    let order = game.chunks.entry_positions(HOME);
    ticks(&mut game, 2);
    assert_eq!(game.chunks.entry_positions(HOME), order);
    assert_eq!(counters(&mut game, AT).lit_time_remaining, 1599);
}

/// A furnace is not a `RandomizableContainerBlockEntity`: `LootTable` says nothing of it.
#[test]
fn a_furnace_with_a_loot_table_smelts_what_it_holds() {
    let stacks = [(0, "minecraft:raw_iron", 2), (1, "minecraft:coal", 1)];
    let (mut game, id) = furnace(AT, &stacks);
    let mut entity = game.chunks.block_entity(AT).unwrap().clone();
    let table = "minecraft:chests/simple_dungeon";
    entity.insert("LootTable", Tag::String(table.into()));
    game.chunks.fill_container(AT, entity);
    ticks(&mut game, 1);
    assert!(lit(&game, AT));
    assert_eq!(holds(&mut game, AT)[0], ("minecraft:raw_iron", 2));
    let position = blazerod_protocol::BlockPos {
        x: AT[0],
        y: AT[1],
        z: AT[2],
    };
    let start = blazerod_protocol::play::serverbound::PlayerActionKind::StartDestroyBlock;
    dig(&mut game, id, start, position, 1);
    assert!(game.chunks.block_entity(AT).is_none());
    let iron = |name| name == "minecraft:raw_iron";
    let mut out = game.items().iter().map(|item| item.stack.kind.item.name());
    assert!(out.any(iron));
}
