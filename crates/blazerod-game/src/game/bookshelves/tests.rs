use blazerod_data::{Block, BlockState, Item, properties};
use blazerod_nbt::Tag;
use blazerod_protocol::BlockPos;
use blazerod_protocol::play::serverbound::Direction as Face;
use blazerod_world::save::GameType;

use crate::collision::BlockView;
use crate::game::Game;
use crate::game::movement::tests::world;
use crate::game::place::Click;
use crate::inventory::{OFFHAND, Slot, Stack};
use crate::world_change::UPDATE_ALL;

/// The flat world of the tests has stone up to -61: the bookshelf stands one above.
const Y: i32 = -59;
const AT: [i32; 3] = [1, Y, 0];

fn run(game: &mut Game, ticks: u32) {
    for _ in 0..ticks {
        game.tick();
    }
}

fn stack(item: Item, count: i32) -> Stack {
    crate::crafting::stack(item, count, None)
}

fn put(game: &mut Game, id: i32, slot: Option<usize>, item: Item, count: i32) {
    let playing = game.players.get_mut(&id).unwrap();
    let slot = slot.unwrap_or(usize::from(playing.player.selected_slot));
    playing.player.inventory_mut().slots[slot] = Slot::Stack(stack(item, count));
}

fn held(game: &Game, id: i32) -> Option<(Item, i32)> {
    let playing = &game.players[&id];
    let slot = usize::from(playing.player.selected_slot);
    match &playing.player.inventory().slots[slot] {
        Slot::Stack(stack) => Some((stack.kind.item, stack.count)),
        _ => None,
    }
}

/// A bookshelf facing north, the player before it.
fn shelf(mode: GameType) -> (Game, i32) {
    let (mut game, id) = world(mode, &[]);
    let state = Block::CHISELED_BOOKSHELF.default_state();
    game.chunks.change_block(AT, state, UPDATE_ALL);
    game.players.get_mut(&id).unwrap().player.position = [1.5, f64::from(Y), -2.0];
    (game, id)
}

/// A click on the north face, seen from the front: `across` from the left and `up`.
fn click(game: &mut Game, id: i32, across: f32, up: f32, offhand: bool) {
    let [x, y, z] = AT;
    let click = Click {
        pos: BlockPos { x, y, z },
        face: Face::North,
        cursor: [1.0 - across, up, 0.0],
        offhand,
    };
    game.place(id, click);
}

fn state(game: &Game) -> BlockState {
    let [x, y, z] = AT;
    game.chunks.block_state(x, y, z).expect("loaded")
}

fn taken(game: &Game) -> Vec<usize> {
    let shown = [
        properties::SLOT_0_OCCUPIED,
        properties::SLOT_1_OCCUPIED,
        properties::SLOT_2_OCCUPIED,
        properties::SLOT_3_OCCUPIED,
        properties::SLOT_4_OCCUPIED,
        properties::SLOT_5_OCCUPIED,
    ];
    let state = state(game);
    let shown = shown.into_iter().enumerate();
    shown
        .filter(|&(_, property)| state.get(property) == Some(true))
        .map(|(at, _)| at)
        .collect()
}

fn signal(game: &Game) -> u8 {
    game.chunks.bookshelf_signal(AT)
}

#[test]
fn a_book_goes_into_the_slot_clicked() {
    for (across, up, slot) in [
        (0.1, 0.9, 0),
        (0.5, 0.9, 1),
        (0.9, 0.9, 2),
        (0.1, 0.1, 3),
        (0.5, 0.1, 4),
        (1.0, 0.0, 5),
    ] {
        let (mut game, id) = shelf(GameType::Survival);
        put(&mut game, id, None, Item::BOOK, 3);
        assert_eq!(signal(&game), 0);
        click(&mut game, id, across, up, false);
        assert_eq!(taken(&game), [slot]);
        assert_eq!(usize::from(signal(&game)), slot + 1);
        assert_eq!(held(&game, id), Some((Item::BOOK, 2)));
    }
}

#[test]
fn a_full_slot_gives_its_book_back() {
    let (mut game, id) = shelf(GameType::Survival);
    put(&mut game, id, None, Item::ENCHANTED_BOOK, 1);
    click(&mut game, id, 0.9, 0.9, false);
    put(&mut game, id, None, Item::BOOK, 1);
    click(&mut game, id, 0.1, 0.9, false);
    assert_eq!(taken(&game), [0, 2]);
    // A book in hand takes out what is there.
    put(&mut game, id, None, Item::BOOK, 1);
    click(&mut game, id, 0.9, 0.9, false);
    assert_eq!(taken(&game), [0]);
    assert_eq!(signal(&game), 3);
    let slots = game.players[&id].player.inventory().slots;
    let enchanted =
        |slot: &Slot| matches!(slot, Slot::Stack(s) if s.kind.item == Item::ENCHANTED_BOOK);
    assert!(slots.iter().any(enchanted));
}

#[test]
fn other_things_neither_go_in_nor_open_anything() {
    let (mut game, id) = shelf(GameType::Survival);
    put(&mut game, id, None, Item::STICK, 1);
    click(&mut game, id, 0.5, 0.9, false);
    assert!(taken(&game).is_empty());
    assert_eq!(game.players[&id].window_id(), 0);
    // A block is not placed against the front.
    put(&mut game, id, None, Item::STONE, 1);
    click(&mut game, id, 0.5, 0.9, false);
    let front = game.chunks.block_state(1, Y, -1).expect("loaded");
    assert_eq!(front.block(), Block::AIR);
    assert_eq!(held(&game, id), Some((Item::STONE, 1)));
}

#[test]
fn the_other_hand_puts_books_and_takes_none() {
    let (mut game, id) = shelf(GameType::Creative);
    put(&mut game, id, Some(OFFHAND), Item::BOOK, 1);
    click(&mut game, id, 0.1, 0.9, true);
    assert_eq!(taken(&game), [0]);
    let other = &game.players[&id].player.inventory().slots[OFFHAND];
    assert!(
        matches!(other, Slot::Stack(s) if s.count == 1),
        "creative keeps it"
    );
    click(&mut game, id, 0.1, 0.9, true);
    assert_eq!(taken(&game), [0]);
}

#[test]
fn a_spectator_touches_nothing() {
    let (mut game, id) = shelf(GameType::Spectator);
    put(&mut game, id, None, Item::BOOK, 1);
    click(&mut game, id, 0.1, 0.9, false);
    assert!(taken(&game).is_empty());
    assert_eq!(game.players[&id].window_id(), 0);
}

#[test]
fn a_hopper_puts_one_book_a_slot_and_takes_them_out() {
    let (mut game, _) = shelf(GameType::Survival);
    let above = [AT[0], Y + 1, AT[2]];
    game.chunks
        .change_block(above, Block::HOPPER.default_state(), UPDATE_ALL);
    assert!(
        game.chunks
            .set_slot(above, 0, Slot::Stack(stack(Item::STICK, 1)))
    );
    assert!(
        game.chunks
            .set_slot(above, 1, Slot::Stack(stack(Item::BOOK, 2)))
    );
    run(&mut game, 24);
    assert_eq!(taken(&game), [0, 1]);
    let books = game.chunks.container(AT).expect("held");
    assert!(
        books[..2]
            .iter()
            .all(|s| matches!(s, Slot::Stack(s) if s.count == 1))
    );
    assert_eq!(signal(&game), 2);
    let below = [AT[0], Y - 1, AT[2]];
    game.chunks
        .change_block(below, Block::HOPPER.default_state(), UPDATE_ALL);
    run(&mut game, 20);
    assert!(taken(&game).is_empty());
    let got = game.chunks.container(below).expect("a hopper");
    assert!(matches!(&got[0], Slot::Stack(s) if s.kind.item == Item::BOOK && s.count == 2));
}

#[test]
fn the_books_and_the_slot_last_touched_are_saved_and_fall_out() {
    let (mut game, id) = shelf(GameType::Survival);
    put(&mut game, id, None, Item::BOOK, 1);
    click(&mut game, id, 0.5, 0.1, false);
    run(&mut game, 1);
    let entry = game
        .chunks
        .synced_block_entity(AT)
        .expect("an entry")
        .clone();
    assert_eq!(entry.get("last_interacted_slot"), Some(&Tag::Int(4)));
    assert!(matches!(entry.get("Items"), Some(Tag::List(items)) if items.len() == 1));
    let air = Block::AIR.default_state();
    game.chunks.change_block(AT, air, UPDATE_ALL);
    run(&mut game, 1);
    let mut items = game.items().iter();
    assert!(items.any(|one| one.stack.kind.item == Item::BOOK));
}

#[test]
fn a_full_hopper_under_it_leaves_the_books() {
    let (mut game, id) = shelf(GameType::Survival);
    let below = [AT[0], Y - 1, AT[2]];
    game.chunks
        .change_block(below, Block::HOPPER.default_state(), UPDATE_ALL);
    let stone = Slot::Stack(stack(Item::STONE, 64));
    for slot in 0..5 {
        assert!(game.chunks.set_slot(below, slot, stone.clone()));
    }
    put(&mut game, id, None, Item::BOOK, 1);
    click(&mut game, id, 0.1, 0.9, false);
    run(&mut game, 20);
    assert_eq!(taken(&game), [0]);
    let held = game.chunks.container(below).expect("a hopper");
    assert!(held.iter().all(|slot| *slot == stone));
}

#[test]
fn a_comparator_reads_the_slot_last_touched() {
    let (mut game, id) = shelf(GameType::Survival);
    let comparator = [AT[0], Y, AT[2] + 1];
    let under = [AT[0], Y - 1, AT[2] + 1];
    game.chunks
        .change_block(under, Block::STONE.default_state(), UPDATE_ALL);
    let state = Block::COMPARATOR.default_state();
    let state = state.set(properties::FACING, properties::Facing::North);
    game.chunks
        .change_block(comparator, state.expect("a comparator"), UPDATE_ALL);
    put(&mut game, id, None, Item::BOOK, 1);
    click(&mut game, id, 0.5, 0.1, false);
    run(&mut game, 4);
    assert_eq!(game.chunks.comparator_output(comparator), 5);
    click(&mut game, id, 0.5, 0.1, false);
    run(&mut game, 4);
    // Emptied again: the slot is the same.
    assert_eq!(game.chunks.comparator_output(comparator), 5);
    put(&mut game, id, None, Item::BOOK, 1);
    click(&mut game, id, 0.1, 0.9, false);
    run(&mut game, 4);
    assert_eq!(game.chunks.comparator_output(comparator), 1);
}

#[test]
fn who_sneaks_with_a_book_puts_none_in() {
    let (mut game, id) = shelf(GameType::Survival);
    put(&mut game, id, None, Item::BOOK, 1);
    let playing = game.players.get_mut(&id).unwrap();
    playing.body.data.set_flag(crate::entity_data::SHIFT, true);
    click(&mut game, id, 0.1, 0.9, false);
    assert!(taken(&game).is_empty());
}

#[test]
fn books_given_together_go_one_a_slot() {
    let (mut game, _) = shelf(GameType::Survival);
    // What a crafter passes on may be several at once.
    let books = crate::crafting::stack(Item::BOOK, 3, None);
    let Ok(Some(reach)) = game.reach(AT, crate::block::Direction::Up) else {
        panic!("no bookshelf");
    };
    assert_eq!(game.insert(reach, &books, 3), 3);
    assert_eq!(taken(&game), [0, 1, 2]);
}

#[test]
fn a_block_is_placed_against_its_side() {
    let (mut game, id) = shelf(GameType::Survival);
    put(&mut game, id, None, Item::STONE, 1);
    let [x, y, z] = AT;
    let click = Click {
        pos: BlockPos { x, y, z },
        face: Face::East,
        cursor: [1.0, 0.5, 0.5],
        offhand: false,
    };
    game.place(id, click);
    let beside = game.chunks.block_state(x + 1, y, z).expect("loaded");
    assert_eq!(beside.block(), Block::STONE);
}
