use blazerod_data::{Block, BlockState, Item, properties};
use blazerod_nbt::Compound;
use blazerod_world::save::GameType;

use crate::chunk_levels::BLOCK_TICKING_LEVEL;
use crate::collision::BlockView;
use crate::game::movement::tests::{FLOOR, advance, arrive, game_seeing, world};
use crate::game::{Game, Out};
use crate::inventory::Stack;
use crate::world_change::UPDATE_ALL;
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::entity::Pose;
use blazerod_world::ChunkPos;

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

/// The sound events `id` is told of, in order.
fn heard(game: &mut Game, id: i32) -> Vec<i32> {
    let sound = |out: Out| match out {
        Out::Packet(body) => match Clientbound::decode(&body) {
            Ok(Clientbound::Sound(sound)) => Some(sound.sound.registered().unwrap()),
            _ => None,
        },
        _ => None,
    };
    game.take_out(id).into_iter().filter_map(sound).collect()
}

#[test]
fn a_plate_clicks_going_down_and_once_more_coming_up() {
    let (mut game, id) = plate(Block::STONE_PRESSURE_PLATE);
    let click = Block::STONE_PRESSURE_PLATE.opening().expect("a plate");
    heard(&mut game, id);
    stand(&mut game, id, ON_IT);
    ticks(&mut game, 25);
    assert_eq!(heard(&mut game, id), [click.open]);
    stand(&mut game, id, OFF_IT);
    ticks(&mut game, 25);
    assert_eq!(heard(&mut game, id), [click.close]);
}

#[test]
fn a_plate_looks_again_after_twenty_ticks_and_a_weighted_one_after_ten() {
    for (block, delay) in [
        (Block::STONE_PRESSURE_PLATE, 20),
        (Block::LIGHT_WEIGHTED_PRESSURE_PLATE, 10),
    ] {
        let (mut game, id) = plate(block);
        stand(&mut game, id, ON_IT);
        ticks(&mut game, 1);
        stand(&mut game, id, OFF_IT);
        ticks(&mut game, delay - 1);
        assert!(signal(&game) > 0, "{block:?}");
        ticks(&mut game, 1);
        assert_eq!(signal(&game), 0, "{block:?}");
    }
}

#[test]
fn a_weighted_plate_which_is_down_follows_what_is_on_it() {
    let (mut game, _) = plate(Block::LIGHT_WEIGHTED_PRESSURE_PLATE);
    let first = drop_on_it(&mut game);
    ticks(&mut game, 1);
    assert_eq!(signal(&game), 1);
    drop_on_it(&mut game);
    drop_on_it(&mut game);
    ticks(&mut game, 10);
    assert_eq!(signal(&game), 3);
    game.remove_entities(&[first]);
    ticks(&mut game, 10);
    assert_eq!(signal(&game), 2);
}

#[test]
fn the_buried_dead_weigh_nothing_and_a_swimmer_is_low() {
    let (mut game, id) = plate(Block::OAK_PRESSURE_PLATE);
    stand(&mut game, id, ON_IT);
    game.players.get_mut(&id).expect("there").death.buried = true;
    game.press_plates();
    assert_eq!(signal(&game), 0);
    let playing = game.players.get_mut(&id).expect("there");
    playing.death.buried = false;
    // Under the plate: only a box of 1.8 reaches up into it.
    stand(&mut game, id, [8.5, FLOOR - 1.7, 8.5]);
    game.players.get_mut(&id).expect("there").body.pose = Pose::Swimming;
    game.press_plates();
    assert_eq!(signal(&game), 0);
    game.players.get_mut(&id).expect("there").body.pose = Pose::Standing;
    game.press_plates();
    assert_eq!(signal(&game), 15);
}

#[test]
fn a_plate_stays_down_under_an_item_which_no_longer_ticks() {
    // Seen farther than entities tick.
    let mut game = game_seeing(12);
    arrive(&mut game, GameType::Creative, 1);
    advance(&mut game, &[]);
    // A chunk which ticks its blocks and not its entities.
    let chunk = (1..13).map(|x| ChunkPos { x, z: 0 }).find(|&at| {
        game.tickets.levels(at).simulation == BLOCK_TICKING_LEVEL && game.chunks.get(at).is_some()
    });
    let x = chunk.expect("a chunk at the edge").x * 16 + 8;
    let at = [x, Y, 8];
    let air = Block::OAK_PRESSURE_PLATE.default_state();
    game.chunks.change_block(at, air, UPDATE_ALL);
    let sword = Item::from_name("minecraft:iron_sword").expect("item");
    let position = [f64::from(x) + 0.5, FLOOR, 8.5];
    let item = game.new_item(position, Stack::new(sword, 1, Compound::new()));
    game.add_item(item);
    ticks(&mut game, 2);
    let down = |game: &Game| crate::block::redstone::plate_signal(state(game, at));
    // It does not tick, so it presses nothing.
    assert_eq!(down(&game), Some(0));
    // Pressed by hand, its tick finds the item and leaves it down.
    let pressed = air.set(properties::POWERED, true).expect("a plate");
    game.chunks.change_block(at, pressed, UPDATE_ALL);
    let time = 20;
    let normal = blazerod_world::ticks::NORMAL_PRIORITY;
    game.chunks.schedule_tick(at, pressed.block(), time, normal);
    ticks(&mut game, 25);
    assert_eq!(down(&game), Some(15));
}

#[test]
fn each_entity_near_the_plates_is_weighed_once_and_those_far_off_never() {
    let (mut game, _) = plate(Block::OAK_PRESSURE_PLATE);
    let plate = Block::OAK_PRESSURE_PLATE.default_state();
    for x in 9..12 {
        game.chunks.change_block([x, Y, 8], plate, UPDATE_ALL);
    }
    let sword = Item::from_name("minecraft:iron_sword").expect("item");
    for x in [8.5, 9.5, 10.5, 11.5, 11.5] {
        let mut item = game.new_item([x, FLOOR, 8.5], Stack::new(sword, 1, Compound::new()));
        item.velocity = [0.0; 3];
        game.add_item(item);
    }
    for _ in 0..50 {
        let item = game.new_item([200.5, FLOOR, 200.5], Stack::new(sword, 1, Compound::new()));
        game.add_item(item);
    }
    game.entities.weighed = 0;
    game.press_plates();
    assert_eq!(game.entities.weighed, 5);
}

#[test]
fn an_item_filed_in_the_next_chunk_still_weighs() {
    let (mut game, _) = plate(Block::OAK_PRESSURE_PLATE);
    let at = [15, Y, 15];
    let plate = Block::OAK_PRESSURE_PLATE.default_state();
    game.chunks.change_block(at, plate, UPDATE_ALL);
    let sword = Item::from_name("minecraft:iron_sword").expect("item");
    let stack = Stack::new(sword, 1, Compound::new());
    let mut item = game.new_item([16.05, FLOOR, 16.05], stack);
    item.velocity = [0.0; 3];
    game.add_item(item);
    game.press_plates();
    assert_eq!(
        crate::block::redstone::plate_signal(state(&game, at)),
        Some(15)
    );
}

/// A cloud presses no plate by itself, and counts on one which something else asks, however far
/// across a border of chunks and of regions it is filed.
#[test]
fn a_wide_cloud_counts_on_a_plate_of_the_next_chunk() {
    for (x, cloud) in [(13, 16.5), (-3, 0.5), (8, 11.0)] {
        let at = [x, Y, 8];
        let (mut game, id) = world(
            GameType::Creative,
            &[(at, Block::LIGHT_WEIGHTED_PRESSURE_PLATE)],
        );
        stand(&mut game, id, [f64::from(x) - 4.5, FLOOR, 4.5]);
        let signal = |game: &Game| crate::block::redstone::plate_signal(state(game, at));
        let summon =
            format!("summon area_effect_cloud {cloud} {FLOOR} 8.5 {{Radius:4f,WaitTime:100}}");
        game.run_console(&summon, true);
        ticks(&mut game, 5);
        assert_eq!(signal(&game), Some(0), "{x}");
        stand(&mut game, id, [f64::from(x) + 0.5, FLOOR, 8.5]);
        game.players.get_mut(&id).unwrap().player.game_mode = GameType::Survival;
        ticks(&mut game, 25);
        assert_eq!(signal(&game), Some(2), "{x}");
    }
}
