use blazerod_data::{DataComponentType, Item, SoundEvent};
use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::BlockPos;
use blazerod_protocol::play::serverbound::PlayerActionKind as Kind;

use super::*;
use crate::game::breaking::tests::hold;
use crate::game::movement::tests::{advance, packets, world};
use crate::game::{Clientbound, GameType, Input};
use crate::inventory::Inventory;

/// A player with a crossbow of these components and `arrows` arrows.
fn shooter(mode: GameType, arrows: i32, components: Option<Compound>) -> (Game, i32) {
    let (mut game, id) = world(mode, &[]);
    advance(&mut game, &[]);
    hold(&mut game, id, 0, "minecraft:crossbow", components);
    let playing = game.players.get_mut(&id).unwrap();
    if arrows > 0 {
        let stack = Stack::plain(Item::ARROW, arrows);
        playing.player.inventory_mut().slots[9] = Slot::Stack(stack);
    }
    playing.loading = 0;
    packets(&mut game, id);
    (game, id)
}

fn enchanted(name: &str, level: i32) -> Option<Compound> {
    let mut levels = Compound::new();
    levels.insert(name, Tag::Int(level));
    let mut components = Compound::new();
    components.insert("minecraft:enchantments", Tag::Compound(levels));
    Some(components)
}

fn press(game: &mut Game, id: i32) {
    let input = Input::UseItem {
        sequence: 1,
        offhand: false,
        rotation: [0.0, 0.0],
    };
    game.input(id, input).unwrap();
}

fn let_go(game: &mut Game, id: i32) {
    let input = Input::Action {
        action: Kind::ReleaseUseItem,
        position: BlockPos { x: 0, y: 0, z: 0 },
        face: 0,
        sequence: 0,
    };
    game.input(id, input).unwrap();
}

/// Draws for `ticks` ticks and lets go.
fn draw(game: &mut Game, id: i32, ticks: usize) {
    press(game, id);
    for _ in 0..ticks {
        advance(game, &[]);
    }
    let_go(game, id);
}

fn slot(game: &mut Game, id: i32, slot: usize) -> Option<Stack> {
    let player = &mut game.players.get_mut(&id).unwrap().player;
    match &player.inventory_mut().slots[slot] {
        Slot::Stack(stack) => Some(stack.clone()),
        _ => None,
    }
}

fn crossbow(game: &mut Game, id: i32) -> Stack {
    slot(game, id, 0).unwrap()
}

/// The arrows left, and those in the crossbow.
fn counts(game: &mut Game, id: i32) -> (i32, usize) {
    let left = slot(game, id, 9).map_or(0, |stack| stack.count);
    (left, loaded(&crossbow(game, id)).len())
}

fn sounds(sent: &[Clientbound]) -> Vec<i32> {
    sent.iter()
        .filter_map(|packet| match packet {
            Clientbound::Sound(sound) => Some(sound.sound.0 - 1),
            _ => None,
        })
        .collect()
}

fn ids<const N: usize>(sounds: [SoundEvent; N]) -> [i32; N] {
    sounds.map(|sound| i32::from(sound.id()))
}

#[test]
fn a_crossbow_loads_one_arrow_and_shoots_it_at_the_next_use() {
    let (mut game, id) = shooter(GameType::Survival, 3, None);
    // Let go too early: nothing goes in.
    draw(&mut game, id, 25);
    assert_eq!(counts(&mut game, id), (3, 0));
    packets(&mut game, id);
    draw(&mut game, id, 26);
    assert_eq!(counts(&mut game, id), (2, 1));
    assert_eq!(game.arrows().len(), 0);
    let sent = packets(&mut game, id);
    // The client is told what is in it.
    assert!(sent.iter().any(|packet| matches!(
        packet,
        Clientbound::ContainerSetSlot(set) if set.item.added.iter().any(|one| one.kind() == DataComponentType::CHARGED_PROJECTILES)
    )));
    assert_eq!(
        sounds(&sent),
        ids([
            SoundEvent::ITEM_CROSSBOW_LOADING_START,
            SoundEvent::ITEM_CROSSBOW_LOADING_MIDDLE,
            SoundEvent::ITEM_CROSSBOW_LOADING_END,
        ])
    );
    press(&mut game, id);
    assert_eq!(counts(&mut game, id), (2, 0));
    let arrow = game.arrows().iter().next().unwrap();
    assert!(arrow.critical && arrow.crossbow);
    assert_eq!(arrow.pickup, Pickup::Allowed);
    let along = arrow.velocity[2];
    assert!((along - 3.15).abs() < 0.1, "{along}");
    assert_eq!(
        sounds(&packets(&mut game, id)),
        ids([SoundEvent::ITEM_CROSSBOW_SHOOT])
    );
    assert_eq!(crossbow(&mut game, id).durability().unwrap().0, 1);
    // Empty again: a use draws, it shoots nothing.
    draw(&mut game, id, 2);
    assert_eq!(game.arrows().len(), 1);
}

#[test]
fn quick_charge_shortens_the_draw_and_has_its_own_sound() {
    assert_eq!(charge_time(&Stack::plain(Item::CROSSBOW, 1)), 25);
    let quick = enchanted("minecraft:quick_charge", 3);
    let (mut game, id) = shooter(GameType::Survival, 1, quick);
    assert_eq!(charge_time(&crossbow(&mut game, id)), 10);
    draw(&mut game, id, 10);
    assert_eq!(counts(&mut game, id), (1, 0));
    packets(&mut game, id);
    draw(&mut game, id, 11);
    assert_eq!(counts(&mut game, id), (0, 1));
    assert_eq!(
        sounds(&packets(&mut game, id)),
        ids([
            SoundEvent::ITEM_CROSSBOW_QUICK_CHARGE_3,
            SoundEvent::ITEM_CROSSBOW_LOADING_END,
        ])
    );
}

#[test]
fn a_hundred_uses_shoot_once_and_creative_needs_no_arrow() {
    let (mut game, id) = shooter(GameType::Creative, 0, None);
    draw(&mut game, id, 27);
    for _ in 0..100 {
        press(&mut game, id);
        let_go(&mut game, id);
    }
    assert_eq!(game.arrows().len(), 1);
    let arrow = game.arrows().iter().next().unwrap();
    assert_eq!(arrow.pickup, Pickup::CreativeOnly);
    assert!(!arrow.stack.has_component(INTANGIBLE));
    let (mut game, id) = shooter(GameType::Survival, 0, None);
    draw(&mut game, id, 27);
    assert_eq!(counts(&mut game, id), (0, 0));
}

#[test]
fn a_loaded_crossbow_is_kept_in_the_player_file_and_its_arrow_in_the_chunk() {
    let (mut game, id) = shooter(GameType::Survival, 1, None);
    draw(&mut game, id, 27);
    let mut file = Compound::new();
    let player = &mut game.players.get_mut(&id).unwrap().player;
    player.inventory_mut().write(&mut file);
    *player.inventory_mut() = Inventory::read(&file);
    assert_eq!(counts(&mut game, id), (0, 1));
    press(&mut game, id);
    let arrow = game.arrows().iter().next().unwrap();
    let read = Arrow::load(1000, &arrow.save(), 1).unwrap();
    assert!(read.crossbow);
    assert_eq!(read.hit_sound(), SoundEvent::ITEM_CROSSBOW_HIT);
}

/// A stack written by hand can hold any number of entries, arrows or not.
#[test]
fn one_shot_takes_at_most_sixty_four_arrows_and_keeps_what_it_cannot_shoot() {
    let entry = |id: &str| {
        let mut entry = Compound::new();
        entry.insert("id", Tag::String(id.into()));
        entry.insert("count", Tag::Int(1));
        Tag::Compound(entry)
    };
    let mut list = vec![entry("minecraft:arrow"); 1000];
    list.push(entry("minecraft:firework_rocket"));
    let mut components = Compound::new();
    components.insert("minecraft:charged_projectiles", Tag::List(list));
    let (mut game, id) = shooter(GameType::Creative, 0, Some(components));
    press(&mut game, id);
    assert_eq!(game.arrows().len(), MOST);
    assert_eq!(counts(&mut game, id).1, 1001 - MOST);
}
