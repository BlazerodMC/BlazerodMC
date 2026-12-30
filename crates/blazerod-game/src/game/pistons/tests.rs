use blazerod_data::{Block, BlockState, Item};
use blazerod_nbt::Compound;
use blazerod_world::save::GameType;

use crate::collision::Bounds;
use crate::game::Game;
use crate::game::movement::tests::world;
use crate::inventory::Stack;
use crate::world_change::UPDATE_ALL;

/// The flat world of the tests has stone up to -61.
const Y: i32 = -60;

fn set(game: &mut Game, pos: [i32; 3], state: BlockState) {
    game.chunks.change_block(pos, state, UPDATE_ALL);
}

fn piston(game: &mut Game, pos: [i32; 3], facing: &str) {
    let state = Block::PISTON.default_state();
    let state = state.with_property("facing", facing).expect("a facing");
    set(game, pos, state);
}

fn power(game: &mut Game, pos: [i32; 3], on: bool) {
    let block = if on {
        Block::REDSTONE_BLOCK
    } else {
        Block::AIR
    };
    set(game, pos, block.default_state());
}

/// An item at rest, of a kind which does not pile up with another.
fn item(game: &mut Game, position: [f64; 3]) -> i32 {
    let sword = Item::from_name("minecraft:iron_sword").expect("item");
    let mut item = game.new_item(position, Stack::new(sword, 1, Compound::new()));
    item.velocity = [0.0; 3];
    game.add_item(item)
}

fn flat() -> Game {
    world(GameType::Spectator, &[]).0
}

fn position(game: &Game, id: i32) -> [f64; 3] {
    let item = game.items().get(id).expect("there");
    item.body.position
}

#[test]
fn what_stands_before_a_piston_is_put_past_where_its_head_goes() {
    let mut game = flat();
    piston(&mut game, [0, Y, 0], "east");
    let y = f64::from(Y);
    let id = item(&mut game, [1.5, y, 0.5]);
    // Beside the way of the head, it is left alone.
    let aside = item(&mut game, [1.5, y, 1.5]);
    for _ in 0..10 {
        game.tick();
    }
    power(&mut game, [-1, Y, 0], true);
    for _ in 0..6 {
        game.tick();
    }
    let [x, _, z] = position(&game, id);
    assert!((x - 2.135).abs() < 1.0e-6, "{x}");
    assert_eq!(z, 0.5);
    assert_eq!(position(&game, aside), [1.5, y, 1.5]);
}

#[test]
fn a_block_pushed_takes_what_is_in_its_way_and_stops_at_a_wall() {
    let mut game = flat();
    piston(&mut game, [0, Y, 0], "east");
    set(&mut game, [1, Y, 0], Block::STONE.default_state());
    set(&mut game, [3, Y, 0], Block::STONE.default_state());
    let y = f64::from(Y);
    let id = item(&mut game, [2.5, y, 0.5]);
    for _ in 0..10 {
        game.tick();
    }
    power(&mut game, [-1, Y, 0], true);
    game.tick();
    game.tick();
    // The wall holds it: it never goes into it.
    let [x, ..] = position(&game, id);
    assert!(x <= 2.875 + 1.0e-6 && x > 2.5, "{x}");
}

#[test]
fn a_piston_which_faces_up_lifts_what_is_on_it() {
    let mut game = flat();
    piston(&mut game, [0, Y, 0], "up");
    let y = f64::from(Y);
    let id = item(&mut game, [0.5, y + 1.0, 0.5]);
    for _ in 0..10 {
        game.tick();
    }
    power(&mut game, [-1, Y, 0], true);
    let mut highest = f64::MIN;
    for _ in 0..40 {
        game.tick();
        highest = highest.max(position(&game, id)[1]);
    }
    // Carried up with the head. Where it then comes to rest is left to chance, as long as a
    // moving block is in nothing's way.
    assert!(highest >= y + 2.0 - 1.0e-3, "{highest}");
}

#[test]
fn a_slime_block_throws_what_it_meets() {
    let mut game = flat();
    piston(&mut game, [0, Y, 0], "up");
    set(&mut game, [0, Y + 1, 0], Block::SLIME_BLOCK.default_state());
    let y = f64::from(Y);
    let id = item(&mut game, [0.5, y + 2.0, 0.5]);
    for _ in 0..10 {
        game.tick();
    }
    power(&mut game, [-1, Y, 0], true);
    let mut highest = f64::MIN;
    for _ in 0..20 {
        game.tick();
        highest = highest.max(position(&game, id)[1]);
    }
    // Far above the block, whose top stops at 3 above the floor.
    assert!(highest > y + 4.0, "{highest}");
}

#[test]
fn a_cow_is_pushed_by_a_piston() {
    let mut game = flat();
    piston(&mut game, [0, Y, 0], "east");
    game.run_console("summon cow 1.5 -60 0.5", true);
    let cow = |game: &Game| {
        let cows: crate::entities::Of<'_, crate::mob::Mob> = game.entities.store.of();
        cows.iter().next().expect("a cow").body.position
    };
    let before = cow(&game);
    power(&mut game, [-1, Y, 0], true);
    for _ in 0..4 {
        game.tick();
    }
    let pushed = cow(&game);
    assert!(pushed[0] > before[0] + 0.4, "{before:?} {pushed:?}");
}

#[test]
fn a_head_drawn_in_does_not_leave_an_entity_in_its_piston() {
    let mut game = flat();
    piston(&mut game, [0, Y, 0], "east");
    power(&mut game, [-1, Y, 0], true);
    for _ in 0..10 {
        game.tick();
    }
    // Under the arm, where the face of the head passes on its way back.
    let y = f64::from(Y);
    let id = item(&mut game, [1.5, y, 0.5]);
    power(&mut game, [-1, Y, 0], false);
    game.tick();
    game.tick();
    game.tick();
    let [x, ..] = position(&game, id);
    assert!(x - 0.125 >= 1.0 - 1.0e-6, "{x}");
}

#[test]
fn a_head_drawn_in_pulls_what_it_passes_and_nothing_which_stands_past_it() {
    let mut game = flat();
    piston(&mut game, [0, Y, 0], "east");
    power(&mut game, [-1, Y, 0], true);
    for _ in 0..10 {
        game.tick();
    }
    let y = f64::from(Y);
    // The face of the head passes through the first and puts it in the piston, which puts it
    // back out; the second stands past where the face starts.
    let passed = item(&mut game, [1.2, y, 0.5]);
    let past = item(&mut game, [2.1, y, 0.5]);
    power(&mut game, [-1, Y, 0], false);
    for _ in 0..3 {
        game.tick();
    }
    let [x, ..] = position(&game, passed);
    assert!((x - 1.145).abs() < 1.0e-6, "{x}");
    assert_eq!(position(&game, past), [2.1, y, 0.5]);
}

#[test]
fn a_face_beside_an_entity_does_not_move_it() {
    // A head which faces east, drawn west: its plate, and the arm which leads.
    let plate = Bounds {
        min: [0.0, 0.0, 0.0],
        max: [0.25, 1.0, 1.0],
    };
    let arm = Bounds {
        min: [0.25, 0.375, 0.375],
        max: [1.25, 0.625, 0.625],
    };
    let at = |y: f64| Bounds {
        min: [1.2, y, 0.4],
        max: [1.45, y + 0.25, 0.65],
    };
    let east = crate::block::Direction::East;
    // Under the arm, its front face passes beside.
    assert_eq!(super::way_out(&[plate, arm], east, at(0.0)), 0.0);
    let level = super::way_out(&[plate, arm], east, at(0.4));
    assert!((level - 0.55).abs() < 1.0e-9, "{level}");
}
