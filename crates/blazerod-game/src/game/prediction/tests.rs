//! The blocks and the acknowledgment returned to a client that predicted a break or placement.

use blazerod_data::{Block, BlockState};
use blazerod_protocol::Decode;
use blazerod_protocol::Reader;
use blazerod_protocol::play::serverbound::PlayerActionKind as Kind;

use super::*;
use crate::game::movement::tests::{FLOOR, world};
use crate::game::{Game, Input, Out};

/// The height of the feet, in blocks: the player is at (0.5, -60, 0.5).
const Y: i32 = FLOOR as i32;

fn at(x: i32, y: i32, z: i32) -> BlockPos {
    BlockPos { x, y, z }
}

#[derive(Debug, PartialEq)]
enum Told {
    Block(BlockPos, BlockState),
    Ack(i32),
}

/// What `id` learns about the blocks, in order.
fn told(game: &mut Game, id: i32) -> Vec<Told> {
    let read = |out: Out| {
        let Out::Packet(body) = out else {
            return None;
        };
        // The other packets are not read: the test is not about them.
        let id = VarInt::decode(&mut Reader::new(&body)).unwrap();
        use blazerod_data::packets::play::clientbound as ids;
        if ![ids::BLOCK_UPDATE, ids::BLOCK_CHANGED_ACK].contains(&id.0) {
            return None;
        }
        match Clientbound::decode(&body).unwrap() {
            Clientbound::BlockUpdate(p) => {
                let state = BlockState::from_id(p.state.0.try_into().unwrap()).unwrap();
                Some(Told::Block(p.position, state))
            }
            Clientbound::BlockChangedAck(p) => Some(Told::Ack(p.sequence.0)),
            _ => None,
        }
    };
    game.take_out(id).into_iter().filter_map(read).collect()
}

fn ticked(game: &mut Game, id: i32) -> Vec<Told> {
    game.tick();
    told(game, id)
}

fn place(game: &mut Game, id: i32, position: BlockPos, face: Direction, sequence: i32) {
    let input = Input::UseItemOn {
        position,
        face,
        cursor: [0.5; 3],
        sequence,
        offhand: false,
    };
    game.input(id, input).unwrap();
}

fn dig(game: &mut Game, id: i32, action: Kind, position: BlockPos, sequence: i32) {
    let input = Input::Action {
        action,
        position,
        face: 0,
        sequence,
    };
    game.input(id, input).unwrap();
}

fn stone() -> BlockState {
    Block::STONE.default_state()
}

fn air() -> BlockState {
    Block::AIR.default_state()
}

#[test]
fn a_placement_gets_both_blocks_then_one_ack() {
    let (mut game, id) = world(GameType::Survival, &[([1, Y, 0], Block::STONE)]);
    let target = at(1, Y, 0);
    place(&mut game, id, target, Direction::Up, 4);
    // The same block twice and an older sequence: a single send.
    place(&mut game, id, target, Direction::Up, 3);
    assert!(told(&mut game, id).is_empty());
    let blocks = [
        Told::Block(target, stone()),
        Told::Block(at(1, Y + 1, 0), air()),
        Told::Ack(4),
    ];
    assert_eq!(ticked(&mut game, id), blocks);
    assert!(ticked(&mut game, id).is_empty());
    for (face, beside) in [
        (Direction::Down, at(1, Y - 1, 0)),
        (Direction::North, at(1, Y, -1)),
        (Direction::South, at(1, Y, 1)),
        (Direction::West, at(0, Y, 0)),
        (Direction::East, at(2, Y, 0)),
    ] {
        place(&mut game, id, target, face, 5);
        let told = ticked(&mut game, id);
        assert!(
            matches!(told[1], Told::Block(pos, _) if pos == beside),
            "{face:?}"
        );
    }
}

#[test]
fn a_refused_placement_is_acknowledged_without_blocks() {
    let (mut game, id) = world(GameType::Survival, &[]);
    // Out of reach; above the world.
    place(&mut game, id, at(9, Y, 0), Direction::Up, 1);
    place(&mut game, id, at(0, 320, 0), Direction::Down, 2);
    assert_eq!(ticked(&mut game, id), [Told::Ack(2)]);
    // A client not loaded gets nothing at all.
    game.players.get_mut(&id).unwrap().loading = 2;
    place(&mut game, id, at(1, Y, 0), Direction::Up, 3);
    dig(&mut game, id, Kind::StopDestroyBlock, at(1, Y, 0), 4);
    game.input(
        id,
        Input::UseItem {
            sequence: 5,
            offhand: false,
            rotation: [0.0, 0.0],
        },
    )
    .unwrap();
    assert!(ticked(&mut game, id).is_empty());
}

#[test]
fn above_the_world_is_void_air() {
    let (mut game, id) = world(GameType::Survival, &[]);
    game.players.get_mut(&id).unwrap().place([0.5, 318.0, 0.5]);
    let void = Block::VOID_AIR.default_state();
    place(&mut game, id, at(0, 319, 0), Direction::Up, 1);
    let blocks = [
        Told::Block(at(0, 319, 0), air()),
        Told::Block(at(0, 320, 0), void),
        Told::Ack(1),
    ];
    assert_eq!(ticked(&mut game, id), blocks);
    // A block targeted above the world: `handleUseItemOn` returns none.
    place(&mut game, id, at(0, 320, 0), Direction::Down, 2);
    assert_eq!(ticked(&mut game, id), [Told::Ack(2)]);
    // `handleBlockBreakAction`: above the world, any action receives the block.
    dig(&mut game, id, Kind::AbortDestroyBlock, at(0, 320, 0), 2);
    let blocks = [Told::Block(at(0, 320, 0), void), Told::Ack(2)];
    assert_eq!(ticked(&mut game, id), blocks);
}

/// What mining changes is in `breaking::tests`: a block not yet broken is not sent back.
#[test]
fn mining_is_acknowledged() {
    let pos = at(1, Y, 0);
    let (mut game, id) = world(GameType::Survival, &[([1, Y, 0], Block::STONE)]);
    for action in [
        Kind::StartDestroyBlock,
        Kind::StopDestroyBlock,
        Kind::AbortDestroyBlock,
        Kind::ChangeDestroyDirection,
    ] {
        dig(&mut game, id, action, pos, 9);
        assert_eq!(ticked(&mut game, id), [Told::Ack(9)], "{action:?}");
    }
    dig(&mut game, id, Kind::StopDestroyBlock, at(9, Y, 0), 10);
    assert_eq!(ticked(&mut game, id), [Told::Ack(10)]);
    // The other actions carry no sequence to acknowledge.
    dig(&mut game, id, Kind::DropItem, pos, 11);
    assert!(ticked(&mut game, id).is_empty());
}

#[test]
fn the_reach_is_measured_from_the_eyes_and_longer_in_creative() {
    // From the eyes (0.5, -58.38, 0.5) to the edge of the block x=6: 5.5, at eye height.
    for (mode, x, reached) in [
        (GameType::Survival, 5, true),
        (GameType::Survival, 6, false),
        (GameType::Creative, 6, true),
        (GameType::Creative, 7, false),
    ] {
        let (mut game, id) = world(mode, &[]);
        place(&mut game, id, at(x, Y + 1, 0), Direction::Up, 0);
        let told = ticked(&mut game, id);
        assert_eq!(told.len() > 1, reached, "{mode:?} {x}");
    }
    // Sneaking, the eyes are lower: the block above goes out of reach.
    let (mut game, id) = world(GameType::Survival, &[]);
    let above = at(0, Y + 7, 0);
    place(&mut game, id, above, Direction::Up, 0);
    assert_eq!(ticked(&mut game, id).len(), 3);
    game.players.get_mut(&id).unwrap().body.pose = blazerod_protocol::play::entity::Pose::Crouching;
    place(&mut game, id, above, Direction::Up, 0);
    assert_eq!(ticked(&mut game, id), [Told::Ack(0)]);
}

#[test]
fn a_negative_sequence_ends_the_connection() {
    let stone = at(1, Y, 0);
    for act in [
        (|game, id| place(game, id, at(1, Y, 0), Direction::Up, -1)) as fn(&mut Game, i32),
        |game, id| dig(game, id, Kind::StopDestroyBlock, at(1, Y, 0), i32::MIN),
        |game, id| {
            game.input(
                id,
                Input::UseItem {
                    sequence: -1,
                    offhand: false,
                    rotation: [0.0, 0.0],
                },
            )
            .unwrap()
        },
    ] {
        let (mut game, id) = world(GameType::Survival, &[]);
        act(&mut game, id);
        // Nothing acts any more after that.
        place(&mut game, id, stone, Direction::Up, 5);
        assert!(!ticked(&mut game, id).contains(&Told::Ack(5)));
        assert_eq!(game.take_expelled(), [(id, "disconnect.packetError")]);
    }
}

#[test]
fn a_flood_is_answered_by_a_bounded_amount() {
    let (mut game, id) = world(GameType::Survival, &[]);
    for n in 0..10_000 {
        let pos = at(n % 9 - 4, Y + n / 9 % 5, n / 45 % 9 - 4);
        place(&mut game, id, pos, Direction::Up, n);
    }
    place(&mut game, id, at(0, Y, 0), Direction::Up, i32::MAX);
    let told = ticked(&mut game, id);
    assert_eq!(told.len(), STALE_BLOCKS + 1);
    assert_eq!(told.last(), Some(&Told::Ack(i32::MAX)));
}

/// Over all items: only a block item placed on a plain block is answered by the hand alone.
#[test]
fn what_is_used_up_filled_or_given_back_is_answered_by_everything() {
    let items = (0..=u16::MAX).map_while(Item::from_id);
    let alone: Vec<&str> = items
        .filter(|&item| changes_the_hand_alone(Block::STONE, Some(item)))
        .map(Item::name)
        .collect();
    assert!(alone.len() > 500, "{}", alone.len());
    assert!(alone.contains(&"minecraft:stone"));
    let given = [
        "bucket",
        "water_bucket",
        "lava_bucket",
        "milk_bucket",
        "powder_snow_bucket",
        "cod_bucket",
        "glass_bottle",
        "potion",
        "honey_bottle",
        "bowl",
        "mushroom_stew",
        "map",
        "writable_book",
        "compass",
        "cow_spawn_egg",
        "bow",
        "apple",
    ];
    for name in given {
        let name = format!("minecraft:{name}");
        assert!(Item::from_name(&name).is_some(), "{name}");
        assert!(!alone.contains(&name.as_str()), "{name}");
    }
    // Whatever is held, a block which answers clicks may give or take.
    for block in [
        Block::FLOWER_POT,
        Block::CAULDRON,
        Block::CHISELED_BOOKSHELF,
    ] {
        assert!(!changes_the_hand_alone(block, None));
        assert!(!changes_the_hand_alone(block, Some(Item::STONE)));
    }
    assert!(changes_the_hand_alone(Block::STONE, None));
}
