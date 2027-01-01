use std::collections::HashMap;

use blazerod_data::{Block, BlockState, properties};

use super::*;
use crate::mob::goals::Seen;
use crate::mob::{Mob, ZOMBIE};

pub(in crate::mob) mod vectors;

#[derive(Default)]
struct World(HashMap<[i32; 3], BlockState>);

impl BlockView for World {
    fn block_state(&self, x: i32, y: i32, z: i32) -> Option<BlockState> {
        self.0.get(&[x, y, z]).copied()
    }
}

/// A stone floor below height 0, with `blocks` put in it.
fn world(blocks: &[([i32; 3], Block)]) -> World {
    let mut world = World::default();
    for x in -8..=20 {
        for z in -8..=8 {
            world.0.insert([x, -1, z], Block::STONE.default_state());
        }
    }
    for &(at, block) in blocks {
        world.0.insert(at, block.default_state());
    }
    world
}

/// A line of `block` across the way at `x`, `high` blocks high.
fn line(x: i32, high: i32, block: Block, width: i32) -> Vec<([i32; 3], Block)> {
    let mut blocks = Vec::new();
    for y in 0..high {
        for z in -width..=width {
            blocks.push(([x, y, z], block));
        }
    }
    blocks
}

fn gait(range: f64) -> Gait {
    Gait {
        doors: false,
        amphibious: false,
        lava: false,
        dry: false,
        range,
        drop: 3,
        floats: true,
    }
}

fn way(world: &World, to: [i32; 3]) -> Vec<[i32; 3]> {
    let mut collider = Collider::default();
    find(
        world,
        &mut collider,
        -64,
        [0.45, 1.4],
        [0, 0, 0],
        to,
        gait(16.0),
    )
    .0
}

fn reaches(way: &[[i32; 3]], to: [i32; 3]) -> bool {
    let end = way[way.len() - 1];
    (0..3).map(|i| (to[i] - end[i]).abs()).sum::<i32>() <= 1
}

#[test]
fn on_open_ground_the_way_is_straight_and_stops_within_a_block() {
    let found = way(&world(&[]), [6, 0, 0]);
    let straight: Vec<_> = (0..=5).map(|x| [x, 0, 0]).collect();
    assert_eq!(found, straight);
    let slanted = way(&world(&[]), [4, 0, 4]);
    assert!(slanted.len() <= 5, "{slanted:?}");
}

#[test]
fn a_wall_is_gone_around_and_a_step_climbed() {
    let walled = world(&line(3, 2, Block::STONE, 2));
    let found = way(&walled, [6, 0, 0]);
    assert!(reaches(&found, [6, 0, 0]), "{found:?}");
    assert!(found.iter().any(|at| at[2].abs() > 2), "{found:?}");
    assert!(found.iter().all(|at| !walled.0.contains_key(at)));
    // One block up is jumped on to.
    let step = way(&world(&line(3, 1, Block::STONE, 8)), [6, 0, 0]);
    assert!(
        step.contains(&[3, 1, 0]) && reaches(&step, [6, 0, 0]),
        "{step:?}"
    );
    // A fence is not, nor two blocks.
    for blocked in [line(3, 1, Block::OAK_FENCE, 8), line(3, 2, Block::STONE, 8)] {
        let found = way(&world(&blocked), [6, 0, 0]);
        assert!(found.iter().all(|at| at[0] < 3), "{found:?}");
    }
}

/// A spider takes two cells by two: not the gap of one which a zombie takes.
#[test]
fn a_wide_body_goes_through_a_gap_of_two_and_not_of_one() {
    let wall = |gaps: &[i32]| {
        let mut blocks = line(3, 2, Block::STONE, 8);
        blocks.retain(|(at, _)| !gaps.contains(&at[2]));
        world(&blocks)
    };
    let through = |world: &World, size: [f64; 2]| {
        let mut collider = Collider::default();
        let (found, _) = find(
            world,
            &mut collider,
            -64,
            size,
            [0, 0, 0],
            [6, 0, 0],
            gait(32.0),
        );
        found.iter().find(|at| at[0] == 3).map(|at| at[2])
    };
    let both = wall(&[0, 4, 5]);
    let [zombie, spider] = [[0.3, 1.95], [0.7, 0.9]];
    assert_eq!(through(&both, zombie), Some(0));
    assert_eq!(through(&both, spider), Some(4));
    assert_eq!(through(&wall(&[0]), spider), None);
}

/// A plateau of `high` blocks under the start, and the floor far below it.
#[test]
fn three_blocks_are_dropped_and_not_four() {
    for (high, gets_down) in [(3, true), (4, false)] {
        let mut blocks = Vec::new();
        for y in 0..high {
            for x in -8..=2 {
                for z in -8..=8 {
                    blocks.push(([x, y, z], Block::STONE));
                }
            }
        }
        let world = world(&blocks);
        let mut collider = Collider::default();
        let (found, _) = find(
            &world,
            &mut collider,
            -64,
            [0.45, 1.4],
            [0, high, 0],
            [6, 0, 0],
            gait(16.0),
        );
        let down = found.iter().any(|at| at[1] == 0);
        assert_eq!(down, gets_down, "{high}: {found:?}");
    }
}

#[test]
fn water_fire_and_cactus_are_kept_away_from() {
    // Costly: gone around when that is shorter than the cost, swum when nothing else leads on.
    let pond = world(&line(3, 1, Block::WATER, 1));
    let found = way(&pond, [6, 0, 0]);
    assert!(found.iter().all(|at| !pond.0.contains_key(at)), "{found:?}");
    let river = way(&world(&line(3, 1, Block::WATER, 8)), [6, 0, 0]);
    assert!(reaches(&river, [6, 0, 0]), "{river:?}");
    // Never entered, and walked at a distance where there is room.
    for hazard in [Block::FIRE, Block::CACTUS] {
        let found = way(&world(&[([3, 0, 0], hazard)]), [6, 0, 0]);
        assert!(reaches(&found, [6, 0, 0]), "{found:?}");
        let beside = |at: &[i32; 3]| (at[0] - 3).abs() <= 1 && at[2].abs() <= 1;
        assert!(!found.iter().any(beside), "{hazard:?}: {found:?}");
    }
}

#[test]
fn a_diagonal_does_not_cut_a_corner() {
    let found = way(
        &world(&[([1, 0, 0], Block::STONE), ([1, 1, 0], Block::STONE)]),
        [2, 0, 2],
    );
    assert_eq!(found[1], [0, 0, 1], "{found:?}");
}

#[test]
fn a_target_out_of_reach_costs_a_bounded_search_and_leads_as_near_as_it_can() {
    let walled = world(&line(12, 2, Block::STONE, 8));
    let found = way(&walled, [30, 0, 0]);
    let end = found[found.len() - 1];
    assert!(end[0] >= 8 && end[0] < 12, "{found:?}");
    assert!(found.len() <= 20, "{}", found.len());
}

/// The way from [0, 0, 0] to six blocks in each direction, whatever is between.
#[test]
fn north_and_west_are_walked_as_east_and_south() {
    let mut floor = World::default();
    for x in -12..=12 {
        for z in -12..=12 {
            floor.0.insert([x, -1, z], Block::STONE.default_state());
        }
    }
    for to in [[6, 0, 0], [-6, 0, 0], [0, 0, 6], [0, 0, -6], [-4, 0, -4]] {
        let found = way(&floor, to);
        assert!(reaches(&found, to), "{to:?}: {found:?}");
        assert!(found.len() <= 7, "{to:?}: {found:?}");
    }
}

#[test]
fn a_step_is_walked_down_and_a_hole_gone_around() {
    // Down from a plateau of one block.
    let mut blocks = Vec::new();
    for x in -8..=2 {
        for z in -8..=8 {
            blocks.push(([x, 0, z], Block::STONE));
        }
    }
    let stepped = world(&blocks);
    let mut collider = Collider::default();
    let (found, _) = find(
        &stepped,
        &mut collider,
        -64,
        [0.45, 1.4],
        [0, 1, 0],
        [6, 0, 0],
        gait(16.0),
    );
    assert!(reaches(&found, [6, 0, 0]), "{found:?}");
    // A hole in the floor, too deep to drop into.
    let mut holed = world(&[]);
    for z in -1..=1 {
        holed.0.remove(&[3, -1, z]);
    }
    let found = way(&holed, [6, 0, 0]);
    assert!(reaches(&found, [6, 0, 0]), "{found:?}");
    assert!(
        !found.iter().any(|at| at[0] == 3 && at[2].abs() <= 1),
        "{found:?}"
    );
}

#[test]
fn an_open_door_or_gate_is_walked_through_and_a_closed_one_is_not() {
    for block in [Block::OAK_DOOR, Block::OAK_FENCE_GATE] {
        for open in [false, true] {
            let mut walled = world(&line(3, 2, Block::STONE, 8));
            let state = block.default_state().set(properties::OPEN, open).unwrap();
            walled.0.insert([3, 0, 0], state);
            walled.0.remove(&[3, 1, 0]);
            let found = way(&walled, [6, 0, 0]);
            assert_eq!(found.contains(&[3, 0, 0]), open, "{block:?}: {found:?}");
        }
    }
}

/// What the cell over each block is to a walker.
#[test]
fn each_block_is_of_its_kind() {
    let cases = [
        (Block::STONE, Kind::Blocked),
        (Block::OAK_SLAB, Kind::Blocked),
        (Block::WHITE_CARPET, Kind::Walkable),
        (Block::SHORT_GRASS, Kind::Walkable),
        (Block::OAK_FENCE, Kind::Fence),
        (Block::COBBLESTONE_WALL, Kind::Fence),
        (Block::OAK_TRAPDOOR, Kind::DropDown),
        (Block::RAIL, Kind::Rail),
        (Block::OAK_LEAVES, Kind::Leaves),
        (Block::WATER, Kind::Water),
        (Block::LAVA, Kind::Lava),
        (Block::FIRE, Kind::Fire),
        (Block::MAGMA_BLOCK, Kind::Fire),
        (Block::CACTUS, Kind::Damaging),
        (Block::HONEY_BLOCK, Kind::Sticky),
        (Block::POWDER_SNOW, Kind::PowderSnow),
    ];
    for (block, kind) in cases {
        let one = world(&[([0, 0, 0], block)]);
        assert_eq!(kind_at(&one, [0, 0, 0]), kind, "{block:?}");
    }
    // The open cell beside each.
    let beside = [
        (Block::CACTUS, Kind::DamagingNear),
        (Block::FIRE, Kind::FireNear),
        (Block::LAVA, Kind::FireNear),
        (Block::WATER, Kind::WaterBorder),
        (Block::STONE, Kind::Walkable),
    ];
    for (block, kind) in beside {
        let one = world(&[([1, 0, 0], block)]);
        assert_eq!(kind_at(&one, [0, 0, 0]), kind, "{block:?}");
    }
}

/// A thousand cows each looking for a way in the same tick: to a near place on open ground, and
/// to one they cannot reach among posts, where each search stops at the bound of its nodes.
/// Run with `--ignored --nocapture` on a quiet machine.
#[test]
#[ignore = "a measurement, not a check"]
fn a_thousand_searches_in_one_tick() {
    let mut collider = Collider::default();
    let ring = |x: i32, z: i32| x.abs() == 2 && z.abs() <= 2 || z.abs() == 2 && x.abs() <= 2;
    let pen: Vec<_> = (-2..=2)
        .flat_map(|x| (-2..=2).map(move |z| (x, z)))
        .filter(|&(x, z)| ring(x, z))
        .map(|(x, z)| ([x, 0, z], Block::OAK_FENCE))
        .collect();
    let pillar: Vec<_> = (0..5).map(|y| ([0, y, 0], Block::STONE)).collect();
    for (name, ground, from, to) in [
        ("near", world(&[]), 0, [6, 0, 0]),
        ("from a pen", world(&pen), 0, [8, 0, 0]),
        ("from a pillar", world(&pillar), 5, [6, 0, 0]),
        ("out of reach among posts", posts(), 0, [8, 12, 8]),
    ] {
        let started = std::time::Instant::now();
        let mut looked = 0;
        for _ in 0..1000 {
            looked += find(
                &ground,
                &mut collider,
                -64,
                [0.45, 1.4],
                [0, from, 0],
                to,
                gait(16.0),
            )
            .1;
        }
        let took = started.elapsed();
        println!(
            "{name}: {took:?} for 1000 searches of {} nodes",
            looked / 1000
        );
    }
}

/// A block at the height of the head alone closes the way as one at the feet does.
#[test]
fn what_is_at_the_height_of_the_head_is_gone_around() {
    let beam: Vec<_> = (-2..=2).map(|z| ([3, 1, z], Block::STONE)).collect();
    let found = way(&world(&beam), [6, 0, 0]);
    assert!(reaches(&found, [6, 0, 0]), "{found:?}");
    assert!(
        !found.iter().any(|at| at[0] == 3 && at[2].abs() <= 2),
        "{found:?}"
    );
}

/// A floor with posts every two blocks: there are more cells around than one search may look at.
fn posts() -> World {
    let mut ground = World::default();
    for x in -20..=20 {
        for z in -20..=20 {
            ground.0.insert([x, -1, z], Block::STONE.default_state());
            if x % 2 == 0 && z % 2 == 0 && (x, z) != (0, 0) {
                ground.0.insert([x, 0, z], Block::STONE.default_state());
                ground.0.insert([x, 1, z], Block::STONE.default_state());
            }
        }
    }
    ground
}

/// Sixteen nodes for each block of follow range.
#[test]
fn one_search_looks_at_sixteen_nodes_a_block_of_follow_range_at_most() {
    let mut collider = Collider::default();
    let size = [0.45, 1.4];
    for (range, most) in [(16.0, 256), (35.0, 560), (10.0, 256)] {
        let to = [8, 12, 8];
        let (_, looked) = find(
            &posts(),
            &mut collider,
            -64,
            size,
            [0, 0, 0],
            to,
            gait(range),
        );
        assert_eq!(looked, most, "{range}");
    }
}

/// The way is as long as the follow range lets it be, and 16 blocks at least.
#[test]
fn a_way_is_as_long_as_the_follow_range() {
    let mut collider = Collider::default();
    let size = [0.45, 1.4];
    let open = world(&[]);
    let mut end = |range| {
        let (way, _) = find(
            &open,
            &mut collider,
            -64,
            size,
            [0, 0, 0],
            [30, 0, 0],
            gait(range),
        );
        way.last().map_or(0, |at| at[0])
    };
    assert_eq!(end(16.0), 15);
    assert_eq!(end(12.0), 15);
    assert!(end(35.0) >= 18);
}

/// The open cell over a block which is not for standing on as others are.
#[test]
fn what_is_below_tells_what_the_open_cell_over_it_is() {
    let cases = [
        (Block::POWDER_SNOW, Kind::Passable),
        (Block::OAK_TRAPDOOR, Kind::Passable),
        (Block::CACTUS, Kind::Damaging),
        (Block::WATER, Kind::Open),
    ];
    for (block, kind) in cases {
        let one = world(&[([0, 0, 0], block)]);
        assert_eq!(kind_at(&one, [0, 1, 0]), kind, "{block:?}");
    }
}

/// Farmland is a sixteenth short of a block: a cow on it starts in the cell over it.
#[test]
fn a_start_on_farmland_is_over_it() {
    let ground = world(&[([0, 0, 0], Block::FARMLAND)]);
    let at = [0.5, 0.9375, 0.5];
    assert_eq!(start(&ground, -64, [0.45, 1.4], at, true, false), [0, 1, 0]);
}

/// A walker drops as far as it dares: three blocks without a reason.
#[test]
fn a_way_drops_no_further_than_the_walker_dares() {
    let ledge: Vec<_> = (-8..=2)
        .flat_map(|x| (-8..=8).map(move |z| ([x, 4, z], Block::STONE)))
        .collect();
    let down = |drop: i32| {
        let mut collider = Collider::default();
        let gait = Gait { drop, ..gait(16.0) };
        let size = [0.3, 1.95];
        let (found, _) = find(
            &world(&ledge),
            &mut collider,
            -64,
            size,
            [0, 5, 0],
            [6, 0, 0],
            gait,
        );
        found.iter().any(|at| at[1] == 0)
    };
    assert!(!down(3));
    assert!(!down(4));
    assert!(down(5));
}

/// One which swims stays on top of the water, the others go along the bottom.
#[test]
fn only_one_which_does_not_swim_goes_down_into_the_water() {
    let pool: Vec<_> = (2..=4)
        .flat_map(|x| (-8..=8).map(move |z| (x, z)))
        .flat_map(|(x, z)| {
            let water = (-3..0).map(move |y| ([x, y, z], Block::WATER));
            water.chain([([x, -4, z], Block::STONE)])
        })
        .collect();
    let lowest = |floats: bool| {
        let mut collider = Collider::default();
        let gait = Gait {
            floats,
            ..gait(16.0)
        };
        let size = [0.3, 1.95];
        let (found, _) = find(
            &world(&pool),
            &mut collider,
            -64,
            size,
            [0, 0, 0],
            [6, 0, 0],
            gait,
        );
        found.iter().map(|at| at[1]).min()
    };
    assert_eq!(lowest(true), Some(-1));
    assert_eq!(lowest(false), Some(-3));
}

/// In water, one which does not swim starts its way at its feet and follows it there.
#[test]
fn a_zombie_starts_and_follows_its_way_under_water() {
    let pool: Vec<_> = (-1..=8)
        .flat_map(|x| (-8..=8).map(move |z| (x, z)))
        .flat_map(|(x, z)| {
            let water = (-3..0).map(move |y| ([x, y, z], Block::WATER));
            water.chain([([x, -4, z], Block::STONE)])
        })
        .collect();
    let pool = world(&pool);
    let seen = Seen {
        world: &pool,
        players: &[],
        others: &[],
        kin: &[],
        fluids: (3.0, 0.0),
        min_y: -64,
    };
    let mut zombie = Mob::new(&ZOMBIE, 1, 2, [0.5, -3.0, 0.5]);
    zombie.on_ground = true;
    let mut collider = Collider::default();
    assert!(zombie.walk_to(&seen, &mut collider, [6.5, -3.0, 0.5], 1.0));
    let way = zombie.walk.way.clone();
    assert!(way.len() > 3 && way.iter().all(|at| at[1] == -3), "{way:?}");
    for (node, &[x, y, z]) in way.iter().enumerate() {
        zombie.position = [x, y, z].map(f64::from);
        zombie.position[0] += 0.5;
        zombie.position[2] += 0.5;
        zombie.navigate(&seen);
        assert!(zombie.walk.next > node, "stuck at {node}: {way:?}");
    }
}

/// The way of a villager, which opens doors.
fn way_through(world: &World, from: [i32; 3], to: [i32; 3], doors: bool) -> Vec<[i32; 3]> {
    let mut collider = Collider::default();
    let gait = Gait {
        doors,
        ..gait(16.0)
    };
    find(world, &mut collider, -64, [0.3, 1.95], from, to, gait).0
}

#[test]
fn no_way_goes_through_the_upper_half_of_a_door_under_a_wall() {
    // The ground is a block higher than the foot of the door on both sides.
    let mut blocks = line(3, 4, Block::STONE, 8);
    blocks.retain(|&([_, y, z], _)| z != 0 || y >= 2);
    for x in [-1, 0, 1, 2, 4, 5, 6] {
        blocks.extend((-8..=8).map(|z| ([x, 0, z], Block::STONE)));
    }
    let mut world = world(&blocks);
    let door = Block::OAK_DOOR.default_state();
    let upper = door.set(properties::HALF, properties::Half::Upper).unwrap();
    world.0.insert([3, 0, 0], door);
    world.0.insert([3, 1, 0], upper);
    let found = way_through(&world, [0, 1, 0], [5, 1, 0], true);
    assert!(found.iter().all(|&[x, ..]| x < 3), "{found:?}");
}

#[test]
fn a_corner_is_cut_by_an_open_door_and_not_by_a_shut_one() {
    let mut world = world(&[([1, 0, 0], Block::OAK_DOOR)]);
    let straight = way_through(&world, [0, 0, 0], [3, 0, 3], true);
    assert_ne!(straight[1], [1, 0, 1], "{straight:?}");
    let door = Block::OAK_DOOR.default_state();
    let open = door.set(properties::OPEN, true).unwrap();
    world.0.insert([1, 0, 0], open);
    let found = way_through(&world, [0, 0, 0], [3, 0, 3], true);
    assert_eq!(found[1], [1, 0, 1], "{found:?}");
    assert_eq!(found, way_through(&world, [0, 0, 0], [3, 0, 3], false));
}

/// The way of one which swims up starts at the top of the water, that of another one where
/// it is.
#[test]
fn only_one_which_swims_up_is_followed_from_the_surface() {
    let pool = world(&[([0, 0, 0], Block::WATER), ([0, 1, 0], Block::WATER)]);
    let at = [0.5, 0.2, 0.5];
    let cow = Mob::new(&crate::mob::COW, 1, 2, at);
    assert_eq!(cow.surface(&pool, 0.8), [0.5, 2.0, 0.5]);
    let zombie = Mob::new(&ZOMBIE, 2, 3, at);
    assert_eq!(zombie.surface(&pool, 0.8), [0.5, 0.0, 0.5]);
}
