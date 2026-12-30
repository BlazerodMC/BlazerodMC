//! What a piston needs the game around it for: its sounds and what clients are told, the time,
//! the border and the tick, commands and breaking.

use blazerod_data::packets::play::clientbound as ids;
use blazerod_data::{Block, BlockState, SoundEvent, properties};
use blazerod_protocol::BlockPos;
use blazerod_protocol::play::serverbound::{Direction as Face, PlayerActionKind};
use blazerod_world::ChunkPos;
use blazerod_world::save::GameType;

use crate::block::Direction;
use crate::chunk_levels::BLOCK_TICKING_LEVEL;
use crate::collision::BlockView;
use crate::game::breaking::tests::dig;
use crate::game::movement::tests::world;
use crate::game::place::Click;
use crate::game::{Game, Out};
use crate::world_change::UPDATE_ALL;

/// The flat world of the tests has stone up to -61.
const Y: i32 = -60;

fn set(game: &mut Game, pos: [i32; 3], state: BlockState) {
    game.chunks.change_block(pos, state, UPDATE_ALL);
}

fn put(game: &mut Game, pos: [i32; 3], block: Block) {
    set(game, pos, block.default_state());
}

fn facing(block: Block, facing: &str) -> BlockState {
    let state = block.default_state();
    state.with_property("facing", facing).expect("a facing")
}

fn block(game: &Game, [x, y, z]: [i32; 3]) -> Block {
    game.chunks.block_state(x, y, z).expect("loaded").block()
}

fn ticks(game: &mut Game, count: usize) {
    for _ in 0..count {
        game.tick();
    }
}

/// The ids of the sounds and the actions of the block events told since the last time.
fn told(game: &mut Game, id: i32) -> (Vec<u32>, Vec<u8>) {
    let (mut sounds, mut events) = (Vec::new(), Vec::new());
    for out in game.take_out(id) {
        let Out::Packet(body) = out else {
            continue;
        };
        if i32::from(body[0]) == ids::SOUND {
            // A VarInt of the sound's id plus one.
            let end = body[1..].iter().position(|byte| byte & 0x80 == 0).unwrap();
            let value = body[1..=end + 1].iter().rev();
            let value = value.fold(0, |all, byte| all << 7 | u32::from(byte & 0x7f));
            sounds.push(value - 1);
        } else if i32::from(body[0]) == ids::BLOCK_EVENT {
            // After the position.
            events.push(body[9]);
        }
    }
    (sounds, events)
}

#[test]
fn players_hear_a_piston_and_are_told_how_it_goes() {
    let (mut game, id) = world(GameType::Creative, &[]);
    set(&mut game, [2, Y, 0], facing(Block::STICKY_PISTON, "east"));
    ticks(&mut game, 1);
    told(&mut game, id);
    put(&mut game, [1, Y, 0], Block::REDSTONE_BLOCK);
    ticks(&mut game, 4);
    let out = u32::from(SoundEvent::BLOCK_PISTON_EXTEND.id());
    assert_eq!(told(&mut game, id), (vec![out], vec![0]));
    put(&mut game, [1, Y, 0], Block::AIR);
    ticks(&mut game, 4);
    let back = u32::from(SoundEvent::BLOCK_PISTON_CONTRACT.id());
    assert_eq!(told(&mut game, id), (vec![back], vec![1]));
}

#[test]
fn a_pulse_which_ends_within_a_tick_makes_a_sticky_piston_drop() {
    let (mut game, id) = world(GameType::Creative, &[]);
    set(&mut game, [2, Y, 0], facing(Block::STICKY_PISTON, "east"));
    put(&mut game, [3, Y, 0], Block::STONE);
    // It watches the west, and gives its pulse of two ticks to the piston.
    set(&mut game, [1, Y, 0], facing(Block::OBSERVER, "west"));
    ticks(&mut game, 8);
    told(&mut game, id);
    put(&mut game, [0, Y, 0], Block::STONE);
    ticks(&mut game, 12);
    assert_eq!(told(&mut game, id).1, [0, 2]);
    assert_eq!(block(&game, [4, Y, 0]), Block::STONE);
}

#[test]
fn a_moving_block_knows_the_game_time_of_its_tick() {
    let (mut game, _) = world(GameType::Creative, &[]);
    set(&mut game, [2, Y, 0], facing(Block::PISTON, "east"));
    ticks(&mut game, 3);
    put(&mut game, [1, Y, 0], Block::REDSTONE_BLOCK);
    ticks(&mut game, 1);
    let moving = game.chunks.moving([3, Y, 0]).expect("its head on its way");
    assert_eq!(moving.ticked, game.time);
}

#[test]
fn nothing_past_the_world_border_is_pushed() {
    for (size, moved) in [(64, true), (6, false)] {
        let (mut game, _) = world(GameType::Creative, &[]);
        game.run_console(&format!("worldborder set {size}"), true);
        set(&mut game, [1, Y, 0], facing(Block::PISTON, "east"));
        put(&mut game, [2, Y, 0], Block::STONE);
        put(&mut game, [3, Y, 0], Block::STONE);
        ticks(&mut game, 1);
        put(&mut game, [0, Y, 0], Block::REDSTONE_BLOCK);
        ticks(&mut game, 4);
        assert_eq!(block(&game, [4, Y, 0]) == Block::STONE, moved, "{size}");
    }
}

#[test]
fn a_moving_block_destroyed_by_a_command_drops_what_it_carries() {
    for command in [
        "setblock 4 -60 0 air destroy",
        "fill 4 -60 0 4 -60 0 glass destroy",
    ] {
        let (mut game, _) = world(GameType::Spectator, &[]);
        set(&mut game, [2, Y, 0], facing(Block::PISTON, "east"));
        put(&mut game, [3, Y, 0], Block::STONE);
        put(&mut game, [1, Y, 0], Block::REDSTONE_BLOCK);
        ticks(&mut game, 1);
        assert_eq!(block(&game, [4, Y, 0]), Block::MOVING_PISTON);
        game.run_console(command, true);
        let dropped: Vec<_> = game
            .items()
            .iter()
            .map(|i| i.stack.kind.item.name())
            .collect();
        assert_eq!(dropped, ["minecraft:cobblestone"], "{command}");
    }
}

#[test]
fn a_moving_block_which_carries_nothing_goes_when_it_is_used() {
    let (mut game, id) = world(GameType::Creative, &[]);
    put(&mut game, [2, Y, 0], Block::MOVING_PISTON);
    let click = Click {
        pos: BlockPos { x: 2, y: Y, z: 0 },
        face: Face::Up,
        cursor: [0.5, 1.0, 0.5],
        offhand: false,
    };
    game.place(id, click);
    assert_eq!(block(&game, [2, Y, 0]), Block::AIR);
}

#[test]
fn a_moving_block_which_carries_something_stays_when_it_is_used() {
    let (mut game, id) = world(GameType::Creative, &[]);
    set(&mut game, [2, Y, 0], facing(Block::PISTON, "east"));
    put(&mut game, [3, Y, 0], Block::STONE);
    put(&mut game, [1, Y, 0], Block::REDSTONE_BLOCK);
    ticks(&mut game, 1);
    let click = Click {
        pos: BlockPos { x: 4, y: Y, z: 0 },
        face: Face::Up,
        cursor: [0.5, 1.0, 0.5],
        offhand: false,
    };
    game.place(id, click);
    assert_eq!(block(&game, [4, Y, 0]), Block::MOVING_PISTON);
    ticks(&mut game, 4);
    assert_eq!(block(&game, [4, Y, 0]), Block::STONE);
}

#[test]
fn a_moving_block_waits_where_blocks_do_not_tick() {
    let (mut game, _) = world(GameType::Creative, &[]);
    let pos = (0..64)
        .map(|chunk| [chunk * 16 + 2, Y, 0])
        .find(|&[x, ..]| {
            let chunk = ChunkPos { x: x >> 4, z: 0 };
            let levels = game.tickets.levels(chunk);
            let ticks = levels.loading.max(levels.simulation) <= BLOCK_TICKING_LEVEL;
            game.chunks.get(chunk).is_some() && !ticks
        })
        .expect("a loaded chunk which does not tick");
    put(&mut game, pos, Block::MOVING_PISTON);
    let stone = Block::STONE.default_state();
    game.chunks
        .start_moving(pos, stone, Direction::East, true, false);
    ticks(&mut game, 4);
    assert_eq!(block(&game, pos), Block::MOVING_PISTON);
}

#[test]
fn a_creative_player_who_breaks_a_moving_head_takes_its_piston_with_it() {
    let (mut game, id) = world(GameType::Creative, &[]);
    set(&mut game, [2, Y, 0], facing(Block::PISTON, "east"));
    put(&mut game, [1, Y, 0], Block::REDSTONE_BLOCK);
    ticks(&mut game, 1);
    assert_eq!(block(&game, [3, Y, 0]), Block::MOVING_PISTON);
    let extended = game.chunks.block_state(2, Y, 0).unwrap();
    assert_eq!(extended.get(properties::EXTENDED), Some(true));
    dig(
        &mut game,
        id,
        PlayerActionKind::StartDestroyBlock,
        BlockPos { x: 3, y: Y, z: 0 },
        1,
    );
    assert_eq!(block(&game, [2, Y, 0]), Block::AIR);
}
