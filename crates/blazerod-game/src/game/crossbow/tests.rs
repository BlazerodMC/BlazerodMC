use blazerod_data::{DataComponentType, Item, SoundEvent};
use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::BlockPos;
use blazerod_protocol::play::serverbound::PlayerActionKind as Kind;

use super::*;
use crate::game::breaking::tests::hold;
use crate::game::eating::OFF_HAND_SLOT;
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
            Clientbound::Sound(sound) => Some(sound.sound.registered().unwrap()),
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
    draw(&mut game, id, 24);
    assert_eq!(counts(&mut game, id), (3, 0));
    packets(&mut game, id);
    // The release is itself the last tick of the draw.
    draw(&mut game, id, 25);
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
    draw(&mut game, id, 9);
    assert_eq!(counts(&mut game, id), (1, 0));
    packets(&mut game, id);
    draw(&mut game, id, 10);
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

/// Where it starts, whose it is and what it was shot from.
#[test]
fn the_arrow_leaves_from_below_the_eyes_and_knows_who_shot_it_with_what() {
    let (mut game, id) = shooter(GameType::Survival, 1, None);
    draw(&mut game, id, 27);
    let feet = game.players[&id].player.position[1];
    let owner = game.players[&id].uuid;
    press(&mut game, id);
    let arrow = game.arrows().iter().next().unwrap();
    let eyes = feet + f64::from(1.62_f32);
    assert_eq!(arrow.position[1], eyes - f64::from(0.1_f32));
    assert_eq!((arrow.owner, arrow.owner_id), (Some(owner), id));
    let weapon = arrow.weapon.as_ref().unwrap();
    assert_eq!(weapon.kind.item, Item::CROSSBOW);
    assert!(loaded(weapon).is_empty());
}

#[test]
fn infinity_keeps_the_arrow_which_goes_in() {
    let infinity = enchanted("minecraft:infinity", 1);
    let (mut game, id) = shooter(GameType::Survival, 1, infinity);
    draw(&mut game, id, 27);
    assert_eq!(counts(&mut game, id), (1, 1));
}

#[test]
fn a_crossbow_of_the_other_hand_is_loaded_there() {
    let (mut game, id) = shooter(GameType::Survival, 1, None);
    let other = crate::game::eating::OFF_HAND_SLOT;
    let player = &mut game.players.get_mut(&id).unwrap().player;
    let slots = &mut player.inventory_mut().slots;
    slots[other] = std::mem::replace(&mut slots[0], Slot::Empty);
    slots[0] = Slot::Stack(Stack::plain(Item::STICK, 1));
    let input = Input::UseItem {
        sequence: 1,
        offhand: true,
        rotation: [0.0, 0.0],
    };
    game.input(id, input).unwrap();
    for _ in 0..27 {
        advance(&mut game, &[]);
    }
    assert_eq!(slot(&mut game, id, 0).unwrap().kind.item, Item::STICK);
    assert_eq!(loaded(&slot(&mut game, id, other).unwrap()).len(), 1);
}

/// The first strike sounds as a crossbow's, what comes after as any arrow.
#[test]
fn a_stuck_arrow_has_the_usual_sound_again() {
    let (mut game, id) = shooter(GameType::Survival, 1, None);
    draw(&mut game, id, 27);
    let input = Input::UseItem {
        sequence: 2,
        offhand: false,
        rotation: [0.0, 80.0],
    };
    packets(&mut game, id);
    game.input(id, input).unwrap();
    for _ in 0..2 {
        advance(&mut game, &[]);
    }
    let heard = sounds(&packets(&mut game, id));
    assert!(heard.contains(&ids([SoundEvent::ITEM_CROSSBOW_HIT])[0]));
    let arrow = game.arrows().iter().next().unwrap();
    assert!(arrow.in_ground);
    assert_eq!(arrow.hit_sound(), SoundEvent::ENTITY_ARROW_HIT);
    let read = Arrow::load(1000, &arrow.save(), 1).unwrap();
    assert_eq!(read.hit_sound(), SoundEvent::ENTITY_ARROW_HIT);
    // Also for one read from a file before it struck.
    let mut flying = arrow.save();
    flying.insert(
        "SoundEvent",
        Tag::String("minecraft:item.crossbow.hit".into()),
    );
    flying.insert("inGround", Tag::Byte(0));
    flying.insert(
        "Motion",
        Tag::List([0.0, -3.0, 0.0].map(Tag::Double).to_vec()),
    );
    let read = Arrow::load(1000, &flying, 2).unwrap();
    assert!(read.crossbow);
    let (mut game, _) = shooter(GameType::Survival, 0, None);
    game.add_entity(read);
    for _ in 0..3 {
        advance(&mut game, &[]);
    }
    let saved = game.arrows().iter().next().unwrap().save();
    let sound = saved.get("SoundEvent").and_then(crate::player::identifier);
    assert_eq!(sound.unwrap().as_str(), "minecraft:entity.arrow.hit");
}

#[test]
fn the_end_of_the_loading_has_a_random_pitch() {
    let (mut game, id) = shooter(GameType::Survival, 1, None);
    draw(&mut game, id, 27);
    let end = ids([SoundEvent::ITEM_CROSSBOW_LOADING_END])[0];
    let pitch = packets(&mut game, id)
        .into_iter()
        .find_map(|packet| match packet {
            Clientbound::Sound(sound) if sound.sound.registered().unwrap() == end => {
                Some(sound.pitch)
            }
            _ => None,
        });
    let pitch = pitch.unwrap();
    assert!(pitch != 1.0 && (0.86..=1.21).contains(&pitch), "{pitch}");
}

#[test]
fn multishot_loads_three_for_one_arrow_and_spreads_them() {
    let (mut game, id) = shooter(GameType::Survival, 2, enchanted("minecraft:multishot", 1));
    draw(&mut game, id, 30);
    assert_eq!(counts(&mut game, id), (1, 3));
    press(&mut game, id);
    advance(&mut game, &[]);
    let arrows: Vec<_> = game.arrows().iter().cloned().collect();
    // Looking south: one straight, one 10 degrees to each side.
    let mut sides: Vec<f64> = arrows.iter().map(|a| a.velocity[0]).collect();
    sides.sort_by(f64::total_cmp);
    assert_eq!(sides.len(), 3, "{sides:?}");
    assert!(
        sides[0] < -0.4 && sides[1].abs() < 0.2 && sides[2] > 0.4,
        "{sides:?}"
    );
    let kept = arrows.iter().filter(|a| a.pickup == Pickup::Allowed);
    assert_eq!(kept.count(), 1);
    assert_eq!(crossbow(&mut game, id).durability().unwrap().0, 3);
}

/// A player with a crossbow and `rockets` rockets in the other hand.
fn gunner(mode: GameType, rockets: i32, components: Option<Compound>) -> (Game, i32) {
    let (mut game, id) = shooter(mode, 0, components);
    let inventory = game.players.get_mut(&id).unwrap().player.inventory_mut();
    inventory.slots[OFF_HAND_SLOT] = Slot::Stack(Stack::plain(Item::FIREWORK_ROCKET, rockets));
    (game, id)
}

fn rockets(game: &Game) -> Vec<&crate::rocket::Rocket> {
    game.entities
        .store
        .of::<crate::rocket::Rocket>()
        .iter()
        .collect()
}

#[test]
fn a_rocket_of_a_hand_is_loaded_and_flies_at_1_6() {
    let (mut game, id) = gunner(GameType::Survival, 4, None);
    draw(&mut game, id, 26);
    let left = slot(&mut game, id, OFF_HAND_SLOT).map(|stack| stack.count);
    assert_eq!((left, loaded(&crossbow(&mut game, id)).len()), (Some(3), 1));
    packets(&mut game, id);
    press(&mut game, id);
    assert!(game.arrows().is_empty());
    let [shot] = rockets(&game)[..] else {
        panic!("one rocket");
    };
    let player = &game.players[&id].player;
    let eyes = player.position[1] + f64::from(1.62_f32);
    assert_eq!(shot.position[1], eyes - f64::from(0.15_f32));
    assert!(shot.shot);
    assert_eq!((shot.owner_id, shot.owner.is_some()), (id, true));
    let speed = shot.velocity[2];
    assert!((speed - 1.6).abs() < 0.1, "{speed}");
    assert_eq!(
        crossbow(&mut game, id).component("damage"),
        Some(&Tag::Int(3))
    );
}

#[test]
fn multishot_shoots_three_rockets_and_each_wears_the_crossbow() {
    let multishot = enchanted("minecraft:multishot", 1);
    let (mut game, id) = gunner(GameType::Survival, 1, multishot);
    draw(&mut game, id, 26);
    assert!(slot(&mut game, id, OFF_HAND_SLOT).is_none());
    press(&mut game, id);
    assert_eq!(rockets(&game).len(), 3);
    assert_eq!(
        crossbow(&mut game, id).component("damage"),
        Some(&Tag::Int(9))
    );
}

#[test]
fn a_rocket_of_the_storage_is_not_loaded_and_a_bow_takes_none() {
    let (mut game, id) = shooter(GameType::Survival, 0, None);
    let inventory = game.players.get_mut(&id).unwrap().player.inventory_mut();
    inventory.slots[9] = Slot::Stack(Stack::plain(Item::FIREWORK_ROCKET, 2));
    draw(&mut game, id, 26);
    assert!(loaded(&crossbow(&mut game, id)).is_empty());

    let (mut game, id) = gunner(GameType::Survival, 2, None);
    hold(&mut game, id, 0, "minecraft:bow", None);
    let rocket = Stack::plain(Item::FIREWORK_ROCKET, 2);
    let inventory = game.players.get_mut(&id).unwrap().player.inventory_mut();
    inventory.slots[OFF_HAND_SLOT] = Slot::Stack(rocket);
    press(&mut game, id);
    advance(&mut game, &[]);
    assert!(!game.players[&id].is_using(), "a bow is not even drawn");
    draw(&mut game, id, 26);
    assert!(game.arrows().is_empty() && rockets(&game).is_empty());
}

#[test]
fn a_rocket_of_the_main_hand_is_loaded_into_the_crossbow_of_the_other() {
    let (mut game, id) = world(GameType::Survival, &[]);
    advance(&mut game, &[]);
    hold(&mut game, id, 0, "minecraft:firework_rocket", None);
    let playing = game.players.get_mut(&id).unwrap();
    playing.player.inventory_mut().slots[OFF_HAND_SLOT] =
        Slot::Stack(Stack::plain(Item::CROSSBOW, 1));
    playing.loading = 0;
    let input = Input::UseItem {
        sequence: 1,
        offhand: true,
        rotation: [0.0; 2],
    };
    game.input(id, input).unwrap();
    for _ in 0..26 {
        advance(&mut game, &[]);
    }
    let_go(&mut game, id);
    let crossbow = slot(&mut game, id, OFF_HAND_SLOT).unwrap();
    assert_eq!(loaded(&crossbow).len(), 1);
    assert!(slot(&mut game, id, 0).is_none());
}

#[test]
fn multishot_sends_its_second_and_third_rocket_to_either_side() {
    let (mut game, id) = gunner(GameType::Survival, 1, enchanted("minecraft:multishot", 1));
    draw(&mut game, id, 26);
    press(&mut game, id);
    // Looking south, in the order shot: straight, then 10 degrees to -x, then to +x.
    let sides: Vec<f64> = rockets(&game).iter().map(|r| r.velocity[0]).collect();
    let side = 1.6 * 10.0_f64.to_radians().sin();
    for (got, want) in sides.iter().zip([0.0, -side, side]) {
        assert!((got - want).abs() < 0.08, "{sides:?}");
    }
    assert!(rockets(&game).iter().all(|r| r.velocity[2] > 1.4));
}
