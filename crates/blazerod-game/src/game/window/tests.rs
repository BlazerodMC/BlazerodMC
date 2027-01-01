use blazerod_data::{Block, Item};
use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::BlockPos;
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::serverbound::{ContainerInput, Direction, PlayerActionKind};
use blazerod_world::save::GameType;

use crate::game::movement::tests::{FLOOR, packets, world};
use crate::game::{Game, Input, SHIFT};
use crate::inventory::{Inventory, Slot, Stack};
use crate::world_change::UPDATE_ALL;

const TABLE: [i32; 3] = [2, FLOOR as i32, 0];
/// Menu slots of a crafting table.
const GRID: [i16; 9] = [1, 2, 3, 4, 5, 6, 7, 8, 9];
const STORAGE: i16 = 10;
/// The `Inventory` slot of the first cell of the table's grid.
const CELL: usize = 47;
const OWN_CELL: usize = 42;
const PLANKS: &str = "minecraft:oak_planks";
const STICK: &str = "minecraft:stick";

pub(crate) fn inventory(stacks: &[(i8, &str, i32)]) -> Inventory {
    let entry = |&(slot, item, count): &(i8, &str, i32)| {
        let mut entry = Compound::new();
        entry.insert("Slot", Tag::Byte(slot));
        entry.insert("id", Tag::String(item.into()));
        entry.insert("count", Tag::Int(count));
        Tag::Compound(entry)
    };
    let mut file = Compound::new();
    file.insert("Inventory", Tag::List(stacks.iter().map(entry).collect()));
    Inventory::read(&file)
}

/// A player with these stacks next to a crafting table.
fn player(mode: GameType, stacks: &[(i8, &str, i32)]) -> (Game, i32) {
    let (mut game, id) = world(mode, &[(TABLE, Block::CRAFTING_TABLE)]);
    let player = &mut game.players.get_mut(&id).unwrap().player;
    *player.inventory_mut() = inventory(stacks);
    (game, id)
}

fn survival(stacks: &[(i8, &str, i32)]) -> (Game, i32) {
    player(GameType::Survival, stacks)
}

fn use_table(game: &mut Game, id: i32, offhand: bool) {
    use_block(game, id, TABLE, offhand);
}

pub(crate) fn use_block(game: &mut Game, id: i32, [x, y, z]: [i32; 3], offhand: bool) {
    let input = Input::UseItemOn {
        position: BlockPos { x, y, z },
        face: Direction::Up,
        cursor: [0.5, 1.0, 0.5],
        sequence: 1,
        offhand,
    };
    game.input(id, input).unwrap();
}

fn click(game: &mut Game, id: i32, container: i32, slot: i16, button: i8, input: ContainerInput) {
    let input = Input::Click {
        container,
        slot,
        button,
        input,
        seen: Default::default(),
    };
    game.input(id, input).unwrap();
}

pub(crate) fn left(game: &mut Game, id: i32, slot: i16) {
    let window = game.players[&id].window_id();
    click(game, id, window, slot, 0, ContainerInput::Pickup);
}

fn right(game: &mut Game, id: i32, slot: i16) {
    let window = game.players[&id].window_id();
    click(game, id, window, slot, 1, ContainerInput::Pickup);
}

fn held(game: &Game, id: i32, slot: usize) -> Option<(&'static str, i32)> {
    match &game.players[&id].player.inventory().slots[slot] {
        Slot::Stack(stack) => Some((stack.kind.item.name(), stack.count)),
        _ => None,
    }
}

pub(crate) fn window(game: &Game, id: i32) -> i32 {
    game.players[&id].window_id()
}

/// What the client is told of windows: `open <id> <menu>`, `close <id>`, `content <id>`.
pub(crate) fn told(game: &mut Game, id: i32) -> Vec<String> {
    let name = |packet: Clientbound| match packet {
        Clientbound::OpenScreen(open) => {
            Some(format!("open {} {}", open.container_id.0, open.menu.0))
        }
        Clientbound::ContainerClose(close) => Some(format!("close {}", close.container_id.0)),
        Clientbound::ContainerSetContent(content) => {
            Some(format!("content {}", content.container_id.0))
        }
        _ => None,
    };
    packets(game, id).into_iter().filter_map(name).collect()
}

/// The slots sent alone: the window, the slot and the count.
pub(crate) fn alone(packets: &[Clientbound]) -> Vec<(i32, i16, i32)> {
    let slots = packets.iter().filter_map(|packet| match packet {
        Clientbound::ContainerSetSlot(p) => Some((p.container_id.0, p.slot, p.item.count)),
        _ => None,
    });
    slots.collect()
}

#[test]
fn a_right_click_opens_the_table_and_shows_its_slots() {
    let (mut game, id) = survival(&[(9, PLANKS, 3), (0, STICK, 2)]);
    packets(&mut game, id);
    use_table(&mut game, id, false);
    game.tick();
    assert_eq!(told(&mut game, id), ["open 1 13", "content 1"]);
    assert_eq!(window(&game, id), 1);
    let shown = game.players[&id].player.inventory().menu();
    // Storage from slot 10, hotbar from slot 37.
    let at = |slot: usize| (shown[slot].item, shown[slot].count);
    let item = |name| Item::from_name(name).unwrap();
    assert_eq!(at(10), (item(PLANKS), 3));
    assert_eq!(at(37), (item(STICK), 2));
}

#[test]
fn a_pickaxe_is_crafted_at_the_table_and_the_grid_given_back_on_close() {
    let (mut game, id) = survival(&[(9, PLANKS, 5), (10, STICK, 3)]);
    use_table(&mut game, id, false);
    left(&mut game, id, STORAGE);
    for slot in [GRID[0], GRID[1], GRID[2]] {
        right(&mut game, id, slot);
    }
    left(&mut game, id, STORAGE);
    left(&mut game, id, STORAGE + 1);
    for slot in [GRID[4], GRID[7]] {
        right(&mut game, id, slot);
    }
    left(&mut game, id, STORAGE + 1);
    left(&mut game, id, 0);
    assert_eq!(
        game.players[&id]
            .player
            .inventory()
            .cursor
            .as_ref()
            .map(|s| s.kind.item),
        Item::from_name("minecraft:wooden_pickaxe")
    );
    assert_eq!(held(&game, id, CELL), None);
    // Put away, then one plank left on the grid.
    left(&mut game, id, STORAGE + 2);
    left(&mut game, id, STORAGE);
    left(&mut game, id, GRID[8]);
    game.input(id, Input::CloseContainer).unwrap();
    assert_eq!(window(&game, id), 0);
    assert_eq!(held(&game, id, 11), Some(("minecraft:wooden_pickaxe", 1)));
    assert_eq!(held(&game, id, 0), Some((PLANKS, 2)));
    assert_eq!(held(&game, id, CELL + 8), None);
}

#[test]
fn clicks_of_another_window_or_out_of_range_change_nothing() {
    let (mut game, id) = survival(&[(9, PLANKS, 5)]);
    use_table(&mut game, id, false);
    let before = game.players[&id].player.inventory();
    for (container, slot) in [(0, 10), (2, 10), (-1, 10), (1, 46), (1, 1000), (1, -1)] {
        click(&mut game, id, container, slot, 0, ContainerInput::Pickup);
        assert_eq!(
            game.players[&id].player.inventory(),
            before,
            "{container} {slot}"
        );
    }
    // Once closed, the old window is ignored.
    game.input(id, Input::CloseContainer).unwrap();
    click(&mut game, id, 1, STORAGE, 0, ContainerInput::Pickup);
    assert!(game.players[&id].player.inventory().cursor.is_none());
}

#[test]
fn a_second_table_is_opened_over_the_first() {
    let (mut game, id) = survival(&[(9, PLANKS, 1), (10, STICK, 1)]);
    use_table(&mut game, id, false);
    left(&mut game, id, STORAGE);
    left(&mut game, id, GRID[0]);
    left(&mut game, id, STORAGE + 1);
    packets(&mut game, id);
    use_table(&mut game, id, false);
    game.tick();
    assert_eq!(told(&mut game, id), ["close 1", "open 2 13", "content 2"]);
    // The cursor into the first free slot, then the grid into the next one.
    assert_eq!(held(&game, id, 0), Some((STICK, 1)));
    assert_eq!(held(&game, id, 1), Some((PLANKS, 1)));
    assert_eq!(held(&game, id, CELL), None);
}

#[test]
fn window_ids_go_from_1_to_100() {
    let (mut game, id) = survival(&[]);
    for expected in (1..=100).chain(1..=2) {
        use_table(&mut game, id, false);
        assert_eq!(window(&game, id), expected);
    }
}

#[test]
fn a_table_broken_or_left_behind_closes_the_window() {
    for broken in [true, false] {
        let (mut game, id) = survival(&[(9, PLANKS, 5)]);
        use_table(&mut game, id, false);
        left(&mut game, id, STORAGE);
        left(&mut game, id, GRID[0]);
        packets(&mut game, id);
        if broken {
            let air = Block::AIR.default_state();
            game.chunks.change_block(TABLE, air, UPDATE_ALL);
        } else {
            game.players.get_mut(&id).unwrap().player.position[0] -= 20.0;
        }
        // A click before the tick is already refused.
        left(&mut game, id, GRID[0]);
        assert_eq!(held(&game, id, CELL), Some((PLANKS, 5)));
        game.tick();
        assert_eq!(told(&mut game, id), ["close 1", "content 0"], "{broken}");
        assert_eq!(held(&game, id, 0), Some((PLANKS, 5)));
        assert_eq!(window(&game, id), 0);
    }
}

#[test]
fn sneaking_with_something_in_hand_places_against_the_table() {
    let (mut game, id) = survival(&[(0, PLANKS, 5)]);
    let sneak = |game: &mut Game| {
        let data = &mut game.players.get_mut(&id).unwrap().body.data;
        data.set_flag(SHIFT, true);
    };
    sneak(&mut game);
    use_table(&mut game, id, false);
    assert_eq!(window(&game, id), 0);
    assert_eq!(held(&game, id, 0), Some((PLANKS, 4)));
    // With both hands empty, it opens all the same.
    let (mut game, id) = survival(&[(9, PLANKS, 5)]);
    let data = &mut game.players.get_mut(&id).unwrap().body.data;
    data.set_flag(SHIFT, true);
    use_table(&mut game, id, false);
    assert_eq!(window(&game, id), 1);
}

#[test]
fn the_off_hand_places_and_does_not_open() {
    let (mut game, id) = survival(&[]);
    let off = inventory(&[(1, PLANKS, 5)]).slots[1].clone();
    game.players
        .get_mut(&id)
        .unwrap()
        .player
        .inventory_mut()
        .slots[40] = off;
    use_table(&mut game, id, true);
    assert_eq!(window(&game, id), 0);
    assert_eq!(held(&game, id, 40), Some((PLANKS, 4)));
}

#[test]
fn a_spectator_sees_the_table_and_cannot_click() {
    let (mut game, id) = player(GameType::Spectator, &[(9, PLANKS, 5)]);
    use_table(&mut game, id, false);
    assert_eq!(window(&game, id), 1);
    left(&mut game, id, STORAGE);
    assert!(game.players[&id].player.inventory().cursor.is_none());
}

#[test]
fn adventure_mode_opens_tables() {
    let (mut game, id) = player(GameType::Adventure, &[]);
    use_table(&mut game, id, false);
    assert_eq!(window(&game, id), 1);
}

#[test]
fn a_save_takes_both_grids_back_and_a_leave_drops_them() {
    let (mut game, id) = survival(&[(9, PLANKS, 2), (10, STICK, 2)]);
    // One plank left in the grid of the inventory, as only a modified client does.
    left(&mut game, id, 9);
    right(&mut game, id, 1);
    left(&mut game, id, 9);
    use_table(&mut game, id, false);
    left(&mut game, id, STORAGE + 1);
    right(&mut game, id, GRID[0]);
    let (uuid, _, saved) = game.save_players().next().unwrap();
    let back = Inventory::read(&saved.save(uuid));
    let count = |slot: usize| match &back.slots[slot] {
        Slot::Stack(stack) => stack.count,
        _ => 0,
    };
    assert_eq!((0..36).map(count).sum::<i32>(), 4);
    assert_eq!(held(&game, id, OWN_CELL), Some((PLANKS, 1)));
    assert_eq!(held(&game, id, CELL), Some((STICK, 1)));
    let (_, left) = game.leave(id).unwrap();
    let inventory = left.inventory();
    assert!(inventory.is_put_away());
    // The plank left in its slot alone.
    let kept = inventory.slots[..36].iter().filter(|s| **s != Slot::Empty);
    assert_eq!(kept.count(), 1);
    // The cursor, then both grids.
    let stick = ("minecraft:stick", 1);
    assert_eq!(
        on_the_ground(&game),
        [stick, ("minecraft:oak_planks", 1), stick]
    );
}

#[test]
fn closing_the_table_leaves_the_grid_of_the_inventory() {
    let (mut game, id) = survival(&[(9, PLANKS, 2)]);
    left(&mut game, id, 9);
    right(&mut game, id, 1);
    left(&mut game, id, 9);
    use_table(&mut game, id, false);
    game.input(id, Input::CloseContainer).unwrap();
    assert_eq!(held(&game, id, OWN_CELL), Some((PLANKS, 1)));
}

pub(super) fn on_the_ground(game: &Game) -> Vec<(&'static str, i32)> {
    let items = game.items().iter();
    items
        .map(|item| (item.stack.kind.item.name(), item.stack.count))
        .collect()
}

#[test]
fn what_is_picked_up_is_sent_in_the_table_window() {
    let (mut game, id) = survival(&[]);
    use_table(&mut game, id, false);
    for _ in 0..20 {
        game.tick();
    }
    packets(&mut game, id);
    let feet = game.players[&id].player.position.map(|c| c.floor() as i32);
    let [x, y, z] = feet;
    let stack = inventory(&[(0, PLANKS, 2)]).slots[0].clone();
    let Slot::Stack(stack) = stack else {
        panic!("no stack");
    };
    game.pop_resource(BlockPos { x, y, z }, stack);
    let mut sent = Vec::new();
    for _ in 0..40 {
        game.tick();
        sent.extend(packets(&mut game, id));
    }
    assert_eq!(held(&game, id, 0), Some((PLANKS, 2)));
    // With the numbers of the table's window.
    assert_eq!(alone(&sent), [(1, 37, 2)]);
}

#[test]
fn what_is_dropped_or_finds_no_room_at_the_table_lies_on_the_ground() {
    let full: Vec<(i8, &str, i32)> = (0..36).map(|slot| (slot, "minecraft:dirt", 64)).collect();
    let (mut game, id) = survival(&full);
    use_table(&mut game, id, false);
    // Outside the window, then the drop key.
    left(&mut game, id, STORAGE);
    click(&mut game, id, 1, -999, 1, ContainerInput::Pickup);
    assert_eq!(on_the_ground(&game), [("minecraft:dirt", 1)]);
    left(&mut game, id, STORAGE);
    click(&mut game, id, 1, STORAGE, 0, ContainerInput::Throw);
    assert_eq!(on_the_ground(&game).len(), 2);
    // A grid left when the next table is opened, with no room for it.
    left(&mut game, id, STORAGE + 1);
    left(&mut game, id, GRID[0]);
    let dirt = game.players[&id].player.inventory().slots[9].clone();
    game.players
        .get_mut(&id)
        .unwrap()
        .player
        .inventory_mut()
        .slots[10] = dirt;
    use_table(&mut game, id, false);
    // Two of the 64 found room on each of the two stacks of 62.
    assert_eq!(on_the_ground(&game).last(), Some(&("minecraft:dirt", 60)));
    assert_eq!(held(&game, id, CELL), None);
}

#[test]
fn leaving_with_a_table_open_drops_the_cursor_then_the_grid() {
    let (mut game, id) = survival(&[(9, PLANKS, 2), (10, STICK, 1)]);
    use_table(&mut game, id, false);
    left(&mut game, id, STORAGE);
    left(&mut game, id, GRID[0]);
    left(&mut game, id, STORAGE + 1);
    let (uuid, _, saved) = game.save_players().next().unwrap();
    let back = Inventory::read(&saved.save(uuid));
    assert!(back.slots[..36].iter().any(|slot| *slot != Slot::Empty));
    let (_, saved) = game.leave(id).unwrap();
    let inventory = saved.inventory();
    assert!(inventory.is_put_away() && inventory.bench.is_none());
    assert!(inventory.slots[..36].iter().all(|s| *s == Slot::Empty));
    assert_eq!(
        on_the_ground(&game),
        [("minecraft:stick", 1), ("minecraft:oak_planks", 2)]
    );
}

#[test]
fn a_slot_to_resend_is_sent_in_the_table_window() {
    let (mut game, id) = survival(&[]);
    use_table(&mut game, id, false);
    for _ in 0..20 {
        game.tick();
    }
    packets(&mut game, id);
    // The drop key with an empty hand: the client is told its held slot again.
    let drop = Input::Action {
        action: PlayerActionKind::DropItem,
        position: BlockPos { x: 0, y: 0, z: 0 },
        face: 0,
        sequence: 0,
    };
    game.input(id, drop).unwrap();
    game.tick();
    assert_eq!(alone(&packets(&mut game, id)), [(1, 37, 0)]);
}

#[test]
fn a_save_takes_the_table_grid_alone() {
    let (mut game, id) = survival(&[(9, PLANKS, 2)]);
    use_table(&mut game, id, false);
    left(&mut game, id, STORAGE);
    left(&mut game, id, GRID[0]);
    let (uuid, _, saved) = game.save_players().next().unwrap();
    let back = Inventory::read(&saved.save(uuid));
    assert!(back.slots[..36].iter().any(|slot| *slot != Slot::Empty));
}

#[test]
fn a_window_stays_open_4_blocks_past_the_reach() {
    // The eye is 0.62 above the table: 8.5 blocks from it are reached 8.48 to its side.
    for (x, open) in [(-6.45, true), (-6.5, false)] {
        let (mut game, id) = survival(&[]);
        use_table(&mut game, id, false);
        game.players.get_mut(&id).unwrap().player.position[0] = x;
        game.tick();
        assert_eq!(window(&game, id) != 0, open, "{x}");
    }
}

#[test]
fn a_spectator_opens_a_table_with_any_click() {
    for (offhand, sneaks) in [(true, false), (false, true)] {
        let (mut game, id) = player(GameType::Spectator, &[(0, STICK, 1)]);
        game.input(id, Input::Sneak(sneaks)).unwrap();
        use_table(&mut game, id, offhand);
        assert_eq!(window(&game, id), 1, "{offhand} {sneaks}");
    }
}

#[test]
fn sneaking_with_the_off_hand_alone_full_does_not_open() {
    let (mut game, id) = survival(&[(9, STICK, 1)]);
    let slots = &mut game
        .players
        .get_mut(&id)
        .unwrap()
        .player
        .inventory_mut()
        .slots;
    // The off hand.
    slots.swap(9, 40);
    game.input(id, Input::Sneak(true)).unwrap();
    use_table(&mut game, id, false);
    assert_eq!(window(&game, id), 0);
}

/// The storage falls at the death, the window when the body is removed, and the one who respawns
/// is in their own inventory, next to the table or not.
#[test]
fn a_death_at_the_table_drops_all_once_and_closes_the_window() {
    for full in [true, false] {
        let (mut game, id) = survival(&[(9, PLANKS, 5), (10, STICK, 3), (0, "minecraft:stone", 7)]);
        if full {
            // Two planks in the grid of the inventory, one in the table's, two on the cursor.
            left(&mut game, id, 9);
            right(&mut game, id, 1);
            right(&mut game, id, 2);
            left(&mut game, id, 9);
        }
        use_table(&mut game, id, false);
        if full {
            left(&mut game, id, STORAGE);
            right(&mut game, id, GRID[4]);
        }
        assert_eq!(window(&game, id), 1);
        assert!(game.hurt(id, "minecraft:generic_kill", 1000.0));
        for _ in 0..20 {
            game.tick();
        }
        assert_eq!(window(&game, id), 0, "{full}");
        assert!(game.players[&id].player.inventory().bench.is_none());
        let mut total = std::collections::BTreeMap::new();
        for (item, count) in on_the_ground(&game) {
            *total.entry(item).or_insert(0) += count;
        }
        let all = [(PLANKS, 5), (STICK, 3), ("minecraft:stone", 7)];
        assert_eq!(total, all.into_iter().collect(), "{full}");
        let empty = |game: &Game| (0..56).all(|slot| held(game, id, slot).is_none());
        assert!(empty(&game));

        told(&mut game, id);
        game.input(id, Input::ClientCommand(0)).unwrap();
        for _ in 0..3 {
            game.tick();
        }
        assert_eq!(game.players[&id].player.health, 20.0);
        assert!(empty(&game));
        assert_eq!(told(&mut game, id), ["content 0"]);
        // Their own window answers, and the next table opened is the first again.
        *game.players.get_mut(&id).unwrap().player.inventory_mut() = inventory(&[(9, STICK, 1)]);
        left(&mut game, id, 9);
        assert!(game.players[&id].player.inventory().cursor.is_some());
    }
}

/// What the cursor holds.
fn carried(game: &Game, id: i32) -> Option<Stack> {
    game.players[&id].player.inventory().cursor.clone()
}

#[test]
fn a_map_extended_at_the_table_gets_its_own_id_when_taken() {
    let (mut game, id) = survival(&[(0, "minecraft:paper", 8)]);
    let old = game.maps.create("minecraft:overworld", [0.0, 0.0]);
    let map = Stack::plain(Item::FILLED_MAP, 1).with_component("map_id", Some(Tag::Int(old)));
    game.players
        .get_mut(&id)
        .unwrap()
        .player
        .inventory_mut()
        .slots[1] = Slot::Stack(map);
    use_table(&mut game, id, false);
    left(&mut game, id, 37);
    for cell in [1, 2, 3, 4, 6, 7, 8, 9] {
        right(&mut game, id, cell);
    }
    left(&mut game, id, 38);
    left(&mut game, id, 5);
    left(&mut game, id, 0);
    let taken = carried(&game, id).expect("the wider map");
    let new = taken.kind.map.expect("a map");
    assert_ne!(new, old);
    assert_eq!(taken.component("map_post_processing"), None);
    assert_eq!(game.maps.data(new).map(|data| data.scale), Some(1));
}

/// The book which is copied stays in the grid.
#[test]
fn a_copied_book_stays_where_it_is() {
    let (mut game, id) = survival(&[(0, "minecraft:writable_book", 1)]);
    let mut writing = Compound::new();
    writing.insert("title", Tag::String("t".into()));
    let book = Stack::plain(Item::WRITTEN_BOOK, 1)
        .with_component("written_book_content", Some(Tag::Compound(writing)));
    let inventory = game.players.get_mut(&id).unwrap().player.inventory_mut();
    inventory.slots[1] = Slot::Stack(book.clone());
    use_table(&mut game, id, false);
    left(&mut game, id, 37);
    left(&mut game, id, 1);
    left(&mut game, id, 38);
    left(&mut game, id, 2);
    left(&mut game, id, 0);
    let copy = carried(&game, id).expect("a copy");
    let written = copy.component("written_book_content");
    let Some(Tag::Compound(written)) = written else {
        panic!("{written:?}");
    };
    assert_eq!(written.get("generation"), Some(&Tag::Int(1)));
    left(&mut game, id, 39);
    // The original lies in its cell, the empty book is used up.
    left(&mut game, id, 2);
    assert_eq!(carried(&game, id), Some(book));
    left(&mut game, id, 1);
}
