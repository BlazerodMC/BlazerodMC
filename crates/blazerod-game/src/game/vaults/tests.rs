use std::sync::Arc;

use blazerod_data::packets::play::clientbound as ids;
use blazerod_data::{Block, Item, SoundEvent, properties};
use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::serverbound::Direction as Face;
use blazerod_protocol::{BlockPos, Encode};
use blazerod_world::save::GameType;

use super::*;
use crate::collision::BlockView;
use crate::game::Out;
use crate::game::movement::tests::{FLOOR, packets, world};
use crate::loaded_chunks::{LoadedChunk, chunk_of};

const AT: [i32; 3] = [2, FLOOR as i32, 0];
/// A table which always gives one dirt.
const DIRT: &str = "minecraft:blocks/dirt";

/// A vault at [`AT`], and a player two blocks west of it.
fn vault(mode: GameType) -> (Game, i32) {
    let (mut game, id) = world(mode, &[]);
    let state = Block::VAULT.default_state();
    assert!(game.chunks.change_block(AT, state, UPDATE_ALL));
    stand(&mut game, id, [0.5, FLOOR, 0.5]);
    (game, id)
}

fn stand(game: &mut Game, id: i32, at: [f64; 3]) {
    game.players.get_mut(&id).unwrap().player.position = at;
}

fn hand(game: &mut Game, id: i32, slot: usize, item: Item, count: i32) {
    let player = &mut game.players.get_mut(&id).unwrap().player;
    player.inventory_mut().slots[slot] = Slot::Stack(Stack::plain(item, count));
}

fn held(game: &Game, id: i32, slot: usize) -> i32 {
    match &game.players[&id].player.inventory().slots[slot] {
        Slot::Stack(stack) => stack.count,
        _ => 0,
    }
}

fn text(value: &str) -> Tag {
    Tag::String(value.into())
}

fn item(name: &str, count: i32) -> Tag {
    let mut item = Compound::new();
    item.insert("id", text(name));
    item.insert("count", Tag::Int(count));
    Tag::Compound(item)
}

/// Writes `config` in the entry of the vault.
fn configure(game: &mut Game, fields: &[(&str, Tag)]) {
    let mut config = Compound::new();
    for (key, value) in fields {
        config.insert(*key, value.clone());
    }
    game.chunks.write_worker(AT, false, |entry| {
        entry.insert("config", Tag::Compound(config));
    });
}

/// A key of `count` sticks, which gives a dirt.
fn sticks(game: &mut Game, count: i32) {
    configure(
        game,
        &[
            ("loot_table", text(DIRT)),
            ("key_item", item("minecraft:stick", count)),
        ],
    );
}

fn state(game: &Game) -> VaultState {
    phase(game.chunks.block_state(AT[0], AT[1], AT[2]).unwrap())
}

fn data(game: &Game) -> Data {
    Data::read(game.chunks.worker_entry(AT).unwrap())
}

fn ticks(game: &mut Game, count: usize) {
    for _ in 0..count {
        game.tick();
    }
}

fn use_key(game: &mut Game, id: i32) -> bool {
    let [x, y, z] = AT;
    let click = Click {
        pos: BlockPos { x, y, z },
        face: Face::West,
        cursor: [0.0, 0.5, 0.5],
        offhand: false,
    };
    game.use_vault(id, click)
}

/// Numbers with their data, and sounds with their pitch.
type Told = (Vec<(i32, i32)>, Vec<(i32, f32)>);

/// The level events told with their data, and the sounds with their pitch.
fn told(game: &mut Game, id: i32) -> Told {
    let kind = u8::try_from(ids::LEVEL_EVENT).unwrap();
    let (mut events, mut sounds) = (Vec::new(), Vec::new());
    for out in game.take_out(id) {
        let Out::Packet(body) = out else {
            continue;
        };
        if body[0] == kind {
            let number = i32::from_be_bytes(body[1..5].try_into().unwrap());
            let data = i32::from_be_bytes(body[13..17].try_into().unwrap());
            let mut at = Vec::new();
            let [x, y, z] = AT;
            BlockPos { x, y, z }.encode(&mut at).unwrap();
            assert_eq!(body[5..13], at);
            events.push((number, data));
        } else if let Clientbound::Sound(sound) = Clientbound::decode(body.to_vec().leak()).unwrap()
        {
            assert_eq!(sound.source.0, BLOCKS_SOURCE);
            sounds.push((sound.sound.registered().unwrap(), sound.pitch));
        }
    }
    (events, sounds)
}

/// An awake vault whose key is `count` sticks, with twice as many in hand.
fn awake(mode: GameType, count: i32) -> (Game, i32) {
    let (mut game, id) = vault(mode);
    sticks(&mut game, count);
    ticks(&mut game, 1);
    assert_eq!(state(&game), VaultState::Active);
    hand(&mut game, id, 0, Item::STICK, 2 * count);
    game.take_out(id);
    (game, id)
}

fn show_all(game: &mut Game, id: i32) -> usize {
    game.send_block_changes();
    let data = |packet: &Clientbound| matches!(packet, Clientbound::BlockEntityData(_));
    packets(game, id).iter().filter(|p| data(p)).count()
}

#[test]
fn it_wakes_for_a_player_close_by_and_sleeps_once_they_are_far() {
    let (mut game, id) = vault(GameType::Survival);
    game.send_block_changes();
    game.take_out(id);
    ticks(&mut game, 1);
    assert_eq!(state(&game), VaultState::Active);
    assert_eq!(data(&game).connected, [game.players[&id].uuid]);
    // Something is shown in its glass.
    assert!(data(&game).shown.is_some());
    assert_eq!(told(&mut game, id).0, [(ACTIVATED, 0)]);
    assert_eq!(show_all(&mut game, id), 1);
    // Past the range it wakes for, within the one it stays awake for.
    stand(&mut game, id, [-1.5, FLOOR, 0.5]);
    ticks(&mut game, 40);
    assert_eq!(state(&game), VaultState::Active);
    stand(&mut game, id, [-3.5, FLOOR, 0.5]);
    game.take_out(id);
    ticks(&mut game, 20);
    assert_eq!(state(&game), VaultState::Inactive);
    assert_eq!(data(&game).shown, None);
    assert_eq!(data(&game).connected, []);
    assert!(told(&mut game, id).0.contains(&(DEACTIVATED, 0)));
    // Four blocks off does not wake it, nor does a height of as much.
    stand(&mut game, id, [-2.0, FLOOR, 0.5]);
    ticks(&mut game, 40);
    assert_eq!(state(&game), VaultState::Inactive);
    stand(&mut game, id, [2.5, FLOOR + 4.0, 0.5]);
    ticks(&mut game, 20);
    assert_eq!(state(&game), VaultState::Inactive);
    stand(&mut game, id, [2.5, FLOOR, 3.5]);
    ticks(&mut game, 20);
    assert_eq!(state(&game), VaultState::Active);
}

#[test]
fn it_looks_for_players_once_a_second_and_not_for_spectators() {
    let (mut game, id) = vault(GameType::Creative);
    stand(&mut game, id, [20.5, FLOOR, 0.5]);
    ticks(&mut game, 1);
    stand(&mut game, id, [0.5, FLOOR, 0.5]);
    ticks(&mut game, 19);
    assert_eq!(state(&game), VaultState::Inactive);
    ticks(&mut game, 1);
    assert_eq!(state(&game), VaultState::Active);
    let (mut game, _) = vault(GameType::Spectator);
    ticks(&mut game, 1);
    assert_eq!(state(&game), VaultState::Inactive);
}

#[test]
fn a_key_opens_it_and_the_reward_comes_out_stack_by_stack() {
    let (mut game, id) = awake(GameType::Survival, 2);
    ticks(&mut game, 1);
    assert!(use_key(&mut game, id));
    assert_eq!(held(&game, id, 0), 2);
    assert_eq!(state(&game), VaultState::Unlocking);
    let uuid = game.players[&id].uuid;
    assert!(data(&game).has_rewarded(uuid));
    assert_eq!(data(&game).connected, []);
    assert_eq!(data(&game).shown.unwrap().kind.item, Item::DIRT);
    let insert = i32::from(SoundEvent::BLOCK_VAULT_INSERT_ITEM.id());
    assert_eq!(told(&mut game, id).1, [(insert, 1.0)]);
    // A second stack, for the order and the pitch.
    game.chunks.write_worker(AT, false, |entry| {
        let mut data = Data::read(entry);
        data.eject.insert(0, Stack::plain(Item::APPLE, 3));
        data.ejections = 2;
        data.write(entry);
    });
    ticks(&mut game, 13);
    assert_eq!(state(&game), VaultState::Unlocking);
    ticks(&mut game, 1);
    assert_eq!(state(&game), VaultState::Ejecting);
    let open = i32::from(SoundEvent::BLOCK_VAULT_OPEN_SHUTTER.id());
    assert_eq!(told(&mut game, id).1, [(open, 1.0)]);
    ticks(&mut game, 19);
    assert!(game.items().is_empty());
    ticks(&mut game, 1);
    let out = i32::from(SoundEvent::BLOCK_VAULT_EJECT_ITEM.id());
    let (events, sounds) = told(&mut game, id);
    assert_eq!(events, [(EJECTED, 0)]);
    assert_eq!(sounds, [(out, 0.8)]);
    let first = game.items().iter().next().unwrap();
    assert_eq!(first.stack.kind.item, Item::DIRT);
    assert!(first.body.velocity[1] > 0.1);
    assert_eq!(data(&game).shown.unwrap().kind.item, Item::APPLE);
    ticks(&mut game, 20);
    assert_eq!(told(&mut game, id).1, [(out, 1.2)]);
    assert_eq!(game.items().len(), 2);
    assert_eq!(data(&game).shown, None);
    ticks(&mut game, 20);
    // Nobody is left whom it has not rewarded.
    assert_eq!(state(&game), VaultState::Inactive);
    let close = i32::from(SoundEvent::BLOCK_VAULT_CLOSE_SHUTTER.id());
    let (events, sounds) = told(&mut game, id);
    assert_eq!(events, [(DEACTIVATED, 0)]);
    assert_eq!(sounds, [(close, 1.0)]);
    assert_eq!(data(&game).ejections, 0);
}

#[test]
fn what_is_not_the_key_is_refused_with_a_sound_now_and_then() {
    let (mut game, id) = awake(GameType::Survival, 2);
    let fail = i32::from(SoundEvent::BLOCK_VAULT_INSERT_ITEM_FAIL.id());
    for (what, count) in [(Item::APPLE, 2), (Item::STICK, 1)] {
        hand(&mut game, id, 0, what, count);
        ticks(&mut game, 15);
        game.take_out(id);
        assert!(use_key(&mut game, id));
        assert_eq!(told(&mut game, id).1, [(fail, 1.0)]);
        ticks(&mut game, 14);
        assert!(use_key(&mut game, id));
        assert_eq!(told(&mut game, id).1, []);
        ticks(&mut game, 1);
        assert!(use_key(&mut game, id));
        assert_eq!(told(&mut game, id).1, [(fail, 1.0)]);
        assert_eq!(held(&game, id, 0), count);
        assert_eq!(state(&game), VaultState::Active);
    }
}

#[test]
fn a_player_is_rewarded_once_and_a_creative_one_keeps_the_key() {
    let (mut game, id) = awake(GameType::Creative, 1);
    ticks(&mut game, 1);
    assert!(use_key(&mut game, id));
    assert_eq!(held(&game, id, 0), 2);
    ticks(&mut game, 60);
    assert_eq!(state(&game), VaultState::Inactive);
    assert_eq!(game.items().len(), 1);
    // Asleep, it takes no click.
    assert!(!use_key(&mut game, id));
    let state = Block::VAULT.default_state();
    let active = state.set(properties::VAULT_STATE, VaultState::Active);
    game.chunks.change_block(AT, active.unwrap(), UPDATE_ALL);
    ticks(&mut game, 1);
    game.take_out(id);
    game.chunks.change_block(AT, active.unwrap(), UPDATE_ALL);
    assert!(use_key(&mut game, id));
    let again = i32::from(SoundEvent::BLOCK_VAULT_REJECT_REWARDED_PLAYER.id());
    assert_eq!(told(&mut game, id).1, [(again, 1.0)]);
}

#[test]
fn an_empty_hand_sneaking_and_a_spectator_pass_it_by() {
    let (mut game, id) = awake(GameType::Survival, 1);
    let player = &mut game.players.get_mut(&id).unwrap().player;
    player.inventory_mut().slots[0] = Slot::Empty;
    assert!(!use_key(&mut game, id));
    hand(&mut game, id, 0, Item::STICK, 1);
    let playing = game.players.get_mut(&id).unwrap();
    playing.body.data.set_flag(SHIFT, true);
    assert!(!use_key(&mut game, id));
    let playing = game.players.get_mut(&id).unwrap();
    playing.body.data.set_flag(SHIFT, false);
    playing.player.game_mode = GameType::Spectator;
    assert!(!use_key(&mut game, id));
    assert_eq!(state(&game), VaultState::Active);
}

#[test]
fn an_ominous_vault_says_so_and_one_without_a_key_shows_nothing() {
    let (mut game, id) = vault(GameType::Survival);
    let state = Block::VAULT.default_state();
    let ominous = state.set(properties::OMINOUS, true).unwrap();
    game.chunks.change_block(AT, ominous, UPDATE_ALL);
    // A config without a key has none.
    configure(&mut game, &[]);
    game.take_out(id);
    ticks(&mut game, 1);
    assert_eq!(told(&mut game, id).0, [(ACTIVATED, 1)]);
    assert_eq!(data(&game).shown, None);
    hand(&mut game, id, 0, Item::TRIAL_KEY, 1);
    assert!(use_key(&mut game, id));
    assert_eq!(held(&game, id, 0), 1);
    assert_eq!(self::state(&game), VaultState::Active);
}

#[test]
fn what_is_shown_changes_each_second_from_the_table_to_display() {
    let (mut game, id) = awake(GameType::Survival, 1);
    let key = item("minecraft:stick", 1);
    configure(
        &mut game,
        &[
            ("key_item", key),
            (
                "override_loot_table_to_display",
                text("minecraft:blocks/sand"),
            ),
        ],
    );
    while game.time % SHOWN != SHOWN - 1 {
        ticks(&mut game, 1);
    }
    game.send_block_changes();
    game.take_out(id);
    ticks(&mut game, 1);
    assert_eq!(data(&game).shown.unwrap().kind.item, Item::SAND);
    assert_eq!(show_all(&mut game, id), 1);
    // The same again is not told again.
    ticks(&mut game, 20);
    assert_eq!(show_all(&mut game, id), 0);
}

#[test]
fn every_reward_of_vanilla_can_be_drawn() {
    let (mut game, id) = vault(GameType::Survival);
    for name in ["reward", "reward_ominous"] {
        let name = format!("minecraft:chests/trial_chambers/{name}");
        for _ in 0..300 {
            assert!(!game.reward(AT, &name, Some(id), false).is_empty());
        }
    }
}

#[test]
fn a_vault_works_again_once_its_chunk_is_back() {
    let (mut game, id) = awake(GameType::Survival, 1);
    ticks(&mut game, 1);
    assert!(use_key(&mut game, id));
    let at = chunk_of(AT);
    let chunk = game.chunks.get(at).unwrap();
    let (saved, light) = (chunk.saved().unwrap().clone(), chunk.light.clone());
    game.chunks.want(at, false);
    assert_eq!(game.chunks.workers().count(), 0);
    game.chunks.want(at, true);
    game.chunk_loaded(at, Ok(Arc::new(LoadedChunk::stored(saved, light))));
    assert_eq!(game.chunks.workers().count(), 1);
    ticks(&mut game, 14);
    assert_eq!(state(&game), VaultState::Ejecting);
    // Another block in its place, and it is held no more.
    let stone = Block::STONE.default_state();
    game.chunks.change_block(AT, stone, UPDATE_ALL);
    assert_eq!(game.chunks.workers().count(), 0);
}
