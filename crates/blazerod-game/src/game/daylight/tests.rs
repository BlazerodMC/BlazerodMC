use blazerod_data::{Block, Item, properties};
use blazerod_protocol::BlockPos;
use blazerod_protocol::play::serverbound::Direction as Face;
use blazerod_world::ChunkPos;
use blazerod_world::save::GameType;

use super::power;
use crate::block::cases;
use crate::collision::BlockView;
use crate::crafting;
use crate::game::Game;
use crate::game::movement::tests::world;
use crate::game::place::Click;
use crate::inventory::Slot;
use crate::world_change::UPDATE_ALL;

/// The flat world of the tests has stone up to -61.
const Y: i32 = -60;

fn flat() -> Game {
    world(GameType::Spectator, &[]).0
}

fn set(game: &mut Game, pos: [i32; 3], block: Block) {
    game.chunks
        .change_block(pos, block.default_state(), UPDATE_ALL);
}

fn run(game: &mut Game, ticks: u32) {
    for _ in 0..ticks {
        game.tick();
    }
}

#[test]
fn the_power_follows_the_sun_as_vanilla_does() {
    let lines: Vec<String> = (0..24_000)
        .step_by(10)
        .map(|time| {
            let powers: Vec<String> = (0..16)
                .map(|sky| power(sky, false, time).to_string())
                .collect();
            format!("{time} {}", powers.join(" "))
        })
        .collect();
    cases::check(
        "daylight",
        &lines,
        100,
        &[
            0xac0f_7d67_5569_9c0a,
            0x9e52_0679_63b8_58e7,
            0x17b6_5fed_38f1_3fb2,
            0x01b5_e36a_1096_41e9,
            0x023c_53b9_9da7_81d2,
            0xc3e1_ce7e_e336_022b,
            0x05f4_f339_4a78_cd77,
            0x9141_77bf_1988_2af5,
            0xebfb_9f30_4a2c_2322,
            0x5eb4_5124_cf88_915f,
            0xfe42_fa6b_1cb4_9199,
            0x6c1d_77f9_0d85_9d29,
            0x9aeb_7bc2_4fdb_6e48,
            0x868f_83b4_107b_a3c4,
            0xccd0_6de5_a0c0_e358,
            0xab66_9b5f_8e7e_b97d,
            0x7ef1_4e72_f055_1635,
            0x6a22_e0b6_bf3a_6241,
            0x1861_cf64_b4da_caf1,
            0x1356_feb3_088e_3ee5,
            0x9d70_6c2c_5270_00e1,
            0xd06d_663f_96a5_8975,
            0x5756_1e61_c48a_b4f1,
            0x982b_4f7a_f617_3888,
        ],
    );
}

fn read(game: &Game, pos: [i32; 3]) -> u8 {
    let [x, y, z] = pos;
    let state = game.chunks.block_state(x, y, z).expect("loaded");
    state.get(properties::POWER).expect("a detector")
}

#[test]
fn a_detector_looks_at_the_sky_every_second_and_powers_what_is_beside() {
    let mut game = flat();
    game.set_day_time(6000);
    set(&mut game, [0, Y, 0], Block::DAYLIGHT_DETECTOR);
    set(&mut game, [1, Y, 0], Block::REDSTONE_LAMP);
    run(&mut game, 20);
    assert_eq!(read(&game, [0, Y, 0]), 15);
    let lamp = game.chunks.block_state(1, Y, 0).expect("loaded");
    assert_eq!(lamp.get(properties::LIT), Some(true));
    // Not before the second ends.
    while game.chunks.time % 20 != 1 {
        game.tick();
    }
    game.set_day_time(18_000);
    run(&mut game, 5);
    assert_eq!(read(&game, [0, Y, 0]), 15);
    run(&mut game, 15);
    assert_eq!(read(&game, [0, Y, 0]), 0);
}

#[test]
fn a_hand_turns_it_over_and_a_chunk_which_arrives_brings_its_own() {
    let (mut game, id) = world(GameType::Survival, &[]);
    game.players.get_mut(&id).unwrap().player.position = [2.5, f64::from(Y), 0.5];
    set(&mut game, [0, Y, 0], Block::DAYLIGHT_DETECTOR);
    let click = Click {
        pos: BlockPos { x: 0, y: Y, z: 0 },
        face: Face::Up,
        cursor: [0.5, 0.4, 0.5],
        offhand: false,
    };
    game.place(id, click);
    let state = game.chunks.block_state(0, Y, 0).expect("loaded");
    assert_eq!(state.get(properties::INVERTED), Some(true));
    let chunk = ChunkPos { x: 0, z: 0 };
    let held = game.chunks.sendable(chunk).expect("loaded").clone();
    game.chunks.want(chunk, false);
    assert!(game.chunks.detectors().is_empty());
    game.chunks.want(chunk, true);
    game.chunks.insert(chunk, Ok(held));
    assert_eq!(game.chunks.detectors(), [[0, Y, 0]]);
}

#[test]
fn a_door_is_placed_beside_a_detector_which_gives_power() {
    let (mut game, id) = world(GameType::Survival, &[]);
    let playing = game.players.get_mut(&id).unwrap();
    playing.player.position = [4.5, f64::from(Y), 0.5];
    let door = crafting::stack(Item::OAK_DOOR, 1, None);
    playing.player.inventory_mut().slots[0] = Slot::Stack(door);
    playing.player.selected_slot = 0;
    game.set_day_time(6000);
    set(&mut game, [0, Y, 0], Block::DAYLIGHT_DETECTOR);
    run(&mut game, 20);
    let click = Click {
        pos: BlockPos {
            x: 1,
            y: Y - 1,
            z: 0,
        },
        face: Face::Up,
        cursor: [0.5, 1.0, 0.5],
        offhand: false,
    };
    game.place(id, click);
    let placed = game.chunks.block_state(1, Y, 0).expect("loaded");
    assert_eq!(placed.block(), Block::OAK_DOOR);
    assert_eq!(placed.get(properties::OPEN), Some(true));
}

#[test]
fn an_inverted_detector_gives_the_dark() {
    let mut game = flat();
    game.set_day_time(18_000);
    set(&mut game, [0, Y, 0], Block::DAYLIGHT_DETECTOR);
    let state = game.chunks.block_state(0, Y, 0).expect("loaded");
    game.invert_detector([0, Y, 0], state);
    // At once, without waiting for the second to end.
    assert_eq!(read(&game, [0, Y, 0]), 15 - (15 - game.sky_darken()));
    game.set_day_time(6000);
    run(&mut game, 20);
    assert_eq!(read(&game, [0, Y, 0]), 0);
}

#[test]
fn a_removed_detector_is_forgotten() {
    let mut game = flat();
    set(&mut game, [0, Y, 0], Block::DAYLIGHT_DETECTOR);
    assert_eq!(game.chunks.detectors(), [[0, Y, 0]]);
    set(&mut game, [0, Y, 0], Block::AIR);
    assert!(game.chunks.detectors().is_empty());
}

/// `mayBuild`: in Adventure the hand leaves it as it is.
#[test]
fn a_hand_without_build_rights_does_not_turn_it() {
    let (mut game, id) = world(GameType::Adventure, &[]);
    game.players.get_mut(&id).unwrap().player.position = [2.5, f64::from(Y), 0.5];
    set(&mut game, [0, Y, 0], Block::DAYLIGHT_DETECTOR);
    let click = Click {
        pos: BlockPos { x: 0, y: Y, z: 0 },
        face: Face::Up,
        cursor: [0.5, 0.4, 0.5],
        offhand: false,
    };
    game.place(id, click);
    let state = game.chunks.block_state(0, Y, 0).expect("loaded");
    assert_eq!(state.get(properties::INVERTED), Some(false));
}
