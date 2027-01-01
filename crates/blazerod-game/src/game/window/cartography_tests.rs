//! The window of a cartography table. In its menu: the map 0, what is added 1, the result 2, the
//! storage from 3 and the hotbar from 30.

use blazerod_data::{Block, Item, SoundEvent};
use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::VarInt;
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::item::{Component, ItemStack};
use blazerod_protocol::play::serverbound::ContainerInput::{
    self, Clone as Middle, Pickup, QuickMove, Swap, Throw,
};
use blazerod_world::save::GameType;

use super::tests::{use_block, window};
use crate::game::movement::tests::{FLOOR, packets, world};
use crate::game::{Game, Input};
use crate::inventory::{Slot, Stack};
use crate::map::MapData;

const AT: [i32; 3] = [2, FLOOR as i32, 0];
/// The slots of the inventory shown by menu slots 3 and 30.
const BAG: usize = 9;
const BAR: usize = 0;

fn map(id: i32, count: i32) -> Stack {
    Stack::plain(Item::FILLED_MAP, count).with_component("map_id", Some(Tag::Int(id)))
}

/// The map 0 of a world which has given out no other, of this scale, with one coloured pixel.
fn charted(scale: u8, locked: bool) -> Tag {
    let mut data = MapData::new("minecraft:overworld", [1600.0, 2400.0], scale);
    data.locked = locked;
    data.colors[5] = 34;
    data.write()
}

/// A player at a cartography table with these stacks in the slots of their inventory, the map 0
/// being as `data`.
fn open(data: &Tag, stacks: &[(usize, Stack)]) -> (Game, i32) {
    let (mut game, id) = world(GameType::Survival, &[(AT, Block::CARTOGRAPHY_TABLE)]);
    let mut last = Compound::new();
    last.insert("map", Tag::Int(0));
    assert!(game.load_map_counter(&Tag::Compound(last)));
    for (slot, stack) in stacks {
        let inventory = game.players.get_mut(&id).unwrap().player.inventory_mut();
        assert!(inventory.replace(*slot, stack.clone()));
    }
    // The map is asked for by who carries it.
    game.tick();
    assert_eq!(game.take_map_requests(), [0]);
    game.map_read(0, Some(data));
    packets(&mut game, id);
    use_block(&mut game, id, AT, false);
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

/// The map in the storage and `count` of `addition` beside it, both shift-clicked in.
fn loaded(data: &Tag, maps: i32, addition: Item, count: i32) -> (Game, i32) {
    let stacks = [
        (BAG, map(0, maps)),
        (BAG + 1, Stack::plain(addition, count)),
    ];
    let (mut game, id) = open(data, &stacks);
    click(&mut game, id, 3, 0, QuickMove);
    click(&mut game, id, 4, 0, QuickMove);
    (game, id)
}

/// The item, count, map and pending step of the stack of a menu slot.
fn at(game: &Game, id: i32, menu: usize) -> Option<(Item, i32, Option<i32>)> {
    let inventory = game.players[&id].player.inventory();
    match &inventory.slots[inventory.slot_at(menu).unwrap()] {
        Slot::Stack(stack) => Some(shown(stack)),
        _ => None,
    }
}

fn shown(stack: &Stack) -> (Item, i32, Option<i32>) {
    assert_eq!(stack.component("map_post_processing"), None, "{stack:?}");
    (stack.kind.item, stack.count, stack.kind.map)
}

fn cursor(game: &Game, id: i32) -> Option<(Item, i32, Option<i32>)> {
    game.players[&id]
        .player
        .inventory()
        .cursor
        .as_ref()
        .map(shown)
}

/// The maps written since the last call, but for the counter, and what the counter says.
fn saved(game: &mut Game) -> (Vec<(i32, MapData)>, Option<i32>) {
    let (mut maps, mut last) = (Vec::new(), None);
    for (id, data) in game.take_maps() {
        match id {
            Some(0) => {}
            Some(id) => maps.push((id, MapData::read(&data).unwrap())),
            None => {
                let Tag::Compound(data) = data else {
                    panic!("{data:?}");
                };
                last = data.get("map").and_then(Tag::as_int);
            }
        }
    }
    (maps, last)
}

/// How many of the sound of the table were heard, from the table.
fn heard(game: &mut Game, id: i32) -> usize {
    let sound = i32::from(SoundEvent::UI_CARTOGRAPHY_TABLE_TAKE_RESULT.id());
    let at = [AT[0] * 8 + 4, AT[2] * 8 + 4];
    let taken = |packet: &Clientbound| {
        matches!(packet, Clientbound::Sound(s) if s.sound.registered() == Some(sound)
            && [s.x, s.z] == at && s.source.0 == 4 && (s.volume, s.pitch) == (1.0, 1.0))
    };
    packets(game, id).iter().filter(|p| taken(p)).count()
}

/// The last thing the client was told the result slot holds.
fn preview(game: &mut Game, id: i32) -> Option<ItemStack> {
    game.tick();
    let sent = packets(game, id).into_iter();
    let mut contents = sent.filter_map(|packet| match packet {
        Clientbound::ContainerSetContent(content) => Some(content.items.0[2].clone()),
        _ => None,
    });
    contents.next_back()
}

#[test]
fn a_right_click_opens_the_table() {
    let (mut game, id) = open(&charted(0, false), &[(BAG, map(0, 1))]);
    let opened = packets(&mut game, id)
        .iter()
        .find_map(|packet| match packet {
            Clientbound::OpenScreen(open) => Some(open.menu),
            _ => None,
        });
    assert_eq!(opened, Some(VarInt(24)));
    assert_eq!(game.players[&id].player.inventory().menu_len(), 39);
}

/// The client draws the preview from the map of the result and from what is to be done to it.
#[test]
fn the_preview_says_what_will_be_done_to_which_map() {
    for (addition, post) in [(Item::PAPER, 1), (Item::GLASS_PANE, 0), (Item::MAP, -1)] {
        let (mut game, id) = loaded(&charted(0, false), 1, addition, 1);
        let result = preview(&mut game, id).unwrap();
        assert_eq!(result.item, Item::FILLED_MAP);
        assert_eq!(result.count, if post < 0 { 2 } else { 1 });
        let steps: Vec<i32> = result
            .added
            .iter()
            .filter_map(|component| match component {
                Component::MapPostProcessing(step) => Some(step.0),
                _ => None,
            })
            .collect();
        assert_eq!(steps, Vec::from_iter((post >= 0).then_some(post)));
        assert_eq!(saved(&mut game).1, None, "a preview gives out no id");
    }
}

#[test]
fn paper_gives_a_blank_map_twice_as_wide() {
    let (mut game, id) = loaded(&charted(1, false), 1, Item::PAPER, 2);
    packets(&mut game, id);
    click(&mut game, id, 2, 0, Pickup);
    assert_eq!(cursor(&game, id), Some((Item::FILLED_MAP, 1, Some(1))));
    assert_eq!(heard(&mut game, id), 1);
    assert_eq!(
        (at(&game, id, 0), at(&game, id, 1)),
        (None, Some((Item::PAPER, 1, None)))
    );
    let (maps, last) = saved(&mut game);
    assert_eq!(last, Some(1));
    let [(1, new)] = &maps[..] else {
        panic!("{maps:?}");
    };
    let old = MapData::read(&charted(1, false)).unwrap();
    assert_eq!((new.scale, new.locked), (2, false));
    let around = MapData::new("minecraft:overworld", old.center.map(f64::from), 2);
    assert_eq!(new.center, around.center);
    assert!(new.colors.iter().all(|&color| color == 0));
}

#[test]
fn a_pane_gives_a_locked_copy_which_nothing_more_is_done_to() {
    let (mut game, id) = loaded(&charted(2, false), 1, Item::GLASS_PANE, 1);
    click(&mut game, id, 2, 0, QuickMove);
    // The result goes from the end of the hotbar.
    assert_eq!(at(&game, id, 38), Some((Item::FILLED_MAP, 1, Some(1))));
    let (maps, _) = saved(&mut game);
    let [(1, new)] = &maps[..] else {
        panic!("{maps:?}");
    };
    assert_eq!((new.scale, new.locked, new.colors[5]), (2, true, 34));
    let old = MapData::read(&charted(2, false)).unwrap();
    assert_eq!(new.center, old.center);
    for (addition, result) in [
        (Item::PAPER, false),
        (Item::GLASS_PANE, false),
        (Item::MAP, true),
    ] {
        let (mut game, id) = loaded(&charted(2, true), 1, addition, 1);
        assert_eq!(at(&game, id, 2).is_some(), result, "{addition:?}");
        assert_eq!(saved(&mut game).1, None);
    }
}

#[test]
fn an_empty_map_copies_and_the_widest_is_not_widened() {
    let (mut game, id) = loaded(&charted(4, false), 1, Item::MAP, 1);
    click(&mut game, id, 2, 0, Pickup);
    assert_eq!(cursor(&game, id), Some((Item::FILLED_MAP, 2, Some(0))));
    assert_eq!((at(&game, id, 0), at(&game, id, 1)), (None, None));
    assert_eq!(saved(&mut game).1, None);
    for (scale, result) in [(3, true), (4, false)] {
        let (game, id) = loaded(&charted(scale, false), 1, Item::PAPER, 1);
        assert_eq!(at_result(&game, id), result, "{scale}");
    }
}

fn at_result(game: &Game, id: i32) -> bool {
    let inventory = game.players[&id].player.inventory();
    inventory.slots[inventory.slot_at(2).unwrap()] != Slot::Empty
}

#[test]
fn an_unknown_map_and_a_map_without_an_id_give_nothing() {
    let paper = Stack::plain(Item::PAPER, 1);
    let stacks = [
        (BAG, map(7, 1)),
        (BAG + 1, paper),
        (BAG + 2, Stack::plain(Item::FILLED_MAP, 1)),
    ];
    let (mut game, id) = open(
        &charted(0, false),
        &[stacks[..].to_vec(), vec![(BAR, map(0, 1))]].concat(),
    );
    click(&mut game, id, 3, 0, QuickMove);
    click(&mut game, id, 4, 0, QuickMove);
    assert!(!at_result(&game, id));
    // Without an id it does not go into the slot of the map.
    click(&mut game, id, 0, 0, QuickMove);
    click(&mut game, id, 5, 0, QuickMove);
    assert_eq!(at(&game, id, 0), None);
}

/// Each way of taking the result gives a new map, one id each.
#[test]
fn every_way_of_taking_draws_up_the_map() {
    let new = |id| Some((Item::FILLED_MAP, 1, Some(id)));
    // A number key.
    let (mut game, id) = loaded(&charted(0, false), 1, Item::PAPER, 1);
    click(&mut game, id, 2, 4, Swap);
    assert_eq!(at(&game, id, 34), new(1));
    assert_eq!(saved(&mut game).1, Some(1));
    // The drop key, then with all: one map for each sheet.
    for (button, taken) in [(0, 1), (1, 3)] {
        let (mut game, id) = loaded(&charted(0, false), 3, Item::PAPER, 3);
        click(&mut game, id, 2, button, Throw);
        let dropped: Vec<_> = game
            .entities
            .store
            .of::<crate::item_entity::ItemEntity>()
            .iter()
            .map(|item| shown(&item.stack))
            .collect();
        let expected: Vec<_> = (1..=taken).filter_map(new).collect();
        assert_eq!(dropped.len(), expected.len());
        assert!(
            expected.iter().all(|map| dropped.contains(map)),
            "{dropped:?}"
        );
        let (maps, last) = saved(&mut game);
        assert_eq!((maps.len(), last), (taken as usize, Some(taken)));
        assert_eq!(heard(&mut game, id), 1, "once a tick");
    }
    // A shift-click takes as long as there is paper.
    let (mut game, id) = loaded(&charted(0, false), 3, Item::PAPER, 2);
    click(&mut game, id, 2, 0, QuickMove);
    assert_eq!((at(&game, id, 38), at(&game, id, 37)), (new(1), new(2)));
    assert_eq!(at(&game, id, 0), Some((Item::FILLED_MAP, 1, Some(0))));
}

#[test]
fn a_creative_clone_is_a_new_map_and_costs_nothing() {
    let (mut game, id) = loaded(&charted(0, false), 1, Item::PAPER, 1);
    let playing = game.players.get_mut(&id).unwrap();
    playing.player.game_mode = GameType::Creative;
    playing.player.abilities.instabuild = true;
    click(&mut game, id, 2, 2, Middle);
    assert_eq!(cursor(&game, id), Some((Item::FILLED_MAP, 64, Some(1))));
    assert_eq!(at(&game, id, 1), Some((Item::PAPER, 1, None)));
    assert_eq!(saved(&mut game).1, Some(1));
}

#[test]
fn closing_gives_the_inputs_back_and_no_result() {
    let (mut game, id) = loaded(&charted(0, false), 1, Item::PAPER, 1);
    game.input(id, Input::CloseContainer).unwrap();
    let inventory = game.players[&id].player.inventory();
    let held: Vec<_> = inventory
        .slots
        .iter()
        .filter_map(|slot| match slot {
            Slot::Stack(stack) => Some(shown(stack)),
            _ => None,
        })
        .collect();
    assert_eq!(held.len(), 2, "{held:?}");
    assert_eq!(saved(&mut game).1, None);
}

/// Two takings within a tick are heard once, the next tick's is heard again.
#[test]
fn the_taking_is_heard_once_a_tick() {
    let (mut game, id) = loaded(&charted(0, false), 3, Item::MAP, 3);
    heard(&mut game, id);
    click(&mut game, id, 2, 0, Throw);
    click(&mut game, id, 2, 0, Throw);
    assert_eq!(at(&game, id, 1), Some((Item::MAP, 1, None)));
    assert_eq!(heard(&mut game, id), 1);
    game.tick();
    click(&mut game, id, 2, 0, Throw);
    assert_eq!(heard(&mut game, id), 1);
}

/// A map which is only on the cursor when it is put in by the mouse is known to the table.
#[test]
fn a_map_put_in_by_the_mouse_shows_its_preview() {
    let stacks = [(BAG, map(0, 1)), (BAG + 1, Stack::plain(Item::PAPER, 1))];
    let (mut game, id) = open(&charted(0, false), &stacks);
    click(&mut game, id, 4, 0, QuickMove);
    click(&mut game, id, 3, 0, Pickup);
    game.tick();
    click(&mut game, id, 0, 0, Pickup);
    let inventory = game.players[&id].player.inventory();
    let Slot::Stack(result) = &inventory.slots[inventory.slot_at(2).unwrap()] else {
        panic!("no preview");
    };
    assert_eq!(result.component("map_post_processing"), Some(&Tag::Int(1)));
}

/// The components of the preview are in the order of their ids, as those of any stack sent,
/// whatever follows that of the step.
#[test]
fn the_components_of_the_preview_are_in_order() {
    let effects = Some(Tag::List(Vec::new()));
    let charted_map = map(0, 1).with_component("suspicious_stew_effects", effects);
    let stacks = [(BAG, charted_map), (BAG + 1, Stack::plain(Item::PAPER, 1))];
    let (mut game, id) = open(&charted(0, false), &stacks);
    click(&mut game, id, 3, 0, QuickMove);
    click(&mut game, id, 4, 0, QuickMove);
    let shown = preview(&mut game, id).expect("no preview");
    let ids: Vec<_> = shown.added.iter().map(|added| added.kind().id()).collect();
    // `map_id`, `map_post_processing`, `suspicious_stew_effects`.
    assert_eq!(ids, [49, 51, 56]);
}

#[test]
fn a_chart_taken_from_the_table_counts_no_craft() {
    let (mut game, id) = loaded(&charted(0, false), 1, Item::PAPER, 1);
    click(&mut game, id, 2, 0, Pickup);
    assert!(cursor(&game, id).is_some());
    let stat = crate::stats::Stat::of(blazerod_data::StatType::CRAFTED, Item::FILLED_MAP.id());
    assert_eq!(game.players[&id].player.statistics.get(stat), 0);
}
