//! What is sent of a menu which changes: the slot alone, nothing after a close, and each menu's
//! own `stateId`.

use blazerod_data::{Block, DataComponentType, Item};
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::item::{HashedItem, HashedStack};
use blazerod_protocol::play::serverbound::ContainerInput;
use blazerod_protocol::{List, VarInt};

use super::container_tests::{AT, double, open, survival};
use super::tests::window;
use crate::game::movement::tests::packets;
use crate::game::{Game, Input, Out, Seen};

const PLANKS: &str = "minecraft:oak_planks";

/// What was sent of menus: `content <menu> <state>`, `slot <menu> <state> <slot> <count>` and
/// `cursor <count>`.
fn sent(game: &mut Game, id: i32) -> Vec<String> {
    let name = |packet: Clientbound| match packet {
        Clientbound::ContainerSetContent(p) => {
            Some(format!("content {} {}", p.container_id.0, p.state_id.0))
        }
        Clientbound::ContainerSetSlot(p) => Some(format!(
            "slot {} {} {} {}",
            p.container_id.0, p.state_id.0, p.slot, p.item.count
        )),
        Clientbound::SetCursorItem(p) => Some(format!("cursor {}", p.item.count)),
        _ => None,
    };
    packets(game, id).into_iter().filter_map(name).collect()
}

fn planks(count: i32) -> HashedStack {
    (count > 0).then(|| HashedItem {
        item: Item::from_name(PLANKS).unwrap(),
        count: VarInt(count),
        added: List(Vec::new()),
        removed: List(Vec::new()),
    })
}

/// A click which says what the client has after it, then a tick.
fn click(
    game: &mut Game,
    id: i32,
    slot: i16,
    input: ContainerInput,
    state_id: i32,
    changed: &[(i16, i32)],
    carried: i32,
) -> Vec<String> {
    let changed = changed.iter().map(|&(slot, count)| (slot, planks(count)));
    let seen = Seen {
        state_id,
        changed: changed.collect(),
        carried: planks(carried),
    };
    claim(game, id, slot, input, seen)
}

fn claim(game: &mut Game, id: i32, slot: i16, input: ContainerInput, seen: Seen) -> Vec<String> {
    let input = Input::Click {
        container: window(game, id),
        slot,
        button: 0,
        input,
        seen: Box::new(seen),
    };
    game.input(id, input).unwrap();
    game.tick();
    sent(game, id)
}

/// The double chest just opened, with five planks in slot 54.
fn looking() -> (Game, i32) {
    let (mut game, id) = double(&[(9, PLANKS, 5)]);
    open(&mut game, id, AT);
    game.tick();
    assert_eq!(sent(&mut game, id), ["content 1 1"]);
    (game, id)
}

#[test]
fn a_shift_click_guessed_right_sends_nothing() {
    let (mut game, id) = looking();
    let guess = [(54, 0), (0, 5)];
    let found = click(&mut game, id, 54, ContainerInput::QuickMove, 1, &guess, 0);
    assert_eq!(found, [""; 0]);
}

#[test]
fn only_what_was_guessed_wrong_is_sent() {
    let (mut game, id) = looking();
    // The planks went to slot 0, not 1: both are put right, and the cursor.
    let guess = [(54, 0), (1, 5)];
    let found = click(&mut game, id, 54, ContainerInput::QuickMove, 1, &guess, 2);
    assert_eq!(found, ["slot 1 2 0 5", "slot 1 3 1 0", "cursor 0"]);
    // What was sent is known: the next right guess is silent.
    let guess = [(54, 5), (0, 0)];
    let found = click(&mut game, id, 0, ContainerInput::QuickMove, 3, &guess, 0);
    assert!(
        found.iter().all(|line| line.starts_with("slot 1")),
        "{found:?}"
    );
}

#[test]
fn a_click_on_an_older_state_gets_the_whole_content() {
    let (mut game, id) = looking();
    let guess = [(54, 0), (0, 5)];
    for state_id in [0, 9] {
        let found = click(
            &mut game,
            id,
            54,
            ContainerInput::QuickMove,
            state_id,
            &guess,
            0,
        );
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(found[0].starts_with("content 1 "), "{found:?}");
    }
}

#[test]
fn a_close_sends_nothing_and_each_menu_counts_alone() {
    let (mut game, id) = looking();
    let guess = [(54, 0), (0, 5)];
    click(&mut game, id, 54, ContainerInput::QuickMove, 1, &guess, 0);
    game.input(id, Input::CloseContainer).unwrap();
    game.tick();
    assert_eq!(sent(&mut game, id), [""; 0]);
    open(&mut game, id, AT);
    game.tick();
    assert_eq!(sent(&mut game, id), ["content 2 1"]);
}

/// What the window moved is what the inventory's menu knows (`transferState`).
#[test]
fn a_click_after_a_close_compares_with_what_the_window_sent() {
    let (mut game, id) = looking();
    let guess = [(54, 0), (0, 5)];
    click(&mut game, id, 54, ContainerInput::QuickMove, 1, &guess, 0);
    let guess = [(0, 0), (89, 5)];
    click(&mut game, id, 0, ContainerInput::QuickMove, 1, &guess, 0);
    game.input(id, Input::CloseContainer).unwrap();
    game.tick();
    assert_eq!(sent(&mut game, id), [""; 0]);
}

#[test]
fn who_looks_on_is_sent_the_slots_which_changed() {
    let (mut game, id) = survival(Block::BARREL, &[]);
    open(&mut game, id, AT);
    game.tick();
    sent(&mut game, id);
    let above = [AT[0], AT[1] + 1, AT[2]];
    super::container_tests::set(&mut game, above, Block::HOPPER.default_state());
    let mut slots = game.chunks.container(above).unwrap().to_vec();
    let stone = crate::inventory::Stack::plain(Item::STONE, 1);
    slots[0] = crate::inventory::Slot::Stack(stone);
    game.chunks.set_container(above, &slots);
    game.tick();
    assert_eq!(sent(&mut game, id), ["slot 1 2 0 1"]);
}

#[test]
fn what_is_given_into_an_open_window_is_one_slot() {
    let (mut game, id) = looking();
    game.run_console("give p1 minecraft:oak_planks 3", false);
    game.tick();
    // The stack of five takes them.
    assert_eq!(sent(&mut game, id), ["slot 1 2 54 8"]);
}

#[test]
fn a_block_placed_sends_the_hand_alone() {
    let (mut game, id) = survival(Block::AIR, &[(0, PLANKS, 5)]);
    super::container_tests::set(&mut game, AT, Block::STONE.default_state());
    game.tick();
    sent(&mut game, id);
    super::tests::use_block(&mut game, id, AT, false);
    game.tick();
    let found = sent(&mut game, id);
    assert_eq!(found, ["slot 0 2 36 4"]);
}

/// The bytes a shift click into a double chest sends back, with 36 full stacks in the inventory:
/// none for a right guess, and what every click was sent before for a wrong state.
#[test]
fn the_bytes_of_a_shift_click_into_a_double_chest() {
    let stacks: Vec<(i8, &str, i32)> = (0..36).map(|slot| (slot, PLANKS, 64)).collect();
    let bytes = |state_id| {
        let (mut game, id) = double(&stacks);
        open(&mut game, id, AT);
        game.tick();
        packets(&mut game, id);
        let input = Input::Click {
            container: window(&game, id),
            slot: 54,
            button: 0,
            input: ContainerInput::QuickMove,
            seen: Box::new(Seen {
                state_id,
                changed: vec![(54, None), (0, planks(64))],
                carried: None,
            }),
        };
        game.input(id, input).unwrap();
        game.tick();
        let sent = game.take_out(id).into_iter().map(|out| match out {
            Out::Packet(body) => match Clientbound::decode(&body) {
                Ok(Clientbound::ContainerSetContent(_))
                | Ok(Clientbound::ContainerSetSlot(_))
                | Ok(Clientbound::SetCursorItem(_)) => body.len(),
                _ => 0,
            },
            _ => 0,
        });
        sent.sum::<usize>()
    };
    assert_eq!((bytes(0), bytes(1)), (203, 0));
}

/// A change which the server makes and only marks, as a block item consumed, is compared too.
#[test]
fn what_the_server_changes_on_its_own_is_compared() {
    let (mut game, id) = survival(Block::AIR, &[(0, PLANKS, 5)]);
    // The client is told what it was given after it joined.
    let playing = game.players.get_mut(&id).unwrap();
    playing.body.equipment.touch();
    game.tick();
    assert_eq!(sent(&mut game, id), ["slot 0 2 36 5"]);
    let playing = game.players.get_mut(&id).unwrap();
    playing.player.inventory_mut().slots[0] = crate::inventory::Slot::Empty;
    playing.body.equipment.touch();
    game.tick();
    assert_eq!(sent(&mut game, id), ["slot 0 3 36 0"]);
}

/// The client may take a plant out of a pot by itself, or fill a bottle: everything is sent.
#[test]
fn what_a_client_may_predict_alone_is_answered_by_the_whole_content() {
    let cases = [
        (Block::FLOWER_POT, PLANKS),
        (Block::STONE, "minecraft:glass_bottle"),
        (Block::STONE, "minecraft:water_bucket"),
    ];
    for (block, held) in cases {
        let (mut game, id) = survival(Block::AIR, &[(0, held, 1)]);
        super::container_tests::set(&mut game, AT, block.default_state());
        game.tick();
        sent(&mut game, id);
        super::tests::use_block(&mut game, id, AT, false);
        game.tick();
        let found = sent(&mut game, id);
        assert_eq!(found, ["content 0 2"], "{block:?} {held}");
    }
}

/// Filling a bottle from a stack puts the full one in another slot, which we do not do: the
/// client's guess is taken back.
#[test]
fn a_use_of_the_hand_in_the_air_is_answered_by_the_whole_content() {
    for held in ["minecraft:glass_bottle", "minecraft:lily_pad", PLANKS] {
        let (mut game, id) = survival(Block::AIR, &[(0, held, 3)]);
        game.tick();
        sent(&mut game, id);
        let input = Input::UseItem {
            sequence: 1,
            offhand: false,
            rotation: [0.0, 0.0],
        };
        game.input(id, input).unwrap();
        game.tick();
        assert_eq!(sent(&mut game, id), ["content 0 2"], "{held}");
    }
}

/// The five planks land in slot 0: a claim which differs in any way from them is put right.
#[test]
fn a_claim_wrong_in_its_item_count_or_components_is_put_right() {
    let other = |change: &dyn Fn(&mut HashedItem)| {
        let mut claim = planks(5).unwrap();
        change(&mut claim);
        Some(claim)
    };
    let wrong = [
        planks(0),
        planks(4),
        other(&|claim| claim.item = Item::STONE),
        other(&|claim| claim.added.0.push((DataComponentType::MAX_STACK_SIZE, 0))),
    ];
    for guess in wrong {
        let (mut game, id) = looking();
        let seen = Seen {
            state_id: 1,
            changed: vec![(54, planks(0)), (0, guess)],
            carried: planks(0),
        };
        let found = claim(&mut game, id, 54, ContainerInput::QuickMove, seen);
        assert_eq!(found, ["slot 1 2 0 5"]);
    }
}

#[test]
fn a_cursor_guessed_empty_is_sent_with_what_it_holds() {
    let (mut game, id) = looking();
    let found = click(&mut game, id, 54, ContainerInput::Pickup, 1, &[(54, 0)], 0);
    assert_eq!(found, ["cursor 5"]);
}
