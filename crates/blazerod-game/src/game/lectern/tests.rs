use blazerod_data::{Block, Item, properties};
use blazerod_nbt::{Compound, Tag, snbt};
use blazerod_protocol::BlockPos;
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::serverbound::Direction as Face;
use blazerod_world::save::GameType;

use crate::collision::BlockView;
use crate::game::movement::tests::{arrive, packets, world};
use crate::game::place::Click;
use crate::game::{Game, Input};
use crate::inventory::{OFFHAND, Slot};
use crate::world_change::UPDATE_ALL;

/// The flat world of the tests has stone up to -61: the lectern stands one above, on a block
/// of stone which it powers.
const Y: i32 = -59;
const AT: [i32; 3] = [1, Y, 0];

fn run(game: &mut Game, ticks: u32) {
    for _ in 0..ticks {
        game.tick();
    }
}

fn set(game: &mut Game, pos: [i32; 3], block: Block) {
    game.chunks
        .change_block(pos, block.default_state(), UPDATE_ALL);
}

fn slot_of(game: &mut Game, id: i32) -> usize {
    usize::from(game.players[&id].player.selected_slot)
}

fn give(game: &mut Game, id: i32, text: &str) {
    let slot = slot_of(game, id);
    let units: Vec<u16> = text.encode_utf16().collect();
    let Ok((tag @ Tag::Compound(_), _)) = snbt::parse_argument(&units, 0) else {
        panic!("not a stack: {text}");
    };
    let stack = crate::inventory::read_slot(&tag);
    let playing = game.players.get_mut(&id).unwrap();
    playing.player.inventory_mut().slots[slot] = stack;
}

/// A written book of `pages` pages, two at a time.
fn book(pages: usize) -> String {
    let pages = vec!["\"a\""; pages].join(",");
    format!(
        "{{id:\"minecraft:written_book\",count:1,components:{{\"minecraft:written_book_content\":{{pages:[{pages}],title:\"t\",author:\"a\"}}}}}}"
    )
}

fn held(game: &mut Game, id: i32) -> Option<(Item, i32)> {
    let slot = slot_of(game, id);
    let playing = game.players.get_mut(&id).unwrap();
    match &playing.player.inventory_mut().slots[slot] {
        Slot::Stack(stack) => Some((stack.kind.item, stack.count)),
        _ => None,
    }
}

fn lectern(mode: GameType) -> (Game, i32) {
    let (mut game, id) = world(mode, &[]);
    set(&mut game, [1, Y - 1, 0], Block::STONE);
    set(&mut game, AT, Block::LECTERN);
    game.players.get_mut(&id).unwrap().player.position = [0.5, f64::from(Y), 0.5];
    (game, id)
}

fn click(game: &mut Game, id: i32) {
    let [x, y, z] = AT;
    let click = Click {
        pos: BlockPos { x, y, z },
        face: Face::Up,
        cursor: [0.5, 1.0, 0.5],
        offhand: false,
    };
    game.place(id, click);
}

/// A lectern with a book of `pages` pages, its screen open for who is returned.
fn reading(pages: usize) -> (Game, i32, i32) {
    let (mut game, id) = lectern(GameType::Survival);
    give(&mut game, id, &book(pages));
    click(&mut game, id);
    click(&mut game, id);
    let window = game.players[&id].reading().expect("open").0;
    packets(&mut game, id);
    (game, id, window)
}

fn press(game: &mut Game, id: i32, container: i32, button: i32) {
    game.input(id, Input::ContainerButton { container, button })
        .unwrap();
}

fn state(game: &Game) -> (bool, bool) {
    let [x, y, z] = AT;
    let state = game.chunks.block_state(x, y, z).expect("loaded");
    let is = |property| state.get(property) == Some(true);
    (is(properties::HAS_BOOK), is(properties::POWERED))
}

fn entry(game: &Game) -> &Compound {
    game.chunks.block_entity(AT).expect("an entry")
}

fn number(game: &Game) -> Option<i32> {
    entry(game)
        .get("Page")
        .and_then(crate::player::number)
        .map(|n| n as i32)
}

fn signal(game: &Game) -> u8 {
    game.chunks.lectern_signal(AT)
}

fn lit(game: &Game) -> bool {
    let state = game.chunks.block_state(2, Y - 1, 0).expect("loaded");
    state.get(properties::LIT) == Some(true)
}

#[test]
fn a_book_is_put_down_from_the_hand_and_saved() {
    let (mut game, id) = lectern(GameType::Survival);
    give(&mut game, id, &book(3));
    click(&mut game, id);
    assert_eq!(state(&game), (true, false));
    assert_eq!(held(&mut game, id), None);
    assert_eq!(number(&game), Some(0));
    let Some(Tag::Compound(kept)) = entry(&game).get("Book") else {
        panic!("no book");
    };
    assert!(kept.get("components").is_some());
}

#[test]
fn creative_keeps_the_book_in_hand() {
    let (mut game, id) = lectern(GameType::Creative);
    give(&mut game, id, &book(1));
    click(&mut game, id);
    assert_eq!(state(&game), (true, false));
    assert_eq!(held(&mut game, id), Some((Item::WRITTEN_BOOK, 1)));
}

#[test]
fn another_item_does_not_go_on_it() {
    let (mut game, id) = lectern(GameType::Survival);
    give(&mut game, id, "{id:\"minecraft:stone\",count:2}");
    click(&mut game, id);
    assert_eq!(state(&game), (false, false));
    assert_eq!(held(&mut game, id), Some((Item::STONE, 2)));
    let above = game.chunks.block_state(1, Y + 1, 0).expect("loaded");
    assert_eq!(above.block(), Block::AIR);
}

/// The signal of a comparator: how far it is read, out of 14, and one for the book.
#[test]
fn the_signal_follows_the_page() {
    let (mut game, id, window) = reading(3);
    assert_eq!(signal(&game), 1);
    press(&mut game, id, window, 2);
    assert_eq!((number(&game), signal(&game)), (Some(1), 8));
    press(&mut game, id, window, 2);
    assert_eq!((number(&game), signal(&game)), (Some(2), 15));
    press(&mut game, id, window, 2);
    assert_eq!(number(&game), Some(2));
    press(&mut game, id, window, 100);
    assert_eq!((number(&game), signal(&game)), (Some(0), 1));
    press(&mut game, id, window, 1);
    assert_eq!(number(&game), Some(0));
    press(&mut game, id, window, 250);
    assert_eq!(number(&game), Some(2));
    let (mut game, _, _) = reading(1);
    assert_eq!(signal(&game), 15);
    run(&mut game, 1);
}

/// A turned page powers the block under for two ticks, and the lamp beside that block.
#[test]
fn a_turned_page_gives_a_pulse() {
    let (mut game, id, window) = reading(3);
    set(&mut game, [2, Y - 1, 0], Block::REDSTONE_LAMP);
    press(&mut game, id, window, 2);
    assert_eq!(state(&game), (true, true));
    assert!(lit(&game));
    let told = packets(&mut game, id);
    let turned = told
        .iter()
        .any(|p| matches!(p, Clientbound::LevelEvent(event) if event.event == 1043));
    let page = told
        .iter()
        .any(|p| matches!(p, Clientbound::ContainerSetData(data) if data.value == 1));
    assert!(page, "{told:?}");
    run(&mut game, 2);
    assert_eq!(state(&game), (true, false));
    // A lamp goes out four ticks after its signal.
    run(&mut game, 5);
    assert!(!lit(&game));
    let told_after = packets(&mut game, id);
    let turned = turned
        || told_after
            .iter()
            .any(|p| matches!(p, Clientbound::LevelEvent(event) if event.event == 1043));
    assert!(turned);
}

#[test]
fn a_lectern_taken_away_while_it_pulses_lets_go() {
    let (mut game, id, window) = reading(3);
    set(&mut game, [2, Y - 1, 0], Block::REDSTONE_LAMP);
    press(&mut game, id, window, 2);
    set(&mut game, AT, Block::AIR);
    run(&mut game, 6);
    assert!(!lit(&game));
}

#[test]
fn the_book_is_taken_back_and_the_screen_closes() {
    let (mut game, id, window) = reading(3);
    press(&mut game, id, window, 2);
    press(&mut game, id, window, 3);
    assert_eq!(state(&game), (false, false));
    assert_eq!(held(&mut game, id), Some((Item::WRITTEN_BOOK, 1)));
    assert!(entry(&game).get("Book").is_none() && entry(&game).get("Page").is_none());
    run(&mut game, 1);
    assert!(game.players[&id].reading().is_none());
}

#[test]
fn a_reader_without_build_rights_turns_but_does_not_take() {
    let (mut game, id, window) = reading(3);
    let playing = game.players.get_mut(&id).unwrap();
    playing.player.abilities.may_build = false;
    press(&mut game, id, window, 2);
    press(&mut game, id, window, 3);
    assert_eq!((number(&game), state(&game).0), (Some(1), true));
}

#[test]
fn every_reader_is_told_of_the_page_and_a_spectator_turns_nothing() {
    let (mut game, id, window) = reading(3);
    let other = arrive(&mut game, GameType::Spectator, 2);
    game.players.get_mut(&other).unwrap().player.position = [1.5, f64::from(Y), 1.5];
    click(&mut game, other);
    let theirs = game.players[&other].reading().expect("open").0;
    press(&mut game, other, theirs, 2);
    assert_eq!(number(&game), Some(0));
    packets(&mut game, other);
    press(&mut game, id, window, 2);
    let told = packets(&mut game, other);
    assert!(
        told.iter()
            .any(|p| matches!(p, Clientbound::ContainerSetData(data) if data.value == 1)),
        "{told:?}"
    );
}

#[test]
fn a_button_of_another_window_does_nothing() {
    let (mut game, id, window) = reading(3);
    press(&mut game, id, window + 1, 2);
    assert_eq!(number(&game), Some(0));
}

fn other_hand(game: &mut Game, id: i32) {
    let [x, y, z] = AT;
    let click = Click {
        pos: BlockPos { x, y, z },
        face: Face::Up,
        cursor: [0.5, 1.0, 0.5],
        offhand: true,
    };
    game.place(id, click);
}

fn give_offhand(game: &mut Game, id: i32, item: Item, count: i32) {
    let stack = crate::crafting::stack(item, count, None);
    let playing = game.players.get_mut(&id).unwrap();
    playing.player.inventory_mut().slots[OFFHAND] = Slot::Stack(stack);
}

#[test]
fn a_book_is_put_down_from_the_other_hand() {
    let (mut game, id) = lectern(GameType::Survival);
    give_offhand(&mut game, id, Item::WRITABLE_BOOK, 1);
    click(&mut game, id);
    other_hand(&mut game, id);
    assert!(state(&game).0);
    let held = &game.players[&id].player.inventory().slots[OFFHAND];
    assert_eq!(*held, Slot::Empty);
}

#[test]
fn a_block_in_the_other_hand_is_placed_on_an_empty_lectern() {
    let (mut game, id) = lectern(GameType::Survival);
    give_offhand(&mut game, id, Item::STONE, 1);
    // Away from the cell the block goes into.
    game.players.get_mut(&id).unwrap().player.position = [2.5, f64::from(Y), 0.5];
    click(&mut game, id);
    other_hand(&mut game, id);
    let above = game.chunks.block_state(1, Y + 1, 0).expect("loaded");
    assert_eq!(above.block(), Block::STONE);
    assert_eq!(state(&game), (false, false));
}

#[test]
fn a_book_taken_with_no_room_for_it_drops() {
    let (mut game, id, window) = reading(1);
    let stone = crate::crafting::stack(Item::STONE, 64, None);
    let playing = game.players.get_mut(&id).unwrap();
    let slots = &mut playing.player.inventory_mut().slots;
    for slot in (0..36).chain([OFFHAND]) {
        slots[slot] = Slot::Stack(stone.clone());
    }
    press(&mut game, id, window, 3);
    assert_eq!(state(&game), (false, false));
    let mut items = game.items().iter();
    assert!(items.any(|one| one.stack.kind.item == Item::WRITTEN_BOOK));
}

#[test]
fn a_reader_clicks_no_slot() {
    let (mut game, id, window) = reading(1);
    give(&mut game, id, "{id:\"minecraft:stone\",count:5}");
    let slot = 36 + slot_of(&mut game, id) as i16;
    for container in [window, 0] {
        let click = Input::Click {
            container,
            slot,
            button: 0,
            input: blazerod_protocol::play::serverbound::ContainerInput::Pickup,
            seen: Default::default(),
        };
        game.input(id, click).unwrap();
    }
    assert_eq!(held(&mut game, id), Some((Item::STONE, 5)));
}

#[test]
fn a_recipe_clicked_while_reading_lays_nothing() {
    let (mut game, id, window) = reading(1);
    game.run_console("give p1 oak_log 3", false);
    game.run_console("recipe give p1 oak_planks", false);
    run(&mut game, 1);
    let index = blazerod_data::recipes::book_index("minecraft:oak_planks").expect("in the book");
    let display = blazerod_data::recipes::BOOK[usize::from(index)].first_display;
    let input = Input::PlaceRecipe {
        container: window,
        display: display.into(),
        most: false,
    };
    game.input(id, input).unwrap();
    let grid = &game.players[&id].player.inventory().slots[42..46];
    assert!(grid.iter().all(|slot| *slot == Slot::Empty));
}

#[test]
fn turning_a_page_is_not_idling() {
    let (mut game, id, window) = reading(3);
    let hour = std::time::Duration::from_secs(3600);
    let long_ago = std::time::Instant::now().checked_sub(hour).unwrap();
    game.players.get_mut(&id).unwrap().watch.last_action = long_ago;
    press(&mut game, id, window, 2);
    assert!(game.players[&id].watch.last_action > long_ago);
}

#[test]
fn a_book_with_nothing_written_reads_as_at_its_end() {
    let (mut game, id) = lectern(GameType::Survival);
    give(&mut game, id, "{id:\"minecraft:written_book\",count:1}");
    click(&mut game, id);
    assert!(state(&game).0);
    // Its end, and nothing for the book.
    assert_eq!(signal(&game), 14);
}

#[test]
fn a_lectern_said_to_have_a_book_without_an_entry_reads_as_at_its_end() {
    let (mut game, _) = lectern(GameType::Survival);
    let state = Block::LECTERN.default_state();
    let state = state.set(properties::HAS_BOOK, true).expect("a lectern");
    game.chunks.change_block(AT, state, UPDATE_ALL);
    assert_eq!(game.chunks.lectern_signal(AT), 14);
}
