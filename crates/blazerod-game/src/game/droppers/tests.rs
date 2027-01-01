use std::time::Instant;

use blazerod_data::packets::play::clientbound as ids;
use blazerod_data::{Block, BlockState, Item, properties};
use blazerod_nbt::Tag;
use blazerod_protocol::{BlockPos, Encode};
use blazerod_world::save::GameType;
use blazerod_worldgen::random::LegacyRandom;

use crate::collision::BlockView;
use crate::game::movement::tests::world;
use crate::game::{Game, Out};
use crate::inventory::{Slot, Stack};
use crate::world_change::UPDATE_ALL;

/// The flat world of the tests has stone up to -61.
const Y: i32 = -60;
const AT: [i32; 3] = [2, Y + 1, 0];
const EAST: [i32; 3] = [3, Y + 1, 0];
/// West of the dropper: where a signal reaches it from.
const WEST: [i32; 3] = [1, Y + 1, 0];

fn set(game: &mut Game, pos: [i32; 3], state: BlockState) {
    game.chunks.change_block(pos, state, UPDATE_ALL);
}

fn put(game: &mut Game, pos: [i32; 3], block: Block) {
    set(game, pos, block.default_state());
}

fn facing(block: Block, towards: &str) -> BlockState {
    let state = block.default_state();
    state.with_property("facing", towards).expect("facing")
}

fn fill(game: &mut Game, pos: [i32; 3], slot: usize, item: Item, count: i32) {
    let mut slots = game.chunks.container(pos).expect("container").to_vec();
    slots[slot] = Slot::Stack(Stack::plain(item, count));
    game.chunks.set_container(pos, &slots);
}

fn holds(game: &mut Game, pos: [i32; 3]) -> Vec<(usize, Item, i32)> {
    let slots = game.chunks.container(pos).expect("container");
    let held = slots
        .iter()
        .enumerate()
        .filter_map(|(at, slot)| match slot {
            Slot::Stack(stack) => Some((at, stack.kind.item, stack.count)),
            _ => None,
        });
    held.collect()
}

fn ticks(game: &mut Game, count: usize) {
    for _ in 0..count {
        game.tick();
    }
}

fn triggered(game: &Game, pos: [i32; 3]) -> Option<bool> {
    let [x, y, z] = pos;
    let state = game.chunks.block_state(x, y, z).expect("loaded");
    state.get(properties::TRIGGERED)
}

/// A dropper facing east with 3 stone in its slot 4.
fn dropper(towards: &str) -> Game {
    let mut game = world(GameType::Spectator, &[]).0;
    // The throw is drawn: a seed of our own, so that a test sees the same one each time.
    game.entities.random = LegacyRandom::new(7);
    set(&mut game, AT, facing(Block::DROPPER, towards));
    fill(&mut game, AT, 4, Item::STONE, 3);
    game
}

#[test]
fn a_signal_makes_one_item_drop_four_ticks_later_and_once() {
    let mut game = dropper("east");
    put(&mut game, WEST, Block::REDSTONE_BLOCK);
    assert_eq!(triggered(&game, AT), Some(true));
    ticks(&mut game, 3);
    assert_eq!(game.items().iter().count(), 0);
    ticks(&mut game, 1);
    assert_eq!(game.items().iter().count(), 1);
    let item = game.items().iter().next().expect("item");
    assert_eq!(item.stack.count, 1);
    assert!(item.body.velocity[0] > 0.05, "{:?}", item.body.velocity);
    let [x, y, z] = item.body.position;
    assert!(x > 3.0 && x < 3.8 && (y - f64::from(Y + 1)).abs() < 0.6 && (z - 0.5).abs() < 0.4);
    assert_eq!(holds(&mut game, AT), [(4, Item::STONE, 2)]);
    ticks(&mut game, 20);
    assert_eq!(holds(&mut game, AT), [(4, Item::STONE, 2)]);
    // Another update while it is still powered is not another signal.
    put(&mut game, [2, Y + 1, 1], Block::STONE);
    ticks(&mut game, 4);
    assert_eq!(holds(&mut game, AT), [(4, Item::STONE, 2)]);
    put(&mut game, WEST, Block::AIR);
    assert_eq!(triggered(&game, AT), Some(false));
    // The signal going away drops nothing.
    ticks(&mut game, 4);
    assert_eq!(holds(&mut game, AT), [(4, Item::STONE, 2)]);
    put(&mut game, WEST, Block::REDSTONE_BLOCK);
    ticks(&mut game, 4);
    assert_eq!(holds(&mut game, AT), [(4, Item::STONE, 1)]);
}

#[test]
fn a_signal_to_the_cell_above_counts_at_the_next_update() {
    let mut game = dropper("east");
    put(&mut game, [2, Y + 3, 0], Block::REDSTONE_BLOCK);
    assert_eq!(triggered(&game, AT), Some(false));
    // Any update of the dropper finds it.
    put(&mut game, WEST, Block::STONE);
    assert_eq!(triggered(&game, AT), Some(true));
}

#[test]
fn a_dropper_feeds_the_container_it_faces_and_keeps_what_does_not_fit() {
    for (slots, left) in [(Item::DIRT, 3), (Item::STONE, 2)] {
        let mut game = dropper("east");
        put(&mut game, EAST, Block::BARREL);
        for slot in 0..27 {
            let count = if slot == 0 && slots == Item::STONE {
                1
            } else {
                64
            };
            fill(&mut game, EAST, slot, slots, count);
        }
        put(&mut game, WEST, Block::REDSTONE_BLOCK);
        ticks(&mut game, 4);
        assert_eq!(holds(&mut game, AT), [(4, Item::STONE, left)]);
        assert_eq!(game.items().iter().count(), 0);
    }
}

#[test]
fn a_hopper_fed_by_a_dropper_waits_eight_ticks() {
    let mut game = dropper("east");
    set(&mut game, EAST, facing(Block::HOPPER, "down"));
    put(&mut game, WEST, Block::REDSTONE_BLOCK);
    ticks(&mut game, 4);
    assert_eq!(holds(&mut game, EAST), [(0, Item::STONE, 1)]);
    // Given 8 before the hoppers' turn of the same tick, which takes one off.
    assert_eq!(game.chunks.hopper(EAST).expect("held").cooldown, 7);
}

#[test]
fn a_hopper_which_has_ticked_waits_as_long_for_a_dropper() {
    let mut game = dropper("east");
    set(&mut game, EAST, facing(Block::HOPPER, "down"));
    game.tick();
    game.tick_dropper(AT);
    // A hopper giving it would leave it one tick less.
    assert_eq!(game.chunks.hopper(EAST).expect("held").cooldown, 8);
}

#[test]
fn a_dropper_does_not_fill_the_result_of_a_furnace() {
    let mut game = dropper("up");
    let above = [2, Y + 2, 0];
    put(&mut game, above, Block::FURNACE);
    put(&mut game, WEST, Block::REDSTONE_BLOCK);
    ticks(&mut game, 4);
    // From below: the result and the fuel, and stone is neither.
    assert_eq!(holds(&mut game, above), []);
    assert_eq!(holds(&mut game, AT), [(4, Item::STONE, 3)]);
}

#[test]
fn every_slot_which_holds_something_is_drawn_and_an_empty_dropper_does_nothing() {
    let mut game = dropper("east");
    fill(&mut game, AT, 0, Item::DIRT, 40);
    fill(&mut game, AT, 4, Item::STONE, 40);
    for _ in 0..30 {
        put(&mut game, WEST, Block::REDSTONE_BLOCK);
        ticks(&mut game, 4);
        put(&mut game, WEST, Block::AIR);
    }
    let held = holds(&mut game, AT);
    assert!(held[0].2 < 40 && held[1].2 < 40, "{held:?}");
    assert_eq!(held[0].2 + held[1].2, 50);
    let mut game = world(GameType::Spectator, &[]).0;
    set(&mut game, AT, facing(Block::DROPPER, "east"));
    put(&mut game, WEST, Block::REDSTONE_BLOCK);
    ticks(&mut game, 5);
    assert_eq!(game.items().iter().count(), 0);
}

const FACINGS: [&str; 6] = ["down", "up", "north", "south", "west", "east"];

fn vectors(kind: &str) -> impl Iterator<Item = (Vec<&'static str>, Vec<&'static str>)> {
    let lines = include_str!("vectors.txt").lines();
    let lines = lines.filter_map(move |line| line.strip_prefix(kind)?.strip_prefix(' '));
    lines.map(|line| {
        let (asked, told) = line.split_once(" = ").unwrap();
        (asked.split(' ').collect(), told.split(' ').collect())
    })
}

#[test]
fn the_slot_drawn_is_the_one_vanilla_draws() {
    let mut cases = 0;
    for (asked, told) in vectors("slot") {
        let mut game = world(GameType::Spectator, &[]).0;
        set(&mut game, AT, facing(Block::DROPPER, "east"));
        for slot in &asked[1..] {
            fill(&mut game, AT, slot.parse().unwrap(), Item::STONE, 1);
        }
        game.entities.random = LegacyRandom::new(asked[0].parse().unwrap());
        let (slot, _) = game.drawn_slot(AT).expect("filled");
        assert_eq!(slot, told[0].parse::<usize>().unwrap(), "{asked:?}");
        cases += 1;
    }
    assert_eq!(cases, 32);
}

/// The level events told, as their number, the position and their data.
fn events(out: &[Out]) -> Vec<Vec<u8>> {
    let kind = u8::try_from(ids::LEVEL_EVENT).unwrap();
    let bodies = out.iter().filter_map(|out| match out {
        Out::Packet(packet) if packet[0] == kind => Some(packet[1..].to_vec()),
        _ => None,
    });
    bodies.collect()
}

fn event(number: i32, [x, y, z]: [i32; 3], data: i32) -> Vec<u8> {
    let mut body = number.to_be_bytes().to_vec();
    BlockPos { x, y, z }.encode(&mut body).unwrap();
    body.extend_from_slice(&data.to_be_bytes());
    body.push(0);
    body
}

#[test]
fn what_is_thrown_goes_out_of_each_face_as_vanillas_does() {
    let mut cases = 0;
    for (asked, told) in vectors("drop") {
        let (mut game, id) = world(GameType::Spectator, &[]);
        let towards = asked[1];
        let number = i32::try_from(FACINGS.iter().position(|&f| f == towards).unwrap()).unwrap();
        set(&mut game, AT, facing(Block::DROPPER, towards));
        fill(&mut game, AT, 4, Item::STONE, 1);
        game.take_out(id);
        game.entities.random = LegacyRandom::new(asked[0].parse().unwrap());
        game.tick_dropper(AT);
        // The smoke first, then the click.
        let out = events(&game.take_out(id));
        assert_eq!(
            out,
            [event(2000, AT, number), event(1000, AT, 0)],
            "{towards}"
        );
        let item = game.items().iter().next().expect("item");
        let told: Vec<f64> = told.iter().map(|word| word.parse().unwrap()).collect();
        let at: [f64; 3] = std::array::from_fn(|a| f64::from(AT[a]) + told[a]);
        for axis in 0..3 {
            assert!(
                (item.body.position[axis] - at[axis]).abs() < 1e-12,
                "{towards}"
            );
            assert_eq!(item.body.velocity[axis], told[3 + axis], "{towards}");
        }
        assert_eq!(item.pickup_delay, 0);
        assert_eq!(holds(&mut game, AT), []);
        cases += 1;
    }
    assert_eq!(cases, 6);
}

#[test]
fn an_empty_dropper_clicks_and_no_more() {
    let (mut game, id) = world(GameType::Spectator, &[]);
    set(&mut game, AT, facing(Block::DROPPER, "east"));
    game.take_out(id);
    game.tick_dropper(AT);
    assert_eq!(events(&game.take_out(id)), [event(1001, AT, 0)]);
    assert_eq!(game.items().iter().count(), 0);
}

#[test]
fn a_dropper_feeds_on_every_side_without_a_sound() {
    for towards in FACINGS {
        let (mut game, id) = world(GameType::Spectator, &[]);
        // One higher, so that there is room under it.
        let at = [AT[0], AT[1] + 1, AT[2]];
        set(&mut game, at, facing(Block::DROPPER, towards));
        fill(&mut game, at, 0, Item::STONE, 2);
        let mut beside = at;
        match towards {
            "down" => beside[1] -= 1,
            "up" => beside[1] += 1,
            "north" => beside[2] -= 1,
            "south" => beside[2] += 1,
            "west" => beside[0] -= 1,
            _ => beside[0] += 1,
        }
        put(&mut game, beside, Block::BARREL);
        game.take_out(id);
        game.tick_dropper(at);
        assert_eq!(events(&game.take_out(id)), [] as [Vec<u8>; 0], "{towards}");
        assert_eq!(holds(&mut game, beside), [(0, Item::STONE, 1)], "{towards}");
        assert_eq!(holds(&mut game, at), [(0, Item::STONE, 1)], "{towards}");
    }
}

#[test]
fn a_signal_gone_before_the_drop_does_not_stop_it_and_a_dropper_gone_does() {
    let mut game = dropper("east");
    put(&mut game, WEST, Block::REDSTONE_BLOCK);
    ticks(&mut game, 1);
    put(&mut game, WEST, Block::AIR);
    ticks(&mut game, 3);
    assert_eq!(holds(&mut game, AT), [(4, Item::STONE, 2)]);
    put(&mut game, WEST, Block::REDSTONE_BLOCK);
    ticks(&mut game, 1);
    // A barrel in its place keeps what it is given.
    put(&mut game, AT, Block::BARREL);
    fill(&mut game, AT, 4, Item::STONE, 3);
    ticks(&mut game, 5);
    assert_eq!(holds(&mut game, AT), [(4, Item::STONE, 3)]);
}

#[test]
fn a_dropper_is_saved_and_compared_as_a_container() {
    let mut game = dropper("east");
    fill(&mut game, AT, 8, Item::DIRT, 64);
    game.chunks.take_changed(Instant::now());
    let entity = game.chunks.block_entity(AT).expect("entry");
    assert_eq!(
        entity.get("id"),
        Some(&Tag::String("minecraft:dropper".into()))
    );
    assert!(matches!(entity.get("Items"), Some(Tag::List(items)) if items.len() == 2));
}

const TABLE: &str = "minecraft:chests/desert_pyramid";

/// Makes the container at `at` one whose loot is not drawn yet.
fn with_table(game: &mut Game, at: [i32; 3], block: Block) {
    let kind = crate::container::kind(block).expect("container");
    let mut entity = crate::container::entity(kind, at);
    entity.insert("LootTable", Tag::String(TABLE.into()));
    entity.insert("LootTableSeed", Tag::Long(7));
    game.chunks.keep_block_entity(at, entity);
}

fn awaits(game: &Game, at: [i32; 3]) -> bool {
    let entity = game.chunks.block_entity(at).expect("entry");
    entity.get("LootTable").is_some()
}

fn total(game: &mut Game, at: [i32; 3]) -> i32 {
    holds(game, at).iter().map(|&(.., count)| count).sum()
}

/// What the table gives by itself.
fn drawn() -> i32 {
    let (mut game, _) = world(GameType::Spectator, &[]);
    put(&mut game, EAST, Block::CHEST);
    with_table(&mut game, EAST, Block::CHEST);
    let [x, y, z] = EAST;
    game.unpack_loot(BlockPos { x, y, z }, None);
    let drawn = total(&mut game, EAST);
    assert!(drawn > 0);
    drawn
}

#[test]
fn a_dropper_draws_the_loot_of_the_chest_it_feeds() {
    let drawn = drawn();
    let mut game = dropper("east");
    put(&mut game, EAST, Block::CHEST);
    with_table(&mut game, EAST, Block::CHEST);
    game.tick_dropper(AT);
    assert!(!awaits(&game, EAST));
    assert_eq!(total(&mut game, EAST), drawn + 1);
    assert_eq!(game.items().iter().count(), 0);
}

#[test]
fn a_dropper_draws_the_loot_of_both_halves_of_a_double_chest() {
    let mut game = dropper("east");
    let other = [EAST[0], EAST[1], EAST[2] + 1];
    let half = |kind: &str| {
        let state = facing(Block::CHEST, "west");
        state.with_property("type", kind).expect("type")
    };
    // Facing west, the right half has its other half to the south.
    set(&mut game, EAST, half("right"));
    set(&mut game, other, half("left"));
    with_table(&mut game, EAST, Block::CHEST);
    with_table(&mut game, other, Block::CHEST);
    game.tick_dropper(AT);
    assert!(!awaits(&game, EAST) && !awaits(&game, other));
}

#[test]
fn a_dropper_with_loot_of_its_own_draws_it_to_act() {
    let mut game = world(GameType::Spectator, &[]).0;
    set(&mut game, AT, facing(Block::DROPPER, "east"));
    with_table(&mut game, AT, Block::DROPPER);
    game.tick_dropper(AT);
    assert!(!awaits(&game, AT));
    assert_eq!(game.items().iter().count(), 1);
}

#[test]
fn a_hopper_draws_the_loot_of_the_chest_above_and_of_the_one_it_faces() {
    let mut game = world(GameType::Spectator, &[]).0;
    let above = [AT[0], AT[1] + 1, AT[2]];
    set(&mut game, AT, facing(Block::HOPPER, "east"));
    put(&mut game, above, Block::CHEST);
    put(&mut game, EAST, Block::CHEST);
    with_table(&mut game, above, Block::CHEST);
    with_table(&mut game, EAST, Block::CHEST);
    fill(&mut game, AT, 0, Item::STONE, 1);
    ticks(&mut game, 1);
    assert!(!awaits(&game, above) && !awaits(&game, EAST));
}
