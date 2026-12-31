//! The window of a loom. In its menu: the banner 0, the dye 1, the pattern item 2, the result 3,
//! the storage from 4 and the hotbar from 31.

use blazerod_data::{Block, Item, synced};
use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::VarInt;
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::serverbound::ContainerInput::{self, Pickup, QuickMove, Throw};
use blazerod_world::save::GameType;

use super::tests::{use_block, window};
use crate::game::movement::tests::{FLOOR, packets, world};
use crate::game::{Game, Input};
use crate::inventory::{Inventory, NAMES_READ, Slot, Stack};

const LOOM: [i32; 3] = [2, FLOOR as i32, 0];
const BANNER: i16 = 0;
const DYE: i16 = 1;
const PATTERN: i16 = 2;
const RESULT: i16 = 3;
const STORAGE: i16 = 4;
const HOTBAR: i16 = 31;
const SOUND: &str = "minecraft:ui.loom.take_result";

fn entry(slot: i8, item: &str, count: i32) -> Compound {
    let mut entry = Compound::new();
    entry.insert("Slot", Tag::Byte(slot));
    let item = format!("minecraft:{item}");
    entry.insert("id", Tag::String(item.as_str().into()));
    entry.insert("count", Tag::Int(count));
    entry
}

/// A layer as the component holds it.
fn layer(pattern: &str, color: &str) -> Tag {
    let mut layer = Compound::new();
    let pattern = format!("minecraft:{pattern}");
    layer.insert("pattern", Tag::String(pattern.as_str().into()));
    layer.insert("color", Tag::String(color.into()));
    Tag::Compound(layer)
}

/// A player with these stacks in their storage from the first slot, the loom open.
fn open(stacks: &[(&str, i32)]) -> (Game, i32) {
    let (mut game, id) = world(GameType::Survival, &[(LOOM, Block::LOOM)]);
    let list = (9..).zip(stacks);
    let list = list.map(|(slot, &(item, count))| Tag::Compound(entry(slot, item, count)));
    let mut file = Compound::new();
    file.insert("Inventory", Tag::List(list.collect()));
    let player = &mut game.players.get_mut(&id).unwrap().player;
    *player.inventory_mut() = Inventory::read(&file);
    packets(&mut game, id);
    use_block(&mut game, id, LOOM, false);
    (game, id)
}

/// The same with the first stacks of the storage shift-clicked into the loom.
fn loaded(stacks: &[(&str, i32)]) -> (Game, i32) {
    let (mut game, id) = open(stacks);
    for slot in (STORAGE..).take(stacks.len()) {
        shift(&mut game, id, slot);
    }
    (game, id)
}

fn click(game: &mut Game, id: i32, slot: i16, button: i8, input: ContainerInput) {
    let container = window(game, id);
    let input = Input::Click {
        container,
        slot,
        button,
        input,
        seen: Default::default(),
    };
    game.input(id, input).unwrap();
}

fn left(game: &mut Game, id: i32, slot: i16) {
    click(game, id, slot, 0, Pickup);
}

fn shift(game: &mut Game, id: i32, slot: i16) {
    click(game, id, slot, 0, QuickMove);
}

fn press(game: &mut Game, id: i32, button: i32) {
    let container = window(game, id);
    game.input(id, Input::ContainerButton { container, button })
        .unwrap();
}

/// The place of a pattern among those which need no item.
fn button(pattern: &str) -> i32 {
    let id = synced::BANNER_PATTERN
        .registry
        .id(&format!("minecraft:{pattern}"));
    let tags = synced::TAGS.iter().flat_map(|registry| registry.tags);
    let mut free = tags.filter(|tag| tag.0 == "minecraft:no_item_required");
    let ids = free.next().unwrap().1;
    ids.iter().position(|&other| Some(other) == id).unwrap() as i32
}

fn stack(game: &Game, id: i32, menu: i16) -> Option<Stack> {
    let inventory = game.players[&id].player.inventory();
    let slot = inventory.slot_at(menu as usize).unwrap();
    match &inventory.slots[slot] {
        Slot::Stack(stack) => Some(stack.clone()),
        _ => None,
    }
}

fn name(item: Item) -> &'static str {
    item.name().strip_prefix("minecraft:").unwrap()
}

fn at(game: &Game, id: i32, menu: i16) -> Option<(&'static str, i32)> {
    stack(game, id, menu).map(|stack| (name(stack.kind.item), stack.count))
}

fn layers(game: &Game, id: i32, menu: i16) -> Vec<Tag> {
    let held = stack(game, id, menu);
    match held
        .as_ref()
        .and_then(|held| held.component("banner_patterns"))
    {
        Some(Tag::List(layers)) => layers.clone(),
        _ => Vec::new(),
    }
}

/// The values of the data slot the client is told, then the sounds of a result taken.
fn told(game: &mut Game, id: i32) -> (Vec<i16>, usize) {
    let (mut values, mut sounds) = (Vec::new(), 0);
    let sound = super::openers::sound(SOUND).unwrap();
    for packet in packets(game, id) {
        match packet {
            Clientbound::ContainerSetData(data) => values.push(data.value),
            Clientbound::Sound(played) if played.sound.registered() == Some(sound) => sounds += 1,
            _ => {}
        }
    }
    (values, sounds)
}

#[test]
fn a_right_click_opens_the_loom_with_no_pattern() {
    let (mut game, id) = open(&[("white_banner", 1)]);
    game.tick();
    let sent = packets(&mut game, id);
    let opened = sent.iter().find_map(|packet| match packet {
        Clientbound::OpenScreen(open) => Some(open.menu),
        _ => None,
    });
    assert_eq!(opened, Some(VarInt(19)));
    assert_eq!(game.players[&id].player.inventory().menu_len(), 40);
    let values = sent.iter().filter_map(|packet| match packet {
        Clientbound::ContainerSetData(data) => Some(data.value),
        _ => None,
    });
    // The first button as the data slot of vanilla starts, though nothing is chosen.
    assert_eq!(values.collect::<Vec<_>>(), [0]);
    left(&mut game, id, STORAGE);
    assert_eq!(game.players[&id].player.inventory().data_slot(), Some(0));
    left(&mut game, id, BANNER);
    assert_eq!(game.players[&id].player.inventory().data_slot(), Some(-1));
}

/// A click on an input marks the inputs changed though nothing moves; others do not.
#[test]
fn a_click_on_an_empty_input_is_already_a_change() {
    for (slot, button, input, value) in [
        (BANNER, 0, Pickup, -1),
        (DYE, 1, Pickup, -1),
        (PATTERN, 0, Pickup, -1),
        (RESULT, 0, Pickup, 0),
        (STORAGE, 0, Pickup, 0),
        (BANNER, 0, QuickMove, 0),
        (BANNER, 0, Throw, 0),
        (BANNER, 0, ContainerInput::Swap, 0),
    ] {
        let (mut game, id) = open(&[]);
        click(&mut game, id, slot, button, input);
        let now = game.players[&id].player.inventory().data_slot();
        assert_eq!(now, Some(value), "{slot} {input:?}");
    }
    // What the slot refuses, on the cursor.
    let (mut game, id) = open(&[("stone", 1)]);
    left(&mut game, id, STORAGE);
    left(&mut game, id, BANNER);
    assert_eq!(game.players[&id].player.inventory().data_slot(), Some(-1));
    assert_eq!(at(&game, id, BANNER), None);
}

#[test]
fn a_button_adds_a_layer_and_taking_uses_the_banner_and_the_dye() {
    let (mut game, id) = loaded(&[("white_banner", 3), ("red_dye", 2)]);
    assert_eq!(at(&game, id, BANNER), Some(("white_banner", 3)));
    assert_eq!(at(&game, id, DYE), Some(("red_dye", 2)));
    assert_eq!(at(&game, id, RESULT), None);
    game.tick();
    told(&mut game, id);
    let cross = button("cross");
    let built = game.players[&id].player.inventory().built;
    press(&mut game, id, cross);
    // The result copies the banner: it counts in `BUILD_BUDGET`.
    assert!(game.players[&id].player.inventory().built > built);
    assert_eq!(at(&game, id, RESULT), Some(("white_banner", 1)));
    assert_eq!(layers(&game, id, RESULT), [layer("cross", "red")]);
    game.tick();
    assert_eq!(told(&mut game, id), (vec![cross as i16], 0));
    // Twice in one tick: one sound.
    shift(&mut game, id, RESULT);
    assert_eq!(at(&game, id, BANNER), Some(("white_banner", 1)));
    assert_eq!(at(&game, id, DYE), None);
    assert_eq!(layers(&game, id, HOTBAR + 8), [layer("cross", "red")]);
    assert_eq!(at(&game, id, HOTBAR + 8), Some(("white_banner", 2)));
    game.tick();
    assert_eq!(told(&mut game, id), (vec![-1], 1));
}

/// `LoomMenu` does not keep its result from a double click: it is taken, and its inputs used.
#[test]
fn a_double_click_gathers_the_result_and_takes_it() {
    let (mut game, id) = loaded(&[("white_banner", 3), ("red_dye", 2)]);
    press(&mut game, id, button("cross"));
    let made = stack(&game, id, RESULT).unwrap();
    let inventory = game.players.get_mut(&id).unwrap().player.inventory_mut();
    inventory.cursor = Some(made);
    click(&mut game, id, STORAGE, 0, ContainerInput::PickupAll);
    let inventory = game.players[&id].player.inventory();
    // The walk is made twice, and the result comes back after each taking.
    assert_eq!(inventory.cursor.as_ref().unwrap().count, 3);
    assert_eq!(at(&game, id, BANNER), Some(("white_banner", 1)));
    assert_eq!(at(&game, id, DYE), None);
}

#[test]
fn a_pattern_item_gives_its_pattern_and_stays() {
    let stacks = [
        ("white_banner", 1),
        ("black_dye", 1),
        ("creeper_banner_pattern", 1),
    ];
    let (mut game, id) = loaded(&stacks);
    assert_eq!(at(&game, id, PATTERN), Some(("creeper_banner_pattern", 1)));
    assert_eq!(layers(&game, id, RESULT), [layer("creeper", "black")]);
    click(&mut game, id, RESULT, 0, Throw);
    assert_eq!(at(&game, id, BANNER), None);
    assert_eq!(at(&game, id, PATTERN), Some(("creeper_banner_pattern", 1)));
    assert_eq!(at(&game, id, RESULT), None);
}

#[test]
fn the_choice_follows_the_pattern_it_names() {
    let stacks = [
        ("white_banner", 2),
        ("red_dye", 1),
        ("skull_banner_pattern", 1),
    ];
    let (mut game, id) = open(&stacks);
    let chosen = |game: &Game| game.players[&id].player.inventory().data_slot();
    shift(&mut game, id, STORAGE);
    shift(&mut game, id, STORAGE + 1);
    let border = button("border");
    press(&mut game, id, border);
    // Another banner under the same choice.
    left(&mut game, id, BANNER);
    assert_eq!(chosen(&game), Some(-1));
    left(&mut game, id, BANNER);
    press(&mut game, id, border);
    assert_eq!(chosen(&game), Some(border as i16));
    // The lone pattern of an item takes the choice, which then goes with the item.
    shift(&mut game, id, STORAGE + 2);
    assert_eq!(chosen(&game), Some(0));
    assert_eq!(layers(&game, id, RESULT), [layer("skull", "red")]);
    left(&mut game, id, PATTERN);
    assert_eq!(chosen(&game), Some(-1));
    assert_eq!(at(&game, id, RESULT), None);
}

#[test]
fn a_button_without_a_pattern_or_past_six_layers_is_ignored() {
    let (mut game, id) = loaded(&[("white_banner", 1), ("red_dye", 8)]);
    for wrong in [-1, 32, 1000, i32::MIN, i32::MAX] {
        press(&mut game, id, wrong);
        assert_eq!(at(&game, id, RESULT), None, "{wrong}");
    }
    for _ in 0..6 {
        press(&mut game, id, button("cross"));
        left(&mut game, id, RESULT);
        left(&mut game, id, BANNER);
    }
    assert_eq!(layers(&game, id, BANNER).len(), 6);
    assert_eq!(at(&game, id, DYE), Some(("red_dye", 2)));
    press(&mut game, id, button("border"));
    assert_eq!(at(&game, id, RESULT), None);
    assert_eq!(game.players[&id].player.inventory().data_slot(), Some(-1));
}

#[test]
fn each_input_takes_only_its_kind_and_closing_gives_them_back() {
    let stacks = [("stone", 3), ("white_banner", 1), ("red_dye", 1)];
    let (mut game, id) = open(&stacks);
    left(&mut game, id, STORAGE);
    for slot in [BANNER, DYE, PATTERN, RESULT] {
        left(&mut game, id, slot);
        assert_eq!(at(&game, id, slot), None, "{slot}");
    }
    left(&mut game, id, STORAGE);
    shift(&mut game, id, STORAGE);
    assert_eq!(at(&game, id, HOTBAR), Some(("stone", 3)));
    shift(&mut game, id, STORAGE + 1);
    shift(&mut game, id, STORAGE + 2);
    game.input(id, Input::CloseContainer).unwrap();
    assert_eq!(window(&game, id), 0);
    let inventory = game.players[&id].player.inventory();
    let held = inventory.slots.iter().filter_map(|slot| match slot {
        Slot::Stack(stack) => Some(name(stack.kind.item)),
        _ => None,
    });
    let mut held: Vec<_> = held.collect();
    held.sort_unstable();
    assert_eq!(held, ["red_dye", "stone", "white_banner"]);
}

/// A made up pattern item with a list of 10,000: one button for each of the first entries, up to
/// what the registry holds, read when something changes and never by a tick.
#[test]
fn a_long_list_of_patterns_is_bounded_and_not_read_at_each_tick() {
    let most = synced::BANNER_PATTERN.registry.entries.len();
    let (mut game, id) = loaded(&[("white_banner", 1), ("red_dye", 1)]);
    let name = Tag::String("minecraft:creeper".into());
    let mut components = Compound::new();
    components.insert(
        "minecraft:provides_banner_patterns",
        Tag::List(vec![name; 10_000]),
    );
    let mut item = entry(11, "creeper_banner_pattern", 1);
    item.insert("components", Tag::Compound(components));
    let mut file = Compound::new();
    file.insert("Inventory", Tag::List(vec![Tag::Compound(item)]));
    let made = Inventory::read(&file);
    // Into the pattern slot, as a creative player would have it.
    let inventory = game.players.get_mut(&id).unwrap().player.inventory_mut();
    let slot = inventory.slot_at(STORAGE as usize + 2).unwrap();
    inventory.slots[slot] = made.slots[11].clone();
    NAMES_READ.with(|read| read.set(0));
    shift(&mut game, id, STORAGE + 2);
    let of_one_change = NAMES_READ.with(std::cell::Cell::get);
    assert!(
        of_one_change > 0 && of_one_change <= 4 * most,
        "{of_one_change}"
    );
    NAMES_READ.with(|read| read.set(0));
    for _ in 0..20 {
        game.tick();
        game.players[&id].player.inventory().data_slot();
    }
    assert_eq!(NAMES_READ.with(std::cell::Cell::get), 0);
    let chosen = |game: &Game| game.players[&id].player.inventory().data_slot();
    press(&mut game, id, most as i32);
    assert_eq!(chosen(&game), Some(-1));
    press(&mut game, id, most as i32 - 1);
    assert_eq!(chosen(&game), Some(most as i16 - 1));
}
