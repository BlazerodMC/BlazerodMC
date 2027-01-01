use blazerod_data::{Block, Item, properties};
use blazerod_protocol::play::Clientbound;
use blazerod_world::save::GameType;

use crate::collision::BlockView;
use crate::game::Game;
use crate::game::movement::tests::{FLOOR, packets, world};
use crate::game::place::tests::give;
use crate::game::window::tests::use_block;
use crate::inventory::Slot;

const Y: i32 = FLOOR as i32;
/// The frame the eye goes in: the middle of the north side of a ring whose inside starts at
/// `[2, Y, 2]`.
const LAST: [i32; 3] = [3, Y, 1];

/// The twelve places of the ring, with the side each faces to look inward.
fn ring() -> Vec<([i32; 3], &'static str)> {
    (2..5)
        .flat_map(|at| {
            [
                ([at, Y, 1], "south"),
                ([at, Y, 5], "north"),
                ([1, Y, at], "east"),
                ([5, Y, at], "west"),
            ]
        })
        .collect()
}

/// The ring, each frame facing as `facing` says and with an eye but the last.
fn built(mode: GameType, facing: impl Fn([i32; 3], &'static str) -> &'static str) -> (Game, i32) {
    let (mut game, id) = world(mode, &[]);
    for (cell @ [x, y, z], inward) in ring() {
        let side = facing(cell, inward);
        let eye = cell != LAST;
        game.run_console(
            &format!("setblock {x} {y} {z} end_portal_frame[facing={side},eye={eye}]"),
            true,
        );
    }
    give(&mut game, id, 0, "minecraft:ender_eye", 3, Vec::new());
    packets(&mut game, id);
    (game, id)
}

fn inside(game: &Game) -> usize {
    let cells = (2..5).flat_map(|x| (2..5).map(move |z| (x, z)));
    let portal = |&(x, z): &(i32, i32)| {
        game.chunks.block_state(x, Y, z).unwrap().block() == Block::END_PORTAL
    };
    cells.filter(portal).count()
}

/// The level events told to the player, with whether all hear them.
fn events(game: &mut Game, id: i32) -> Vec<(i32, bool)> {
    let sent = packets(game, id).into_iter();
    sent.filter_map(|packet| match packet {
        Clientbound::LevelEvent(event) => Some((event.event, event.global)),
        _ => None,
    })
    .collect()
}

#[test]
fn the_twelfth_eye_opens_the_portal_for_all_to_hear() {
    for (mode, left) in [(GameType::Survival, 2), (GameType::Creative, 3)] {
        let (mut game, id) = built(mode, |_, inward| inward);
        game.run_console(&format!("setblock 3 {Y} 3 torch"), true);
        use_block(&mut game, id, LAST, false);
        assert_eq!(inside(&game), 9);
        assert_eq!(held(&game, id, 0), left);
        let [x, y, z] = LAST;
        let frame = game.chunks.block_state(x, y, z).unwrap();
        assert_eq!(frame.get(properties::EYE), Some(true));
        game.tick();
        let events = events(&mut game, id);
        assert!(events.contains(&(1503, false)), "{events:?}");
        assert!(events.contains(&(1038, true)), "{events:?}");
        // The torch which stood inside dropped.
        let dropped = game.items();
        assert!(
            dropped
                .iter()
                .any(|item| item.stack.kind.item == Item::TORCH)
        );
    }
}

#[test]
fn a_ring_with_a_frame_turned_or_without_its_eye_stays_shut() {
    // One frame turned out, and all of them.
    let turned = |cell: [i32; 3], inward: &'static str| {
        if cell == [2, Y, 5] { "south" } else { inward }
    };
    let (mut game, id) = built(GameType::Survival, turned);
    use_block(&mut game, id, LAST, false);
    assert_eq!(inside(&game), 0);
    let out = |_, inward| match inward {
        "south" => "north",
        "north" => "south",
        "east" => "west",
        _ => "east",
    };
    let (mut game, id) = built(GameType::Survival, out);
    use_block(&mut game, id, LAST, false);
    assert_eq!(inside(&game), 0);
    // An eye lacks at another place.
    let (mut game, id) = built(GameType::Survival, |_, inward| inward);
    game.run_console(
        &format!("setblock 4 {Y} 5 end_portal_frame[facing=north,eye=false]"),
        true,
    );
    use_block(&mut game, id, LAST, false);
    assert_eq!(inside(&game), 0);
}

#[test]
fn a_frame_which_has_its_eye_takes_none_and_the_comparator_reads_it() {
    let (mut game, id) = built(GameType::Survival, |_, inward| inward);
    game.run_console(&format!("setblock 3 {Y} 0 comparator[facing=south]"), true);
    let powered = |game: &Game| {
        let state = game.chunks.block_state(3, Y, 0).unwrap();
        state.get(properties::POWERED)
    };
    use_block(&mut game, id, [2, Y, 1], false);
    assert_eq!(held(&game, id, 0), 3);
    use_block(&mut game, id, LAST, false);
    for _ in 0..4 {
        game.tick();
    }
    assert_eq!(powered(&game), Some(true));
}

#[test]
fn without_the_game_rule_only_those_near_hear_the_portal() {
    let (mut game, id) = built(GameType::Survival, |_, inward| inward);
    game.run_console("gamerule global_sound_events false", true);
    packets(&mut game, id);
    use_block(&mut game, id, LAST, false);
    let events = events(&mut game, id);
    assert!(events.contains(&(1038, false)), "{events:?}");
}

fn held(game: &Game, id: i32, slot: usize) -> i32 {
    match &game.players[&id].player.inventory().slots[slot] {
        Slot::Stack(stack) => stack.count,
        _ => 0,
    }
}
