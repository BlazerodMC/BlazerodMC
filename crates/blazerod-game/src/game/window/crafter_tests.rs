//! What a player does with the window of a crafter, and what goes into one without it.

use blazerod_data::{Block, Item};
use blazerod_nbt::Tag;
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::serverbound::ContainerInput;
use blazerod_text::Text;
use blazerod_world::ChunkPos;
use blazerod_world::save::GameType;

use super::container_tests::{AT, open, set};
use super::tests::{inventory, left, window};
use crate::collision::BlockView;
use crate::game::movement::tests::{arrive, packets, world};
use crate::game::{Game, Input};
use crate::inventory::{Slot, Stack};
use crate::world_change::UPDATE_ALL;

/// Menu slot of the first of the hotbar, and of what the grid would make.
const HOTBAR: i16 = 36;
const MADE: i16 = 45;

/// A player with these stacks before a crafter, its window open.
fn crafter(mode: GameType, stacks: &[(i8, &str, i32)]) -> (Game, i32) {
    let (mut game, id) = world(mode, &[]);
    set(&mut game, AT, Block::CRAFTER.default_state());
    let player = &mut game.players.get_mut(&id).unwrap().player;
    *player.inventory_mut() = inventory(stacks);
    open(&mut game, id, AT);
    game.take_out(id);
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

fn turn(game: &mut Game, id: i32, slot: i32, enabled: bool) {
    let container = window(game, id);
    let input = Input::SlotState {
        container,
        slot,
        enabled,
    };
    game.input(id, input).unwrap();
}

/// The grid: item and count of each slot.
fn grid(game: &mut Game) -> [Option<(Item, i32)>; 9] {
    let slots = game.chunks.container(AT).expect("crafter");
    std::array::from_fn(|at| match &slots[at] {
        Slot::Stack(stack) => Some((stack.kind.item, stack.count)),
        _ => None,
    })
}

/// Which of the nine slots the crafter has turned off.
fn off(game: &mut Game) -> Vec<usize> {
    let disabled = game.chunks.disabled_slots(AT);
    (0..16).filter(|slot| disabled >> slot & 1 != 0).collect()
}

/// The values told of the window, in the order they were told.
fn data(game: &mut Game, id: i32) -> Vec<(i16, i16)> {
    game.tick();
    let value = |packet: Clientbound| match packet {
        Clientbound::ContainerSetData(data) => Some((data.id, data.value)),
        _ => None,
    };
    packets(game, id).into_iter().filter_map(value).collect()
}

/// The item and count the window shows as made.
fn made(game: &Game, id: i32) -> (Item, i32) {
    let shown = game.players[&id].player.inventory().menu();
    assert_eq!(shown.len(), 46);
    (shown[45].item, shown[45].count)
}

#[test]
fn a_right_click_opens_the_window_of_a_crafter() {
    let (mut game, id) = world(GameType::Survival, &[]);
    set(&mut game, AT, Block::CRAFTER.default_state());
    game.take_out(id);
    open(&mut game, id, AT);
    let title = Text::translatable("container.crafter").to_nbt();
    let mut written = Vec::new();
    blazerod_nbt::write_network(Some(&title), &mut written).unwrap();
    let opened = |packet: Clientbound| match packet {
        Clientbound::OpenScreen(open) => Some((open.menu.0, open.title.0.to_vec())),
        _ => None,
    };
    let seen: Vec<_> = packets(&mut game, id)
        .into_iter()
        .filter_map(opened)
        .collect();
    assert_eq!(seen, [(7, written)]);
    let values: Vec<_> = (0..10).map(|id| (id, 0)).collect();
    assert_eq!(data(&mut game, id), values);
    assert_eq!(made(&game, id), (Item::AIR, 0));
}

#[test]
fn what_the_grid_would_make_is_shown_and_cannot_be_taken() {
    let planks = [(0, "minecraft:oak_planks", 2)];
    let (mut game, id) = crafter(GameType::Survival, &planks);
    left(&mut game, id, HOTBAR);
    // One plank over another.
    click(&mut game, id, 4, 1, ContainerInput::Pickup);
    assert_eq!(made(&game, id), (Item::OAK_BUTTON, 1));
    click(&mut game, id, 7, 1, ContainerInput::Pickup);
    assert_eq!(made(&game, id), (Item::STICK, 4));
    for (button, input) in [
        (0, ContainerInput::Pickup),
        (1, ContainerInput::Pickup),
        (0, ContainerInput::QuickMove),
        (0, ContainerInput::Swap),
        (1, ContainerInput::Throw),
        (0, ContainerInput::PickupAll),
    ] {
        click(&mut game, id, MADE, button, input);
        assert_eq!(made(&game, id), (Item::STICK, 4), "{input:?}");
        assert_eq!(game.players[&id].player.inventory().cursor, None);
        assert_eq!(game.items().iter().count(), 0, "{input:?}");
    }
    let plank = Some((Item::OAK_PLANKS, 1));
    assert_eq!(grid(&mut game)[4], plank);
    assert_eq!(grid(&mut game)[7], plank);
}

#[test]
fn an_empty_slot_is_turned_off_and_on() {
    let (mut game, id) = crafter(GameType::Survival, &[(0, "minecraft:stick", 3)]);
    data(&mut game, id);
    for slot in [0, 8] {
        turn(&mut game, id, slot, false);
        assert_eq!(data(&mut game, id), [(slot as i16, 1)]);
    }
    assert_eq!(off(&mut game), [0, 8]);
    // What the entry says, which a save writes.
    game.chunks.sync_containers(ChunkPos { x: 0, z: 0 });
    let entry = game.chunks.block_entity(AT).expect("entry");
    let listed = entry.get("disabled_slots");
    assert_eq!(listed, Some(&Tag::IntArray(vec![0, 8])));
    // Again, past the grid, and not a number of a slot.
    for slot in [0, -1, 9, 15, 16, 40, i32::MAX, i32::MIN] {
        turn(&mut game, id, slot, false);
        assert_eq!(off(&mut game), [0, 8], "{slot}");
    }
    turn(&mut game, id, 0, true);
    assert_eq!(off(&mut game), [8]);
    assert_eq!(data(&mut game, id), [(0, 0)]);
    // One which holds something stays on.
    left(&mut game, id, HOTBAR);
    left(&mut game, id, 1);
    assert_eq!(grid(&mut game)[1], Some((Item::STICK, 3)));
    turn(&mut game, id, 1, false);
    assert_eq!(off(&mut game), [8]);
}

#[test]
fn a_spectator_and_another_window_turn_nothing_off() {
    let (mut game, id) = crafter(GameType::Survival, &[]);
    let container = window(&game, id) + 1;
    let input = Input::SlotState {
        container,
        slot: 3,
        enabled: false,
    };
    game.input(id, input).unwrap();
    assert_eq!(off(&mut game), [] as [usize; 0]);
    game.players.get_mut(&id).unwrap().player.game_mode = GameType::Spectator;
    turn(&mut game, id, 3, false);
    assert_eq!(off(&mut game), [] as [usize; 0]);
}

#[test]
fn others_who_look_see_a_slot_turned_off() {
    let (mut game, id) = crafter(GameType::Survival, &[]);
    let other = arrive(&mut game, GameType::Survival, 2);
    open(&mut game, other, AT);
    data(&mut game, other);
    turn(&mut game, id, 2, false);
    assert_eq!(data(&mut game, other), [(2, 1)]);
}

#[test]
fn nothing_goes_by_hand_into_a_slot_turned_off() {
    let (mut game, id) = crafter(GameType::Survival, &[(0, "minecraft:stick", 8)]);
    turn(&mut game, id, 0, false);
    // Shift-click passes it by.
    click(&mut game, id, HOTBAR, 0, ContainerInput::QuickMove);
    assert_eq!(grid(&mut game)[0], None);
    assert_eq!(grid(&mut game)[1], Some((Item::STICK, 8)));
    click(&mut game, id, 1, 0, ContainerInput::QuickMove);
    left(&mut game, id, HOTBAR + 8);
    for button in [0, 1] {
        click(&mut game, id, 0, button, ContainerInput::Pickup);
        assert_eq!(grid(&mut game)[0], None);
    }
    // A drag over it and its neighbour.
    for (slot, button) in [(-999, 0), (0, 1), (1, 1), (-999, 2)] {
        click(&mut game, id, slot, button, ContainerInput::QuickCraft);
    }
    assert_eq!(grid(&mut game)[0], None);
    assert_eq!(grid(&mut game)[1], Some((Item::STICK, 8)));
    assert_eq!(off(&mut game), [0]);
}

#[test]
fn a_number_key_puts_nothing_into_a_slot_turned_off() {
    let (mut game, id) = crafter(GameType::Survival, &[(2, "minecraft:stick", 8)]);
    turn(&mut game, id, 5, false);
    click(&mut game, id, 5, 2, ContainerInput::Swap);
    assert_eq!(grid(&mut game)[5], None);
    click(&mut game, id, 4, 2, ContainerInput::Swap);
    assert_eq!(grid(&mut game)[4], Some((Item::STICK, 8)));
}

#[test]
fn what_is_written_into_a_slot_turns_it_on_again() {
    let (mut game, id) = crafter(GameType::Survival, &[]);
    turn(&mut game, id, 4, false);
    turn(&mut game, id, 5, false);
    let stick = Slot::Stack(Stack::plain(Item::STICK, 1));
    assert!(game.chunks.set_slot(AT, 4, stick.clone()));
    assert_eq!(off(&mut game), [5]);
    let mut all = vec![Slot::Empty; 9];
    all[5] = stick;
    game.chunks.set_container(AT, &all);
    assert_eq!(off(&mut game), [] as [usize; 0]);
}

#[test]
fn a_crafter_read_back_keeps_its_slots_off() {
    let (mut game, _) = world(GameType::Survival, &[]);
    set(&mut game, AT, Block::CRAFTER.default_state());
    let mut entry = crate::container::entity(crate::container::kind(Block::CRAFTER).unwrap(), AT);
    // Past the grid's end, and one which holds something: neither counts.
    entry.insert("disabled_slots", Tag::IntArray(vec![-1, 1, 3, 8, 9, 40]));
    let mut held = vec![Slot::Empty; 9];
    held[3] = Slot::Stack(Stack::plain(Item::STICK, 1));
    crate::container::write(&mut entry, &held);
    game.chunks.replace_container(AT, entry);
    assert_eq!(off(&mut game), [1, 8]);
}

/// Puts `count` sticks into a hopper above the crafter and lets it work.
fn pour(game: &mut Game, count: i32) {
    let above = [AT[0], AT[1] + 1, AT[2]];
    let hopper = Block::HOPPER.default_state();
    game.chunks.change_block(above, hopper, UPDATE_ALL);
    let mut slots = vec![Slot::Empty; 5];
    slots[0] = Slot::Stack(Stack::plain(Item::STICK, count));
    game.chunks.set_container(above, &slots);
    for _ in 0..(8 * count + 8) {
        game.tick();
    }
}

#[test]
fn a_hopper_fills_the_slots_which_are_on_evenly() {
    let (mut game, id) = crafter(GameType::Survival, &[]);
    for slot in [0, 2, 3, 4, 5, 6] {
        turn(&mut game, id, slot, false);
    }
    pour(&mut game, 7);
    let stick = |count| Some((Item::STICK, count));
    let filled = grid(&mut game);
    assert_eq!(
        [filled[1], filled[7], filled[8]],
        [stick(3), stick(2), stick(2)]
    );
    assert_eq!(filled.iter().flatten().count(), 3);
    assert_eq!(off(&mut game), [0, 2, 3, 4, 5, 6]);
}

#[test]
fn a_hopper_evens_out_what_holds_less() {
    let (mut game, id) = crafter(GameType::Survival, &[]);
    let stick = |count| Slot::Stack(Stack::plain(Item::STICK, count));
    let mut held = vec![Slot::Stack(Stack::plain(Item::STONE, 1)); 9];
    held[0] = stick(3);
    held[8] = stick(1);
    game.chunks.set_container(AT, &held);
    for slot in 0..9 {
        turn(&mut game, id, slot, false);
    }
    pour(&mut game, 2);
    let count = |count| Some((Item::STICK, count));
    assert_eq!(
        [grid(&mut game)[0], grid(&mut game)[8]],
        [count(3), count(3)]
    );
    // Stone is not sticks: its smaller stacks hold nothing back.
    pour(&mut game, 1);
    assert_eq!(
        [grid(&mut game)[0], grid(&mut game)[8]],
        [count(4), count(3)]
    );
}

#[test]
fn a_comparator_counts_the_slots_taken_and_turned_off() {
    let (mut game, id) = crafter(GameType::Survival, &[]);
    let behind = [AT[0] - 1, AT[1], AT[2]];
    let comparator = Block::COMPARATOR.default_state();
    let comparator = comparator.with_property("facing", "east").unwrap();
    set(&mut game, behind, comparator);
    let signal = |game: &mut Game| {
        for _ in 0..4 {
            game.tick();
        }
        game.chunks.comparator_output(behind)
    };
    assert_eq!(signal(&mut game), 0);
    for slot in [0, 1, 8] {
        turn(&mut game, id, slot, false);
    }
    assert_eq!(signal(&mut game), 3);
    let mut all = game.chunks.container(AT).expect("crafter").to_vec();
    all[4] = Slot::Stack(Stack::plain(Item::STICK, 64));
    game.chunks.set_container(AT, &all);
    assert_eq!(signal(&mut game), 4);
    turn(&mut game, id, 8, true);
    assert_eq!(signal(&mut game), 3);
}

#[test]
fn a_placed_crafter_faces_who_places_it() {
    for (yaw, pitch, orientation) in [
        (0.0, 0.0, "north_up"),
        (180.0, 0.0, "south_up"),
        (90.0, 0.0, "east_up"),
        (-90.0, 0.0, "west_up"),
        (0.0, 90.0, "up_south"),
        (90.0, 90.0, "up_west"),
        (0.0, -90.0, "down_north"),
        (90.0, -90.0, "down_east"),
    ] {
        let (mut game, id) = world(GameType::Creative, &[]);
        let player = &mut game.players.get_mut(&id).unwrap().player;
        *player.inventory_mut() = inventory(&[(0, "minecraft:crafter", 1)]);
        (player.yaw, player.pitch) = (yaw, pitch);
        let under = [AT[0], AT[1] - 1, AT[2]];
        super::tests::use_block(&mut game, id, under, false);
        let state = game.chunks.block_state(AT[0], AT[1], AT[2]);
        let expected = Block::CRAFTER.default_state();
        let expected = expected.with_property("orientation", orientation);
        assert_eq!(state, expected, "{yaw} {pitch}");
    }
}

#[test]
fn the_window_says_whether_the_crafter_has_a_signal() {
    let (mut game, id) = crafter(GameType::Survival, &[]);
    data(&mut game, id);
    let beside = [AT[0] - 1, AT[1], AT[2]];
    set(&mut game, beside, Block::REDSTONE_BLOCK.default_state());
    assert_eq!(data(&mut game, id), [(9, 1)]);
    set(&mut game, beside, Block::AIR.default_state());
    assert_eq!(data(&mut game, id), [(9, 0)]);
}
