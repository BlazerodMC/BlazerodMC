//! The compass used on a lodestone, and what it does when the lodestone goes.

use blazerod_data::{Block, Item};
use blazerod_nbt::Tag;
use blazerod_protocol::play::Clientbound;
use blazerod_world::save::GameType;

use super::*;
use crate::game::movement::tests::{FLOOR, packets, world};
use crate::game::place::tests::give;
use crate::game::window::tests::use_block;
use crate::world_change::UPDATE_ALL;

const AT: [i32; 3] = [2, FLOOR as i32, 0];

/// A player with `count` compasses beside a lodestone.
fn beside(mode: GameType, count: i32) -> (Game, i32) {
    let (mut game, id) = world(mode, &[(AT, Block::LODESTONE)]);
    give(&mut game, id, 0, "minecraft:compass", count, Vec::new());
    (game, id)
}

/// The count of each compass carried, and the place it follows.
fn compasses(game: &mut Game, id: i32) -> Vec<(i32, Option<[i32; 3]>)> {
    let inventory = game.players[&id].player.inventory();
    let stacks = inventory.slots.iter().filter_map(|slot| match slot {
        Slot::Stack(stack) if stack.kind.item == Item::COMPASS => Some(stack),
        _ => None,
    });
    stacks
        .map(|stack| (stack.count, followed(stack, LEVELS[0])))
        .collect()
}

#[test]
fn a_compass_used_on_a_lodestone_follows_it() {
    let (mut game, id) = beside(GameType::Survival, 1);
    packets(&mut game, id);
    use_block(&mut game, id, AT, false);
    assert_eq!(compasses(&mut game, id), [(1, Some(AT))]);
    let mut heard = packets(&mut game, id).into_iter();
    assert!(heard.any(|packet| matches!(packet, Clientbound::Sound(_))));
    // One of a pile, and in creative the pile stays whole.
    for (mode, left) in [(GameType::Survival, 2), (GameType::Creative, 3)] {
        let (mut game, id) = beside(mode, 3);
        use_block(&mut game, id, AT, false);
        let mut found = compasses(&mut game, id);
        found.sort_by_key(|one| one.1.is_some());
        assert_eq!(found, [(left, None), (1, Some(AT))], "{mode:?}");
    }
}

#[test]
fn it_forgets_a_lodestone_which_is_gone() {
    let (mut game, id) = beside(GameType::Survival, 1);
    use_block(&mut game, id, AT, false);
    game.tick();
    assert_eq!(compasses(&mut game, id), [(1, Some(AT))]);
    let [x, y, z] = AT;
    let air = Block::AIR.default_state();
    assert!(game.chunks.change_block(AT, air, UPDATE_ALL));
    packets(&mut game, id);
    for _ in 0..2 {
        game.tick();
    }
    assert_eq!(compasses(&mut game, id), [(1, None)]);
    // The client is told, or its needle would go on pointing.
    let mut told = packets(&mut game, id).into_iter();
    assert!(told.any(|packet| matches!(packet, Clientbound::ContainerSetSlot(_))));
    // Still a lodestone compass: it keeps its name and spins.
    let inventory = game.players[&id].player.inventory();
    let held = inventory.slots.iter().find_map(|slot| match slot {
        Slot::Stack(stack) => stack.component(TRACKER).cloned(),
        _ => None,
    });
    // The tracker stays, empty: `tracked` is not written when true.
    assert_eq!(
        held,
        Some(Tag::Compound(blazerod_nbt::Compound::new())),
        "{x} {y} {z}"
    );
}

#[test]
fn one_which_follows_where_no_chunk_is_keeps_its_place() {
    let (mut game, id) = beside(GameType::Survival, 1);
    let far = [10_000, AT[1], 0];
    let playing = game.players.get_mut(&id).unwrap();
    let slot = &mut playing.player.inventory_mut().slots[0];
    let Slot::Stack(stack) = slot else {
        panic!("no compass");
    };
    let there = tracker(Some((LEVELS[0], far)));
    *stack = stack.with_component(TRACKER, Some(there));
    playing.body.equipment.touch();
    for _ in 0..3 {
        game.tick();
    }
    assert_eq!(compasses(&mut game, id), [(1, Some(far))]);
}

#[test]
fn only_who_carries_a_bound_compass_is_looked_through() {
    let (mut game, id) = beside(GameType::Survival, 3);
    let looks = |game: &mut Game| {
        LOOKS.with(|looks| looks.set(0));
        for _ in 0..20 {
            game.tick();
        }
        LOOKS.with(std::cell::Cell::get)
    };
    // Compasses which follow nothing.
    assert_eq!(looks(&mut game), 0);
    use_block(&mut game, id, AT, false);
    game.tick();
    assert_eq!(looks(&mut game), 20);
    // Forgotten, it is looked through no more.
    let air = Block::AIR.default_state();
    assert!(game.chunks.change_block(AT, air, UPDATE_ALL));
    game.tick();
    game.tick();
    assert_eq!(looks(&mut game), 0);
}
