//! The loot of a chest, drawn by whoever reads its items first.

use std::collections::BTreeMap;
use std::time::Instant;

use blazerod_data::Block;
use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::BlockPos;
use blazerod_protocol::play::serverbound::PlayerActionKind as Kind;
use blazerod_world::ChunkPos;
use blazerod_world::save::GameType;

use super::container_tests::{AT, EAST, double, open, player, survival};
use super::tests::window;
use crate::container;
use crate::game::Game;
use crate::game::breaking::tests::{AT as DUG, dig, mine};
use crate::inventory::Slot;
use crate::world_change::UPDATE_ALL;

const PYRAMID: &str = "minecraft:chests/desert_pyramid";
/// Seeds which `loot/chest_vectors.txt` has for that table.
const SEED: i64 = -1_274_487_290_655_817_866;
const OTHER: i64 = -8_329_814_654_830_982_662;

/// What vanilla 26.4.1 puts in an empty chest for `seed`: the items and their count, by slot.
fn expected(seed: i64) -> BTreeMap<usize, (String, i32)> {
    let head = format!("V chests/desert_pyramid {seed} - ");
    let vectors = include_str!("../../loot/chest_vectors.txt");
    let line = vectors.lines().find_map(|line| line.strip_prefix(&head));
    let slots = line.unwrap().split_whitespace().map(|slot| {
        let (at, stack) = slot.split_once('=').unwrap();
        let stack = stack.split('@').next().unwrap();
        let (item, count) = stack.split_once('*').unwrap();
        let item = format!("minecraft:{item}");
        (at.parse().unwrap(), (item, count.parse().unwrap()))
    });
    slots.collect()
}

fn held(game: &mut Game, at: [i32; 3]) -> BTreeMap<usize, (String, i32)> {
    let slots = game.chunks.container(at).unwrap().iter().enumerate();
    slots
        .filter_map(|(at, slot)| match slot {
            Slot::Stack(stack) => Some((at, (stack.kind.item.name().to_owned(), stack.count))),
            _ => None,
        })
        .collect()
}

/// How many of each item.
fn total<'a>(stacks: impl Iterator<Item = (&'a str, i32)>) -> BTreeMap<String, i32> {
    let mut total = BTreeMap::new();
    for (item, count) in stacks {
        *total.entry(item.to_owned()).or_default() += count;
    }
    total
}

fn on_the_ground(game: &Game) -> BTreeMap<String, i32> {
    let items = game.items().iter();
    total(items.map(|item| (item.stack.kind.item.name(), item.stack.count)))
}

fn give_table(game: &mut Game, at: [i32; 3], table: &str, seed: i64) {
    let kind = container::kind(Block::CHEST).unwrap();
    let mut entity = container::entity(kind, at);
    entity.insert("LootTable", Tag::String(table.into()));
    entity.insert("LootTableSeed", Tag::Long(seed));
    game.chunks.keep_block_entity(at, entity);
}

fn entry(game: &Game, at: [i32; 3]) -> &Compound {
    game.chunks.block_entity(at).unwrap()
}

#[test]
fn a_chest_is_filled_when_it_is_first_opened() {
    let (mut game, id) = survival(Block::CHEST, &[]);
    give_table(&mut game, AT, PYRAMID, SEED);
    open(&mut game, id, AT);
    assert_ne!(window(&game, id), 0);
    assert_eq!(held(&mut game, AT), expected(SEED));
    let kept = entry(&game, AT);
    assert_eq!(kept.get("LootTable"), None);
    assert_eq!(kept.get("LootTableSeed"), None);
    // The book of this seed keeps what it was enchanted with.
    let (mut game, id) = survival(Block::CHEST, &[]);
    give_table(&mut game, AT, PYRAMID, 1);
    open(&mut game, id, AT);
    let Slot::Stack(book) = &game.chunks.container(AT).unwrap()[13] else {
        panic!("no book");
    };
    assert_eq!(book.kind.item.name(), "minecraft:enchanted_book");
    assert!(book.kind.raw.get("components").is_some());
}

#[test]
fn each_half_of_a_double_chest_draws_its_own_loot() {
    let (mut game, id) = double(&[]);
    give_table(&mut game, AT, PYRAMID, SEED);
    give_table(&mut game, EAST, PYRAMID, OTHER);
    open(&mut game, id, AT);
    assert_ne!(window(&game, id), 0);
    assert_eq!(held(&mut game, AT), expected(SEED));
    assert_eq!(held(&mut game, EAST), expected(OTHER));
}

/// The chunk is to be written, without the table: loaded again, nothing is drawn again.
#[test]
fn what_was_drawn_is_written_with_the_chunk() {
    let chunk = ChunkPos { x: 0, z: 0 };
    let (mut game, id) = survival(Block::CHEST, &[]);
    give_table(&mut game, AT, PYRAMID, 0);
    game.chunks.take_written();
    game.chunks.applied(u64::MAX);
    for chunk in game.chunks.take_changed(Instant::now()) {
        chunk.mark_saved();
    }
    assert_eq!(game.take_random_sequences(), None);
    open(&mut game, id, AT);
    let drawn = held(&mut game, AT);
    assert!(!drawn.is_empty());
    // Without a seed, the sequence of the table is drawn from, and saved too.
    assert!(game.take_random_sequences().is_some());
    assert!(game.chunks.get(chunk).unwrap().is_unsaved());
    game.chunks.want(chunk, false);
    let released = game.chunks.take_unloaded();
    let released = released.iter().find(|c| c.chunk.pos() == chunk).unwrap();
    assert!(released.is_unsaved());
    game.chunks.want(chunk, true);
    game.chunks.insert(chunk, Ok(released.clone()));
    assert_eq!(entry(&game, AT).get("LootTable"), None);
    open(&mut game, id, AT);
    assert_eq!(held(&mut game, AT), drawn);
    assert_eq!(game.take_random_sequences(), None);
}

/// Drawn alone, with nothing else to say that the chunk changed: an opened chest also
/// schedules a tick, which would have it written all the same.
#[test]
fn a_chunk_whose_loot_was_drawn_is_to_be_written() {
    let (mut game, id) = survival(Block::CHEST, &[]);
    give_table(&mut game, AT, PYRAMID, SEED);
    game.chunks.take_written();
    game.chunks.applied(u64::MAX);
    for chunk in game.chunks.take_changed(Instant::now()) {
        chunk.mark_saved();
    }
    let [x, y, z] = AT;
    game.unpack_loot(BlockPos { x, y, z }, Some(id));
    let due = game.chunks.take_changed(Instant::now());
    let chunk = ChunkPos { x: 0, z: 0 };
    assert!(due.iter().any(|c| c.chunk.pos() == chunk && c.is_unsaved()));
}

#[test]
fn a_spectator_does_not_draw_the_loot() {
    let (mut game, id) = player(GameType::Spectator, Block::CHEST, &[]);
    give_table(&mut game, AT, PYRAMID, SEED);
    open(&mut game, id, AT);
    assert_eq!(window(&game, id), 0);
    assert!(entry(&game, AT).get("LootTable").is_some());
}

#[test]
fn a_chest_broken_before_it_was_opened_lets_its_loot_out() {
    let stacks = expected(SEED);
    let loot = total(stacks.values().map(|(item, count)| (item.as_str(), *count)));
    for mode in [GameType::Survival, GameType::Creative] {
        let (mut game, miner, watcher) = mine(mode, Block::CHEST);
        let at = [DUG.x, DUG.y, DUG.z];
        give_table(&mut game, at, PYRAMID, SEED);
        // Too far to pick up what comes out without a delay.
        for (id, away) in [(miner, 2.0), (watcher, 8.0)] {
            game.players.get_mut(&id).unwrap().player.position[0] -= away;
        }
        dig(&mut game, miner, Kind::StartDestroyBlock, DUG, 1);
        dig(&mut game, miner, Kind::StopDestroyBlock, DUG, 2);
        for _ in 0..400 {
            if game.state_at(DUG).block() != Block::CHEST {
                break;
            }
            game.tick();
        }
        assert_eq!(game.state_at(DUG).block(), Block::AIR, "{mode:?}");
        let mut lying = on_the_ground(&game);
        if mode == GameType::Survival {
            assert_eq!(lying.remove("minecraft:chest"), Some(1));
        }
        assert_eq!(lying, loot, "{mode:?}");
    }
}

/// Gone otherwise than broken by a player.
#[test]
fn a_chest_which_goes_lets_its_loot_out() {
    let (mut game, _) = survival(Block::CHEST, &[]);
    give_table(&mut game, AT, PYRAMID, SEED);
    let BlockPos { x, y, z } = BlockPos {
        x: AT[0],
        y: AT[1],
        z: AT[2],
    };
    game.chunks
        .change_block([x, y, z], Block::AIR.default_state(), UPDATE_ALL);
    game.spill_removed();
    let stacks = expected(SEED);
    let loot = total(stacks.values().map(|(item, count)| (item.as_str(), *count)));
    assert_eq!(on_the_ground(&game), loot);
}
