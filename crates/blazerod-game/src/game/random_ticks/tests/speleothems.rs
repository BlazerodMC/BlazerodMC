use blazerod_data::{Block, BlockState, properties};

use super::Y;
use crate::collision::BlockView;
use crate::falling::FallingBlock;
use crate::game::movement::tests::world_of;
use crate::world_change::UPDATE_ALL;
use blazerod_world::save::GameType;

fn hanging(block: Block) -> BlockState {
    let tip = properties::VerticalDirection::Down;
    let state = block.default_state();
    state.set(properties::VERTICAL_DIRECTION, tip).expect("tip")
}

#[test]
fn a_column_without_its_hold_breaks_one_piece_at_a_time() {
    let stone = Block::STONE.default_state();
    let piece = hanging(Block::POINTED_DRIPSTONE);
    let standing = Block::SULFUR_SPIKE.default_state();
    let edits = [
        ([8, Y + 6, 8], stone),
        ([8, Y + 5, 8], piece),
        ([8, Y + 4, 8], piece),
        ([2, Y, 2], stone),
        ([2, Y + 1, 2], standing),
    ];
    let mut game = world_of(GameType::Creative, &edits).0;
    let air = Block::AIR.default_state();
    game.chunks.change_block([8, Y + 6, 8], air, UPDATE_ALL);
    game.chunks.change_block([2, Y, 2], air, UPDATE_ALL);
    let block = |game: &crate::game::Game, [x, y, z]: [i32; 3]| {
        game.chunks.block_state(x, y, z).unwrap().block()
    };
    // A stalagmite goes on the next tick, a stalactite a tick later.
    game.tick();
    assert_eq!(block(&game, [2, Y + 1, 2]), Block::AIR);
    assert_eq!(block(&game, [8, Y + 5, 8]), Block::POINTED_DRIPSTONE);
    for _ in 0..8 {
        game.tick();
    }
    assert_eq!(block(&game, [8, Y + 5, 8]), Block::AIR);
    assert_eq!(block(&game, [8, Y + 4, 8]), Block::AIR);
}

/// Over magma, and anywhere water evaporates.
#[test]
fn an_icicle_melts_but_not_the_one_the_others_hang_from() {
    let icicle = hanging(Block::ICICLE);
    for (below, evaporates) in [(Block::MAGMA_BLOCK, false), (Block::STONE, true)] {
        let edits = [
            ([8, Y + 6, 8], Block::PACKED_ICE.default_state()),
            ([8, Y + 5, 8], icicle),
            ([8, Y + 4, 8], icicle),
            ([8, Y + 3, 8], below.default_state()),
        ];
        let mut game = world_of(GameType::Creative, &edits).0;
        game.chunks.fluid_rules.water_evaporates = evaporates;
        game.set_random_tick_speed(4096);
        for _ in 0..20 {
            game.tick();
        }
        let block = |y| game.chunks.block_state(8, Y + y, 8).unwrap().block();
        assert_eq!(
            (block(5), block(4)),
            (Block::ICICLE, Block::AIR),
            "{below:?}"
        );
    }
}

/// Each piece which melts drops what breaking it gives.
#[test]
fn a_melted_icicle_drops() {
    let icicle = hanging(Block::ICICLE);
    let mut edits = vec![([8, Y + 9, 8], Block::PACKED_ICE.default_state())];
    edits.extend((4..=8).map(|y| ([8, Y + y, 8], icicle)));
    let mut game = world_of(GameType::Creative, &edits).0;
    game.chunks.fluid_rules.water_evaporates = true;
    game.set_random_tick_speed(4096);
    for _ in 0..40 {
        game.tick();
    }
    let dropped = game.items().iter().map(|item| {
        assert_eq!(item.stack.kind.item.name(), "minecraft:icicle");
        item.stack.count
    });
    assert_eq!(dropped.sum::<i32>(), 4);
}

/// Within its two ticks, a stalactite takes no new thickness.
#[test]
fn a_stalactite_about_to_fall_keeps_its_shape() {
    let stone = Block::STONE.default_state();
    let piece = hanging(Block::POINTED_DRIPSTONE);
    let edits = [([8, Y + 6, 8], stone), ([8, Y + 5, 8], piece)];
    let mut game = world_of(GameType::Creative, &edits).0;
    let air = Block::AIR.default_state();
    game.chunks.change_block([8, Y + 6, 8], air, UPDATE_ALL);
    game.chunks.change_block([8, Y + 4, 8], piece, UPDATE_ALL);
    let tip = game.chunks.block_state(8, Y + 5, 8).unwrap();
    assert_eq!(tip, piece);
}

/// The second piece of a column: as its tip over air, and above the tip of a longer one which
/// stands on a block. The first never melts.
#[test]
fn an_icicle_which_melts_falls_where_it_would_not_only_break() {
    let tip = hanging(Block::ICICLE);
    let thick = |thickness| {
        let piece = tip.set(properties::THICKNESS, thickness);
        piece.expect("thickness")
    };
    let root = thick(properties::Thickness::Base);
    let frustum = thick(properties::Thickness::Frustum);
    let air = Block::AIR.default_state();
    let stone = Block::STONE.default_state();
    for column in [[root, tip, air, air], [root, frustum, tip, stone]] {
        let mut edits = vec![([8, Y + 9, 8], Block::PACKED_ICE.default_state())];
        edits.extend((0..4).map(|below| ([8, Y + 8 - below, 8], column[below as usize])));
        let mut game = world_of(GameType::Creative, &edits).0;
        game.chunks.fluid_rules.water_evaporates = true;
        game.set_random_tick_speed(4096);
        let fell = (0..40).any(|_| {
            game.tick();
            let falling = game.entities.store.of::<FallingBlock>();
            falling.iter().any(|one| one.start[1] == Y + 7)
        });
        assert!(fell, "{column:?}");
    }
}
