use blazerod_data::{Block, BlockState, Item, SoundEvent, properties};
use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::serverbound::Direction as Face;
use blazerod_world::save::GameType;
use blazerod_worldgen::random::{LegacyRandom, RandomSource};

use super::{Layers, layers};
use crate::collision::BlockView;
use crate::game::movement::tests::{FLOOR, packets};
use crate::game::place::tests::{builder, click, click_face, give};
use crate::game::{Game, SHIFT};
use crate::inventory::{OFFHAND, Slot, Stack};
use crate::world_change::UPDATE_ALL;

const Y: i32 = FLOOR as i32;
const AT: [i32; 3] = [2, Y, 2];

fn set(game: &mut Game, at: [i32; 3], state: BlockState) {
    game.chunks.change_block(at, state, UPDATE_ALL);
}

fn composter(level: u8) -> BlockState {
    let empty = Block::COMPOSTER.default_state();
    empty.set(properties::LEVEL, level).unwrap()
}

fn level(game: &Game) -> Option<u8> {
    let state = game.chunks.block_state(AT[0], AT[1], AT[2]).unwrap();
    state.get(properties::LEVEL)
}

/// A player with 3 of `item` beside a composter at `filled`.
fn beside(item: &str, filled: u8) -> (Game, i32) {
    let (mut game, id) = builder(GameType::Survival, item, &[]);
    set(&mut game, AT, composter(filled));
    packets(&mut game, id);
    (game, id)
}

fn count(game: &Game, id: i32, slot: usize) -> i32 {
    match &game.players[&id].player.inventory().slots[slot] {
        Slot::Stack(stack) => stack.count,
        _ => 0,
    }
}

fn selected(game: &Game, id: i32) -> i32 {
    let slot = game.players[&id].player.selected_slot;
    count(game, id, slot.into())
}

/// The data of the fill events and the sounds `id` was told of since the last look.
fn told(game: &mut Game, id: i32) -> (Vec<i32>, Vec<i32>) {
    let (mut events, mut sounds) = (Vec::new(), Vec::new());
    for packet in packets(game, id) {
        match packet {
            Clientbound::LevelEvent(event) if event.event == 1500 => events.push(event.data),
            Clientbound::Sound(sound) => sounds.extend(sound.sound.registered()),
            _ => {}
        }
    }
    (events, sounds)
}

/// A seed whose first draw of a hundred is `drawn`.
fn drawing(drawn: i32) -> u64 {
    let first = |seed: &u64| LegacyRandom::new(*seed as i64).next_int_bounded(100) == drawn;
    (0..).find(first).unwrap()
}

#[test]
fn an_empty_composter_takes_a_layer_of_anything_without_a_draw() {
    let (mut game, id) = beside("minecraft:oak_leaves", 0);
    game.loot.level = LegacyRandom::new(drawing(99) as i64);
    click(&mut game, id, AT, false);
    assert_eq!(level(&game), Some(1));
    assert_eq!(selected(&game, id), 2);
    assert_eq!(told(&mut game, id).0, [1]);
    assert_eq!(game.loot.level.next_int_bounded(100), 99);
}

#[test]
fn each_kind_of_item_rises_as_often_as_vanillas_provider_says() {
    for (item, chance) in [
        ("minecraft:oak_leaves", 30),
        ("minecraft:cactus", 50),
        ("minecraft:apple", 65),
        ("minecraft:bread", 85),
    ] {
        for (drawn, more) in [(chance - 1, 1), (chance, 0)] {
            let (mut game, id) = beside(item, 1);
            game.loot.level = LegacyRandom::new(drawing(drawn) as i64);
            click(&mut game, id, AT, false);
            assert_eq!(level(&game), Some(1 + more), "{item} {drawn}");
            // Thrown in either way.
            assert_eq!(selected(&game, id), 2);
            assert_eq!(told(&mut game, id).0, [i32::from(more)]);
        }
    }
    let (mut game, id) = beside("minecraft:pumpkin_pie", 1);
    click(&mut game, id, AT, false);
    assert_eq!(level(&game), Some(2));
}

#[test]
fn a_full_composter_ripens_a_second_later_and_takes_nothing_more() {
    let (mut game, id) = beside("minecraft:pumpkin_pie", 6);
    click(&mut game, id, AT, false);
    assert_eq!((level(&game), selected(&game, id)), (Some(7), 2));
    click(&mut game, id, AT, false);
    assert_eq!(selected(&game, id), 2);
    told(&mut game, id);
    for _ in 0..19 {
        game.tick();
    }
    assert_eq!(level(&game), Some(7));
    game.tick();
    assert_eq!(level(&game), Some(8));
    let ready = i32::from(SoundEvent::BLOCK_COMPOSTER_READY.id());
    assert!(told(&mut game, id).1.contains(&ready));
}

#[test]
fn a_ripe_composter_gives_one_bone_meal_to_the_main_hand() {
    for item in ["minecraft:apple", "minecraft:stick"] {
        let (mut game, id) = beside(item, 8);
        // Neither the other hand nor somebody sneaking with something.
        click(&mut game, id, AT, true);
        game.players
            .get_mut(&id)
            .unwrap()
            .body
            .data
            .set_flag(SHIFT, true);
        click(&mut game, id, AT, false);
        assert_eq!(level(&game), Some(8));
        game.players
            .get_mut(&id)
            .unwrap()
            .body
            .data
            .set_flag(SHIFT, false);
        click(&mut game, id, AT, false);
        assert_eq!(level(&game), Some(0), "{item}");
        assert_eq!(selected(&game, id), 3, "{item}");
        let items = game.items();
        let stacks: Vec<_> = items
            .iter()
            .map(|i| (i.stack.kind.item, i.stack.count))
            .collect();
        assert_eq!(stacks, [(Item::BONE_MEAL, 1)]);
        assert_eq!(items.iter().next().unwrap().pickup_delay, 10, "{item}");
        let out = items.iter().next().unwrap().body.position;
        assert!(
            (out[0] - 2.5).abs() <= 0.36 && (out[2] - 2.5).abs() <= 0.36,
            "{out:?}"
        );
        assert!(out[1] > f64::from(Y) + 0.9, "{out:?}");
        let emptied = i32::from(SoundEvent::BLOCK_COMPOSTER_EMPTY.id());
        assert!(told(&mut game, id).1.contains(&emptied));
    }
}

#[test]
fn the_other_hand_composts_too_and_a_creative_player_keeps_the_item() {
    let (mut game, id) = beside("minecraft:stone", 0);
    let offhand = i8::try_from(40).unwrap();
    give(
        &mut game,
        id,
        offhand,
        "minecraft:pumpkin_pie",
        2,
        Vec::new(),
    );
    click(&mut game, id, AT, true);
    assert_eq!((level(&game), count(&game, id, OFFHAND)), (Some(1), 1));

    let (mut game, id) = builder(GameType::Creative, "minecraft:pumpkin_pie", &[]);
    set(&mut game, AT, composter(0));
    click(&mut game, id, AT, false);
    assert_eq!((level(&game), selected(&game, id)), (Some(1), 3));
}

#[test]
fn what_is_not_composted_is_placed_against_it_and_a_sneaker_leaves_it_alone() {
    let (mut game, id) = beside("minecraft:stone", 3);
    click_face(&mut game, id, AT, Face::Up);
    let above = game.chunks.block_state(2, Y + 1, 2).unwrap();
    assert_eq!((above.block(), level(&game)), (Block::STONE, Some(3)));

    let (mut game, id) = beside("minecraft:apple", 0);
    game.players
        .get_mut(&id)
        .unwrap()
        .body
        .data
        .set_flag(SHIFT, true);
    click(&mut game, id, AT, false);
    assert_eq!((level(&game), selected(&game, id)), (Some(0), 3));
}

#[test]
fn a_component_of_the_stack_says_what_it_is_worth() {
    let stack = |tag: Tag| {
        let plain = Stack::plain(Item::STONE, 1);
        let mut compostable = Compound::new();
        compostable.insert("layers", tag);
        plain.with_component("compostable", Some(Tag::Compound(compostable)))
    };
    let provider = |name: &str| stack(Tag::String(name.into()));
    assert_eq!(layers(&stack(Tag::Int(3))), Some(Layers::Fixed(3)));
    assert_eq!(
        layers(&provider("minecraft:compostable/low")),
        Some(Layers::Chance(30))
    );
    assert_eq!(layers(&provider("minecraft:cooking/low")), None);
    assert_eq!(layers(&Stack::plain(Item::STONE, 1)), None);
    // Three layers at once, never past seven, and none taken back.
    for (from, more, to) in [
        (0, 3, 3),
        (6, 3, 7),
        (0, i32::MAX, 7),
        (4, 0, 4),
        (4, -2, 4),
    ] {
        let (mut game, _) = beside("minecraft:stone", from);
        assert!(game.compost(AT, &stack(Tag::Int(more))));
        assert_eq!(level(&game), Some(to), "{from} {more}");
    }
}

fn hopper(game: &mut Game, at: [i32; 3], facing: &str) {
    let hopper = Block::HOPPER.default_state();
    set(game, at, hopper.with_property("facing", facing).unwrap());
}

fn inside(game: &mut Game, at: [i32; 3]) -> Vec<(usize, Item, i32)> {
    let slots = game.chunks.container(at).unwrap().iter().enumerate();
    let filled = slots.filter_map(|(slot, held)| match held {
        Slot::Stack(stack) => Some((slot, stack.kind.item, stack.count)),
        _ => None,
    });
    filled.collect()
}

fn put(game: &mut Game, at: [i32; 3], slot: usize, item: Item, count: i32) {
    let stack = Slot::Stack(Stack::plain(item, count));
    assert!(game.chunks.set_slot(at, slot, stack));
}

#[test]
fn a_hopper_above_feeds_it_and_one_beside_does_not() {
    let (mut game, _) = beside("minecraft:stone", 0);
    let above = [2, Y + 1, 2];
    hopper(&mut game, above, "down");
    put(&mut game, above, 0, Item::STONE, 1);
    put(&mut game, above, 1, Item::PUMPKIN_PIE, 2);
    game.tick();
    assert_eq!(level(&game), Some(1));
    assert_eq!(
        inside(&mut game, above),
        [(0, Item::STONE, 1), (1, Item::PUMPKIN_PIE, 1)]
    );

    let (mut game, _) = beside("minecraft:stone", 0);
    let beside_it = [3, Y, 2];
    hopper(&mut game, beside_it, "west");
    put(&mut game, beside_it, 0, Item::PUMPKIN_PIE, 2);
    for _ in 0..20 {
        game.tick();
    }
    assert_eq!(level(&game), Some(0));
    assert_eq!(inside(&mut game, beside_it), [(0, Item::PUMPKIN_PIE, 2)]);
}

#[test]
fn a_hopper_below_takes_the_bone_meal_of_a_ripe_one_only() {
    for (filled, after, taken) in [(6, 6, 0), (8, 0, 1)] {
        let (mut game, _) = beside("minecraft:stone", filled);
        let below = [2, Y - 1, 2];
        hopper(&mut game, below, "down");
        game.tick();
        assert_eq!(level(&game), Some(after));
        let meal: i32 = inside(&mut game, below).iter().map(|held| held.2).sum();
        assert_eq!(meal, taken);
    }
    // One with no room for it empties the composter all the same.
    let (mut game, _) = beside("minecraft:stone", 8);
    let below = [2, Y - 1, 2];
    hopper(&mut game, below, "down");
    for slot in 0..5 {
        put(&mut game, below, slot, Item::STONE, 1);
    }
    game.tick();
    assert_eq!(level(&game), Some(0));
    assert_eq!(inside(&mut game, below).len(), 5);
}

#[test]
fn a_dropper_throws_into_it_from_above_and_keeps_its_item_otherwise() {
    for (at, facing, after, left) in [([2, Y + 1, 2], "down", 1, 1), ([3, Y, 2], "west", 0, 2)] {
        let (mut game, _) = beside("minecraft:stone", 0);
        let dropper = Block::DROPPER.default_state();
        set(
            &mut game,
            at,
            dropper.with_property("facing", facing).unwrap(),
        );
        put(&mut game, at, 0, Item::PUMPKIN_PIE, 2);
        set(
            &mut game,
            [at[0], at[1] + 1, at[2]],
            Block::REDSTONE_BLOCK.default_state(),
        );
        for _ in 0..10 {
            game.tick();
        }
        assert_eq!(level(&game), Some(after), "{facing}");
        assert_eq!(inside(&mut game, at), [(0, Item::PUMPKIN_PIE, left)]);
        assert!(game.items().is_empty(), "{facing}");
    }
}

#[test]
fn a_hopper_takes_what_lies_in_its_bowl_but_not_through_a_composter() {
    // What covers the hopper, how high from its top the item lies, how many go in.
    for (block, height, taken) in [
        (composter(6), 0.2, 0),
        (composter(6), -0.3, 1),
        (Block::AIR.default_state(), 0.2, 1),
        (Block::CHEST.default_state(), -0.3, 1),
        (Block::STONE.default_state(), -0.3, 1),
    ] {
        let (mut game, _) = beside("minecraft:stone", 0);
        set(&mut game, AT, block);
        let below = [2, Y - 1, 2];
        hopper(&mut game, below, "down");
        let lying = [2.5, f64::from(Y) + height, 2.5];
        let mut item = game.new_item(lying, Stack::plain(Item::STONE, 1));
        item.velocity = [0.0; 3];
        game.add_item(item);
        game.tick();
        let held: i32 = inside(&mut game, below).iter().map(|held| held.2).sum();
        assert_eq!(held, taken, "{block:?} {height}");
        assert_eq!(game.items().len(), 1 - taken as usize);
    }
}
