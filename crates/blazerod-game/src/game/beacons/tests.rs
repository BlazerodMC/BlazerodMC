use blazerod_data::{Block, MobEffect};
use blazerod_nbt::{Compound, Tag, snbt};
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::serverbound::ContainerInput::{self, Pickup, QuickMove};
use blazerod_world::save::GameType;

use crate::game::movement::tests::{packets, world};
use crate::game::window::tests::{use_block, window};
use crate::game::{Game, Input};
use crate::inventory::{Inventory, Slot, Stack};
use crate::world_change::UPDATE_ALL;

/// The beacon stands on the stone of the flat world of the tests, one above.
const AT: [i32; 3] = [2, -59, 0];
/// Long enough for the beam to be followed and the pyramid to be looked at.
const SETTLED: u32 = 170;

fn set(game: &mut Game, pos: [i32; 3], block: Block) {
    game.chunks
        .change_block(pos, block.default_state(), UPDATE_ALL);
}

fn run(game: &mut Game, ticks: u32) {
    for _ in 0..ticks {
        game.tick();
    }
}

/// The square layers of iron blocks under the beacon.
fn pyramid(game: &mut Game, levels: i32) {
    for step in 1..=levels {
        for x in -step..=step {
            for z in -step..=step {
                let pos = [AT[0] + x, AT[1] - step, AT[2] + z];
                set(game, pos, Block::IRON_BLOCK);
            }
        }
    }
}

fn beacon(mode: GameType, levels: i32) -> (Game, i32) {
    let (mut game, id) = world(mode, &[]);
    set(&mut game, AT, Block::BEACON);
    pyramid(&mut game, levels);
    game.players.get_mut(&id).unwrap().player.position = [0.5, -59.0, 0.5];
    packets(&mut game, id);
    (game, id)
}

fn chosen(game: &mut Game, primary: MobEffect, secondary: Option<MobEffect>) {
    game.chunks.write_worker(AT, false, |entry| {
        super::keep(entry, Some(primary), secondary);
    });
}

/// The ticks left of `effect` and its amplifier.
fn has(game: &Game, id: i32, effect: MobEffect) -> Option<(i32, u8, bool)> {
    let found = game.players[&id].player.effects.get(effect);
    found.map(|found| (found.duration, found.amplifier, found.ambient))
}

fn levels(game: &Game) -> i32 {
    game.beacon(AT).levels
}

#[test]
fn the_levels_are_the_whole_layers_under_it() {
    for built in [0, 1, 4] {
        let (mut game, _) = beacon(GameType::Survival, built);
        run(&mut game, SETTLED);
        assert_eq!(levels(&game), built);
        let entry = game.chunks.worker_entry(AT).unwrap();
        assert_eq!(
            entry.get("Levels").cloned().unwrap_or(Tag::Int(0)),
            Tag::Int(built)
        );
    }
    let (mut game, _) = beacon(GameType::Survival, 2);
    run(&mut game, SETTLED);
    set(&mut game, [AT[0] + 1, AT[1] - 1, AT[2] + 1], Block::STONE);
    run(&mut game, 90);
    assert_eq!(levels(&game), 0);
}

#[test]
fn it_gives_its_power_as_far_as_its_levels_say() {
    let (mut game, id) = beacon(GameType::Survival, 1);
    chosen(&mut game, MobEffect::SPEED, None);
    run(&mut game, SETTLED);
    let (ticks, amplifier, ambient) = has(&game, id, MobEffect::SPEED).expect("speed");
    assert!(ticks > 130 && ticks <= 220);
    assert_eq!((amplifier, ambient), (0, true));
    // Twenty blocks around the block, and its own.
    for (x, near) in [(22.9, true), (23.5, false)] {
        let (mut game, id) = beacon(GameType::Survival, 1);
        chosen(&mut game, MobEffect::SPEED, None);
        game.players.get_mut(&id).unwrap().player.position = [x + 0.3, -59.0, 0.5];
        run(&mut game, SETTLED);
        assert_eq!(has(&game, id, MobEffect::SPEED).is_some(), near, "{x}");
    }
    let (mut game, id) = beacon(GameType::Spectator, 1);
    chosen(&mut game, MobEffect::SPEED, None);
    run(&mut game, SETTLED);
    assert_eq!(has(&game, id, MobEffect::SPEED), None);
}

#[test]
fn four_levels_double_the_power_or_add_regeneration() {
    let (mut game, id) = beacon(GameType::Survival, 4);
    chosen(&mut game, MobEffect::STRENGTH, Some(MobEffect::STRENGTH));
    run(&mut game, SETTLED);
    assert_eq!(has(&game, id, MobEffect::STRENGTH).map(|e| e.1), Some(1));
    let (mut game, id) = beacon(GameType::Survival, 4);
    chosen(&mut game, MobEffect::SPEED, Some(MobEffect::REGENERATION));
    run(&mut game, SETTLED);
    assert_eq!(has(&game, id, MobEffect::SPEED).map(|e| e.1), Some(0));
    assert!(has(&game, id, MobEffect::REGENERATION).is_some());
}

#[test]
fn what_is_opaque_over_it_stops_the_beam_and_glass_does_not() {
    for (over, lit) in [
        (Block::STONE, false),
        (Block::TINTED_GLASS, false),
        (Block::RED_STAINED_GLASS, true),
        (Block::BEDROCK, true),
    ] {
        let (mut game, id) = beacon(GameType::Survival, 1);
        set(&mut game, [AT[0], AT[1] + 25, AT[2]], over);
        chosen(&mut game, MobEffect::SPEED, None);
        run(&mut game, SETTLED);
        assert_eq!(has(&game, id, MobEffect::SPEED).is_some(), lit, "{over:?}");
    }
}

/// The level sounds heard since the last call.
fn sounds(game: &mut Game, id: i32) -> usize {
    let sent = packets(game, id).into_iter();
    sent.filter(|packet| matches!(packet, Clientbound::Sound(_)))
        .count()
}

#[test]
fn it_is_heard_as_it_starts_and_as_it_goes() {
    let (mut game, id) = beacon(GameType::Survival, 1);
    run(&mut game, SETTLED);
    // It becomes active, and is heard at each look at the pyramid.
    let active = i32::from(blazerod_data::SoundEvent::BLOCK_BEACON_ACTIVATE.id());
    let sent = packets(&mut game, id);
    let activated = sent.iter().filter(
        |packet| matches!(packet, Clientbound::Sound(s) if s.sound.registered() == Some(active)),
    );
    assert_eq!(activated.count(), 1);
    set(&mut game, AT, Block::AIR);
    run(&mut game, 2);
    assert_eq!(sounds(&mut game, id), 1);
    assert_eq!(levels(&game), 0);
}

fn click(game: &mut Game, id: i32, slot: i16, input: ContainerInput) {
    let container = window(game, id);
    let input = Input::Click {
        container,
        slot,
        button: 0,
        input,
        seen: Default::default(),
    };
    game.input(id, input).unwrap();
}

fn stack(text: &str) -> Slot {
    let units: Vec<u16> = text.encode_utf16().collect();
    let (tag, _) = snbt::parse_argument(&units, 0).unwrap();
    crate::inventory::read_slot(&tag)
}

/// The menu slot of the first place of the hotbar.
const HOTBAR: i16 = 28;

/// The beacon open, `held` in the first place of the hotbar.
fn open(levels: i32, held: &str) -> (Game, i32) {
    let (mut game, id) = beacon(GameType::Survival, levels);
    run(&mut game, SETTLED);
    let player = &mut game.players.get_mut(&id).unwrap().player;
    *player.inventory_mut() = Inventory::read(&Compound::new());
    let selected = usize::from(player.selected_slot);
    player.inventory_mut().slots[selected] = stack(held);
    packets(&mut game, id);
    use_block(&mut game, id, AT, false);
    (game, id)
}

fn menu(game: &Game, id: i32, slot: usize) -> i32 {
    let inventory = game.players[&id].player.inventory();
    match &inventory.slots[inventory.slot_at(slot).unwrap()] {
        Slot::Stack(Stack { count, .. }) => *count,
        _ => 0,
    }
}

fn set_beacon(game: &mut Game, id: i32, primary: MobEffect, second: Option<MobEffect>) {
    let id_of = |effect: MobEffect| i32::from(effect.id());
    let input = Input::SetBeacon(Some(id_of(primary)), second.map(id_of));
    game.input(id, input).unwrap();
}

#[test]
fn its_window_takes_one_payment_and_shows_its_values() {
    let (mut game, id) = open(2, "{id:\"minecraft:iron_ingot\",count:3}");
    let sent = packets(&mut game, id);
    let menu_id = sent.iter().find_map(|packet| match packet {
        Clientbound::OpenScreen(open) => Some(open.menu.0),
        _ => None,
    });
    assert_eq!(menu_id, Some(10));
    assert_eq!(game.players[&id].player.inventory().menu_len(), 37);
    // A shift click moves no stack of several.
    click(&mut game, id, HOTBAR, QuickMove);
    assert_eq!(menu(&game, id, 0), 0);
    click(&mut game, id, 1, Pickup);
    click(&mut game, id, 0, Pickup);
    assert_eq!(menu(&game, id, 0), 1);
}

/// The values told to the window since the last call, by their place.
fn told(game: &mut Game, id: i32) -> Vec<(i16, i16)> {
    let sent = packets(game, id).into_iter();
    sent.filter_map(|packet| match packet {
        Clientbound::ContainerSetData(data) => Some((data.id, data.value)),
        _ => None,
    })
    .collect()
}

/// What the window is told of `effect`: its id and one, none being 0.
fn shown(effect: MobEffect) -> i16 {
    i16::try_from(effect.id()).unwrap() + 1
}

#[test]
fn its_window_is_told_the_levels_and_the_powers() {
    let (mut game, id) = beacon(GameType::Survival, 2);
    chosen(&mut game, MobEffect::HASTE, None);
    run(&mut game, SETTLED);
    packets(&mut game, id);
    use_block(&mut game, id, AT, false);
    game.tick();
    let opened = told(&mut game, id);
    assert_eq!(opened, [(0, 2), (1, shown(MobEffect::HASTE)), (2, 0)]);
    set(&mut game, [AT[0] + 2, AT[1] - 2, AT[2] + 2], Block::STONE);
    run(&mut game, 90);
    assert_eq!(told(&mut game, id), [(0, 1)]);
}

#[test]
fn the_second_power_is_chosen_in_the_window() {
    for second in [MobEffect::REGENERATION, MobEffect::SPEED] {
        let (mut game, id) = open(4, "{id:\"minecraft:diamond\",count:1}");
        click(&mut game, id, HOTBAR, QuickMove);
        game.tick();
        packets(&mut game, id);
        set_beacon(&mut game, id, MobEffect::SPEED, Some(second));
        let entry = game.chunks.worker_entry(AT).unwrap();
        assert_eq!(super::kept(entry, "secondary_effect"), Some(second));
        game.tick();
        assert!(told(&mut game, id).contains(&(2, shown(second))));
    }
}

#[test]
fn a_choice_without_its_window_is_ignored() {
    let (mut game, id) = beacon(GameType::Survival, 1);
    run(&mut game, SETTLED);
    set_beacon(&mut game, id, MobEffect::SPEED, None);
    assert!(game.take_expelled().is_empty());
    let entry = game.chunks.worker_entry(AT).unwrap();
    assert_eq!(super::kept(entry, "primary_effect"), None);
}

#[test]
fn the_choice_is_paid_saved_and_told() {
    let (mut game, id) = open(2, "{id:\"minecraft:emerald\",count:1}");
    click(&mut game, id, HOTBAR, QuickMove);
    assert_eq!(menu(&game, id, 0), 1);
    packets(&mut game, id);
    set_beacon(&mut game, id, MobEffect::JUMP_BOOST, None);
    assert_eq!(menu(&game, id, 0), 0);
    let entry = game.chunks.worker_entry(AT).unwrap();
    let name = Tag::String("minecraft:jump_boost".into());
    assert_eq!(entry.get("primary_effect"), Some(&name));
    game.tick();
    let told = packets(&mut game, id);
    let value = i16::try_from(MobEffect::JUMP_BOOST.id()).unwrap() + 1;
    let primary = told.iter().any(|packet| {
        matches!(packet, Clientbound::ContainerSetData(data) if data.id == 1 && data.value == value)
    });
    assert!(primary);
    assert!(game.take_expelled().is_empty());
}

#[test]
fn a_choice_the_pyramid_does_not_give_or_unpaid_puts_out() {
    let (mut game, id) = open(1, "{id:\"minecraft:diamond\",count:1}");
    set_beacon(&mut game, id, MobEffect::SPEED, None);
    assert_eq!(game.take_expelled().len(), 1);
    for (primary, second) in [
        (MobEffect::STRENGTH, None),
        (MobEffect::SPEED, Some(MobEffect::SPEED)),
        (MobEffect::POISON, None),
    ] {
        let (mut game, id) = open(1, "{id:\"minecraft:diamond\",count:1}");
        click(&mut game, id, HOTBAR, QuickMove);
        set_beacon(&mut game, id, primary, second);
        assert_eq!(game.take_expelled().len(), 1, "{primary:?} {second:?}");
        assert_eq!(menu(&game, id, 0), 1);
    }
}

#[test]
fn what_is_no_payment_stays_out_and_a_payment_left_is_thrown() {
    let (mut game, id) = open(1, "{id:\"minecraft:stick\",count:1}");
    click(&mut game, id, HOTBAR, Pickup);
    click(&mut game, id, 0, Pickup);
    assert_eq!(menu(&game, id, 0), 0);
    let (mut game, id) = open(1, "{id:\"minecraft:gold_ingot\",count:1}");
    click(&mut game, id, HOTBAR, QuickMove);
    assert!(game.items().is_empty());
    game.input(id, Input::CloseContainer).unwrap();
    game.tick();
    assert_eq!(game.items().len(), 1);
    assert!(
        game.players[&id]
            .player
            .inventory()
            .slots
            .iter()
            .all(|slot| *slot == Slot::Empty)
    );
}

#[test]
fn setblock_takes_its_powers_and_its_name() {
    let (mut game, _) = beacon(GameType::Survival, 0);
    let data = "{primary_effect:\"minecraft:haste\",secondary_effect:\"minecraft:poison\",\
        CustomName:\"Lamp\",Levels:4}";
    game.run_console(&format!("setblock 6 -59 0 beacon{data}"), true);
    let entry = game.chunks.synced_block_entity([6, -59, 0]).unwrap();
    let haste = Tag::String("minecraft:haste".into());
    assert_eq!(entry.get("primary_effect"), Some(&haste));
    assert_eq!(entry.get("secondary_effect"), None);
    assert_eq!(entry.get("Levels"), Some(&Tag::Int(0)));
    assert!(entry.get("CustomName").is_some());
}

#[test]
fn a_payment_is_thrown_as_the_player_leaves_or_the_beacon_goes() {
    let (mut game, id) = open(1, "{id:\"minecraft:netherite_ingot\",count:1}");
    click(&mut game, id, HOTBAR, QuickMove);
    assert_eq!(menu(&game, id, 0), 1);
    game.leave(id).unwrap();
    game.tick();
    assert_eq!(game.items().len(), 1);

    let (mut game, id) = open(1, "{id:\"minecraft:netherite_ingot\",count:1}");
    click(&mut game, id, HOTBAR, QuickMove);
    set(&mut game, AT, Block::AIR);
    run(&mut game, 2);
    let inventory = game.players[&id].player.inventory();
    assert!(!inventory.window_open());
    let held = inventory.slots.iter();
    let held = held.filter(|slot| **slot != Slot::Empty).count();
    // In the hand or on the ground, one and only one.
    assert_eq!(held + game.items().len(), 1);
}

#[test]
fn a_shift_click_takes_the_payment_back() {
    let (mut game, id) = open(1, "{id:\"minecraft:iron_ingot\",count:1}");
    click(&mut game, id, HOTBAR, QuickMove);
    click(&mut game, id, 0, QuickMove);
    assert_eq!(menu(&game, id, 0), 0);
    assert!(game.items().is_empty());
    let inventory = game.players[&id].player.inventory();
    let held = inventory.slots.iter().filter(|slot| **slot != Slot::Empty);
    assert_eq!(held.count(), 1);
}

#[test]
fn a_lock_keeps_it_shut() {
    let (mut game, id) = beacon(GameType::Survival, 1);
    let mut lock = Compound::new();
    lock.insert("items", Tag::String("minecraft:stick".into()));
    game.chunks.write_worker(AT, false, |entry| {
        entry.insert("lock", Tag::Compound(lock));
    });
    packets(&mut game, id);
    use_block(&mut game, id, AT, false);
    let opened = packets(&mut game, id)
        .iter()
        .any(|packet| matches!(packet, Clientbound::OpenScreen(_)));
    assert!(!opened);
}
