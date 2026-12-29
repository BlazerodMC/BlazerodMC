use blazerod_data::{Block, BlockState, MobEffect, properties};
use blazerod_protocol::BlockPos;
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::entity::{EntityValue, Pose};
use blazerod_protocol::play::serverbound::{Direction as Face, PlayerCommandAction};
use blazerod_world::save::GameType;

use crate::collision::BlockView;
use crate::effect::Instance;
use crate::entity_data::{EFFECT_PARTICLES, FLAGS, GLOWING, INVISIBLE, POSE, SLEEPING_POS};
use crate::game::movement::tests::{FLOOR, go, packets, world};
use crate::game::tests::advance;
use crate::game::{Game, Input};

const Y: i32 = FLOOR as i32;
const FOOT: [i32; 3] = [2, Y, 0];
const HEAD: [i32; 3] = [3, Y, 0];
const BED: BlockPos = BlockPos { x: 3, y: Y, z: 0 };
/// `getY() + 9/16 + 0.125`.
const LYING: [f64; 3] = [3.5, FLOOR + 0.6875, 0.5];
pub(in crate::game) const NIGHT: i64 = 18_000;

fn part(block: Block, head: bool) -> BlockState {
    let bed = block.default_state();
    let bed = bed.set(properties::FACING, properties::Facing::East);
    let part = match head {
        true => properties::Part::Head,
        false => properties::Part::Foot,
    };
    bed.and_then(|bed| bed.set(properties::PART, part)).unwrap()
}

/// A world at night with a bed beside the player, its head to the east.
pub(in crate::game) fn bedroom(block: Block) -> (Game, i32) {
    let (mut game, id) = world(GameType::Survival, &[]);
    assert!(game.chunks.change_block(FOOT, part(block, false), 0));
    assert!(game.chunks.change_block(HEAD, part(block, true), 0));
    game.set_day_time(NIGHT);
    packets(&mut game, id);
    (game, id)
}

pub(in crate::game) fn click(game: &mut Game, id: i32) {
    let [x, y, z] = FOOT;
    let input = Input::UseItemOn {
        position: BlockPos { x, y, z },
        face: Face::Up,
        cursor: [0.5, 0.5, 0.5],
        sequence: 1,
        offhand: false,
    };
    game.input(id, input).unwrap();
}

/// Accepts the teleports told, as a client does.
fn accept(game: &mut Game, id: i32) -> Vec<Clientbound<'static>> {
    let told = packets(game, id);
    for packet in &told {
        if let Clientbound::PlayerPosition(to) = packet {
            let input = Input::AcceptTeleport {
                id: to.teleport_id.0,
                position: [to.position.x, to.position.y, to.position.z],
                rotation: [to.y_rot, to.x_rot],
            };
            game.input(id, input).unwrap();
        }
    }
    told
}

pub(in crate::game) fn asleep(block: Block) -> (Game, i32) {
    let (mut game, id) = bedroom(block);
    click(&mut game, id);
    accept(&mut game, id);
    assert_eq!(game.players[&id].player.sleeping, Some(BED));
    (game, id)
}

fn occupied(game: &Game, [x, y, z]: [i32; 3]) -> bool {
    let state = game.chunks.block_state(x, y, z).unwrap();
    state.get(properties::OCCUPIED) == Some(true)
}

fn woke_animated(told: &[Clientbound], id: i32) -> bool {
    told.iter().any(
        |packet| matches!(packet, Clientbound::Animate(a) if a.entity_id.0 == id && a.action == 0),
    )
}

/// Standing beside the bed, which is free.
fn up(game: &Game, id: i32) {
    let playing = &game.players[&id];
    assert_eq!(playing.player.sleeping, None);
    let [x, y, _] = playing.player.position;
    assert_eq!(y, FLOOR, "{x}");
    assert_eq!(playing.player.pitch, 0.0);
    assert_eq!(playing.body.pose, Pose::Standing);
    assert!(!occupied(game, HEAD));
}

#[test]
fn a_player_lies_down_at_night_and_the_others_see_it() {
    let (mut game, id) = bedroom(Block::RED_BED);
    let other = crate::game::movement::tests::arrive(&mut game, GameType::Survival, 2);
    // Seen once the chunk has been sent.
    for _ in 0..10 {
        advance(&mut game);
        game.input(other, Input::ChunkBatch(64.0)).unwrap();
    }
    // Who sees whom is only re-examined when someone moves.
    go(&mut game, other, [0.6, FLOOR, 0.5], true);
    game.update_view(other);
    advance(&mut game);
    packets(&mut game, id);
    packets(&mut game, other);
    assert!(
        game.tracker.sees(other).any(|seen| seen == id),
        "not tracked"
    );
    click(&mut game, id);
    let playing = &game.players[&id];
    assert_eq!(playing.player.position, LYING);
    assert_eq!(playing.player.sleeping, Some(BED));
    assert!(occupied(&game, HEAD));
    advance(&mut game);
    assert!(occupied(&game, FOOT), "the other half follows");
    assert_eq!(game.players[&id].body.pose, Pose::Sleeping);
    assert_eq!(
        game.players[&id].player.position, LYING,
        "nothing moves them"
    );
    let values: Vec<_> = packets(&mut game, other)
        .into_iter()
        .filter_map(|packet| match packet {
            Clientbound::SetEntityData(data) if data.entity_id == id => Some(data.values),
            _ => None,
        })
        .flatten()
        .collect();
    let value = |index| values.iter().find(|(i, _)| *i == index).map(|(_, v)| v);
    assert_eq!(value(POSE), Some(&EntityValue::Pose(Pose::Sleeping)));
    assert_eq!(
        value(SLEEPING_POS),
        Some(&EntityValue::OptionalBlockPos(Some(BED)))
    );
    // A second sleeper finds it taken.
    click(&mut game, other);
    assert_eq!(game.players[&other].player.sleeping, None);
}

#[test]
fn a_bed_cannot_be_slept_in_by_day_but_keeps_its_point() {
    for (time, slept) in [
        (12_522, false),
        (12_523, true),
        (23_477, true),
        (23_478, false),
    ] {
        let (mut game, id) = bedroom(Block::RED_BED);
        game.set_day_time(time + 24_000);
        click(&mut game, id);
        let player = &game.players[&id].player;
        assert_eq!(player.sleeping.is_some(), slept, "{time}");
        assert!(player.respawn.is_some());
    }
}

#[test]
fn a_sleeper_does_not_move() {
    let (mut game, id) = asleep(Block::RED_BED);
    for near in [[3.0, LYING[1], 0.5], [LYING[0], LYING[1] + 0.9, 0.5]] {
        go(&mut game, id, near, false);
        assert_eq!(game.players[&id].player.position, LYING);
        assert!(accept(&mut game, id).is_empty());
        advance(&mut game);
        packets(&mut game, id);
    }
    go(&mut game, id, [1.5, FLOOR, 0.5], true);
    assert_eq!(game.players[&id].player.position, LYING);
    let told = packets(&mut game, id);
    assert!(
        told.iter()
            .any(|p| matches!(p, Clientbound::PlayerPosition(_)))
    );
}

#[test]
fn a_sleeper_gets_up_when_asked_when_day_comes_when_hurt_or_without_a_bed() {
    let leave = || Input::Command(PlayerCommandAction::StopSleeping);
    for (why, timer) in [("asked", 101), ("day", 100), ("hurt", 0), ("spectator", 0)] {
        let (mut game, id) = asleep(Block::RED_BED);
        match why {
            "asked" => game.input(id, leave()).unwrap(),
            "day" => game.set_day_time(0),
            "hurt" => assert!(game.hurt(id, "minecraft:generic", 1.0)),
            _ => game.players.get_mut(&id).unwrap().player.game_mode = GameType::Spectator,
        }
        advance(&mut game);
        assert!(woke_animated(&accept(&mut game, id), id), "{why}");
        up(&game, id);
        assert_eq!(game.players[&id].player.sleep_timer, timer, "{why}");
    }
    // The bed broken: they stay where they lay.
    let (mut game, id) = asleep(Block::RED_BED);
    game.chunks
        .change_block(HEAD, Block::AIR.default_state(), 0);
    advance(&mut game);
    assert_eq!(game.players[&id].player.sleeping, None);
    assert_eq!(game.players[&id].player.position, LYING);
    assert!(woke_animated(&packets(&mut game, id), id));
}

#[test]
fn a_sleeper_who_leaves_is_saved_up_and_one_saved_asleep_comes_back_up() {
    let (mut game, id) = asleep(Block::RED_BED);
    let mut saved = game.players[&id].player.clone();
    let (_, left) = game.leave(id).unwrap();
    assert_eq!(left.sleeping, None);
    assert_eq!(left.position[1], FLOOR);
    assert!(!occupied(&game, HEAD));
    // A save during the sleep, then a crash: the bed stayed taken in the chunk.
    let taken = part(Block::RED_BED, true)
        .set(properties::OCCUPIED, true)
        .unwrap();
    game.chunks.change_block(HEAD, taken, 0);
    saved.respawn = None;
    saved.sleep_timer = 100;
    let id = crate::game::movement::tests::arrive_as(&mut game, *saved, 3);
    up(&game, id);
    assert_eq!(game.players[&id].player.sleep_timer, 0);
}

#[test]
fn a_straw_bed_breaks_when_left_and_sets_no_point() {
    let (mut game, id) = asleep(Block::STRAW_BED);
    assert_eq!(game.players[&id].player.position[1], FLOOR + 0.375);
    assert_eq!(game.players[&id].player.respawn, None);
    game.input(id, Input::Command(PlayerCommandAction::StopSleeping))
        .unwrap();
    for [x, y, z] in [HEAD, FOOT] {
        assert!(game.chunks.block_state(x, y, z).unwrap().air(), "{x}");
    }
}

#[test]
fn a_sleeper_with_nowhere_to_stand_gets_up_above_the_head_of_the_bed() {
    let (mut game, id) = asleep(Block::RED_BED);
    for x in 0..=6 {
        for z in -3..=3 {
            for y in [Y, Y + 1] {
                if y != Y || ![[2, 0], [3, 0]].contains(&[x, z]) {
                    let stone = Block::STONE.default_state();
                    game.chunks.change_block([x, y, z], stone, 0);
                }
            }
        }
    }
    game.input(id, Input::Command(PlayerCommandAction::StopSleeping))
        .unwrap();
    let position = game.players[&id].player.position;
    assert_eq!(position, [3.5, f64::from(Y) + 1.1, 0.5]);
}

#[test]
fn a_sleeping_position_at_the_ends_of_the_numbers_is_no_harm() {
    for end in [i32::MAX, i32::MIN] {
        for axis in 0..3 {
            let mut at = [3, Y, 0];
            at[axis] = end;
            let [x, y, z] = at;
            let bed = Some(BlockPos { x, y, z });
            // Read from a file, then found in a player who is already there.
            let (mut game, id) = bedroom(Block::RED_BED);
            let mut saved = game.players[&id].player.clone();
            saved.sleeping = bed;
            let id = crate::game::movement::tests::arrive_as(&mut game, *saved, 3);
            assert_eq!(game.players[&id].player.sleeping, None, "{at:?}");
            game.players.get_mut(&id).unwrap().player.sleeping = bed;
            advance(&mut game);
            // In a chunk which is not there they lie on until they get up.
            game.input(id, Input::Command(PlayerCommandAction::StopSleeping))
                .unwrap();
            assert_eq!(game.players[&id].player.sleeping, None, "{at:?}");
        }
    }
}

#[test]
fn every_sleep_timer_of_a_file_counts_as_in_vanilla() {
    let after = |game: &mut Game, id: i32, timer: i16| {
        game.players.get_mut(&id).unwrap().player.sleep_timer = timer;
        advance(game);
        game.players[&id].player.sleep_timer
    };
    let (mut game, id) = bedroom(Block::RED_BED);
    for (read, counted) in [
        (i16::MIN, i16::MIN),
        (-1, -1),
        (0, 0),
        (1, 2),
        (108, 109),
        (109, 0),
        (110, 0),
        (200, 0),
        (i16::MAX, 0),
    ] {
        assert_eq!(after(&mut game, id, read), counted, "awake, {read}");
    }
    let (mut game, id) = asleep(Block::RED_BED);
    // No night is skipped under them.
    game.set_night_rules(101, true);
    for (read, counted) in [
        (i16::MIN, i16::MIN + 1),
        (-1, 0),
        (99, 100),
        (100, 100),
        (i16::MAX, 100),
    ] {
        assert_eq!(after(&mut game, id, read), counted, "asleep, {read}");
    }
}

#[test]
fn a_sleeper_with_effects_is_shown_as_both_and_comes_back_from_death_as_neither() {
    let (mut game, id) = bedroom(Block::RED_BED);
    for effect in [MobEffect::INVISIBILITY, MobEffect::GLOWING] {
        assert!(game.add_effect(id, effect, Instance::new(600, 0)));
    }
    click(&mut game, id);
    accept(&mut game, id);
    advance(&mut game);
    // Comes once they lie there.
    let other = crate::game::movement::tests::arrive(&mut game, GameType::Survival, 2);
    let mut seen = Vec::new();
    for _ in 0..10 {
        advance(&mut game);
        game.input(other, Input::ChunkBatch(64.0)).unwrap();
        seen.extend(packets(&mut game, other));
    }
    // Who sees whom is only re-examined when someone moves.
    go(&mut game, other, [0.6, FLOOR, 0.5], true);
    game.update_view(other);
    advance(&mut game);
    seen.extend(packets(&mut game, other));
    fn told(packets: &[Clientbound<'static>], id: i32, index: u8) -> Option<EntityValue<'static>> {
        let values = packets.iter().filter_map(|packet| match packet {
            Clientbound::SetEntityData(data) if data.entity_id == id => Some(&data.values),
            _ => None,
        });
        let mut values = values.flatten().filter(|value| value.0 == index);
        values.next_back().map(|value| value.1.clone())
    }
    let flags = INVISIBLE | GLOWING;
    assert_eq!(told(&seen, id, FLAGS), Some(EntityValue::Byte(flags as i8)));
    assert_eq!(
        told(&seen, id, POSE),
        Some(EntityValue::Pose(Pose::Sleeping))
    );
    let bed = EntityValue::OptionalBlockPos(Some(BED));
    assert_eq!(told(&seen, id, SLEEPING_POS), Some(bed));
    let particles = told(&seen, id, EFFECT_PARTICLES);
    let Some(EntityValue::Particles(particles)) = particles else {
        panic!("{particles:?}");
    };
    assert_eq!(particles.len(), 2);
    assert_eq!(game.players[&id].player.sleeping, Some(BED), "slept on");

    // Killed in their sleep: the bed is freed, then the dead come back with nothing of both.
    assert!(game.hurt(id, "minecraft:generic_kill", 1000.0));
    assert!(!occupied(&game, HEAD));
    accept(&mut game, id);
    game.input(id, Input::ClientCommand(0)).unwrap();
    for _ in 0..3 {
        advance(&mut game);
    }
    let playing = &game.players[&id];
    assert!(playing.player.health > 0.0);
    assert!(playing.player.effects.is_empty());
    assert_eq!(playing.player.sleeping, None);
    assert_eq!(playing.body.pose, Pose::Standing);
    for (index, _) in playing.body.data.for_newcomer() {
        assert!(![FLAGS, POSE, SLEEPING_POS, EFFECT_PARTICLES].contains(&index));
    }
}
