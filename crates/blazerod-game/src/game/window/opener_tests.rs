//! Who looks into a barrel or a chest, and what the others see and hear of it.

use blazerod_data::{Block, properties};
use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::play::Clientbound;
use blazerod_world::save::GameType;

use super::container_tests::{AT, EAST, double, open, player, set, survival};
use super::openers::sound;
use super::tests::left;
use crate::collision::BlockView;
use crate::game::movement::tests::{arrive, packets};
use crate::game::{Game, Input};

/// `action count` of the block events, `name x y z` of the sounds, coordinates in eighths from
/// [`AT`].
pub(super) fn seen(game: &mut Game, id: i32) -> Vec<String> {
    let name = |packet: Clientbound| match packet {
        Clientbound::BlockEvent(event) => {
            let block = Block::from_id(event.block.0 as u16).unwrap();
            let x = event.position.x - AT[0];
            Some(format!(
                "event {x} {} {} {}",
                block.name(),
                event.action,
                event.parameter
            ))
        }
        Clientbound::Sound(packet) => {
            let name = [
                "barrel.open",
                "barrel.close",
                "chest.open",
                "chest.close",
                "chest.locked",
                "copper_chest.open",
                "ender_chest.open",
                "ender_chest.close",
                "shulker_box.open",
                "shulker_box.close",
            ]
            .into_iter()
            .find(|name| {
                sound(&format!("minecraft:block.{name}"))
                    == Some(packet.sound.registered().unwrap())
            })?;
            let [x, y, z] = [packet.x, packet.y, packet.z];
            Some(format!(
                "{name} {} {} {}",
                x - AT[0] * 8,
                y - AT[1] * 8,
                z - AT[2] * 8
            ))
        }
        _ => None,
    };
    packets(game, id).into_iter().filter_map(name).collect()
}

pub(super) fn ticks(game: &mut Game, count: usize) {
    for _ in 0..count {
        game.tick();
    }
}

fn is_open(game: &Game, at: [i32; 3]) -> bool {
    let state = game.chunks.block_state(at[0], at[1], at[2]).unwrap();
    state.get(properties::OPEN).unwrap()
}

pub(super) fn close(game: &mut Game, id: i32) {
    game.input(id, Input::CloseContainer).unwrap();
}

/// A second player, at the same place.
pub(super) fn join(game: &mut Game, first: i32) -> i32 {
    let second = arrive(game, GameType::Survival, 2);
    let position = game.players[&first].player.position;
    game.players.get_mut(&second).unwrap().player.position = position;
    game.tick();
    packets(game, second);
    second
}

#[test]
fn a_hopper_is_silent_and_counts_nobody() {
    let (mut game, id) = survival(Block::HOPPER, &[]);
    seen(&mut game, id);
    open(&mut game, id, AT);
    ticks(&mut game, 1);
    assert_eq!(seen(&mut game, id), Vec::<String>::new());
    close(&mut game, id);
    ticks(&mut game, 1);
    assert_eq!(seen(&mut game, id), Vec::<String>::new());
}

#[test]
fn a_barrel_is_open_while_someone_looks_into_it() {
    let (mut game, first) = survival(Block::BARREL, &[]);
    let second = join(&mut game, first);
    open(&mut game, first, AT);
    assert!(is_open(&game, AT));
    // The default barrel faces north: the sound comes from that face.
    assert_eq!(seen(&mut game, second), ["barrel.open 4 4 0"]);
    open(&mut game, second, AT);
    ticks(&mut game, 6);
    close(&mut game, first);
    assert!(is_open(&game, AT));
    assert_eq!(seen(&mut game, second), Vec::<String>::new());
    close(&mut game, second);
    assert!(!is_open(&game, AT));
    assert_eq!(seen(&mut game, second), ["barrel.close 4 4 0"]);
}

#[test]
fn the_lid_of_a_chest_follows_the_count_of_those_who_look() {
    let (mut game, first) = survival(Block::CHEST, &[]);
    let second = join(&mut game, first);
    open(&mut game, first, AT);
    assert_eq!(seen(&mut game, second), ["chest.open 4 4 4"]);
    game.tick();
    assert_eq!(seen(&mut game, second), ["event 0 minecraft:chest 1 1"]);
    open(&mut game, second, AT);
    game.tick();
    assert_eq!(seen(&mut game, second), ["event 0 minecraft:chest 1 2"]);
    close(&mut game, first);
    close(&mut game, second);
    game.tick();
    // One event for each count: the sound comes as the window closes, the events with the tick.
    assert_eq!(
        seen(&mut game, second),
        [
            "chest.close 4 4 4",
            "event 0 minecraft:chest 1 1",
            "event 0 minecraft:chest 1 0"
        ]
    );
}

#[test]
fn a_double_chest_has_two_lids_and_one_sound() {
    for clicked in [AT, EAST] {
        let (mut game, id) = double(&[]);
        open(&mut game, id, clicked);
        game.tick();
        // The right half, to the east, first; the sound between the two.
        assert_eq!(
            seen(&mut game, id),
            [
                "chest.open 8 4 4",
                "event 1 minecraft:chest 1 1",
                "event 0 minecraft:chest 1 1"
            ]
        );
    }
}

#[test]
fn a_spectator_opens_nothing_the_others_could_see() {
    let (mut game, id) = player(GameType::Spectator, Block::BARREL, &[]);
    open(&mut game, id, AT);
    game.tick();
    assert!(!is_open(&game, AT));
    assert_eq!(seen(&mut game, id), Vec::<String>::new());
}

/// A spectator is no longer counted, and their closing is not heard of.
#[test]
fn the_recheck_counts_again_those_who_look() {
    let (mut game, id) = survival(Block::BARREL, &[]);
    open(&mut game, id, AT);
    ticks(&mut game, 12);
    assert!(is_open(&game, AT));
    game.players.get_mut(&id).unwrap().player.game_mode = GameType::Spectator;
    close(&mut game, id);
    assert!(is_open(&game, AT));
    ticks(&mut game, 5);
    assert!(!is_open(&game, AT));
}

#[test]
fn the_recheck_tells_the_lid_again_while_it_is_open() {
    let (mut game, id) = survival(Block::CHEST, &[]);
    open(&mut game, id, AT);
    game.tick();
    seen(&mut game, id);
    let mut told = Vec::new();
    for tick in 2..=10 {
        game.tick();
        told.extend(seen(&mut game, id).into_iter().map(|event| (tick, event)));
    }
    let lid = "event 0 minecraft:chest 1 1".to_owned();
    assert_eq!(told, [(5, lid.clone()), (10, lid)]);
}

#[test]
fn a_player_who_leaves_or_dies_no_longer_counts() {
    for dies in [false, true] {
        let (mut game, id) = survival(Block::BARREL, &[]);
        let watcher = join(&mut game, id);
        open(&mut game, id, AT);
        if dies {
            assert!(game.hurt(id, "minecraft:generic_kill", 1000.0));
            ticks(&mut game, 20);
        } else {
            game.leave(id).unwrap();
        }
        assert!(!is_open(&game, AT), "{dies}");
        let heard = seen(&mut game, watcher);
        assert_eq!(heard, ["barrel.open 4 4 0", "barrel.close 4 4 0"]);
    }
}

/// Another window replaces this one: its container is told.
#[test]
fn opening_another_container_closes_the_first() {
    let (mut game, id) = survival(Block::BARREL, &[]);
    set(&mut game, EAST, Block::BARREL.default_state());
    open(&mut game, id, AT);
    open(&mut game, id, EAST);
    assert!(!is_open(&game, AT));
    assert!(is_open(&game, EAST));
}

/// The new barrel has been opened by nobody, and the closing of the old one is not its own.
#[test]
fn a_barrel_put_in_the_place_of_an_open_one_is_shut() {
    let (mut game, id) = survival(Block::BARREL, &[]);
    open(&mut game, id, AT);
    set(&mut game, AT, Block::AIR.default_state());
    set(&mut game, AT, Block::BARREL.default_state());
    packets(&mut game, id);
    close(&mut game, id);
    assert_eq!(seen(&mut game, id), Vec::<String>::new());
    open(&mut game, id, AT);
    assert!(is_open(&game, AT));
}

#[test]
fn a_block_event_is_told_within_64_blocks_while_the_block_is_there() {
    let (mut game, id) = survival(Block::CHEST, &[]);
    let far = join(&mut game, id);
    game.players.get_mut(&far).unwrap().player.position[0] += 70.0;
    // Queued once for two equal events, and not for a block which takes none.
    game.block_event(AT, Block::CHEST, 1, 3);
    game.block_event(AT, Block::CHEST, 1, 3);
    game.block_event(AT, Block::CHEST, 2, 3);
    game.block_event(AT, Block::BARREL, 1, 3);
    game.tick();
    assert_eq!(seen(&mut game, id), ["event 0 minecraft:chest 1 3"]);
    assert_eq!(seen(&mut game, far), Vec::<String>::new());
    game.block_event(AT, Block::CHEST, 1, 1);
    set(&mut game, AT, Block::STONE.default_state());
    game.tick();
    assert_eq!(seen(&mut game, id), Vec::<String>::new());
}

#[test]
fn a_block_event_waits_for_its_chunk_to_tick() {
    let (mut game, _) = survival(Block::CHEST, &[]);
    game.block_event([10_000, AT[1], 0], Block::CHEST, 1, 1);
    ticks(&mut game, 3);
    assert_eq!(game.waiting_block_events(), 1);
}

/// `runBlockEvents` follows the block changes of the tick.
#[test]
fn block_events_are_told_after_the_block_changes() {
    let (mut game, id) = survival(Block::CHEST, &[]);
    game.block_event(AT, Block::CHEST, 1, 1);
    set(&mut game, EAST, Block::STONE.default_state());
    game.tick();
    let told = packets(&mut game, id).into_iter();
    let told: Vec<_> = told
        .filter_map(|packet| match packet {
            Clientbound::BlockUpdate(_) | Clientbound::SectionBlocksUpdate(_) => Some("block"),
            Clientbound::BlockEvent(_) => Some("event"),
            _ => None,
        })
        .collect();
    assert_eq!(told, ["block", "event"]);
}

#[test]
fn a_locked_container_rattles() {
    let mut lock = Compound::new();
    lock.insert("items", Tag::String("minecraft:stick".into()));
    for (chest, at) in [(false, "chest.locked 4 4 4"), (true, "chest.locked 8 4 4")] {
        let (mut game, id) = if chest {
            double(&[])
        } else {
            survival(Block::CHEST, &[])
        };
        let mut entity = game.chunks.block_entity(AT).unwrap().clone();
        entity.insert("lock", Tag::Compound(lock.clone()));
        game.chunks.keep_block_entity(AT, entity);
        packets(&mut game, id);
        open(&mut game, id, AT);
        assert_eq!(seen(&mut game, id), [at]);
    }
}

#[test]
fn each_copper_chest_sounds_as_its_oxidation() {
    for (block, name) in [
        (Block::COPPER_CHEST, "copper_chest"),
        (Block::EXPOSED_COPPER_CHEST, "copper_chest"),
        (
            Block::WAXED_WEATHERED_COPPER_CHEST,
            "copper_chest_weathered",
        ),
        (Block::OXIDIZED_COPPER_CHEST, "copper_chest_oxidized"),
        (Block::TRAPPED_CHEST, "chest"),
    ] {
        for (open, action) in [(true, "open"), (false, "close")] {
            let expected = sound(&format!("minecraft:block.{name}.{action}"));
            assert!(expected.is_some());
            assert_eq!(super::openers::lid_sound(block, open), expected);
        }
    }
}

/// The tick which closes a window too far from its barrel shuts it, without waiting for the
/// recheck.
#[test]
fn walking_away_shuts_the_barrel() {
    let (mut game, id) = survival(Block::BARREL, &[]);
    open(&mut game, id, AT);
    game.players.get_mut(&id).unwrap().player.position[0] += 20.0;
    game.tick();
    assert!(!is_open(&game, AT));
}

/// The window of a player who goes with a stack on the cursor is closed by what drops it.
#[test]
fn leaving_or_dying_with_a_stack_on_the_cursor_shuts_the_barrel() {
    for dies in [false, true] {
        let (mut game, id) = survival(Block::BARREL, &[(0, "minecraft:stick", 3)]);
        open(&mut game, id, AT);
        left(&mut game, id, 0);
        if dies {
            assert!(game.hurt(id, "minecraft:generic_kill", 1000.0));
            ticks(&mut game, 20);
        } else {
            game.leave(id).unwrap();
        }
        assert!(!is_open(&game, AT), "{dies}");
    }
}

#[test]
fn a_player_turned_spectator_no_longer_counts_at_the_recheck() {
    let (mut game, id) = survival(Block::BARREL, &[]);
    open(&mut game, id, AT);
    game.players.get_mut(&id).unwrap().player.game_mode = GameType::Spectator;
    ticks(&mut game, 6);
    assert!(!is_open(&game, AT));
}
