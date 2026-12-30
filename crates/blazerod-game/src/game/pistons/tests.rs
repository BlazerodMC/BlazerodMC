use blazerod_data::{Block, BlockState, Item, properties};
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

/// An item at rest moves of itself only one tick in four, told by its id and its age: the
/// lift is the same in each.
#[test]
fn a_piston_which_faces_up_lifts_what_is_on_it() {
    for phase in 0..4 {
        let mut game = flat();
        piston(&mut game, [0, Y, 0], "up");
        let y = f64::from(Y);
        for _ in 0..phase {
            item(&mut game, [5.5, y, 5.5]);
        }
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
        // Held by the head all the way up, and left on it: never thrown.
        let [x, rest, z] = position(&game, id);
        assert!(highest <= y + 2.011, "{phase}: {highest}");
        assert!((rest - (y + 2.0)).abs() < 1.0e-6, "{phase}: {rest}");
        assert_eq!([x, z], [0.5, 0.5], "{phase}");
    }
}

#[test]
fn what_lies_on_a_block_pushed_sideways_stays_up_while_the_block_is_under_it() {
    for phase in 0..4 {
        let mut game = flat();
        piston(&mut game, [0, Y, 0], "east");
        set(&mut game, [1, Y, 0], Block::STONE.default_state());
        let y = f64::from(Y);
        for _ in 0..phase {
            item(&mut game, [5.5, y, 5.5]);
        }
        // Over the far edge of the block, and still over it where the block ends.
        let id = item(&mut game, [1.9, y + 1.0, 0.5]);
        for _ in 0..10 {
            game.tick();
        }
        power(&mut game, [-1, Y, 0], true);
        for _ in 0..10 {
            game.tick();
            assert_eq!(position(&game, id), [1.9, y + 1.0, 0.5], "{phase}");
        }
    }
}

/// A wall is one block and a half high: what rests on it is beside its cell, across an edge of
/// the area its collisions read.
#[test]
fn what_lies_on_a_wall_pushed_sideways_does_not_sink_into_it() {
    for phase in 0..4 {
        let mut game = flat();
        piston(&mut game, [0, Y, 0], "east");
        set(
            &mut game,
            [1, Y, 0],
            Block::COBBLESTONE_WALL.default_state(),
        );
        let y = f64::from(Y);
        for _ in 0..phase {
            item(&mut game, [5.5, y, 5.5]);
        }
        let id = item(&mut game, [1.7, y + 1.5, 0.5]);
        for _ in 0..10 {
            game.tick();
        }
        power(&mut game, [-1, Y, 0], true);
        for _ in 0..2 {
            game.tick();
            assert_eq!(position(&game, id), [1.7, y + 1.5, 0.5], "{phase}");
        }
    }
}

/// What moves another way than the push is in its way.
#[test]
fn a_push_is_stopped_by_a_block_which_moves_another_way() {
    let mut game = flat();
    // A block which goes north out of the cell beyond the item, its own cell until it moves.
    piston(&mut game, [2, Y, 1], "north");
    set(&mut game, [2, Y, 0], Block::STONE.default_state());
    piston(&mut game, [0, Y, 0], "east");
    let y = f64::from(Y);
    // Clear of the head as it starts: an item inside it leaves it to a side drawn.
    let id = item(&mut game, [1.2, y, 0.5]);
    // Powered after the other, so that it is still in the way when that one ends its stroke.
    power(&mut game, [-1, Y, 0], true);
    power(&mut game, [2, Y, 2], true);
    for _ in 0..2 {
        game.tick();
    }
    let [x, ..] = position(&game, id);
    assert!((x - 1.875).abs() < 1.0e-6, "{x}");
}

/// A slime block gives its speed to all that its stroke goes through, met by a face or not.
#[test]
fn a_slime_block_gives_its_speed_to_what_no_face_of_it_meets() {
    let mut game = flat();
    // Off the floor, which slime would take along.
    piston(&mut game, [0, Y + 5, 0], "east");
    set(&mut game, [1, Y + 5, 0], Block::SLIME_BLOCK.default_state());
    power(&mut game, [-1, Y + 5, 0], true);
    // Inside the block as it starts, behind the face which leads.
    let id = item(&mut game, [1.5, f64::from(Y + 5) + 0.25, 0.5]);
    game.tick();
    let velocity = game.items().get(id).expect("there").body.velocity;
    assert_eq!(velocity[0], 1.0);
}

#[test]
fn a_cow_is_lifted_by_a_piston() {
    let mut game = flat();
    piston(&mut game, [0, Y, 0], "up");
    game.run_console("summon cow 0.5 -59 0.5", true);
    for _ in 0..3 {
        game.tick();
    }
    power(&mut game, [-1, Y, 0], true);
    for _ in 0..6 {
        game.tick();
    }
    let cows: crate::entities::Of<'_, crate::mob::Mob> = game.entities.store.of();
    let height = cows.iter().next().expect("a cow").body.position[1];
    let y = f64::from(Y);
    assert!((y + 2.0 - 1.0e-6..y + 2.011).contains(&height), "{height}");
}

/// What two pistons meet at once is moved by one of them as far as by both, and neither head is
/// in the way of the other's push.
#[test]
fn two_pistons_one_above_the_other_move_as_one() {
    let mut game = flat();
    piston(&mut game, [0, Y, 0], "east");
    piston(&mut game, [0, Y + 1, 0], "east");
    let y = f64::from(Y);
    let id = item(&mut game, [1.5, y + 0.875, 0.5]);
    power(&mut game, [-1, Y, 0], true);
    power(&mut game, [-1, Y + 1, 0], true);
    for _ in 0..6 {
        game.tick();
    }
    let [x, ..] = position(&game, id);
    assert!((x - 2.135).abs() < 1.0e-6, "{x}");
}

#[test]
fn a_moving_block_stops_rays_arrows_and_players_where_it_has_got_to() {
    let (mut game, id) = world(GameType::Creative, &[]);
    piston(&mut game, [2, Y, 0], "east");
    set(&mut game, [3, Y, 0], Block::STONE.default_state());
    power(&mut game, [1, Y, 0], true);
    game.tick();
    // Half way: the stone is from 3.5 to 4.5, in the cell it goes to.
    let y = f64::from(Y);
    let through = |x: f64| {
        let (from, to) = ([x, y + 0.5, -1.0], [x, y + 0.5, 2.0]);
        crate::raycast::clip_colliders(&game.chunks, from, to).is_some()
    };
    assert!(through(4.25));
    assert!(!through(4.75));
    let stack = Stack::plain(Item::ARROW, 1);
    let mut arrow = crate::arrow::Arrow::new(99, 5, [4.25, y + 0.5, 0.5], stack);
    let mut collider = crate::collision::Collider::default();
    let mut random = blazerod_worldgen::random::LegacyRandom::new(1);
    arrow.tick(&game.chunks, &mut collider, &mut random, -64, &[]);
    assert!(arrow.in_ground);
    game.players.get_mut(&id).expect("in").place([5.5, y, 0.5]);
    crate::game::movement::tests::go(&mut game, id, [4.6, y, 0.5], true);
    assert_eq!(game.players[&id].player.position, [5.5, y, 0.5]);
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
    // Under the arm, out of the way of the head until its second stroke.
    let y = f64::from(Y);
    let id = item(&mut game, [1.1, y, 0.5]);
    power(&mut game, [-1, Y, 0], false);
    game.tick();
    assert_eq!(position(&game, id), [1.1, y, 0.5]);
    game.tick();
    let [x, ..] = position(&game, id);
    assert!((x - 1.145).abs() < 1.0e-6, "{x}");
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
    let past = item(&mut game, [2.2, y, 0.5]);
    power(&mut game, [-1, Y, 0], false);
    // The first stroke. It is left over the edge of the plate, and thrown from there.
    game.tick();
    let [x, ..] = position(&game, passed);
    assert!((x - 1.145).abs() < 1.0e-6, "{x}");
    assert_eq!(position(&game, past), [2.2, y, 0.5]);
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
    // Nor one which the face has already passed.
    let behind = Bounds {
        min: [0.0, 0.0, 0.4],
        max: [0.2, 0.25, 0.65],
    };
    assert_eq!(super::way_out(&[plate], east, behind), 0.0);
    let level = super::way_out(&[plate, arm], east, at(0.4));
    assert!((level - 0.55).abs() < 1.0e-9, "{level}");
}

#[test]
fn a_lingering_cloud_is_left_where_it_is() {
    let mut game = flat();
    piston(&mut game, [0, Y, 0], "east");
    game.run_console(
        "summon area_effect_cloud 1.5 -60 0.5 {Radius:3f,Duration:2000}",
        true,
    );
    let cloud = |game: &Game| {
        let clouds: crate::entities::Of<'_, crate::cloud::Cloud> = game.entities.store.of();
        clouds.iter().next().expect("a cloud").body.position
    };
    let before = cloud(&game);
    power(&mut game, [-1, Y, 0], true);
    for _ in 0..4 {
        game.tick();
    }
    assert_eq!(cloud(&game), before);
}

#[test]
fn an_entity_pushed_into_the_next_section_is_found_there_at_once() {
    let mut game = flat();
    piston(&mut game, [14, Y, 0], "east");
    let y = f64::from(Y);
    let id = item(&mut game, [15.5, y, 0.5]);
    power(&mut game, [13, Y, 0], true);
    while position(&game, id)[0] < 16.0 {
        game.tick();
    }
    let next = crate::entities::section([17.0, y, 0.5]);
    let mut found = Vec::new();
    game.entities
        .store
        .find(next, next, None, |_, _| true, &mut found);
    assert_eq!(found.len(), 1);
}

#[test]
fn an_entity_pushed_off_a_ledge_no_longer_stands() {
    let mut game = flat();
    set(&mut game, [2, Y, 0], Block::STONE.default_state());
    piston(&mut game, [1, Y + 1, 0], "east");
    let id = item(&mut game, [2.5, f64::from(Y + 1), 0.5]);
    for _ in 0..3 {
        game.tick();
    }
    let on_ground = |game: &Game| game.items().get(id).expect("there").body.on_ground;
    assert!(on_ground(&game));
    power(&mut game, [0, Y + 1, 0], true);
    // The tick in which the second stroke takes it past the edge of the block.
    while position(&game, id)[0] < 3.125 {
        game.tick();
    }
    assert!(!on_ground(&game));
}

#[test]
fn a_slime_block_keeps_the_sideways_speed_of_what_it_throws() {
    let mut game = flat();
    piston(&mut game, [0, Y, 0], "up");
    set(&mut game, [0, Y + 1, 0], Block::SLIME_BLOCK.default_state());
    let id = item(&mut game, [0.5, f64::from(Y + 2), 0.5]);
    for _ in 0..10 {
        game.tick();
    }
    power(&mut game, [-1, Y, 0], true);
    let store = &mut game.entities.store;
    let item = store
        .get_mut::<crate::item_entity::ItemEntity>(id)
        .expect("there");
    item.body.velocity[2] = 0.05;
    game.tick();
    let velocity = game.items().get(id).expect("there").body.velocity;
    assert_eq!(velocity[1], 1.0);
    assert!(velocity[2] > 0.0, "{velocity:?}");
}

#[test]
fn a_head_on_its_way_back_is_short_once_it_is_a_quarter_in() {
    let mut game = flat();
    piston(&mut game, [0, Y, 0], "east");
    power(&mut game, [-1, Y, 0], true);
    for _ in 0..10 {
        game.tick();
    }
    power(&mut game, [-1, Y, 0], false);
    game.tick();
    let mut moving = *game.chunks.moving([0, Y, 0]).expect("drawing in");
    for (progress, short) in [(0.0, false), (0.5, true)] {
        moving.progress = progress;
        let head = super::pushing(&moving);
        assert_eq!(head.get(properties::SHORT), Some(short), "{progress}");
    }
}
