//! The blocks which answer a change around them on the next tick.

use blazerod_data::{Block, BlockState, properties};
use blazerod_world::ChunkPos;
use blazerod_world::save::GameType;

use super::Game;
use super::movement::tests::world_of;
use crate::collision::BlockView;
use crate::world_change::UPDATE_ALL;

/// The first air above the stone of the flat world.
const Y: i32 = -60;

fn state(block: Block) -> BlockState {
    block.default_state()
}

/// `soil` with three blocks of `plant` on it, away from the player, and `beside` next to the soil.
fn column(soil: Block, plant: BlockState, beside: Block) -> Game {
    let mut edits = vec![([5, Y, 5], state(soil)), ([6, Y, 5], state(beside))];
    edits.extend((1..=3).map(|up| ([5, Y + up, 5], plant)));
    world_of(GameType::Survival, &edits).0
}

fn change(game: &mut Game, pos: [i32; 3], block: Block) {
    assert!(game.chunks.change_block(pos, state(block), UPDATE_ALL));
}

/// The blocks left in the column, from its foot.
fn standing(game: &Game) -> Vec<bool> {
    let air = |up| game.chunks.block_state(5, Y + up, 5).unwrap().air();
    (1..=3).map(|up| !air(up)).collect()
}

fn scaffolding(distance: u8) -> BlockState {
    let state = state(Block::SCAFFOLDING);
    state.set(properties::DISTANCE, distance).unwrap()
}

#[test]
fn a_column_without_its_foot_breaks_one_block_a_tick_and_drops() {
    for (soil, plant, beside) in [
        (Block::SAND, state(Block::CACTUS), Block::AIR),
        (Block::SAND, state(Block::SUGAR_CANE), Block::WATER),
        (Block::DIRT, state(Block::BAMBOO), Block::AIR),
        (Block::STONE, scaffolding(0), Block::AIR),
    ] {
        let mut game = column(soil, plant, beside);
        change(&mut game, [5, Y + 1, 5], Block::AIR);
        let name = plant.block().name();
        assert_eq!(standing(&game), [false, true, true], "{name}");
        let waiting = game.chunks.ticks.saved(ChunkPos { x: 0, z: 0 });
        // Sand as soil asks for its own tick, as any sand does whose neighbour changes.
        let column = waiting.iter().filter(|tick| tick.kind == plant.block());
        assert_eq!(column.map(|tick| tick.delay).collect::<Vec<_>>(), [1]);
        game.tick();
        assert_eq!(standing(&game), [false, false, true], "{name}");
        game.tick();
        assert_eq!(standing(&game), [false; 3], "{name}");
        assert_eq!(game.items().len(), 2, "{name}");
    }
}

#[test]
fn a_cactus_or_a_cane_breaks_when_its_place_no_longer_holds_it() {
    let cactus = state(Block::CACTUS);
    let cane = state(Block::SUGAR_CANE);
    // What holds the column, the change, and whether it stays.
    for (soil, plant, beside, at, block, stays) in [
        (Block::SAND, cactus, Block::AIR, [6, 1], Block::STONE, false),
        (Block::SAND, cactus, Block::AIR, [6, 1], Block::LAVA, false),
        (Block::SAND, cactus, Block::AIR, [6, 1], Block::TORCH, true),
        (Block::SAND, cactus, Block::AIR, [5, 4], Block::WATER, false),
        (Block::SAND, cane, Block::WATER, [5, 0], Block::STONE, false),
        (
            Block::SAND,
            cane,
            Block::FROSTED_ICE,
            [6, 1],
            Block::STONE,
            true,
        ),
        (Block::SAND, cane, Block::STONE, [6, 1], Block::STONE, false),
        // Told again, with its water still there.
        (Block::SAND, cane, Block::WATER, [6, 1], Block::STONE, true),
    ] {
        let mut game = column(soil, plant, beside);
        let [x, up] = at;
        change(&mut game, [x, Y + up, 5], block);
        for _ in 0..4 {
            game.tick();
        }
        let top = game.chunks.block_state(5, Y + 3, 5).unwrap();
        let case = (plant.block().name(), block.name(), beside.name());
        assert_eq!(!top.air(), stays, "{case:?}");
    }
}

#[test]
fn a_bamboo_sapling_and_stalk_follow_their_neighbours() {
    let mut game = column(Block::DIRT, state(Block::AIR), Block::AIR);
    let block = |game: &Game, up| game.chunks.block_state(5, Y + up, 5).unwrap();
    change(&mut game, [5, Y + 1, 5], Block::BAMBOO_SAPLING);
    change(&mut game, [5, Y + 2, 5], Block::BAMBOO);
    assert_eq!(block(&game, 1).block(), Block::BAMBOO);
    let thick = state(Block::BAMBOO).set(properties::AGE, 1).unwrap();
    assert!(game.chunks.change_block([5, Y + 2, 5], thick, UPDATE_ALL));
    assert_eq!(block(&game, 1).get(properties::AGE), Some(1));
    change(&mut game, [5, Y + 2, 5], Block::AIR);
    change(&mut game, [5, Y + 1, 5], Block::BAMBOO_SAPLING);
    // Without its soil, at once.
    change(&mut game, [5, Y, 5], Block::AIR);
    assert!(block(&game, 1).air());
}

#[test]
fn scaffolding_measures_its_distance_again_and_is_kept_when_it_would_fall() {
    let distances = |game: &Game| {
        let at = |x| game.chunks.block_state(x, Y + 1, 5).unwrap();
        [5, 6, 7].map(|x| {
            let state = at(x);
            (
                state.get(properties::DISTANCE),
                state.get(properties::BOTTOM),
            )
        })
    };
    // A foot, two blocks which hang from it, all told the wrong distance.
    let mut edits = vec![([5, Y, 5], state(Block::STONE))];
    edits.extend([5, 6, 7].map(|x| ([x, Y + 1, 5], scaffolding(3))));
    let (mut game, _) = world_of(GameType::Survival, &edits);
    change(&mut game, [5, Y + 2, 5], Block::STONE);
    for _ in 0..6 {
        game.tick();
    }
    let expected = [
        (Some(0), Some(false)),
        (Some(1), Some(true)),
        (Some(2), Some(true)),
    ];
    assert_eq!(distances(&game), expected);
    // Unsupported already: it would fall as an entity, which there is not.
    let edits = [([5, Y + 1, 5], scaffolding(7))];
    let (mut game, _) = world_of(GameType::Survival, &edits);
    change(&mut game, [6, Y + 1, 5], Block::STONE);
    game.tick();
    game.tick();
    let left = game.chunks.block_state(5, Y + 1, 5).unwrap();
    assert_eq!(left, scaffolding(7));
}
