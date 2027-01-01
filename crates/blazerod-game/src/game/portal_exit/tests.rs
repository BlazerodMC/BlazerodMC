use blazerod_data::{Block, BlockState};
use blazerod_world::ChunkPos;
use blazerod_world::poi::PoiRecord;
use blazerod_world::save::GameType;

use super::{PortalEntry, PortalExit, Wanted, rectangle, spiral, under};
use crate::block::cases;
use crate::block::portal::portal;
use crate::collision::BlockView;
use crate::game::Game;
use crate::game::movement::tests::{FLOOR, world};
use crate::world_change::{UPDATE_ALL, UPDATE_CLIENTS, UPDATE_KNOWN_SHAPE, UPDATE_SKIP_ON_PLACE};

const Y: i32 = FLOOR as i32;

/// A player who came from the middle of the bottom of a portal along x.
const ENTRY: PortalEntry = PortalEntry {
    axis_x: true,
    offset: [0.5, 0.0, 0.0],
    size: [0.6, 1.8],
    may_make: true,
};

fn flat() -> Game {
    // No spawn protection nor player in the way of what is asked.
    world(GameType::Creative, &[]).0
}

fn state(game: &Game, [x, y, z]: [i32; 3]) -> BlockState {
    game.chunks.block_state(x, y, z).unwrap()
}

fn exit(game: &mut Game, target: [i32; 3], entry: &PortalEntry) -> PortalExit {
    game.portal_exit(target, true, entry, &[])
        .expect("loaded")
        .expect("room")
}

/// The portal cells and the obsidian within four blocks of `at`.
fn counted(game: &Game, [x, y, z]: [i32; 3]) -> (usize, usize) {
    let mut found = (0, 0);
    for dx in -4..=4 {
        for dy in -4..=5 {
            for dz in -4..=4 {
                let block = state(game, [x + dx, y + dy, z + dz]).block();
                found.0 += usize::from(block == Block::NETHER_PORTAL);
                found.1 += usize::from(block == Block::OBSIDIAN);
            }
        }
    }
    found
}

#[test]
fn the_spiral_goes_ring_after_ring_from_the_middle() {
    let first: Vec<_> = spiral(16).take(9).collect();
    assert_eq!(
        first,
        [
            [0, 0],
            [1, 0],
            [1, 1],
            [0, 1],
            [-1, 1],
            [-1, 0],
            [-1, -1],
            [0, -1],
            [1, -1]
        ]
    );
    // It fills the square, and no more.
    assert_eq!(spiral(16).count(), 33 * 33);
}

#[test]
fn the_largest_rectangle_is_the_first_of_the_largest() {
    assert_eq!(under(&[3, 3, 0, 2, 2, 2]), (0, 2, 3));
    assert_eq!(under(&[1, 4, 4, 1]), (1, 3, 4));
    // A portal of 4 by 5, asked from one of its cells.
    let inside = |[x, y, z]: [i32; 3]| (0..4).contains(&x) && (0..5).contains(&y) && z == 0;
    let found = rectangle(inside, [2, 3, 0], true);
    assert_eq!((found.corner, found.width, found.height), ([0, 0, 0], 4, 5));
}

#[test]
fn without_a_portal_one_is_made_on_the_nearest_ground_and_found_again() {
    let mut game = flat();
    let made = exit(&mut game, [3, Y, 3], &ENTRY);
    // Two by three of portal in a frame of obsidian, whose bottom is the ground.
    assert_eq!(counted(&game, [3, Y, 3]), (6, 14));
    assert_eq!(state(&game, [3, Y, 3]), portal(true));
    assert_eq!(state(&game, [3, Y - 1, 3]).block(), Block::OBSIDIAN);
    assert_eq!(made.position, [4.0, f64::from(Y), 3.5]);
    assert_eq!(made.turn, 0.0);
    let again = exit(&mut game, [5, Y + 20, 5], &ENTRY);
    assert_eq!(again, made);
    assert_eq!(counted(&game, [3, Y, 3]), (6, 14));
    // Entered along z, who comes out is turned.
    let turned = exit(
        &mut game,
        [3, Y, 3],
        &PortalEntry {
            axis_x: false,
            ..ENTRY
        },
    );
    assert_eq!(turned.turn, 90.0);
}

#[test]
fn one_who_watches_has_none_made() {
    let mut game = flat();
    let watching = PortalEntry {
        may_make: false,
        ..ENTRY
    };
    assert_eq!(game.portal_exit([3, Y, 3], true, &watching, &[]), Ok(None));
    assert_eq!(counted(&game, [3, Y, 3]), (0, 0));
}

#[test]
fn with_no_ground_it_is_made_in_the_air_on_a_platform() {
    let mut game = flat();
    // Nothing to stand a frame on: the floor is water all round.
    let water = Block::WATER.default_state();
    for x in -20..=20 {
        for z in -20..=20 {
            game.chunks.change_block([x, Y - 1, z], water, UPDATE_ALL);
        }
    }
    let made = exit(&mut game, [2, Y, 2], &ENTRY);
    // No lower than 70, and with obsidian under a body on both sides of the frame.
    assert_eq!(made.position[1], 70.0);
    for side in [1, 3] {
        assert_eq!(
            state(&game, [2, 69, side]).block(),
            Block::OBSIDIAN,
            "{side}"
        );
    }
    assert_eq!(counted(&game, [2, 70, 2]).0, 6);
}

#[test]
fn the_chunks_it_needs_are_asked_for() {
    let mut game = flat();
    let Err(Wanted(chunks)) = game.portal_exit([4000, Y, 0], true, &ENTRY, &[]) else {
        panic!("answered without its chunks");
    };
    assert!(chunks.contains(&ChunkPos { x: 250, z: 0 }));
    assert!(chunks.len() <= 16, "{chunks:?}");
}

#[test]
fn who_would_stand_in_a_block_is_put_clear_of_it() {
    let mut game = flat();
    let made = exit(&mut game, [3, Y, 3], &ENTRY);
    // At the back of the portal, a wall where one comes out.
    let behind = PortalEntry {
        offset: [0.0, 0.0, 0.4],
        ..ENTRY
    };
    let free = exit(&mut game, [3, Y, 3], &behind);
    assert!((free.position[2] - made.position[2] - 0.4).abs() < 1.0e-9);
    let stone = Block::STONE.default_state();
    for x in 2..=5 {
        for y in 0..3 {
            game.chunks.change_block([x, Y + y, 4], stone, UPDATE_ALL);
        }
    }
    let clear = exit(&mut game, [3, Y, 3], &behind);
    assert!(clear.position[2] <= 3.7 + 1.0e-5, "{clear:?}");
    assert_eq!(clear.position[1], free.position[1]);
}

/// The generator of the terrains, the same in the Java program which pins the answers.
struct Rolls(u64);

impl Rolls {
    fn next(&mut self, bound: u64) -> i32 {
        self.0 = self
            .0
            .wrapping_mul(0x5851_F42D_4C95_7F2D)
            .wrapping_add(0x1405_7B7E_F767_814F);
        ((self.0 >> 33) % bound) as i32
    }
}

fn kind(at: i32) -> BlockState {
    match at {
        0 => Block::STONE,
        1 => Block::WATER,
        2 => Block::STRUCTURE_VOID,
        3 => Block::OAK_SLAB,
        4 => Block::COBWEB,
        5 => Block::OAK_FENCE,
        6 => Block::LAVA,
        _ => Block::AIR,
    }
    .default_state()
}

/// Where a portal is made in the terrain of `seed`, and what then stands around it: a floor of
/// holes, water and gaps, loose blocks over it, floors at other heights, no ground at all for
/// one seed in five and the Nether's ceiling for another.
fn made_in(seed: u64) -> String {
    let mut game = flat();
    let put = |game: &mut Game, pos, state| {
        let flags = UPDATE_CLIENTS | UPDATE_KNOWN_SHAPE | UPDATE_SKIP_ON_PLACE;
        game.chunks.change_block(pos, state, flags);
    };
    let mut rolls = Rolls(seed);
    let shape = (seed % 5) as i32;
    if shape == 4 {
        game.dimension = 1;
    }
    let (ox, oz, oy) = (rolls.next(9) - 4, rolls.next(9) - 4, -60 + rolls.next(20));
    for x in -22..=22 {
        for z in -22..=22 {
            let roll = rolls.next(100);
            let ground = match roll {
                _ if shape == 3 => 1,
                ..70 => 0,
                70..80 => 1,
                80..90 => 7,
                _ => 2,
            };
            if ground != 0 {
                put(&mut game, [ox + x, -61, oz + z], kind(ground));
            }
            let extra = match shape {
                0 => 0,
                shape => rolls.next(shape as u64),
            };
            for _ in 0..extra {
                let y = -60 + rolls.next(9);
                let state = kind(rolls.next(8));
                put(&mut game, [ox + x, y, oz + z], state);
            }
        }
    }
    for _ in 0..if shape == 3 { 0 } else { 5 } {
        let (px, pz) = (rolls.next(33) - 16, rolls.next(33) - 16);
        let (py, w, d) = (-58 + rolls.next(30), 1 + rolls.next(7), 1 + rolls.next(7));
        for x in 0..w {
            for z in 0..d {
                put(&mut game, [ox + px + x, py, oz + pz + z], kind(0));
            }
        }
    }
    let along_x = rolls.next(2) == 0;
    let Some(made) = game.make_portal([ox, oy, oz], along_x) else {
        return format!("{seed} none");
    };
    let [px, py, pz] = made.corner;
    let mut around = String::new();
    for x in -2..=3 {
        for y in -2..=4 {
            for z in -2..=3 {
                let found = state(&game, [px + x, py + y, pz + z]);
                around.push(match found.block() {
                    Block::OBSIDIAN => 'o',
                    Block::NETHER_PORTAL => 'p',
                    _ if found.air() => '.',
                    _ => '#',
                });
            }
        }
    }
    format!("{seed} {px} {py} {pz} {around}")
}

/// The digests are those of `PortalForcer.createPortal` over the same terrains.
#[test]
fn a_portal_is_made_where_vanilla_makes_it() {
    let lines: Vec<String> = (0..200).map(made_in).collect();
    cases::check(
        "portal-made",
        &lines,
        20,
        &[
            0x63d0_810c_a83d_45a2,
            0xdddb_4574_fe64_6fba,
            0x2b77_1e79_138c_ecfc,
            0xa9c9_1bbe_c127_a51f,
            0x3c59_03cd_4e3c_8b88,
            0x1d11_dfe2_cde2_11ba,
            0xa6f2_be98_bb76_732c,
            0x0abc_5a25_9446_de14,
            0xad14_8355_6533_0db1,
            0xba1a_a7cd_ab93_04b3,
        ],
    );
}

/// A portal block by itself, which its record makes a portal of, and that record.
fn lone(game: &mut Game, [x, y, z]: [i32; 3]) -> ([i32; 3], PoiRecord) {
    game.run_console(&format!("setblock {x} {y} {z} nether_portal[axis=x]"), true);
    let record = game.chunks.point_at([x, y, z]).expect("a record");
    ([x, y, z], record)
}

const FROM: [i32; 3] = [0, Y + 2, 0];

#[test]
fn the_nearest_portal_is_taken_and_the_lowest_of_those_as_near() {
    let mut game = flat();
    lone(&mut game, [9, Y + 2, 0]);
    lone(&mut game, [5, Y + 2, 0]);
    lone(&mut game, [-7, Y + 2, 0]);
    let found = game.closest_portal(FROM, true, &[]);
    assert_eq!(found, Ok(Some([5, Y + 2, 0])));
    // Four up and four down are as near.
    lone(&mut game, [0, Y + 6, 0]);
    lone(&mut game, [0, Y - 2, 0]);
    assert_eq!(
        game.closest_portal(FROM, true, &[]),
        Ok(Some([0, Y - 2, 0]))
    );
}

#[test]
fn it_is_looked_for_sixteen_blocks_off_in_the_nether_and_a_hundred_and_twenty_eight_outside() {
    let mut game = flat();
    let (at, _) = lone(&mut game, [17, Y + 2, -16]);
    assert_eq!(game.closest_portal(FROM, true, &[]), Ok(None));
    assert_eq!(game.closest_portal(FROM, false, &[]), Ok(Some(at)));
    let (at, record) = lone(&mut game, [-16, Y + 2, 16]);
    assert_eq!(game.closest_portal(FROM, true, &[]), Ok(Some(at)));
    // Further than anything loaded: by its record alone.
    let mut game = flat();
    for (x, known) in [(128, true), (129, false)] {
        let stored = [([x, Y, 0], record)];
        let found = game.closest_portal(FROM, false, &stored);
        assert_eq!(found.is_err(), known, "{x}");
        assert_eq!(game.closest_portal(FROM, true, &stored), Ok(None), "{x}");
    }
}

#[test]
fn a_recorded_portal_of_an_unloaded_chunk_is_asked_for_and_none_is_made_beside_it() {
    let mut game = flat();
    let (_, record) = lone(&mut game, [0, Y + 2, 40]);
    let stored = [([100, Y, 0], record)];
    let mut alone = flat();
    let Err(Wanted(chunks)) = alone.portal_exit(FROM, false, &ENTRY, &stored) else {
        panic!("answered without the chunk of the record");
    };
    assert!(chunks.contains(&ChunkPos { x: 6, z: 0 }), "{chunks:?}");
    assert_eq!(counted(&alone, [0, Y, 0]), (0, 0));
}

#[test]
fn a_record_whose_portal_is_gone_and_one_past_the_border_are_passed_over() {
    let mut game = flat();
    let (_, record) = lone(&mut game, [12, Y + 2, 0]);
    // Nearer, and no portal there.
    let stored = [([2, Y + 2, 0], record)];
    assert_eq!(
        game.closest_portal(FROM, true, &stored),
        Ok(Some([12, Y + 2, 0]))
    );
    game.run_console("worldborder set 20", true);
    assert_eq!(game.closest_portal(FROM, true, &[]), Ok(None));
}
