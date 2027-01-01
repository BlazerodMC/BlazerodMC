//! What a crafter does when a signal reaches it.

use blazerod_data::packets::play::clientbound as ids;
use blazerod_data::{Block, BlockState, Item, properties};
use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::{BlockPos, Encode};
use blazerod_world::ChunkPos;
use blazerod_world::save::GameType;

use crate::collision::BlockView;
use crate::game::movement::tests::world;
use crate::game::{Game, Out};
use crate::inventory::{Slot, Stack};
use crate::world_change::UPDATE_ALL;

const Y: i32 = -60;
const AT: [i32; 3] = [2, Y + 1, 0];
const EAST: [i32; 3] = [3, Y + 1, 0];
/// West of the crafter: where a signal reaches it from.
const WEST: [i32; 3] = [1, Y + 1, 0];

fn set(game: &mut Game, pos: [i32; 3], state: BlockState) {
    game.chunks.change_block(pos, state, UPDATE_ALL);
}

fn put(game: &mut Game, pos: [i32; 3], block: Block) {
    set(game, pos, block.default_state());
}

fn facing(orientation: &str) -> BlockState {
    let state = Block::CRAFTER.default_state();
    state
        .with_property("orientation", orientation)
        .expect("orientation")
}

/// A crafter facing east, watched, its window of events emptied.
fn crafter(grid: &[(usize, Item, i32)]) -> (Game, i32) {
    let (mut game, id) = world(GameType::Spectator, &[]);
    set(&mut game, AT, facing("east_up"));
    fill(&mut game, AT, grid);
    game.take_out(id);
    (game, id)
}

fn fill(game: &mut Game, pos: [i32; 3], held: &[(usize, Item, i32)]) {
    let mut slots = game.chunks.container(pos).expect("container").to_vec();
    for &(slot, item, count) in held {
        slots[slot] = Slot::Stack(Stack::plain(item, count));
    }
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

/// The items thrown out, sorted.
fn thrown(game: &Game) -> Vec<(&'static str, i32)> {
    let mut all: Vec<_> = game
        .items()
        .iter()
        .map(|item| (item.stack.kind.item.name(), item.stack.count))
        .collect();
    all.sort_unstable();
    all
}

fn ticks(game: &mut Game, count: usize) {
    for _ in 0..count {
        game.tick();
    }
}

fn state(game: &Game, [x, y, z]: [i32; 3]) -> BlockState {
    game.chunks.block_state(x, y, z).expect("loaded")
}

fn crafting(game: &Game) -> Option<bool> {
    state(game, AT).get(properties::CRAFTING)
}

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

/// Two planks one over the other, which make four sticks.
const STICKS: [(usize, Item, i32); 2] = [(4, Item::OAK_PLANKS, 3), (7, Item::OAK_PLANKS, 2)];

#[test]
fn a_signal_crafts_four_ticks_later_once_and_shows_it_for_six() {
    let (mut game, id) = crafter(&STICKS);
    put(&mut game, WEST, Block::REDSTONE_BLOCK);
    assert_eq!(state(&game, AT).get(properties::TRIGGERED), Some(true));
    ticks(&mut game, 3);
    assert_eq!(thrown(&game), []);
    ticks(&mut game, 1);
    assert_eq!(thrown(&game), [("minecraft:stick", 4)]);
    let left = [(4, Item::OAK_PLANKS, 2), (7, Item::OAK_PLANKS, 1)];
    assert_eq!(holds(&mut game, AT), left);
    let seen = events(&game.take_out(id));
    assert_eq!(seen, [event(1049, AT, 0), event(2010, AT, 5)]);
    // It shows that it crafted for six ticks, the tick of the craft being one.
    assert_eq!(crafting(&game), Some(true));
    ticks(&mut game, 4);
    assert_eq!(crafting(&game), Some(true));
    ticks(&mut game, 1);
    assert_eq!(crafting(&game), Some(false));
    // A signal which stays crafts no more, however the blocks around change.
    put(&mut game, [AT[0], AT[1] + 1, AT[2]], Block::STONE);
    ticks(&mut game, 20);
    assert_eq!(holds(&mut game, AT), left);
    put(&mut game, WEST, Block::AIR);
    assert_eq!(state(&game, AT).get(properties::TRIGGERED), Some(false));
    ticks(&mut game, 5);
    assert_eq!(holds(&mut game, AT), left);
    put(&mut game, WEST, Block::REDSTONE_BLOCK);
    ticks(&mut game, 4);
    assert_eq!(holds(&mut game, AT), [(4, Item::OAK_PLANKS, 1)]);
}

#[test]
fn a_signal_which_goes_ends_the_show_at_once() {
    let (mut game, _) = crafter(&STICKS);
    put(&mut game, WEST, Block::REDSTONE_BLOCK);
    ticks(&mut game, 4);
    put(&mut game, WEST, Block::AIR);
    assert_eq!(crafting(&game), Some(false));
}

#[test]
fn a_grid_which_makes_nothing_fails_aloud() {
    for grid in [&[][..], &[(0, Item::STONE, 5), (8, Item::STONE, 5)]] {
        let (mut game, id) = crafter(grid);
        put(&mut game, WEST, Block::REDSTONE_BLOCK);
        ticks(&mut game, 4);
        assert_eq!(events(&game.take_out(id)), [event(1050, AT, 0)]);
        assert_eq!(holds(&mut game, AT), grid);
        assert_eq!(thrown(&game), []);
        assert_eq!(crafting(&game), Some(false));
    }
}

#[test]
fn what_is_made_comes_out_of_the_front_whichever_way_it_is() {
    for (orientation, number, step) in [
        ("down_north", 0, [0, -1, 0]),
        ("up_north", 1, [0, 1, 0]),
        ("north_up", 2, [0, 0, -1]),
        ("south_up", 3, [0, 0, 1]),
        ("west_up", 4, [-1, 0, 0]),
        ("east_up", 5, [1, 0, 0]),
    ] {
        let (mut game, id) = crafter(&STICKS);
        set(&mut game, AT, facing(orientation));
        game.take_out(id);
        // From above or from the side, never from in front.
        let from = if number == 4 { EAST } else { WEST };
        put(&mut game, from, Block::REDSTONE_BLOCK);
        ticks(&mut game, 4);
        let seen = events(&game.take_out(id));
        assert_eq!(seen[1], event(2010, AT, number), "{orientation}");
        let at = game.items().iter().next().expect("thrown").body.position;
        for axis in [0, 2] {
            let side = at[axis] - f64::from(AT[axis]) - 0.5;
            assert_eq!(
                side.signum() as i32 * i32::from(side.abs() > 0.4),
                step[axis]
            );
        }
    }
}

#[test]
fn a_container_in_front_takes_what_is_made_without_a_sound() {
    let (mut game, id) = crafter(&STICKS);
    put(&mut game, EAST, Block::CHEST);
    game.take_out(id);
    put(&mut game, WEST, Block::REDSTONE_BLOCK);
    ticks(&mut game, 4);
    assert_eq!(holds(&mut game, EAST), [(0, Item::STICK, 4)]);
    assert_eq!(thrown(&game), []);
    assert_eq!(events(&game.take_out(id)), Vec::<Vec<u8>>::new());
}

#[test]
fn what_does_not_fit_in_front_is_thrown() {
    let (mut game, id) = crafter(&STICKS);
    put(&mut game, EAST, Block::CHEST);
    let mut full: Vec<_> = (0..27).map(|slot| (slot, Item::STONE, 64)).collect();
    full[5] = (5, Item::STICK, 62);
    fill(&mut game, EAST, &full);
    game.take_out(id);
    put(&mut game, WEST, Block::REDSTONE_BLOCK);
    ticks(&mut game, 4);
    assert_eq!(holds(&mut game, EAST)[5], (5, Item::STICK, 64));
    assert_eq!(thrown(&game), [("minecraft:stick", 2)]);
    let seen = events(&game.take_out(id));
    assert_eq!(seen, [event(1049, AT, 0), event(2010, AT, 5)]);
}

#[test]
fn a_crafter_in_front_is_filled_one_at_a_time() {
    let (mut game, _) = crafter(&STICKS);
    set(&mut game, EAST, facing("north_up"));
    for slot in [0, 2, 3, 4, 5, 6, 7] {
        assert!(game.chunks.set_slot_state(EAST, slot, false));
    }
    put(&mut game, WEST, Block::REDSTONE_BLOCK);
    ticks(&mut game, 4);
    assert_eq!(
        holds(&mut game, EAST),
        [(1, Item::STICK, 2), (8, Item::STICK, 2)]
    );
    assert_eq!(thrown(&game), []);
}

#[test]
fn a_hopper_which_was_empty_waits_before_it_passes_on() {
    let (mut game, _) = crafter(&STICKS);
    let hopper = Block::HOPPER.default_state();
    set(
        &mut game,
        EAST,
        hopper.with_property("facing", "east").unwrap(),
    );
    // A chest for the hopper to pass on to.
    let beyond = [EAST[0] + 1, EAST[1], EAST[2]];
    put(&mut game, beyond, Block::CHEST);
    ticks(&mut game, 1);
    put(&mut game, WEST, Block::REDSTONE_BLOCK);
    ticks(&mut game, 4);
    assert_eq!(holds(&mut game, EAST), [(0, Item::STICK, 4)]);
    ticks(&mut game, 6);
    assert_eq!(holds(&mut game, EAST), [(0, Item::STICK, 4)]);
}

#[test]
fn what_a_recipe_leaves_behind_comes_out_too() {
    let mut cake = vec![
        (0, Item::MILK_BUCKET, 1),
        (1, Item::MILK_BUCKET, 1),
        (2, Item::MILK_BUCKET, 1),
        (3, Item::SUGAR, 1),
        (4, Item::EGG, 2),
        (5, Item::SUGAR, 1),
    ];
    cake.extend((6..9).map(|slot| (slot, Item::WHEAT, 1)));
    let (mut game, _) = crafter(&cake);
    put(&mut game, WEST, Block::REDSTONE_BLOCK);
    ticks(&mut game, 4);
    let bucket = ("minecraft:bucket", 1);
    let made = [bucket, bucket, bucket, ("minecraft:cake", 1)];
    assert_eq!(thrown(&game), made);
    assert_eq!(holds(&mut game, AT), [(4, Item::EGG, 1)]);
}

#[test]
fn who_looks_sees_the_grid_emptied() {
    let (mut game, id) = world(GameType::Creative, &[]);
    set(&mut game, AT, facing("east_up"));
    fill(&mut game, AT, &STICKS);
    crate::game::window::tests::use_block(&mut game, id, AT, false);
    put(&mut game, WEST, Block::REDSTONE_BLOCK);
    ticks(&mut game, 4);
    let shown = game.players[&id].player.inventory().menu();
    assert_eq!((shown[4].count, shown[7].count), (2, 1));
}

#[test]
fn a_crafter_placed_where_it_has_a_signal_crafts() {
    let (mut game, id) = world(GameType::Creative, &[]);
    // On the floor, beside a signal.
    let at = [AT[0], Y, AT[2]];
    put(&mut game, [WEST[0], Y, WEST[2]], Block::REDSTONE_BLOCK);
    let player = &mut game.players.get_mut(&id).unwrap().player;
    player.inventory_mut().slots[0] = Slot::Stack(Stack::plain(Item::CRAFTER, 1));
    crate::game::window::tests::use_block(&mut game, id, [at[0], Y - 1, at[2]], false);
    assert_eq!(state(&game, at).get(properties::TRIGGERED), Some(true));
    game.chunks.sync_containers(ChunkPos { x: 0, z: 0 });
    let written = game.chunks.block_entity(at).expect("entry");
    assert_eq!(written.get("triggered"), Some(&Tag::Int(1)));
    game.take_out(id);
    ticks(&mut game, 3);
    assert_eq!(events(&game.take_out(id)), Vec::<Vec<u8>>::new());
    ticks(&mut game, 1);
    assert_eq!(events(&game.take_out(id)), [event(1050, at, 0)]);
}

fn entry(game: &mut Game) -> Compound {
    game.chunks.sync_containers(ChunkPos { x: 0, z: 0 });
    game.chunks.block_entity(AT).expect("entry").clone()
}

#[test]
fn the_entry_says_the_signal_and_the_ticks_left_and_they_are_read_back() {
    let (mut game, _) = crafter(&STICKS);
    put(&mut game, WEST, Block::REDSTONE_BLOCK);
    ticks(&mut game, 4);
    let saved = entry(&mut game);
    assert_eq!(saved.get("triggered"), Some(&Tag::Int(1)));
    assert_eq!(saved.get("crafting_ticks_remaining"), Some(&Tag::Int(5)));
    // The signal alone has the entry written anew, going and coming.
    put(&mut game, WEST, Block::AIR);
    assert_eq!(entry(&mut game).get("triggered"), Some(&Tag::Int(0)));
    put(&mut game, WEST, Block::REDSTONE_BLOCK);
    assert_eq!(entry(&mut game).get("triggered"), Some(&Tag::Int(1)));
    put(&mut game, WEST, Block::AIR);
    // One read while it shows that it crafted stops after the ticks left.
    let mut read = entry(&mut game);
    read.insert("crafting_ticks_remaining", Tag::Int(2));
    let shown = state(&game, AT).set(properties::CRAFTING, true).unwrap();
    set(&mut game, AT, shown);
    game.chunks.replace_container(AT, read);
    assert_eq!(game.chunks.container(AT).map(<[Slot]>::len), Some(9));
    ticks(&mut game, 1);
    assert_eq!(crafting(&game), Some(true));
    ticks(&mut game, 1);
    assert_eq!(crafting(&game), Some(false));
}

#[test]
fn a_crafter_with_loot_of_its_own_draws_it_to_craft() {
    let (mut game, _) = crafter(&[]);
    // A chunk which holds nothing yet of this crafter: its entry is read again.
    let mut written = entry(&mut game);
    written.insert(
        "LootTable",
        Tag::String("minecraft:chests/desert_pyramid".into()),
    );
    written.insert("LootTableSeed", Tag::Long(7));
    game.chunks.replace_container(AT, written);
    game.tick_crafter(AT);
    assert!(entry(&mut game).get("LootTable").is_none());
    assert!(!holds(&mut game, AT).is_empty());
}

/// The special recipes are those of the table: two worn pickaxes make one.
#[test]
fn a_crafter_repairs_two_worn_tools() {
    let (mut game, _) = crafter(&[]);
    let mut slots = game.chunks.container(AT).expect("container").to_vec();
    for (slot, damage) in [(0, 40), (1, 50)] {
        slots[slot] = Slot::Stack(Stack::plain(Item::WOODEN_PICKAXE, 1).damaged(damage));
    }
    game.chunks.set_container(AT, &slots);
    put(&mut game, WEST, Block::REDSTONE_BLOCK);
    ticks(&mut game, 4);
    let made: Vec<_> = game.items().iter().map(|item| &item.stack).collect();
    assert_eq!(made.len(), 1);
    // 59 of each: 19 and 9 left, and 2 of the 59.
    assert_eq!(made[0].durability(), Some((29, 59)));
    assert_eq!(holds(&mut game, AT), []);
}

/// A map is drawn up as it comes out, with an id of its own.
#[test]
fn a_crafter_extends_a_map() {
    let (mut game, _) = crafter(&[]);
    let old = game.maps.create("minecraft:overworld", [0.0, 0.0]);
    let map = Stack::plain(Item::FILLED_MAP, 1).with_component("map_id", Some(Tag::Int(old)));
    let mut slots = vec![Slot::Stack(Stack::plain(Item::PAPER, 1)); 9];
    slots[4] = Slot::Stack(map);
    game.chunks.set_container(AT, &slots);
    put(&mut game, WEST, Block::REDSTONE_BLOCK);
    ticks(&mut game, 4);
    let made: Vec<_> = game.items().iter().map(|item| item.stack.clone()).collect();
    assert_eq!(made.len(), 1);
    let new = made[0].kind.map.expect("a map");
    assert_ne!(new, old);
    assert_eq!(made[0].component("map_post_processing"), None);
    assert_eq!(game.maps.data(new).map(|data| data.scale), Some(1));
    assert_eq!(game.maps.data(old).map(|data| data.scale), Some(0));
}

#[test]
fn a_crafter_which_points_down_composts_one_of_what_it_makes() {
    // A pumpkin gives four seeds: one goes into the composter, the others are thrown out.
    for (orientation, at, level, out) in [
        ("down_north", [2, Y, 0], 1, 3),
        // One beside it takes nothing through its side.
        ("east_up", EAST, 0, 4),
    ] {
        let (mut game, _) = crafter(&[(4, Item::PUMPKIN, 1)]);
        set(&mut game, AT, facing(orientation));
        fill(&mut game, AT, &[(4, Item::PUMPKIN, 1)]);
        put(&mut game, at, Block::COMPOSTER);
        put(&mut game, WEST, Block::REDSTONE_BLOCK);
        ticks(&mut game, 5);
        let filled = state(&game, at).get(properties::LEVEL);
        assert_eq!(filled, Some(level), "{orientation}");
        assert_eq!(thrown(&game), [("minecraft:pumpkin_seeds", out)]);
    }
}
