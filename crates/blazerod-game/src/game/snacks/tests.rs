use blazerod_data::{Block, BlockState, Item, SoundEvent, properties};
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::serverbound::Direction as Face;
use blazerod_world::save::GameType;

use crate::collision::BlockView;
use crate::game::movement::tests::{FLOOR, arrive, packets};
use crate::game::place::tests::{builder, click, click_face, give};
use crate::game::{Game, SHIFT};
use crate::inventory::{OFFHAND, Slot, Stack};
use crate::world_change::UPDATE_ALL;

const Y: i32 = FLOOR as i32;
const AT: [i32; 3] = [2, Y, 2];

fn set(game: &mut Game, state: BlockState) {
    game.chunks.change_block(AT, state, UPDATE_ALL);
}

fn there(game: &Game) -> BlockState {
    game.chunks.block_state(AT[0], AT[1], AT[2]).unwrap()
}

fn cake(bites: u8) -> BlockState {
    let whole = Block::CAKE.default_state();
    whole.set(properties::BITES, bites).unwrap()
}

/// A hungry player with 3 of `item` beside `state`.
fn beside(item: &str, state: BlockState) -> (Game, i32) {
    let (mut game, id) = builder(GameType::Survival, item, &[]);
    set(&mut game, state);
    let player = &mut game.players.get_mut(&id).unwrap().player;
    (player.food, player.saturation) = (10, 0.0);
    packets(&mut game, id);
    (game, id)
}

fn empty_hand(game: &mut Game, id: i32) {
    let player = &game.players[&id].player;
    let mut inventory = player.inventory();
    inventory.slots[usize::from(player.selected_slot)] = Slot::Empty;
    *game.players.get_mut(&id).unwrap().player.inventory_mut() = inventory;
}

fn held(game: &Game, id: i32, slot: usize) -> Vec<(Item, i32)> {
    match &game.players[&id].player.inventory().slots[slot] {
        Slot::Stack(stack) => vec![(stack.kind.item, stack.count)],
        _ => Vec::new(),
    }
}

fn hand(game: &Game, id: i32) -> Vec<(Item, i32)> {
    held(game, id, game.players[&id].player.selected_slot.into())
}

/// The sounds heard, with their pitches.
fn sounds(game: &mut Game, id: i32) -> Vec<(i32, f32)> {
    let sound = |packet| match packet {
        Clientbound::Sound(sound) => Some((sound.sound.registered()?, sound.pitch)),
        _ => None,
    };
    packets(game, id).into_iter().filter_map(sound).collect()
}

fn lying(game: &Game) -> Vec<(Item, i32)> {
    let items = game.items().iter();
    items.map(|i| (i.stack.kind.item, i.stack.count)).collect()
}

fn food(game: &Game, id: i32) -> (i32, f32) {
    let player = &game.players[&id].player;
    (player.food, player.saturation)
}

fn sneak(game: &mut Game, id: i32) {
    let playing = game.players.get_mut(&id).unwrap();
    playing.body.data.set_flag(SHIFT, true);
}

#[test]
fn a_cake_feeds_the_hungry_seven_slices() {
    // A block in hand does not keep the cake from being eaten.
    let (mut game, id) = beside("minecraft:stone", cake(0));
    for bite in 1..=6 {
        game.players.get_mut(&id).unwrap().player.food = 10;
        click(&mut game, id, AT, false);
        assert_eq!(there(&game), cake(bite));
    }
    assert_eq!(food(&game, id).0, 12);
    click(&mut game, id, AT, false);
    assert_eq!(there(&game).block(), Block::AIR);
    assert_eq!(hand(&game, id), [(Item::STONE, 3)]);
    assert!(lying(&game).is_empty());
}

#[test]
fn a_slice_gives_two_of_food_and_four_tenths_of_saturation() {
    let (mut game, id) = beside("minecraft:stick", cake(2));
    game.players.get_mut(&id).unwrap().player.food = 19;
    click(&mut game, id, AT, false);
    assert_eq!(food(&game, id), (20, 0.4));
    assert_eq!(there(&game), cake(3));
}

#[test]
fn who_is_full_or_sneaks_or_gives_the_other_hand_eats_nothing() {
    let (mut game, id) = beside("minecraft:stick", cake(0));
    game.players.get_mut(&id).unwrap().player.food = 20;
    click(&mut game, id, AT, false);
    assert_eq!(there(&game), cake(0));
    // The invulnerable eat all the same.
    let abilities = |game: &mut Game, on| {
        game.players
            .get_mut(&id)
            .unwrap()
            .player
            .abilities
            .invulnerable = on;
    };
    abilities(&mut game, true);
    click(&mut game, id, AT, false);
    assert_eq!(there(&game), cake(1));
    abilities(&mut game, false);
    game.players.get_mut(&id).unwrap().player.food = 10;
    click(&mut game, id, AT, true);
    sneak(&mut game, id);
    click(&mut game, id, AT, false);
    assert_eq!(there(&game), cake(1));
}

#[test]
fn who_sneaks_with_a_candle_places_it_beside_the_cake() {
    let (mut game, id) = beside("minecraft:candle", cake(0));
    sneak(&mut game, id);
    click(&mut game, id, AT, false);
    assert_eq!(there(&game), cake(0));
}

#[test]
fn an_empty_hand_eats_a_cake_with_a_dark_candle() {
    let (mut game, id) = beside("minecraft:stick", Block::CANDLE_CAKE.default_state());
    empty_hand(&mut game, id);
    click(&mut game, id, AT, false);
    assert_eq!(there(&game), cake(1));
}

#[test]
fn who_is_full_places_a_block_against_the_cake() {
    let (mut game, id) = beside("minecraft:stone", cake(0));
    game.players.get_mut(&id).unwrap().player.food = 20;
    click_face(&mut game, id, AT, Face::North);
    assert_eq!(hand(&game, id), [(Item::STONE, 2)]);
}

#[test]
fn a_candle_of_either_hand_goes_on_a_whole_cake() {
    for (candle, expected) in [
        ("minecraft:candle", Block::CANDLE_CAKE),
        ("minecraft:red_candle", Block::RED_CANDLE_CAKE),
    ] {
        let (mut game, id) = beside(candle, cake(0));
        game.players.get_mut(&id).unwrap().player.food = 20;
        click(&mut game, id, AT, false);
        assert_eq!(there(&game), expected.default_state());
        assert_eq!(hand(&game, id)[0].1, 2);
        let added = i32::from(SoundEvent::BLOCK_CAKE_ADD_CANDLE.id());
        assert_eq!(sounds(&mut game, id), [(added, 1.0)]);
    }
    let (mut game, id) = beside("minecraft:stick", cake(0));
    empty_hand(&mut game, id);
    game.players.get_mut(&id).unwrap().player.food = 20;
    give(&mut game, id, 40, "minecraft:candle", 2, Vec::new());
    click(&mut game, id, AT, true);
    assert_eq!(there(&game).block(), Block::CANDLE_CAKE);
    assert_eq!(held(&game, id, OFFHAND), [(Item::CANDLE, 1)]);
}

#[test]
fn a_bitten_cake_takes_no_candle_and_a_creative_player_keeps_it() {
    let (mut game, id) = beside("minecraft:candle", cake(1));
    game.players.get_mut(&id).unwrap().player.food = 20;
    click_face(&mut game, id, AT, Face::North);
    assert_eq!(there(&game), cake(1));
    let (mut game, id) = beside("minecraft:candle", cake(0));
    let abilities = &mut game.players.get_mut(&id).unwrap().player.abilities;
    abilities.instabuild = true;
    click(&mut game, id, AT, false);
    assert_eq!(there(&game).block(), Block::CANDLE_CAKE);
    assert_eq!(hand(&game, id), [(Item::CANDLE, 3)]);
}

#[test]
fn a_cake_with_a_candle_is_eaten_and_gives_the_candle_back() {
    let (mut game, id) = beside("minecraft:stick", Block::RED_CANDLE_CAKE.default_state());
    click(&mut game, id, AT, false);
    assert_eq!(there(&game), cake(1));
    assert_eq!(food(&game, id), (12, 0.4));
    assert_eq!(lying(&game), [(Item::RED_CANDLE, 1)]);
}

#[test]
fn an_empty_hand_puts_a_lit_cake_candle_out_and_eats_below_it() {
    let lit = Block::CANDLE_CAKE.default_state();
    let lit = lit.set(properties::LIT, true).unwrap();
    let (mut game, id) = beside("minecraft:stick", lit);
    empty_hand(&mut game, id);
    // The top half: the click of the helper.
    click(&mut game, id, AT, false);
    assert_eq!(there(&game), Block::CANDLE_CAKE.default_state());
    assert_eq!(food(&game, id).0, 10);
    set(&mut game, lit);
    click_face(&mut game, id, AT, Face::North);
    assert_eq!(there(&game), cake(1));
}

#[test]
fn a_lighter_lights_a_cake_candle_and_nothing_is_eaten() {
    let dark = Block::CANDLE_CAKE.default_state();
    let (mut game, id) = beside("minecraft:flint_and_steel", dark);
    click(&mut game, id, AT, false);
    assert_eq!(there(&game).get(properties::LIT), Some(true));
    assert_eq!(food(&game, id).0, 10);
}

#[test]
fn a_bush_gives_its_berries_and_goes_back_to_age_one() {
    let bush = |age: u8| {
        let state = Block::SWEET_BERRY_BUSH.default_state();
        state.set(properties::AGE, age).unwrap()
    };
    for (age, least, most) in [(2, 1, 2), (3, 2, 3)] {
        let (mut game, id) = beside("minecraft:stick", bush(age));
        click(&mut game, id, AT, false);
        assert_eq!(there(&game), bush(1), "{age}");
        let stacks = lying(&game);
        assert!(stacks.iter().all(|stack| stack.0 == Item::SWEET_BERRIES));
        let all: i32 = stacks.iter().map(|stack| stack.1).sum();
        assert!((least..=most).contains(&all), "{age} {stacks:?}");
        let picked = i32::from(SoundEvent::BLOCK_SWEET_BERRY_BUSH_PICK_BERRIES.id());
        let heard = sounds(&mut game, id);
        assert_eq!(heard.len(), 1);
        assert_eq!(heard[0].0, picked);
        assert!((0.8..1.2).contains(&heard[0].1), "{heard:?}");
    }
    // Young bushes keep theirs, and bone meal grows one which is not ripe.
    for (item, age, after) in [
        ("minecraft:stick", 1, 1),
        ("minecraft:bone_meal", 2, 3),
        ("minecraft:bone_meal", 3, 1),
    ] {
        let (mut game, id) = beside(item, bush(age));
        click(&mut game, id, AT, false);
        assert_eq!(there(&game), bush(after), "{item} {age}");
        // Nothing comes off but from the ripe one, or berries would have no end.
        assert_eq!(lying(&game).is_empty(), age < 3, "{item} {age}");
    }
}

#[test]
fn cave_vines_give_one_glow_berry_where_they_have_any() {
    for block in [Block::CAVE_VINES, Block::CAVE_VINES_PLANT] {
        let bare = block.default_state();
        let lit = bare.set(properties::BERRIES, true).unwrap();
        let (mut game, id) = beside("minecraft:stick", lit);
        // Held up by nothing: looked at before any update reaches it.
        click(&mut game, id, AT, false);
        assert_eq!(there(&game), bare);
        assert_eq!(lying(&game), [(Item::GLOW_BERRIES, 1)]);
        let picked = i32::from(SoundEvent::BLOCK_CAVE_VINES_PICK_BERRIES.id());
        assert_eq!(sounds(&mut game, id)[0].0, picked);
        // Bare now: nothing comes off, and nothing is heard of picking.
        click(&mut game, id, AT, false);
        assert_eq!(lying(&game), [(Item::GLOW_BERRIES, 1)]);
        assert!(sounds(&mut game, id).iter().all(|sound| sound.0 != picked));
    }
}

#[test]
fn a_spectator_picks_and_eats_nothing() {
    let (mut game, id) = beside("minecraft:stick", cake(0));
    game.players.get_mut(&id).unwrap().player.game_mode = GameType::Spectator;
    click(&mut game, id, AT, false);
    assert_eq!(there(&game), cake(0));
}

#[test]
fn powder_snow_is_placed_from_its_bucket_which_stays_in_the_hand() {
    for (creative, kept) in [(false, Item::BUCKET), (true, Item::POWDER_SNOW_BUCKET)] {
        let (mut game, id) = builder(GameType::Survival, "minecraft:stick", &[]);
        let slot = usize::from(game.players[&id].player.selected_slot);
        let player = &mut game.players.get_mut(&id).unwrap().player;
        player.abilities.instabuild = creative;
        let mut inventory = player.inventory();
        inventory.slots[slot] = Slot::Stack(Stack::plain(Item::POWDER_SNOW_BUCKET, 1));
        *player.inventory_mut() = inventory;
        let other = arrive(&mut game, GameType::Survival, 2);
        game.tick();
        packets(&mut game, id);
        packets(&mut game, other);
        click(&mut game, id, [AT[0], Y - 1, AT[2]], false);
        assert_eq!(there(&game).block(), Block::POWDER_SNOW);
        assert_eq!(hand(&game, id), [(kept, 1)]);
        // Placed by this player, who hears it from their own client.
        assert!(sounds(&mut game, id).is_empty());
        let poured = i32::from(SoundEvent::ITEM_BUCKET_EMPTY_POWDER_SNOW.id());
        assert_eq!(sounds(&mut game, other), [(poured, 0.8)]);
    }
}

#[test]
fn a_cake_with_or_without_a_candle_goes_with_its_ground() {
    for (cake, left) in [
        (cake(0), Vec::new()),
        (Block::CANDLE_CAKE.default_state(), vec![(Item::CANDLE, 1)]),
    ] {
        let (mut game, _) = beside("minecraft:stick", cake);
        let under = [AT[0], AT[1] - 1, AT[2]];
        let air = Block::AIR.default_state();
        game.chunks.change_block(under, air, UPDATE_ALL);
        game.tick();
        assert_eq!(there(&game).block(), Block::AIR, "{cake:?}");
        assert_eq!(lying(&game), left, "{cake:?}");
    }
}

#[test]
fn what_is_picked_off_obeys_block_drops() {
    let bush = Block::SWEET_BERRY_BUSH.default_state();
    let bush = bush.set(properties::AGE, 3).unwrap();
    let vines = Block::CAVE_VINES.default_state();
    let vines = vines.set(properties::BERRIES, true).unwrap();
    for state in [bush, vines] {
        let (mut game, id) = beside("minecraft:stick", state);
        game.set_block_drops(false);
        click(&mut game, id, AT, false);
        assert_ne!(there(&game), state);
        assert!(lying(&game).is_empty(), "{state:?}");
    }
}
