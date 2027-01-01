use blazerod_data::{Block, SoundEvent, properties};
use blazerod_protocol::play::Clientbound;
use blazerod_world::save::GameType;

use crate::collision::BlockView;
use crate::game::movement::tests::{FLOOR, packets, world};
use crate::game::place::tests::give;
use crate::game::window::tests::use_block;
use crate::game::{Game, Input};
use crate::inventory::Slot;

const AT: [i32; 3] = [2, FLOOR as i32, 0];
const OFFHAND: i8 = 40;

fn anchor(mode: GameType, charges: u8, held: Option<&str>) -> (Game, i32) {
    let (mut game, id) = world(mode, &[]);
    let [x, y, z] = AT;
    game.run_console(
        &format!("setblock {x} {y} {z} respawn_anchor[charges={charges}]"),
        true,
    );
    if let Some(item) = held {
        give(&mut game, id, 0, item, 2, Vec::new());
    }
    packets(&mut game, id);
    (game, id)
}

fn charges(game: &Game) -> Option<u8> {
    let [x, y, z] = AT;
    let state = game.chunks.block_state(x, y, z).unwrap();
    state.get(properties::CHARGES)
}

fn held(game: &Game, id: i32, slot: usize) -> i32 {
    match &game.players[&id].player.inventory().slots[slot] {
        Slot::Stack(stack) => stack.count,
        _ => 0,
    }
}

#[test]
fn glowstone_of_either_hand_charges_it_up_to_four() {
    for (mode, left) in [(GameType::Survival, 1), (GameType::Creative, 2)] {
        let (mut game, id) = anchor(mode, 0, Some("minecraft:glowstone"));
        use_block(&mut game, id, AT, false);
        assert_eq!(charges(&game), Some(1));
        assert_eq!(held(&game, id, 0), left);
    }
    let (mut game, id) = anchor(GameType::Survival, 3, None);
    give(&mut game, id, OFFHAND, "minecraft:glowstone", 2, Vec::new());
    // The main hand passes: it does not blow up.
    use_block(&mut game, id, AT, false);
    assert_eq!(charges(&game), Some(3));
    use_block(&mut game, id, AT, true);
    assert_eq!(charges(&game), Some(4));
    assert_eq!(held(&game, id, OFFHAND as usize), 1);
}

#[test]
fn who_sneaks_or_watches_and_an_empty_anchor_change_nothing() {
    let (mut game, id) = anchor(GameType::Survival, 2, Some("minecraft:glowstone"));
    game.input(id, Input::Sneak(true)).unwrap();
    use_block(&mut game, id, AT, false);
    assert_eq!(charges(&game), Some(2));
    for (mode, charge) in [(GameType::Spectator, 2), (GameType::Survival, 0)] {
        let (mut game, id) = anchor(mode, charge, None);
        use_block(&mut game, id, AT, false);
        assert_eq!(charges(&game), Some(charge), "{mode:?}");
    }
}

#[test]
fn a_charged_one_blows_up_out_of_the_nether_and_leaves_fire() {
    let (mut game, id) = anchor(GameType::Creative, 1, None);
    use_block(&mut game, id, AT, false);
    assert_eq!(charges(&game), None);
    let [x, y, z] = AT;
    let around = (-4..=4).flat_map(|dx| (-4..=4).map(move |dz| (dx, dz)));
    let blocks: Vec<_> = around
        .flat_map(|(dx, dz)| (-3..=1).map(move |dy| [x + dx, y + dy, z + dz]))
        .map(|[x, y, z]| game.chunks.block_state(x, y, z).unwrap())
        .collect();
    assert!(blocks.iter().any(|state| state.block() == Block::FIRE));
    let sent = packets(&mut game, id);
    assert!(sent.iter().any(|p| matches!(p, Clientbound::Explode(_))));
}

#[test]
fn water_at_its_side_keeps_the_blocks() {
    for water in [[3, FLOOR as i32, 0], [2, FLOOR as i32 + 1, 0]] {
        let (mut game, id) = anchor(GameType::Creative, 4, None);
        let [x, y, z] = water;
        game.run_console(&format!("setblock {x} {y} {z} water"), true);
        use_block(&mut game, id, AT, false);
        let floor = game.chunks.block_state(1, FLOOR as i32 - 1, 0).unwrap();
        assert!(!floor.air(), "{water:?}");
        assert_eq!(charges(&game), None);
    }
}

#[test]
fn whom_it_kills_is_told_of_the_game_design() {
    let (mut game, id) = anchor(GameType::Survival, 1, None);
    game.players.get_mut(&id).unwrap().player.health = 1.0;
    use_block(&mut game, id, AT, false);
    let told = crate::game::death::tests::kill_messages(&packets(&mut game, id));
    assert_eq!(told, ["death.attack.badRespawnPoint.message"]);
}

#[test]
fn in_the_nether_it_keeps_the_respawn_point_once() {
    let (mut game, id) = anchor(GameType::Survival, 1, None);
    game.dimension = 1;
    use_block(&mut game, id, AT, false);
    assert_eq!(charges(&game), Some(1));
    let point = game.players[&id].player.respawn.clone().expect("a point");
    assert_eq!([point.position.x, point.position.z], [AT[0], AT[2]]);
    // Where a player comes back once the Nether is open.
    assert_eq!(point.dimension, game.players[&id].player.dimension);
    let set = i32::from(SoundEvent::BLOCK_RESPAWN_ANCHOR_SET_SPAWN.id());
    let heard = |game: &mut Game| {
        let sent = packets(game, id);
        sent.iter().any(
            |packet| matches!(packet, Clientbound::Sound(s) if s.sound.registered() == Some(set)),
        )
    };
    assert!(heard(&mut game));
    use_block(&mut game, id, AT, false);
    assert!(!heard(&mut game));
}

#[test]
fn a_full_one_takes_no_more_and_the_comparator_reads_each_charge() {
    let (mut game, id) = anchor(GameType::Survival, 0, Some("minecraft:glowstone"));
    give(&mut game, id, 0, "minecraft:glowstone", 6, Vec::new());
    let [x, y, z] = [AT[0] + 1, AT[1], AT[2]];
    game.run_console(
        &format!("setblock {x} {y} {z} comparator[facing=west]"),
        true,
    );
    for (charge, signal) in [(1, 3), (2, 7), (3, 11), (4, 15)] {
        use_block(&mut game, id, AT, false);
        assert_eq!(charges(&game), Some(charge));
        for _ in 0..4 {
            game.tick();
        }
        let entry = game.chunks.synced_block_entity([x, y, z]).unwrap();
        assert_eq!(
            entry.get("OutputSignal"),
            Some(&blazerod_nbt::Tag::Int(signal))
        );
    }
    assert_eq!(held(&game, id, 0), 2);
    // A fifth block of glowstone stays in the hand, which the anchor blows up.
    game.dimension = 1;
    use_block(&mut game, id, AT, false);
    assert_eq!(charges(&game), Some(4));
    assert_eq!(held(&game, id, 0), 2);
}
