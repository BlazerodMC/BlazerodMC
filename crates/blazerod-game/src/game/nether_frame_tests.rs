//! Fire in a frame of obsidian makes a Nether portal, which goes with its frame.

use blazerod_data::{Block, Item};
use blazerod_world::save::{Difficulty, GameType};
use blazerod_worldgen::random::LegacyRandom;

use crate::block::portal::portal;
use crate::collision::BlockView;
use crate::game::Game;
use crate::game::movement::tests::world;
use crate::inventory::Stack;

/// The height of the lowest cell inside the frames.
const Y: i32 = -50;

fn run(game: &mut Game, command: &str) {
    game.run_console(command, true);
}

fn at(game: &Game, [x, y, z]: [i32; 3]) -> Block {
    game.chunks.block_state(x, y, z).unwrap().block()
}

/// The cell `step` along the portal and `up` from its first.
fn cell(along_x: bool, step: i32, up: i32) -> [i32; 3] {
    match along_x {
        true => [step, Y + up, 0],
        false => [0, Y + up, step],
    }
}

/// A frame of obsidian, corners included, around `width` by `height` of air.
fn frame(game: &mut Game, along_x: bool, width: i32, height: i32) {
    for (first, last, block) in [
        (
            cell(along_x, -1, -1),
            cell(along_x, width, height),
            "obsidian",
        ),
        (
            cell(along_x, 0, 0),
            cell(along_x, width - 1, height - 1),
            "air",
        ),
    ] {
        let ([a, b, c], [x, y, z]) = (first, last);
        run(game, &format!("fill {a} {b} {c} {x} {y} {z} {block}"));
    }
}

fn light(game: &mut Game, [x, y, z]: [i32; 3]) {
    run(game, &format!("setblock {x} {y} {z} fire"));
}

/// How many cells inside hold portal.
fn filled(game: &Game, along_x: bool, width: i32, height: i32) -> i32 {
    let cells = (0..height).flat_map(|up| (0..width).map(move |step| cell(along_x, step, up)));
    let portals = cells.filter(|&pos| at(game, pos) == Block::NETHER_PORTAL);
    portals.count() as i32
}

fn lit(along_x: bool, width: i32, height: i32) -> (Game, i32) {
    let (mut game, _) = world(GameType::Creative, &[]);
    frame(&mut game, along_x, width, height);
    light(&mut game, cell(along_x, 0, 0));
    let count = filled(&game, along_x, width, height);
    (game, count)
}

#[test]
fn every_size_from_the_smallest_to_the_largest_lights_and_none_past_it() {
    for along_x in [true, false] {
        for (width, height) in [(2, 3), (3, 4), (2, 21), (21, 3)] {
            let (game, count) = lit(along_x, width, height);
            assert_eq!(count, width * height, "{along_x} {width}x{height}");
            let [x, y, z] = cell(along_x, width - 1, height - 1);
            assert_eq!(game.chunks.block_state(x, y, z), Some(portal(along_x)));
        }
        for (width, height) in [(1, 3), (2, 2), (22, 3), (2, 22)] {
            let (_, count) = lit(along_x, width, height);
            assert_eq!(count, 0, "{along_x} {width}x{height}");
        }
    }
}

#[test]
fn the_corners_may_lack_and_a_side_may_not() {
    for (step, up, whole) in [
        (-1, -1, true),
        (2, 3, true),
        (0, -1, false),
        (1, 3, false),
        (-1, 1, false),
        (2, 2, false),
    ] {
        let (mut game, _) = world(GameType::Creative, &[]);
        frame(&mut game, true, 2, 3);
        let [x, y, z] = cell(true, step, up);
        run(&mut game, &format!("setblock {x} {y} {z} stone"));
        light(&mut game, cell(true, 0, 0));
        assert_eq!(filled(&game, true, 2, 3) == 6, whole, "{step} {up}");
    }
}

#[test]
fn what_stands_inside_prevents_it_and_any_cell_of_the_frame_lights() {
    let (mut game, _) = world(GameType::Creative, &[]);
    frame(&mut game, true, 3, 3);
    let [x, y, z] = cell(true, 1, 1);
    run(&mut game, &format!("setblock {x} {y} {z} cobweb"));
    light(&mut game, cell(true, 0, 0));
    assert_eq!(filled(&game, true, 3, 3), 0);
    run(&mut game, &format!("setblock {x} {y} {z} air"));
    // The bottom row, away from its corner.
    light(&mut game, cell(true, 2, 0));
    assert_eq!(filled(&game, true, 3, 3), 9);
}

/// Flint and steel of a dispenser, against the air of the frame's second row, which holds no
/// fire by itself.
#[test]
fn fire_which_holds_on_nothing_is_lit_in_a_frame() {
    let (mut game, _) = world(GameType::Creative, &[]);
    frame(&mut game, true, 2, 3);
    assert!(game.set_fire(cell(true, 1, 1)));
    assert_eq!(filled(&game, true, 2, 3), 6);
    // With no frame to make a portal of, nothing holds it.
    assert!(!game.set_fire([6, Y + 5, 6]));
    // A dispenser facing a frame, at the height of its second row.
    let (mut game, id) =
        crate::game::dispensers::tests::dispenser("north", Stack::plain(Item::FLINT_AND_STEEL, 1));
    let [x, y, z] = crate::game::dispensers::tests::AT;
    let (a, z, b) = (y - 2, z - 1, y + 2);
    run(
        &mut game,
        &format!("fill {} {a} {z} {} {b} {z} obsidian", x - 1, x + 2),
    );
    run(
        &mut game,
        &format!("fill {x} {} {z} {} {} {z} air", y - 1, x + 1, y + 1),
    );
    game.take_out(id);
    game.tick_dropper(crate::game::dispensers::tests::AT);
    assert_eq!(at(&game, [x, y + 1, z]), Block::NETHER_PORTAL);
}

#[test]
fn the_end_has_no_portal_of_the_nether() {
    let (mut game, _) = world(GameType::Creative, &[]);
    game.chunks.no_portals = true;
    frame(&mut game, true, 2, 3);
    light(&mut game, cell(true, 0, 0));
    assert_eq!(filled(&game, true, 2, 3), 0);
    assert!(!game.set_fire(cell(true, 1, 1)));
    assert!(game.open_dimension("minecraft:the_end"));
    let none = game.in_dimension("minecraft:the_end", |end| end.chunks.no_portals);
    assert_eq!(none, Some(true));
}

#[test]
fn it_goes_with_any_part_of_its_frame_or_of_itself_and_not_with_water() {
    for along_x in [true, false] {
        for (step, up) in [(0, -1), (1, 3), (-1, 1), (3, 2), (1, 1)] {
            let (mut game, count) = lit(along_x, 3, 3);
            assert_eq!(count, 9);
            let [x, y, z] = cell(along_x, step, up);
            run(&mut game, &format!("setblock {x} {y} {z} air"));
            game.tick();
            assert_eq!(filled(&game, along_x, 3, 3), 0, "{along_x} {step} {up}");
        }
    }
    // A corner holds nothing, and a block at its side is not part of it.
    let (mut game, _) = lit(true, 3, 3);
    let [x, y, z] = cell(true, -1, -1);
    run(&mut game, &format!("setblock {x} {y} {z} air"));
    run(&mut game, &format!("setblock 1 {} 1 stone", Y));
    run(&mut game, &format!("setblock 1 {} 1 water", Y + 1));
    for _ in 0..40 {
        game.tick();
    }
    assert_eq!(filled(&game, true, 3, 3), 9);
}

#[test]
fn an_explosion_takes_the_portal_and_leaves_the_obsidian() {
    let (mut game, count) = lit(true, 3, 3);
    assert_eq!(count, 9);
    run(&mut game, &format!("summon tnt 1.5 {Y} 1.5 {{fuse:1}}"));
    for _ in 0..3 {
        game.tick();
    }
    assert_eq!(filled(&game, true, 3, 3), 0);
    assert_eq!(at(&game, cell(true, -1, 1)), Block::OBSIDIAN);
}

/// `LightningBolt.spawnFire` asks whether the fire holds, and nothing of portals.
#[test]
fn lightning_lights_a_frame_from_its_floor_alone() {
    for (up, cells) in [(1, 0), (0, 6)] {
        let (mut game, _) = world(GameType::Creative, &[]);
        frame(&mut game, true, 2, 3);
        let [x, y, z] = cell(true, 0, up);
        run(&mut game, &format!("summon lightning_bolt {x}.5 {y} {z}.5"));
        for _ in 0..20 {
            game.tick();
        }
        assert_eq!(filled(&game, true, 2, 3), cells, "{up}");
    }
}

#[test]
fn the_largest_portal_goes_whole_with_one_block_of_its_frame() {
    for along_x in [true, false] {
        let (mut game, count) = lit(along_x, 21, 21);
        assert_eq!(count, 441);
        let [x, y, z] = cell(along_x, 10, 21);
        run(&mut game, &format!("setblock {x} {y} {z} air"));
        game.tick();
        assert_eq!(filled(&game, along_x, 21, 21), 0);
    }
}

#[test]
fn a_player_lights_it_with_flint_and_steel_or_a_fire_charge() {
    for item in ["minecraft:flint_and_steel", "minecraft:fire_charge"] {
        let (mut game, id) = world(GameType::Survival, &[]);
        frame(&mut game, true, 2, 3);
        game.players.get_mut(&id).unwrap().player.position = [0.5, f64::from(Y), 2.5];
        crate::game::place::tests::give(&mut game, id, 0, item, 1, Vec::new());
        // The top of the floor of the frame.
        let [x, y, z] = cell(true, 0, -1);
        crate::game::window::tests::use_block(&mut game, id, [x, y, z], false);
        assert_eq!(filled(&game, true, 2, 3), 6, "{item}");
    }
}

/// A portal set by hand without a frame is looked at by a change along its axis alone.
#[test]
fn a_change_at_the_side_of_the_other_axis_is_passed_over() {
    let (mut game, _) = world(GameType::Creative, &[]);
    let [x, y, z] = [2, Y, 2];
    run(
        &mut game,
        &format!("setblock {x} {y} {z} nether_portal[axis=x]"),
    );
    run(&mut game, &format!("setblock {x} {y} 3 stone"));
    game.tick();
    assert_eq!(at(&game, [x, y, z]), Block::NETHER_PORTAL);
    run(&mut game, &format!("setblock 3 {y} {z} stone"));
    game.tick();
    assert_eq!(at(&game, [x, y, z]), Block::AIR);
}

/// The fires around a strike are lit where they hold, no portal is made of them.
#[test]
fn the_fires_around_a_strike_light_no_portal() {
    let (mut game, _) = world(GameType::Creative, &[]);
    game.rules.difficulty = Difficulty::Hard;
    // The middle of a tall frame: nothing around holds a fire.
    frame(&mut game, true, 2, 5);
    let [x, y, z] = cell(true, 0, 2);
    let at = [f64::from(x) + 0.5, f64::from(y), f64::from(z) + 0.5];
    for seed in 0..40 {
        game.entities.random = LegacyRandom::new(seed);
        game.light_around(at, 4);
        assert_eq!(filled(&game, true, 2, 5), 0, "{seed}");
    }
}
