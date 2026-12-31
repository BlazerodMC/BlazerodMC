use blazerod_data::SoundEvent;
use blazerod_nbt::{Compound, Tag, snbt};
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::serverbound::{ContainerInput, PlayerActionKind};

use super::*;
use crate::game::Input;
use crate::game::movement::tests::{advance, arrive, packets, world};
use crate::inventory::Inventory;

const HEAD: usize = 39;
const HELMET: &str = r#"{id:"minecraft:iron_helmet",count:1}"#;
const DIAMOND: &str = r#"{id:"minecraft:diamond_helmet",count:1}"#;
const CURSED: &str = r#"{id:"minecraft:iron_helmet",count:1,components:{"minecraft:enchantments":{"minecraft:binding_curse":1}}}"#;
/// Three sticks made to go on the head.
const HATS: &str =
    r#"{id:"minecraft:stick",count:3,components:{"minecraft:equippable":{slot:"head"}}}"#;

fn stack(text: &str) -> Slot {
    let units: Vec<u16> = text.encode_utf16().collect();
    let (Tag::Compound(mut entry), _) = snbt::parse_argument(&units, 0).unwrap() else {
        panic!("{text}");
    };
    entry.insert("Slot", Tag::Byte(0));
    let mut file = Compound::new();
    file.insert("Inventory", Tag::List(vec![Tag::Compound(entry)]));
    Inventory::read(&file).slots[0].clone()
}

/// A player in `mode` holding and wearing what is given, and another beside them.
fn table(mode: GameType, slots: &[(usize, &str)]) -> (Game, i32, i32) {
    let (mut game, id) = world(mode, &[]);
    let watcher = arrive(&mut game, GameType::Creative, 2);
    for &(slot, text) in slots {
        let playing = game.players.get_mut(&id).unwrap();
        playing.player.inventory_mut().slots[slot] = stack(text);
    }
    for _ in 0..3 {
        advance(&mut game, &[]);
    }
    packets(&mut game, id);
    packets(&mut game, watcher);
    (game, id, watcher)
}

/// The item and count of the `Inventory` slot.
fn held(game: &mut Game, id: i32, slot: usize) -> Option<(&'static str, i32)> {
    let playing = game.players.get_mut(&id).unwrap();
    match &playing.player.inventory_mut().slots[slot] {
        Slot::Stack(stack) => Some((stack.kind.item.name(), stack.count)),
        _ => None,
    }
}

fn right_click(game: &mut Game, id: i32) {
    let input = Input::UseItem {
        sequence: 1,
        offhand: false,
        rotation: [0.0, 0.0],
    };
    game.input(id, input).unwrap();
}

fn click(game: &mut Game, id: i32, slot: i16, input: ContainerInput) {
    let input = Input::Click {
        container: 0,
        slot,
        button: 0,
        input,
        seen: Default::default(),
    };
    game.input(id, input).unwrap();
}

/// The sounds, with their source.
fn heard(game: &mut Game, id: i32) -> Vec<(i32, i32)> {
    let sound = |p: &Clientbound| match p {
        Clientbound::Sound(sound) => Some((sound.sound.registered().unwrap(), sound.source.0)),
        _ => None,
    };
    packets(game, id).iter().filter_map(sound).collect()
}

fn equip(name: &str) -> (i32, i32) {
    let name = format!("minecraft:item.armor.equip_{name}");
    let sound = SoundEvent::from_name(&name).unwrap();
    (sound.id().into(), PLAYERS_SOURCE)
}

#[test]
fn a_right_click_puts_on_and_changes_places_with_what_is_worn() {
    let (mut game, id, watcher) = table(GameType::Survival, &[(0, HELMET)]);
    right_click(&mut game, id);
    assert_eq!(held(&mut game, id, 0), None);
    assert_eq!(
        held(&mut game, id, HEAD),
        Some(("minecraft:iron_helmet", 1))
    );
    assert_eq!(heard(&mut game, id), [equip("iron")]);
    assert_eq!(heard(&mut game, watcher), [equip("iron")]);

    let playing = game.players.get_mut(&id).unwrap();
    playing.player.inventory_mut().slots[0] = stack(DIAMOND);
    right_click(&mut game, id);
    assert_eq!(held(&mut game, id, 0), Some(("minecraft:iron_helmet", 1)));
    assert_eq!(
        held(&mut game, id, HEAD),
        Some(("minecraft:diamond_helmet", 1))
    );
    assert_eq!(heard(&mut game, watcher), [equip("diamond")]);
}

#[test]
fn one_item_of_a_stack_is_put_on_and_what_was_there_goes_to_the_bag() {
    let (mut game, id, watcher) = table(GameType::Survival, &[(0, HATS), (HEAD, HELMET)]);
    right_click(&mut game, id);
    assert_eq!(held(&mut game, id, 0), Some(("minecraft:stick", 2)));
    assert_eq!(held(&mut game, id, HEAD), Some(("minecraft:stick", 1)));
    assert_eq!(held(&mut game, id, 1), Some(("minecraft:iron_helmet", 1)));
    assert_eq!(heard(&mut game, watcher), [equip("generic")]);
}

#[test]
fn what_was_worn_is_thrown_when_the_bag_is_full() {
    let mut slots = vec![(0, HATS), (HEAD, HELMET), (40, DIAMOND)];
    slots.extend((1..36).map(|slot| (slot, DIAMOND)));
    let (mut game, id, _) = table(GameType::Survival, &slots);
    let thrown = |sent: &[Clientbound]| {
        let added = |p: &&Clientbound| matches!(p, Clientbound::AddEntity(_));
        sent.iter().filter(added).count()
    };
    right_click(&mut game, id);
    assert_eq!(held(&mut game, id, HEAD), Some(("minecraft:stick", 1)));
    for _ in 0..3 {
        advance(&mut game, &[]);
    }
    assert_eq!(thrown(&packets(&mut game, id)), 1);
}

#[test]
fn the_curse_of_binding_and_the_same_item_refuse_the_swap() {
    for (worn, mode, swaps) in [
        (CURSED, GameType::Survival, false),
        (CURSED, GameType::Creative, true),
        (DIAMOND, GameType::Survival, false),
    ] {
        let (mut game, id, watcher) = table(mode, &[(0, DIAMOND), (HEAD, worn)]);
        right_click(&mut game, id);
        let on_head = held(&mut game, id, HEAD).unwrap().0;
        assert_eq!(
            on_head == "minecraft:diamond_helmet",
            swaps || worn == DIAMOND
        );
        assert_eq!(!heard(&mut game, watcher).is_empty(), swaps, "{worn}");
    }
}

#[test]
fn a_stack_of_what_is_already_worn_stays_as_it_is() {
    let one = HATS.replace("count:3", "count:1");
    let (mut game, id, watcher) = table(GameType::Survival, &[(0, HATS), (HEAD, &one)]);
    right_click(&mut game, id);
    assert_eq!(held(&mut game, id, 0), Some(("minecraft:stick", 3)));
    assert_eq!(held(&mut game, id, 1), None);
    assert_eq!(heard(&mut game, watcher), []);
}

#[test]
fn a_creative_player_keeps_what_they_put_on_and_their_stack() {
    let (mut game, id, _) = table(GameType::Creative, &[(0, DIAMOND)]);
    right_click(&mut game, id);
    for slot in [0, HEAD] {
        assert_eq!(
            held(&mut game, id, slot),
            Some(("minecraft:diamond_helmet", 1))
        );
    }
    let (mut game, id, _) = table(GameType::Creative, &[(0, HATS)]);
    right_click(&mut game, id);
    assert_eq!(held(&mut game, id, 0), Some(("minecraft:stick", 3)));
    assert_eq!(held(&mut game, id, HEAD), Some(("minecraft:stick", 1)));
}

#[test]
fn what_cannot_be_swapped_or_is_eaten_stays_in_hand() {
    let pumpkin = r#"{id:"minecraft:carved_pumpkin",count:1}"#;
    let bread =
        r#"{id:"minecraft:bread",count:1,components:{"minecraft:equippable":{slot:"head"}}}"#;
    for text in [pumpkin, bread] {
        let (mut game, id, watcher) = table(GameType::Survival, &[(0, text)]);
        right_click(&mut game, id);
        assert_eq!(held(&mut game, id, HEAD), None, "{text}");
        assert_eq!(heard(&mut game, watcher), []);
    }
}

#[test]
fn clicks_in_the_inventory_and_the_off_hand_key_are_heard_too() {
    let shield = r#"{id:"minecraft:shield",count:1}"#;
    let (mut game, id, watcher) = table(GameType::Survival, &[(0, HELMET)]);
    // The hotbar slot 0 is 36 in the menu, the head 5.
    click(&mut game, id, 36, ContainerInput::QuickMove);
    assert_eq!(heard(&mut game, watcher), [equip("iron")]);
    click(&mut game, id, 5, ContainerInput::Pickup);
    assert_eq!(heard(&mut game, watcher), []);
    click(&mut game, id, 5, ContainerInput::Pickup);
    assert_eq!(heard(&mut game, watcher), [equip("iron")]);

    let playing = game.players.get_mut(&id).unwrap();
    playing.player.inventory_mut().slots[0] = stack(shield);
    let swap = Input::Action {
        action: PlayerActionKind::SwapItemWithOffhand,
        position: blazerod_protocol::BlockPos { x: 0, y: 0, z: 0 },
        face: 0,
        sequence: 0,
    };
    game.input(id, swap).unwrap();
    assert_eq!(heard(&mut game, watcher), [equip("generic")]);
}

fn press(game: &mut Game, id: i32, slot: i16, button: i8, input: ContainerInput) {
    let input = Input::Click {
        container: 0,
        slot,
        button,
        input,
        seen: Default::default(),
    };
    game.input(id, input).unwrap();
}

/// `ContainerInput.SWAP`: the key of a hotbar slot, or 40 for that of the off hand.
#[test]
fn a_swap_key_is_heard_for_the_slot_under_the_pointer_only() {
    let shield = r#"{id:"minecraft:shield",count:1}"#;
    // The menu slot under the pointer, the key, what was where, and what is heard.
    for (under, button, slots, expected) in [
        // A helmet put on the head by its hotbar key.
        (5, 0, vec![(0, HELMET)], vec![equip("iron")]),
        // Between two storage slots.
        (9, 0, vec![(0, HELMET)], Vec::new()),
        // The off hand key over a slot of the storage: `Inventory.setItem`.
        (9, 40, vec![(9, shield)], Vec::new()),
        // Over the head: only the head is set by the player, not the off hand.
        (
            5,
            40,
            vec![(HEAD, shield), (40, HELMET)],
            vec![equip("iron")],
        ),
        (5, 40, vec![(HEAD, HELMET)], Vec::new()),
        // The off hand slot itself, filled by a hotbar key.
        (45, 0, vec![(0, shield)], vec![equip("generic")]),
    ] {
        let (mut game, id, watcher) = table(GameType::Survival, &slots);
        press(&mut game, id, under, button, ContainerInput::Swap);
        assert_eq!(
            heard(&mut game, watcher),
            expected,
            "{under} {button} {slots:?}"
        );
    }
}

#[test]
fn a_creative_slot_is_heard_for_the_armor_and_the_off_hand_only() {
    for (menu, expected) in [(5, vec![equip("iron")]), (36, Vec::new()), (9, Vec::new())] {
        let (mut game, id, watcher) = table(GameType::Creative, &[]);
        let Slot::Stack(helmet) = stack(HELMET) else {
            panic!("no helmet");
        };
        let helmet = crate::inventory::Creative::Set(Some(helmet));
        game.input(id, Input::CreativeSlot(menu, helmet)).unwrap();
        assert_eq!(heard(&mut game, watcher), expected, "{menu}");
    }
}

#[test]
fn what_is_given_picked_up_or_kept_through_death_is_silent() {
    let (mut game, id, watcher) = table(GameType::Survival, &[(HEAD, HELMET), (0, DIAMOND)]);
    let equips = |heard: Vec<(i32, i32)>| {
        let worn = [equip("iron"), equip("diamond"), equip("generic")];
        heard.into_iter().filter(|h| worn.contains(h)).count()
    };
    game.run_console("give p1 minecraft:iron_chestplate", true);
    // Thrown at the feet, then picked up again.
    game.players.get_mut(&id).unwrap().player.pitch = 90.0;
    let drop = Input::Action {
        action: PlayerActionKind::DropItem,
        position: blazerod_protocol::BlockPos { x: 0, y: 0, z: 0 },
        face: 0,
        sequence: 0,
    };
    game.input(id, drop).unwrap();
    for _ in 0..80 {
        advance(&mut game, &[]);
    }
    let diamond =
        (0..36).any(|slot| held(&mut game, id, slot) == Some(("minecraft:diamond_helmet", 1)));
    assert!(diamond, "picked up");
    assert_eq!(equips(heard(&mut game, watcher)), 0);
    game.rules.keep_inventory = true;
    assert!(game.hurt(id, "minecraft:generic_kill", f32::MAX));
    game.input(id, Input::ClientCommand(0)).unwrap();
    for _ in 0..10 {
        advance(&mut game, &[]);
    }
    assert_eq!(
        held(&mut game, id, HEAD),
        Some(("minecraft:iron_helmet", 1))
    );
    assert_eq!(equips(heard(&mut game, watcher)), 0);
}
