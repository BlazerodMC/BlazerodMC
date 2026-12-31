use blazerod_data::{Block, BlockState, Item, properties};
use blazerod_world::ChunkPos;
use blazerod_world::save::GameType;

use crate::chunk_levels::BLOCK_TICKING_LEVEL;
use crate::collision::BlockView;
use crate::game::Game;
use crate::game::movement::tests::world;
use crate::inventory::{Slot, Stack};
use crate::world_change::UPDATE_ALL;

/// The flat world of the tests has stone up to -61.
const Y: i32 = -60;
const HOPPER: [i32; 3] = [2, Y + 1, 0];
const UNDER: [i32; 3] = [2, Y, 0];
const ABOVE: [i32; 3] = [2, Y + 2, 0];

fn set(game: &mut Game, pos: [i32; 3], state: BlockState) {
    game.chunks.change_block(pos, state, UPDATE_ALL);
}

fn put(game: &mut Game, pos: [i32; 3], block: Block) {
    set(game, pos, block.default_state());
}

fn hopper(game: &mut Game, facing: &str) {
    let state = Block::HOPPER.default_state();
    set(
        game,
        HOPPER,
        state.with_property("facing", facing).expect("facing"),
    );
}

fn stack(item: Item, count: i32) -> Slot {
    Slot::Stack(Stack::plain(item, count))
}

fn fill(game: &mut Game, pos: [i32; 3], slot: usize, held: Slot) {
    let mut slots = game.chunks.container(pos).expect("container").to_vec();
    slots[slot] = held;
    game.chunks.set_container(pos, &slots);
}

/// What the container at `pos` holds, slot by slot: the empty ones left out.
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

fn flat() -> Game {
    world(GameType::Spectator, &[]).0
}

#[test]
fn an_item_goes_through_every_eight_ticks() {
    let mut game = flat();
    put(&mut game, UNDER, Block::BARREL);
    hopper(&mut game, "down");
    put(&mut game, ABOVE, Block::BARREL);
    fill(&mut game, ABOVE, 3, stack(Item::STONE, 5));
    ticks(&mut game, 1);
    assert_eq!(holds(&mut game, HOPPER), [(0, Item::STONE, 1)]);
    ticks(&mut game, 7);
    assert_eq!(holds(&mut game, UNDER), []);
    // One goes on as the next comes in.
    ticks(&mut game, 1);
    assert_eq!(holds(&mut game, UNDER), [(0, Item::STONE, 1)]);
    assert_eq!(holds(&mut game, HOPPER), [(0, Item::STONE, 1)]);
    assert_eq!(holds(&mut game, ABOVE), [(3, Item::STONE, 3)]);
    ticks(&mut game, 80);
    assert_eq!(holds(&mut game, UNDER), [(0, Item::STONE, 5)]);
}

#[test]
fn a_signal_stops_a_hopper_and_its_wait_is_written_with_it() {
    let mut game = flat();
    put(&mut game, ABOVE, Block::BARREL);
    fill(&mut game, ABOVE, 0, stack(Item::STONE, 5));
    put(&mut game, [3, Y + 1, 0], Block::REDSTONE_BLOCK);
    hopper(&mut game, "down");
    ticks(&mut game, 20);
    assert_eq!(holds(&mut game, HOPPER), []);
    put(&mut game, [3, Y + 1, 0], Block::AIR);
    ticks(&mut game, 3);
    assert_eq!(holds(&mut game, HOPPER), [(0, Item::STONE, 1)]);
    assert_eq!(game.chunks.hopper(HOPPER).expect("held").cooldown, 6);
    game.chunks
        .sync_containers(crate::loaded_chunks::chunk_of(HOPPER));
    let entry = game.chunks.block_entity(HOPPER).expect("entry");
    let wait = entry
        .get("TransferCooldown")
        .and_then(crate::player::number);
    assert_eq!(wait, Some(6.0));
}

#[test]
fn items_lying_on_a_hopper_are_taken_as_a_stack_unless_a_block_covers_it() {
    for (cover, taken) in [(Block::AIR, true), (Block::STONE, false)] {
        let mut game = flat();
        hopper(&mut game, "down");
        put(&mut game, ABOVE, cover);
        let at = [2.5, f64::from(Y + 2), 0.5];
        game.spawn_item(at, Stack::plain(Item::STONE, 12));
        ticks(&mut game, 12);
        let held: &[_] = if taken { &[(0, Item::STONE, 12)] } else { &[] };
        assert_eq!(holds(&mut game, HOPPER), held, "{cover:?}");
    }
}

#[test]
fn a_furnace_takes_and_gives_by_its_faces() {
    // Above a furnace: its input. Beside it: its fuel, and no other thing.
    let mut game = flat();
    put(&mut game, UNDER, Block::FURNACE);
    hopper(&mut game, "down");
    fill(&mut game, HOPPER, 0, stack(Item::STONE, 1));
    ticks(&mut game, 1);
    assert_eq!(holds(&mut game, UNDER), [(0, Item::STONE, 1)]);

    let mut game = flat();
    put(&mut game, [3, Y + 1, 0], Block::FURNACE);
    hopper(&mut game, "east");
    fill(&mut game, HOPPER, 0, stack(Item::STONE, 1));
    fill(&mut game, HOPPER, 1, stack(Item::COAL, 1));
    ticks(&mut game, 1);
    assert_eq!(holds(&mut game, HOPPER), [(0, Item::STONE, 1)]);

    // From below: the result and an empty bucket, never the fuel.
    let mut game = flat();
    hopper(&mut game, "down");
    put(&mut game, ABOVE, Block::FURNACE);
    fill(&mut game, ABOVE, 1, stack(Item::LAVA_BUCKET, 1));
    fill(&mut game, ABOVE, 2, stack(Item::GLASS, 1));
    ticks(&mut game, 40);
    let held = holds(&mut game, HOPPER);
    assert_eq!(held, [(0, Item::GLASS, 1)]);
}

#[test]
fn a_double_chest_is_one_container_its_right_half_first() {
    let chest = |game: &mut Game, x: i32, kind: &str| {
        let state = Block::CHEST.default_state();
        let state = state.with_property("type", kind).expect("type");
        game.chunks.change_block([x, Y, 0], state, 2 | 16);
    };
    for under in [2, 3] {
        let mut game = flat();
        chest(&mut game, 2, "left");
        chest(&mut game, 3, "right");
        let at = [under, Y + 1, 0];
        put(&mut game, at, Block::HOPPER);
        fill(&mut game, at, 0, stack(Item::DIRT, 1));
        ticks(&mut game, 1);
        assert_eq!(holds(&mut game, [3, Y, 0]), [(0, Item::DIRT, 1)], "{under}");
    }
    // The second half takes over when the first is full, and only a true half.
    for (kind, goes_on) in [("right", true), ("left", false), ("single", false)] {
        let mut game = flat();
        chest(&mut game, 2, "left");
        chest(&mut game, 3, kind);
        let full = vec![stack(Item::STONE, 64); 27];
        let [first, other] = if goes_on {
            [[3, Y, 0], [2, Y, 0]]
        } else {
            [[2, Y, 0], [3, Y, 0]]
        };
        assert!(game.chunks.container(first).is_some());
        game.chunks.set_container(first, &full);
        hopper(&mut game, "down");
        fill(&mut game, HOPPER, 0, stack(Item::DIRT, 1));
        ticks(&mut game, 1);
        let expected: &[_] = if goes_on { &[(0, Item::DIRT, 1)] } else { &[] };
        assert_eq!(holds(&mut game, other), expected, "{kind}");
    }
}

#[test]
fn a_furnace_takes_only_fuel_and_one_bucket_from_the_side() {
    let mut game = flat();
    let furnace = [3, Y + 1, 0];
    put(&mut game, furnace, Block::FURNACE);
    hopper(&mut game, "east");
    fill(&mut game, HOPPER, 0, stack(Item::BUCKET, 2));
    ticks(&mut game, 20);
    assert_eq!(holds(&mut game, furnace), [(1, Item::BUCKET, 1)]);
}

#[test]
fn a_bucket_of_lava_stays_in_the_fuel_of_a_furnace() {
    for (fuel, taken) in [(Item::LAVA_BUCKET, false), (Item::BUCKET, true)] {
        let mut game = flat();
        hopper(&mut game, "down");
        put(&mut game, ABOVE, Block::FURNACE);
        fill(&mut game, ABOVE, 1, stack(fuel, 1));
        ticks(&mut game, 1);
        assert_eq!(!holds(&mut game, HOPPER).is_empty(), taken);
    }
}

#[test]
fn a_brewing_stand_takes_by_its_faces() {
    let stand = [3, Y + 1, 0];
    let mut game = flat();
    put(&mut game, stand, Block::BREWING_STAND);
    hopper(&mut game, "east");
    fill(&mut game, HOPPER, 0, stack(Item::GLASS_BOTTLE, 2));
    fill(&mut game, HOPPER, 1, stack(Item::BLAZE_POWDER, 1));
    fill(&mut game, HOPPER, 2, stack(Item::COAL, 1));
    ticks(&mut game, 30);
    let held = holds(&mut game, stand);
    // The powder goes to the fuel, which the stand burns, and coal to nothing.
    let bottles = [(0, Item::GLASS_BOTTLE, 1), (1, Item::GLASS_BOTTLE, 1)];
    assert_eq!(held, bottles);
    assert_eq!(holds(&mut game, HOPPER), [(2, Item::COAL, 1)]);

    // From above, the ingredient.
    let mut game = flat();
    put(&mut game, UNDER, Block::BREWING_STAND);
    hopper(&mut game, "down");
    fill(&mut game, HOPPER, 0, stack(Item::NETHER_WART, 1));
    ticks(&mut game, 1);
    assert_eq!(holds(&mut game, UNDER), [(3, Item::NETHER_WART, 1)]);

    // From above, the ingredient alone.
    let mut game = flat();
    put(&mut game, UNDER, Block::BREWING_STAND);
    hopper(&mut game, "down");
    fill(&mut game, HOPPER, 0, stack(Item::GLASS_BOTTLE, 1));
    ticks(&mut game, 1);
    assert_eq!(holds(&mut game, UNDER), []);
}

#[test]
fn a_brewing_stand_keeps_its_ingredient_from_below() {
    for (slot, item, taken) in [
        (3, Item::NETHER_WART, false),
        (3, Item::GLASS_BOTTLE, true),
        (0, Item::POTION, true),
    ] {
        let mut game = flat();
        hopper(&mut game, "down");
        put(&mut game, ABOVE, Block::BREWING_STAND);
        fill(&mut game, ABOVE, slot, stack(item, 1));
        ticks(&mut game, 1);
        assert_eq!(!holds(&mut game, HOPPER).is_empty(), taken, "{item:?}");
    }
}

#[test]
fn a_full_or_different_stack_is_not_added_to() {
    let mut game = flat();
    put(&mut game, UNDER, Block::BARREL);
    fill(&mut game, UNDER, 0, stack(Item::STONE, 64));
    let mut named = Stack::plain(Item::STONE, 1);
    let mut data = blazerod_nbt::Compound::new();
    data.insert("minecraft:max_stack_size", blazerod_nbt::Tag::Int(16));
    named = Stack::new(named.kind.item, 1, data);
    fill(&mut game, UNDER, 1, Slot::Stack(named));
    hopper(&mut game, "down");
    fill(&mut game, HOPPER, 0, stack(Item::STONE, 1));
    ticks(&mut game, 1);
    assert_eq!(holds(&mut game, UNDER)[2], (2, Item::STONE, 1));
}

/// The wait of the hopper which another pushes its first item into, at the end of that tick: the
/// same whichever of the two ticks first.
#[test]
fn an_empty_hopper_given_an_item_waits_less_if_it_has_had_its_tick() {
    let from = [3, Y + 1, 0];
    let into = HOPPER;
    for order in [[from, into], [into, from]] {
        let mut game = flat();
        put(&mut game, UNDER, Block::STONE);
        for at in order {
            let facing = if at == from { "west" } else { "down" };
            let state = Block::HOPPER.default_state();
            let state = state.with_property("facing", facing).expect("facing");
            set(&mut game, at, state);
        }
        fill(&mut game, from, 0, stack(Item::STONE, 2));
        ticks(&mut game, 1);
        assert_eq!(
            game.chunks.hopper(into).expect("held").cooldown,
            7,
            "{order:?}"
        );
    }
}

#[test]
fn a_longer_wait_is_not_shortened_by_an_item() {
    let mut game = flat();
    put(&mut game, UNDER, Block::HOPPER);
    let mut waiting = game.chunks.hopper(UNDER).expect("held");
    waiting.cooldown = 20;
    game.chunks.set_hopper(UNDER, waiting);
    put(&mut game, HOPPER, Block::HOPPER);
    fill(&mut game, HOPPER, 0, stack(Item::STONE, 1));
    ticks(&mut game, 1);
    assert_eq!(holds(&mut game, UNDER), [(0, Item::STONE, 1)]);
    assert_eq!(game.chunks.hopper(UNDER).expect("held").cooldown, 19);
}

#[test]
fn a_hopper_with_nothing_to_do_does_not_wait() {
    let mut game = flat();
    hopper(&mut game, "down");
    ticks(&mut game, 20);
    assert_eq!(game.chunks.hopper(HOPPER).expect("held").cooldown, 0);
    put(&mut game, ABOVE, Block::BARREL);
    fill(&mut game, ABOVE, 0, stack(Item::STONE, 1));
    ticks(&mut game, 1);
    assert_eq!(holds(&mut game, HOPPER), [(0, Item::STONE, 1)]);
}

#[test]
fn a_hopper_waits_where_blocks_do_not_tick() {
    let mut game = flat();
    let at = (0..64)
        .map(|chunk| [chunk * 16 + 2, Y + 1, 0])
        .find(|&[x, ..]| {
            let chunk = ChunkPos { x: x >> 4, z: 0 };
            let levels = game.tickets.levels(chunk);
            let ticks = levels.loading.max(levels.simulation) <= BLOCK_TICKING_LEVEL;
            game.chunks.get(chunk).is_some() && !ticks
        })
        .expect("a loaded chunk which does not tick");
    let above = [at[0], at[1] + 1, at[2]];
    put(&mut game, at, Block::HOPPER);
    put(&mut game, above, Block::BARREL);
    fill(&mut game, above, 0, stack(Item::STONE, 1));
    ticks(&mut game, 3);
    assert_eq!(holds(&mut game, at), []);
}

#[test]
fn a_hopper_reads_its_wait_from_its_entry() {
    let mut game = flat();
    put(&mut game, ABOVE, Block::BARREL);
    fill(&mut game, ABOVE, 0, stack(Item::STONE, 1));
    put(&mut game, HOPPER, Block::HOPPER);
    let mut entry = game.chunks.block_entity(HOPPER).expect("entry").clone();
    entry.insert("TransferCooldown", blazerod_nbt::Tag::Int(5));
    game.chunks.fill_container(HOPPER, entry);
    ticks(&mut game, 4);
    assert_eq!(holds(&mut game, HOPPER), []);
    ticks(&mut game, 1);
    assert_eq!(holds(&mut game, HOPPER), [(0, Item::STONE, 1)]);
}

#[test]
fn a_hopper_set_down_next_to_a_signal_is_stopped() {
    let mut game = flat();
    put(&mut game, [3, Y + 1, 0], Block::REDSTONE_BLOCK);
    put(&mut game, HOPPER, Block::HOPPER);
    let [x, y, z] = HOPPER;
    let state = game.chunks.block_state(x, y, z).expect("loaded");
    assert_eq!(state.get(properties::ENABLED), Some(false));
}

/// A hopper with `held`, and an item entity of 5 stone at `at`, after 10 ticks: what the hopper
/// holds in its last slot.
fn after_an_item(at: [f64; 3], cover: Block, held: &[Slot]) -> (Game, Vec<(usize, Item, i32)>) {
    let mut game = flat();
    hopper(&mut game, "down");
    put(&mut game, ABOVE, cover);
    for (slot, stack) in held.iter().enumerate() {
        fill(&mut game, HOPPER, slot, stack.clone());
    }
    game.spawn_item(at, Stack::plain(Item::STONE, 5));
    ticks(&mut game, 1);
    let held = holds(&mut game, HOPPER);
    (game, held)
}

#[test]
fn only_what_lies_over_a_hopper_is_taken_and_some_blocks_do_not_cover_it() {
    let over = [2.5, f64::from(Y + 2), 0.5];
    // Far enough that no first move brings it over.
    let beside = [3.4, f64::from(Y + 2), 0.5];
    let taken = [(0, Item::STONE, 5)];
    assert_eq!(after_an_item(over, Block::AIR, &[]).1, taken);
    assert_eq!(after_an_item(beside, Block::AIR, &[]).1, []);
    assert_eq!(after_an_item(over, Block::STONE_SLAB, &[]).1, taken);
    assert_eq!(after_an_item(over, Block::BEE_NEST, &[]).1, taken);
    assert_eq!(after_an_item(over, Block::STONE, &[]).1, []);
}

#[test]
fn a_stack_which_only_partly_fits_stays_and_is_not_waited_for() {
    let over = [2.5, f64::from(Y + 2), 0.5];
    let mut held = vec![stack(Item::DIRT, 64); 4];
    held.push(stack(Item::STONE, 62));
    let (mut game, slots) = after_an_item(over, Block::AIR, &held);
    assert_eq!(slots[4], (4, Item::STONE, 64));
    let left: Vec<i32> = game.items().iter().map(|item| item.stack.count).collect();
    assert_eq!(left, [3]);
    assert_eq!(game.chunks.hopper(HOPPER).expect("held").cooldown, 0);
}

/// Taken as every other way does it: gone for who sees it, and from what is saved.
#[test]
fn a_stack_taken_from_the_ground_is_gone_after_a_save_too() {
    let mut game = flat();
    hopper(&mut game, "down");
    let at = [2.5, f64::from(Y + 2), 0.5];
    game.spawn_item(at, Stack::plain(Item::STONE, 12));
    ticks(&mut game, 12);
    assert_eq!(holds(&mut game, HOPPER), [(0, Item::STONE, 12)]);
    assert_eq!(game.items().iter().count(), 0);
    assert!(game.entities.store.live().next().is_none());
}

/// 64 of one stack go in at once, over the slots they need.
#[test]
fn a_stack_fills_the_slots_it_needs() {
    let mut game = flat();
    hopper(&mut game, "down");
    fill(&mut game, HOPPER, 0, stack(Item::STONE, 60));
    fill(&mut game, HOPPER, 1, stack(Item::DIRT, 1));
    let at = [2.5, f64::from(Y + 2), 0.5];
    game.spawn_item(at, Stack::plain(Item::STONE, 64));
    ticks(&mut game, 1);
    let held = holds(&mut game, HOPPER);
    let expected = [
        (0, Item::STONE, 64),
        (1, Item::DIRT, 1),
        (2, Item::STONE, 60),
    ];
    assert_eq!(held, expected);
    assert_eq!(game.items().iter().count(), 0);
}

#[test]
fn a_clogged_hopper_keeps_its_items_and_does_not_wait() {
    let mut game = flat();
    put(&mut game, UNDER, Block::BARREL);
    for slot in 0..27 {
        fill(&mut game, UNDER, slot, stack(Item::STONE, 64));
    }
    hopper(&mut game, "down");
    fill(&mut game, HOPPER, 0, stack(Item::STONE, 3));
    ticks(&mut game, 3);
    assert_eq!(holds(&mut game, HOPPER), [(0, Item::STONE, 3)]);
    assert_eq!(game.chunks.hopper(HOPPER).expect("held").cooldown, 0);
}

#[test]
fn a_hopper_which_holds_something_is_not_made_to_wait() {
    let mut game = flat();
    let from = [3, Y + 1, 0];
    put(&mut game, UNDER, Block::STONE);
    put(&mut game, HOPPER, Block::HOPPER);
    fill(&mut game, HOPPER, 0, stack(Item::DIRT, 1));
    let west = Block::HOPPER.default_state();
    let west = west.with_property("facing", "west").expect("facing");
    set(&mut game, from, west);
    fill(&mut game, from, 0, stack(Item::STONE, 1));
    ticks(&mut game, 1);
    let held = holds(&mut game, HOPPER);
    assert_eq!(held, [(0, Item::DIRT, 1), (1, Item::STONE, 1)]);
    assert_eq!(game.chunks.hopper(HOPPER).expect("held").cooldown, 0);
}

/// An item entity of one `item`, at rest at `at`.
fn lying(game: &mut Game, at: [f64; 3], item: Item) -> i32 {
    let mut entity = game.new_item(at, Stack::plain(item, 1));
    entity.velocity = [0.0; 3];
    game.add_item(entity)
}

const BOWL: [f64; 3] = [2.5, (Y + 1) as f64 + 0.7, 0.5];

#[test]
fn what_lies_in_the_bowl_goes_in_before_what_is_above() {
    let mut game = flat();
    put(&mut game, UNDER, Block::BARREL);
    hopper(&mut game, "down");
    put(&mut game, ABOVE, Block::CHEST);
    fill(&mut game, ABOVE, 0, stack(Item::STONE, 5));
    fill(&mut game, HOPPER, 4, stack(Item::GRAVEL, 2));
    lying(&mut game, BOWL, Item::DIRT);
    ticks(&mut game, 1);
    // The same visit gives one on, and the wait starts.
    let held = holds(&mut game, HOPPER);
    assert_eq!(held, [(0, Item::DIRT, 1), (4, Item::GRAVEL, 1)]);
    assert_eq!(holds(&mut game, UNDER), [(0, Item::GRAVEL, 1)]);
    assert_eq!(holds(&mut game, ABOVE), [(0, Item::STONE, 5)]);
    assert_eq!(game.chunks.hopper(HOPPER).expect("held").cooldown, 7);
}

#[test]
fn a_hopper_which_waits_or_is_stopped_or_full_hears_nothing_from_its_bowl() {
    for case in ["waits", "stopped", "full"] {
        let mut game = flat();
        hopper(&mut game, "down");
        put(&mut game, ABOVE, Block::CHEST);
        match case {
            "waits" => {
                let mut wait = game.chunks.hopper(HOPPER).expect("held");
                wait.cooldown = 3;
                game.chunks.set_hopper(HOPPER, wait);
            }
            "stopped" => put(&mut game, [3, Y + 1, 0], Block::REDSTONE_BLOCK),
            _ => (0..5).for_each(|at| fill(&mut game, HOPPER, at, stack(Item::STONE, 64))),
        }
        lying(&mut game, BOWL, Item::DIRT);
        ticks(&mut game, 1);
        assert_eq!(game.items().len(), 1, "{case}");
        assert!(holds(&mut game, HOPPER).iter().all(|h| h.1 != Item::DIRT));
    }
}

#[test]
fn an_item_below_the_bowl_is_not_heard() {
    let mut game = flat();
    hopper(&mut game, "down");
    let low = lying(&mut game, [2.5, f64::from(Y + 1) + 0.4, 0.5], Item::DIRT);
    game.item_in_hopper(HOPPER, low);
    assert_eq!(holds(&mut game, HOPPER), []);
    let high = lying(&mut game, BOWL, Item::DIRT);
    game.item_in_hopper(HOPPER, high);
    assert_eq!(holds(&mut game, HOPPER), [(0, Item::DIRT, 1)]);
}

#[test]
fn an_item_over_two_bowls_goes_into_one() {
    let mut game = flat();
    let other = [3, Y + 1, 0];
    hopper(&mut game, "down");
    put(&mut game, other, Block::HOPPER);
    lying(&mut game, [3.0, BOWL[1], 0.5], Item::DIRT);
    ticks(&mut game, 1);
    let held = holds(&mut game, HOPPER).len() + holds(&mut game, other).len();
    assert_eq!(held, 1);
    assert!(game.items().is_empty());
}
