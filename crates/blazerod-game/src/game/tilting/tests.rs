use blazerod_data::{Block, BlockState, SoundEvent, properties, properties::Tilt};
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::clientbound::SoundHolder;
use blazerod_world::save::GameType;

use crate::collision::BlockView;
use crate::game::Game;
use crate::game::movement::tests::{FLOOR, packets, world};
use crate::world_change::{UPDATE_ALL, UPDATE_CLIENTS, UPDATE_KNOWN_SHAPE};

const Y: i32 = FLOOR as i32;
const LEAF: [i32; 3] = [2, Y, 0];
const BESIDE: [i32; 3] = [3, Y, 0];
/// The top of a flat leaf.
const TOP: f64 = FLOOR + 0.9375;

fn set(game: &mut Game, at: [i32; 3], block: BlockState) {
    game.chunks.change_block(at, block, UPDATE_ALL);
}

fn tilt(game: &Game) -> Tilt {
    let [x, y, z] = LEAF;
    let state = game.chunks.block_state(x, y, z).unwrap();
    state.get(properties::TILT).unwrap()
}

/// A leaf on clay, and a player far from it.
fn leaf(mode: GameType) -> (Game, i32) {
    let (mut game, id) = world(mode, &[]);
    set(&mut game, [2, Y - 1, 0], Block::CLAY.default_state());
    set(&mut game, LEAF, Block::BIG_DRIPLEAF.default_state());
    game.tick();
    game.take_out(id);
    (game, id)
}

fn stand(game: &mut Game, id: i32, height: f64, on_ground: bool) {
    let player = &mut game.players.get_mut(&id).unwrap().player;
    player.position = [2.5, height, 0.5];
    player.on_ground = on_ground;
}

fn away(game: &mut Game, id: i32) {
    let player = &mut game.players.get_mut(&id).unwrap().player;
    player.position = [0.5, FLOOR, 0.5];
}

/// The sounds of the leaf told since the last call: down or up, volume and pitch.
fn heard(game: &mut Game, id: i32) -> Vec<bool> {
    let [down, up] = [
        SoundEvent::BLOCK_BIG_DRIPLEAF_TILT_DOWN,
        SoundEvent::BLOCK_BIG_DRIPLEAF_TILT_UP,
    ]
    .map(|sound| SoundHolder::Registered(i32::from(sound.id())));
    let mut all = Vec::new();
    for packet in packets(game, id) {
        let Clientbound::Sound(sound) = packet else {
            continue;
        };
        if sound.sound != down && sound.sound != up {
            continue;
        }
        assert_eq!((sound.source.0, sound.volume), (4, 1.0));
        assert!((0.8..1.2).contains(&sound.pitch), "{}", sound.pitch);
        all.push(sound.sound == down);
    }
    all
}

/// The ticks until the leaf changes, and what it then is.
fn next_change(game: &mut Game) -> (usize, Tilt) {
    let before = tilt(game);
    for ticks in 1..=200 {
        game.tick();
        if tilt(game) != before {
            return (ticks, tilt(game));
        }
    }
    (0, before)
}

#[test]
fn a_leaf_stood_on_goes_down_step_by_step_and_comes_back() {
    let (mut game, id) = leaf(GameType::Survival);
    stand(&mut game, id, TOP, true);
    game.tick();
    assert_eq!(tilt(&game), Tilt::Unstable);
    // Nothing is heard of the first step.
    assert!(heard(&mut game, id).is_empty());
    away(&mut game, id);
    assert_eq!(next_change(&mut game), (10, Tilt::Partial));
    assert_eq!(heard(&mut game, id), [true]);
    assert_eq!(next_change(&mut game), (10, Tilt::Full));
    assert_eq!(heard(&mut game, id), [true]);
    assert_eq!(next_change(&mut game), (100, Tilt::None));
    assert_eq!(heard(&mut game, id), [false]);
}

#[test]
fn who_stands_and_how_high_says_whether_it_tilts() {
    for (mode, height, on_ground, tilts) in [
        (GameType::Survival, TOP, true, true),
        (GameType::Creative, TOP, true, true),
        (GameType::Spectator, TOP, true, false),
        (GameType::Survival, TOP, false, false),
        // Just above and at the height which counts.
        (GameType::Survival, FLOOR + 0.69, true, true),
        (GameType::Survival, FLOOR + 0.6875, true, false),
    ] {
        let (mut game, id) = leaf(mode);
        stand(&mut game, id, height, on_ground);
        game.tilt_leaves();
        let tilted = tilt(&game) != Tilt::None;
        assert_eq!(tilted, tilts, "{mode:?} {height} {on_ground}");
    }
}

#[test]
fn an_entity_lying_on_it_tilts_it() {
    let (mut game, id) = leaf(GameType::Survival);
    let line = format!(
        "summon item 2.5 {} 0.5 {{Item:{{id:\"stone\"}}}}",
        FLOOR + 1.2
    );
    game.run_console(&line, true);
    for _ in 0..10 {
        game.tick();
    }
    assert_ne!(tilt(&game), Tilt::None);
    assert!(heard(&mut game, id).is_empty());
}

#[test]
fn a_signal_holds_it_up_and_brings_it_back() {
    let redstone = Block::REDSTONE_BLOCK.default_state();
    let (mut game, id) = leaf(GameType::Survival);
    set(&mut game, BESIDE, redstone);
    game.tick();
    // A leaf which was up is brought back without a sound.
    assert!(heard(&mut game, id).is_empty());
    stand(&mut game, id, TOP, true);
    game.tilt_leaves();
    assert_eq!(tilt(&game), Tilt::None);
    away(&mut game, id);

    let (mut game, id) = leaf(GameType::Survival);
    stand(&mut game, id, TOP, true);
    game.tick();
    away(&mut game, id);
    set(&mut game, BESIDE, redstone);
    assert_eq!(tilt(&game), Tilt::None);
    game.tick();
    assert_eq!(heard(&mut game, id), [false]);
}

#[test]
fn its_tick_finds_a_signal_which_nothing_told_of() {
    let (mut game, id) = leaf(GameType::Survival);
    stand(&mut game, id, TOP, true);
    game.tick();
    away(&mut game, id);
    let redstone = Block::REDSTONE_BLOCK.default_state();
    let quiet = UPDATE_CLIENTS | UPDATE_KNOWN_SHAPE;
    game.chunks.change_block(BESIDE, redstone, quiet);
    assert_eq!(next_change(&mut game), (10, Tilt::None));
}

#[test]
fn an_arrow_and_a_snowball_send_it_all_the_way_down() {
    for what in ["arrow", "snowball"] {
        let (mut game, id) = leaf(GameType::Creative);
        let line = format!(
            "summon {what} 2.5 {} 0.5 {{Motion:[0.0d,-1.0d,0.0d]}}",
            FLOOR + 3.0
        );
        game.run_console(&line, true);
        let mut ticks = 0;
        while tilt(&game) == Tilt::None && ticks < 20 {
            game.tick();
            ticks += 1;
        }
        assert_eq!(tilt(&game), Tilt::Full, "{what}");
        // Sounds queued while the entities tick go out at the next game tick.
        game.tick();
        assert_eq!(heard(&mut game, id), [true], "{what}");
    }
}

#[test]
fn a_tilted_leaf_still_stood_on_goes_on_down() {
    let (mut game, id) = leaf(GameType::Survival);
    stand(&mut game, id, TOP, true);
    game.tick();
    assert_eq!(next_change(&mut game), (10, Tilt::Partial));
    assert_eq!(next_change(&mut game), (10, Tilt::Full));
}
