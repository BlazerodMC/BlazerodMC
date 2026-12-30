use blazerod_data::{Block, BlockState, Item, properties};
use blazerod_nbt::Compound;
use blazerod_world::save::GameType;

use crate::collision::BlockView;
use crate::game::Game;
use crate::game::movement::tests::{FLOOR, world};
use crate::inventory::Stack;
use crate::world_change::UPDATE_ALL;

/// The height of a plate on the floor of the test world.
const Y: i32 = FLOOR as i32;
/// Where the plate is.
const AT: [i32; 3] = [8, Y, 8];
/// A lamp beside the block under the plate: two steps from it.
const LAMP: [i32; 3] = [9, Y - 1, 8];
const ON_IT: [f64; 3] = [8.5, FLOOR, 8.5];
const OFF_IT: [f64; 3] = [4.5, FLOOR, 4.5];

/// A plate with its lamp, and a player in creative away from it.
fn plate(block: Block) -> (Game, i32) {
    let (mut game, id) = world(
        GameType::Creative,
        &[(LAMP, Block::REDSTONE_LAMP), (AT, block)],
    );
    stand(&mut game, id, OFF_IT);
    (game, id)
}

fn stand(game: &mut Game, id: i32, position: [f64; 3]) {
    game.players.get_mut(&id).expect("there").player.position = position;
}

fn state(game: &Game, [x, y, z]: [i32; 3]) -> BlockState {
    game.chunks.block_state(x, y, z).expect("a chunk")
}

/// The signal of the plate at [`AT`].
fn signal(game: &Game) -> u8 {
    crate::block::redstone::plate_signal(state(game, AT)).expect("a plate")
}

fn lit(game: &Game) -> bool {
    state(game, LAMP).get(properties::LIT) == Some(true)
}

fn ticks(game: &mut Game, count: usize) {
    for _ in 0..count {
        game.tick();
    }
}

/// An item at rest on the plate, of a kind which does not pile up with another.
fn drop_on_it(game: &mut Game) -> i32 {
    let sword = Item::from_name("minecraft:iron_sword").expect("item");
    let mut item = game.new_item(ON_IT, Stack::new(sword, 1, Compound::new()));
    item.velocity = [0.0; 3];
    game.add_item(item)
}

#[test]
fn a_player_presses_a_plate_which_comes_up_after_they_leave() {
    let (mut game, id) = plate(Block::STONE_PRESSURE_PLATE);
    ticks(&mut game, 1);
    assert_eq!((signal(&game), lit(&game)), (0, false));
    stand(&mut game, id, ON_IT);
    ticks(&mut game, 1);
    assert_eq!((signal(&game), lit(&game)), (15, true));
    // Held down as long as they stay.
    ticks(&mut game, 45);
    assert_eq!(signal(&game), 15);
    stand(&mut game, id, OFF_IT);
    ticks(&mut game, 21);
    assert_eq!(signal(&game), 0);
    ticks(&mut game, 5);
    assert!(!lit(&game));
}

#[test]
fn the_edge_of_the_cell_is_not_the_plate_and_a_spectator_weighs_nothing() {
    let (mut game, id) = plate(Block::OAK_PRESSURE_PLATE);
    // Their box stops short of the sixteenth at the side.
    stand(&mut game, id, [7.75, FLOOR, 8.5]);
    ticks(&mut game, 1);
    assert_eq!(signal(&game), 0);
    // And above the quarter of a block.
    stand(&mut game, id, [8.5, FLOOR + 0.3, 8.5]);
    ticks(&mut game, 1);
    assert_eq!(signal(&game), 0);
    game.players.get_mut(&id).expect("there").player.game_mode = GameType::Spectator;
    stand(&mut game, id, ON_IT);
    ticks(&mut game, 1);
    assert_eq!(signal(&game), 0);
}

#[test]
fn an_item_presses_wood_but_not_stone() {
    for (block, down) in [
        (Block::OAK_PRESSURE_PLATE, 15),
        (Block::STONE_PRESSURE_PLATE, 0),
        (Block::POLISHED_BLACKSTONE_PRESSURE_PLATE, 0),
    ] {
        let (mut game, _) = plate(block);
        let item = drop_on_it(&mut game);
        ticks(&mut game, 2);
        assert_eq!(signal(&game), down, "{block:?}");
        game.remove_entities(&[item]);
        ticks(&mut game, 21);
        assert_eq!(signal(&game), 0, "{block:?}");
    }
}

#[test]
fn a_creature_presses_stone() {
    let (mut game, _) = plate(Block::STONE_PRESSURE_PLATE);
    let cow = game.new_mob(&crate::mob::COW, ON_IT);
    game.add_entity(crate::entities::Entity::Mob(Box::new(cow)));
    ticks(&mut game, 1);
    assert_eq!(signal(&game), 15);
}

#[test]
fn a_weighted_plate_counts_what_is_on_it() {
    for (block, items, power) in [
        (Block::LIGHT_WEIGHTED_PRESSURE_PLATE, 3, 3),
        (Block::LIGHT_WEIGHTED_PRESSURE_PLATE, 17, 15),
        (Block::HEAVY_WEIGHTED_PRESSURE_PLATE, 1, 1),
        (Block::HEAVY_WEIGHTED_PRESSURE_PLATE, 11, 2),
    ] {
        let (mut game, _) = plate(block);
        for _ in 0..items {
            drop_on_it(&mut game);
        }
        // It weighs what was there as it went down, then looks again every ten ticks.
        ticks(&mut game, 12);
        assert_eq!(signal(&game), power, "{block:?} {items}");
    }
}

#[test]
fn a_plate_taken_away_stops_powering_the_block_it_lay_on() {
    let (mut game, id) = plate(Block::STONE_PRESSURE_PLATE);
    stand(&mut game, id, ON_IT);
    ticks(&mut game, 1);
    assert!(lit(&game));
    stand(&mut game, id, OFF_IT);
    let air = Block::AIR.default_state();
    game.chunks.change_block(AT, air, UPDATE_ALL);
    ticks(&mut game, 5);
    assert!(!lit(&game));
}
