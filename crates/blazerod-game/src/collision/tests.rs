//! The readable cases, then vectors produced by the real vanilla classes outside the repository
//! (`vectors.txt`, one resolution per line).

use std::collections::HashMap;

use blazerod_data::{Block, BlockState};

use super::*;

#[derive(Default)]
struct World {
    blocks: HashMap<[i32; 3], BlockState>,
    missing: Option<[i32; 2]>,
}

impl BlockView for World {
    fn block_state(&self, x: i32, y: i32, z: i32) -> Option<BlockState> {
        if self.missing == Some([x >> 4, z >> 4]) {
            return None;
        }
        let air = Block::AIR.default_state();
        Some(self.blocks.get(&[x, y, z]).copied().unwrap_or(air))
    }
}

fn floor(extra: &[([i32; 3], Block)]) -> World {
    let mut world = World::default();
    for x in -3..=3 {
        for z in -3..=3 {
            world
                .blocks
                .insert([x, -1, z], Block::STONE.default_state());
        }
    }
    for &(at, block) in extra {
        world.blocks.insert(at, block.default_state());
    }
    world
}

const FEET: [f64; 3] = [0.5, 0.0, 0.5];

fn walk(world: &World, wanted: [f64; 3], on_ground: bool) -> Outcome {
    let mover = Mover::default();
    let bounds = Bounds::player(FEET, 1.8);
    Collider::default().movement(world, mover, bounds, wanted, on_ground, 0.6)
}

#[test]
fn a_slab_is_climbed_from_the_ground_and_a_full_block_stops() {
    let slab = floor(&[([1, 0, 0], Block::STONE_SLAB)]);
    let climbed = walk(&slab, [0.5, -0.0784, 0.0], true);
    assert_eq!(climbed.movement, [0.5, 0.5, 0.0]);
    assert!(!climbed.horizontal_collision && climbed.vertical_collision);
    // In the air with nothing underneath, no step up.
    let flying = walk(&slab, [0.5, 0.0, 0.0], false);
    assert!(flying.horizontal_collision && flying.movement[1] == 0.0);

    let wall = floor(&[([1, 0, 0], Block::STONE)]);
    let stopped = walk(&wall, [0.5, -0.0784, 0.1], true);
    assert!(stopped.horizontal_collision && stopped.collision_below);
    assert_eq!(stopped.movement[1..], [0.0, 0.1]);
}

#[test]
fn a_missing_chunk_holds_nothing_back() {
    let mut world = floor(&[]);
    world.missing = Some([0, 0]);
    let fallen = walk(&world, [0.0, -3.0, 0.0], false);
    assert_eq!(fallen.movement, [0.0, -3.0, 0.0]);
    assert!(!fallen.vertical_collision);
}

#[test]
fn an_endless_movement_goes_nowhere() {
    let world = floor(&[]);
    for wanted in [f64::INFINITY, f64::NEG_INFINITY, f64::NAN, 1.0e9] {
        let outcome = walk(&world, [wanted, -1.0, 0.0], true);
        assert_eq!(outcome.movement, [0.0; 3]);
    }
}

#[test]
fn touching_is_not_entering() {
    let world = floor(&[([1, 0, 0], Block::STONE)]);
    let mut collider = Collider::default();
    let mover = Mover::default();
    let free = Bounds::player(FEET, 1.8);
    assert!(!collider.touches(&world, mover, free));
    let inside = free.moved([0.4, 0.0, 0.0]);
    assert!(collider.touches(&world, mover, inside));
    assert!(collider.touches_new(&world, free, inside));
    // Already inside: nothing new.
    assert!(!collider.touches_new(&world, inside, inside));
}

/// A line of `vectors.txt`; the `f64` are their bits.
fn check(line: &str) -> Result<(), String> {
    let mut fields = line.split(' ');
    let mut next = || fields.next().ok_or("short line");
    let double = |text: &str| u64::from_str_radix(text, 16).map(f64::from_bits);
    let mut triple = || -> Result<[f64; 3], String> {
        let mut out = [0.0; 3];
        for value in &mut out {
            *value = double(next()?).map_err(|e| e.to_string())?;
        }
        Ok(out)
    };
    let position = triple()?;
    let height = f32::from_bits(next()?.parse().map_err(|_| "height")?);
    let sneaking = next()? == "1";
    let fall_distance = double(next()?).map_err(|e| e.to_string())?;
    let on_ground = next()? == "1";
    let mut triple = || -> Result<[f64; 3], String> {
        let mut out = [0.0; 3];
        for value in &mut out {
            *value = double(next()?).map_err(|e| e.to_string())?;
        }
        Ok(out)
    };
    let (wanted, expected) = (triple()?, triple()?);
    let flags = next()?;
    let mut world = World::default();
    if let Some((x, z)) = next()?.split_once(',') {
        let number = |t: &str| t.parse().map_err(|_| "chunk");
        world.missing = Some([number(x)?, number(z)?]);
    }
    let mut step = 0.6;
    for block in fields {
        // `s` followed by the bits of an `f32`: a step height other than a player's.
        if let Some(bits) = block.strip_prefix('s') {
            step = f32::from_bits(bits.parse().map_err(|_| "step")?);
            continue;
        }
        let mut parts = block.split(',').map(str::parse::<i32>);
        let mut part = || parts.next().and_then(Result::ok).ok_or("block");
        let at = [part()?, part()?, part()?];
        let state = u16::try_from(part()?).ok().and_then(BlockState::from_id);
        world.blocks.insert(at, state.ok_or("state")?);
    }

    let mover = Mover {
        bottom: position[1],
        sneaking,
        fall_distance,
        snowshoes: false,
    };
    let bounds = Bounds::player(position, height);
    let mut collider = Collider::default();
    let got = collider.movement(&world, mover, bounds, wanted, on_ground, step);
    // `newAABB`: the box moved by the target minus the position.
    let target = [0, 1, 2].map(|a| position[a] + wanted[a] - position[a]);
    let found = [
        got.horizontal_collision,
        got.vertical_collision,
        got.collision_below,
        got.applies,
        collider.touches(&world, mover, bounds),
        collider.touches_new(&world, bounds, bounds.moved(target)),
    ];
    let found: String = found.iter().map(|&f| if f { '1' } else { '0' }).collect();
    if got.movement.map(f64::to_bits) != expected.map(f64::to_bits) || found != flags {
        return Err(format!(
            "{:?} {found} instead of {expected:?} {flags}",
            got.movement
        ));
    }
    Ok(())
}

#[test]
fn the_vectors_of_vanilla_match_to_the_bit() {
    let lines = include_str!("vectors.txt").lines();
    let failures: Vec<String> = lines
        .enumerate()
        .filter_map(|(n, line)| check(line).err().map(|e| format!("{}: {e}", n + 1)))
        .collect();
    assert!(
        failures.is_empty(),
        "{} failures, including {:#?}",
        failures.len(),
        &failures[..failures.len().min(8)]
    );
}

/// Reading on demand yields, to the bit, what the full list yields, on randomly drawn worlds and
/// movements.
#[test]
fn a_move_read_on_demand_is_the_move_of_the_whole_list() {
    let mut seed = 0x9E37_79B9_7F4A_7C15_u64;
    let mut rand = move |n: u64| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed % n
    };
    let blocks = [
        Block::STONE,
        Block::STONE_SLAB,
        Block::OAK_STAIRS,
        Block::OAK_FENCE,
        Block::BAMBOO,
        Block::SNOW,
        Block::SCAFFOLDING,
        Block::PISTON_HEAD,
    ];
    let all: Vec<_> = (0..=u16::MAX).map_while(BlockState::from_id).collect();
    let states = blocks.map(|block| {
        let of = all.iter().filter(|state| state.block() == block);
        of.copied().collect::<Vec<_>>()
    });
    let mut whole = Collider {
        direct: u64::MAX,
        ..Collider::default()
    };
    let mut lazy = Collider {
        direct: 0,
        ..Collider::default()
    };
    for _ in 0..60 {
        let mut world = World::default();
        for _ in 0..[4, 40, 600][rand(3) as usize] {
            let at = [0; 3].map(|_| rand(16) as i32 - 8);
            let of = &states[rand(states.len() as u64) as usize];
            let state = of[rand(of.len() as u64) as usize];
            world.blocks.insert(at, state);
        }
        for _ in 0..40 {
            // Right at the planes, or a hair away from them.
            let feet = [0; 3].map(|_| {
                let off = [0.0, 0.5, 0.3_f32 as f64, -(0.3_f32 as f64), 1.0e-9];
                rand(16) as f64 - 8.0 + off[rand(5) as usize]
            });
            let wanted = [0; 3].map(|_| {
                let values = [
                    0.0, -0.0, 1.0e-9, -1.0e-8, -0.0784, 0.5, -1.0, 3.0, -7.0, 20.0,
                ];
                values[rand(values.len() as u64) as usize]
            });
            let mover = Mover {
                bottom: feet[1],
                sneaking: rand(2) == 0,
                fall_distance: 0.0,
                snowshoes: false,
            };
            let bounds = Bounds::player(feet, 1.8);
            let on_ground = rand(2) == 0;
            let [a, b] = [&mut whole, &mut lazy].map(|collider| {
                let out = collider.movement(&world, mover, bounds, wanted, on_ground, 0.6);
                let flags = (
                    out.horizontal_collision,
                    out.vertical_collision,
                    out.applies,
                );
                let touches = collider.touches(&world, mover, bounds);
                (
                    out.movement.map(f64::to_bits),
                    flags,
                    out.collision_below,
                    touches,
                )
            });
            assert_eq!(a, b, "{feet:?} {wanted:?} {on_ground}");
        }
    }
}

/// What [`Lazy`] assumes about shapes, like the margin of the full list: none extends more than one
/// cell out of its cell.
#[test]
fn no_shape_reaches_further_than_the_lazy_reading_looks() {
    for state in (0..=u16::MAX).map_while(BlockState::from_id) {
        for shape in state.collision_shape() {
            assert!(shape.iter().all(|c| (-0.5..=1.5).contains(c)));
        }
    }
}

/// Only a moving piston is asked for its shape: whoever is near none pays nothing for them.
#[test]
fn nothing_is_asked_of_pistons_where_none_is_moving() {
    struct Counted(World, std::cell::Cell<u32>);
    impl BlockView for Counted {
        fn block_state(&self, x: i32, y: i32, z: i32) -> Option<BlockState> {
            self.0.block_state(x, y, z)
        }

        fn moves_blocks(&self) -> bool {
            true
        }

        #[allow(private_interfaces)]
        fn moving_shapes(&self, _: [i32; 3]) -> Parts {
            self.1.set(self.1.get() + 1);
            [None; 2]
        }
    }
    let ask = |block: Block| {
        let view = Counted(floor(&[([1, 0, 0], block)]), 0.into());
        let bounds = Bounds::player(FEET, 1.8);
        let wanted = [1.0, -0.1, 0.0];
        Collider::default().movement(&view, Mover::default(), bounds, wanted, true, 0.6);
        view.1.get()
    };
    assert_eq!(ask(Block::STONE), 0);
    assert!(ask(Block::MOVING_PISTON) > 0);
}
