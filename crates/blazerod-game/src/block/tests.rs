//! The vectors of `vectors.txt` come from vanilla 26.4.1 `BlockItem.place`, called on an
//! in-memory fake world. `BLAZEROD_PLACEMENTS` names another file of the same format.

use std::collections::HashMap;

use blazerod_data::{Block, Item};
use blazerod_worldgen::mth::{cos, sin};
use blazerod_worldgen::random::{LegacyRandom, RandomSource};

use super::bonemeal::{Grown, bonemeal};
use super::*;

const HEIGHTS: RangeInclusive<i32> = -64..=319;

type Written = ([i32; 3], BlockState);

/// The given blocks; air everywhere else.
#[derive(Default)]
struct World(HashMap<[i32; 3], BlockState>);

impl World {
    fn with(blocks: &[([i32; 3], BlockState)]) -> Self {
        Self(blocks.iter().copied().collect())
    }
}

impl BlockView for World {
    fn block_state(&self, x: i32, y: i32, z: i32) -> Option<BlockState> {
        let air = Block::AIR.default_state();
        Some(self.0.get(&[x, y, z]).copied().unwrap_or(air))
    }
}

fn numbers<T: std::str::FromStr>(text: &str) -> Vec<T> {
    let parse = |n: &str| n.parse().ok().expect("number");
    text.split(',').map(parse).collect()
}

fn list(text: &str) -> impl Iterator<Item = &str> {
    text.split(';').filter(|part| *part != "-")
}

fn cell(text: &str) -> Written {
    let [x, y, z, state] = numbers::<i32>(text)[..] else {
        panic!("block: {text}");
    };
    let state = BlockState::from_id(state as u16).expect("state");
    ([x, y, z], state)
}

fn direction(rank: &str) -> Direction {
    let all = [
        Direction::Down,
        Direction::Up,
        Direction::North,
        Direction::South,
        Direction::West,
        Direction::East,
    ];
    all[rank.parse::<usize>().expect("face")]
}

/// Replays a case: what vanilla wrote, and what we say about it.
fn replay(line: &str) -> (Option<Vec<Written>>, Result<Placed, Refusal>) {
    let fields: Vec<&str> = line.split(' ').collect();
    let [
        item,
        clicked,
        face,
        cursor,
        angles,
        blocks,
        entities,
        result,
    ] = fields[..]
    else {
        panic!("case: {line}");
    };
    let entities: Vec<Bounds> = list(entities)
        .map(|entity| {
            let c = numbers::<f64>(entity);
            Bounds {
                min: [c[0], c[1], c[2]],
                max: [c[3], c[4], c[5]],
            }
        })
        .collect();
    let angles = numbers::<f32>(angles);
    let used = Use {
        item: Item::from_id(item.parse().expect("item")).expect("item"),
        clicked: numbers(clicked).try_into().expect("case"),
        face: direction(face),
        cursor: numbers(cursor).try_into().expect("point"),
        sneaking: false,
        yaw: angles[0],
        pitch: angles[1],
        heights: HEIGHTS,
        entities: &entities,
    };
    let world = World(list(blocks).map(cell).collect());
    let vanilla = (result != "-").then(|| list(result).map(cell).collect());
    (vanilla, place(&world, &used))
}

#[test]
fn placements_match_vanilla() {
    let other = std::env::var("BLAZEROD_PLACEMENTS").ok();
    let other = other.map(|path| std::fs::read_to_string(path).expect("vectors"));
    let lines = other.as_deref().unwrap_or(include_str!("vectors.txt"));
    let (mut cases, mut unsupported, mut differences) = (0, 0, Vec::new());
    for line in lines.lines().filter(|line| !line.starts_with('#')) {
        cases += 1;
        let same = match replay(line) {
            (_, Err(Refusal::Unsupported)) => {
                unsupported += 1;
                true
            }
            (None, ours) => ours == Err(Refusal::Denied),
            (Some(mut written), Ok(ours)) => {
                let [x, y, z] = ours.pos;
                let above = ours.above.map(|state| ([x, y + 1, z], state));
                written.sort();
                written
                    == [Some((ours.pos, ours.state)), above]
                        .into_iter()
                        .flatten()
                        .collect::<Vec<_>>()
            }
            (Some(_), Err(_)) => false,
        };
        if !same {
            differences.push((line, replay(line).1));
        }
    }
    println!(
        "{cases} cases, {unsupported} refused for lack of a rule, {} differences",
        differences.len()
    );
    let first: Vec<_> = differences.iter().take(5).collect();
    assert!(
        differences.is_empty(),
        "{} differences: {first:#?}",
        differences.len()
    );
    // The only refusals for lack of a rule are the placements near a signal source. Their
    // number is exact on the file of the repository, so that a rule that starts refusing shows.
    let expected = if other.is_some() {
        unsupported * 50 < cases
    } else {
        unsupported == 11
    };
    assert!(cases > 1000 && expected, "{unsupported}/{cases}");
}

fn item(name: &str) -> Item {
    Item::from_name(name).expect("item")
}

fn block(name: &str) -> BlockState {
    Block::from_name(name).expect("block").default_state()
}

/// `name` on top of the block at (0, 63, 0), stone unless `world` says otherwise.
fn put(world: &World, name: &str) -> Result<Placed, Refusal> {
    let used = Use {
        item: item(name),
        clicked: [0, 63, 0],
        face: Direction::Up,
        cursor: [0.5, 1.0, 0.5],
        sneaking: false,
        yaw: 0.0,
        pitch: 30.0,
        heights: HEIGHTS,
        entities: &[],
    };
    place(world, &used)
}

fn floor() -> World {
    World::with(&[([0, 63, 0], block("minecraft:stone"))])
}

#[test]
fn a_family_not_done_is_refused_and_never_placed_by_default() {
    for name in [
        "minecraft:copper_chest",
        "minecraft:command_block",
        "minecraft:oak_sign",
        "minecraft:lily_pad",
    ] {
        assert_eq!(put(&floor(), name), Err(Refusal::Unsupported), "{name}");
    }
    assert_eq!(put(&floor(), "minecraft:stick"), Err(Refusal::Denied));
    // Its block has an implemented family, but not its item class.
    assert_eq!(
        put(&floor(), "minecraft:test_instance_block"),
        Err(Refusal::Unsupported)
    );
    assert_eq!(
        put(&floor(), "minecraft:structure_block"),
        Err(Refusal::Unsupported)
    );
}

#[test]
fn a_piston_or_a_hopper_next_to_a_signal_source_is_refused() {
    assert!(put(&floor(), "minecraft:piston").is_ok());
    assert!(put(&floor(), "minecraft:hopper").is_ok());
    let mut world = floor();
    world
        .0
        .insert([1, 64, 0], block("minecraft:redstone_block"));
    assert_eq!(put(&world, "minecraft:piston"), Err(Refusal::Unsupported));
    assert_eq!(put(&world, "minecraft:hopper"), Err(Refusal::Unsupported));
    // A block of redstone gives nothing through a conducting block; a source whose signal is
    // not known here may.
    let mut world = floor();
    world.0.insert([1, 64, 0], block("minecraft:stone"));
    let beyond = [2, 64, 0];
    world.0.insert(beyond, block("minecraft:redstone_block"));
    assert!(put(&world, "minecraft:piston").is_ok());
    world.0.insert(beyond, block("minecraft:trapped_chest"));
    assert_eq!(put(&world, "minecraft:piston"), Err(Refusal::Unsupported));
}

#[test]
fn a_lamp_placed_beside_power_is_lit_at_once() {
    let lit = |placed: Result<Placed, Refusal>| {
        let state = placed.expect("placed").state;
        state.get(blazerod_data::properties::LIT)
    };
    assert_eq!(lit(put(&floor(), "minecraft:redstone_lamp")), Some(false));
    let mut world = floor();
    world
        .0
        .insert([1, 64, 0], block("minecraft:redstone_block"));
    assert_eq!(lit(put(&world, "minecraft:redstone_lamp")), Some(true));
}

#[test]
fn dust_is_placed_on_a_full_top_face_or_a_hopper_only() {
    let on = |under: &str| {
        let world = World::with(&[([0, 63, 0], block(under))]);
        put(&world, "minecraft:redstone").map(|placed| placed.pos)
    };
    assert_eq!(on("minecraft:stone"), Ok([0, 64, 0]));
    assert_eq!(on("minecraft:hopper"), Ok([0, 64, 0]));
    assert_eq!(on("minecraft:oak_slab"), Err(Refusal::Denied));
    assert_eq!(on("minecraft:oak_fence"), Err(Refusal::Denied));
}

#[test]
fn a_redstone_torch_is_placed_on_what_holds_a_torch_only() {
    let on = |under: &str| {
        let world = World::with(&[([0, 63, 0], block(under))]);
        let placed = put(&world, "minecraft:redstone_torch");
        placed.map(|placed| placed.state.block())
    };
    assert_eq!(on("minecraft:stone"), Ok(Block::REDSTONE_TORCH));
    assert_eq!(on("minecraft:oak_fence"), Ok(Block::REDSTONE_TORCH));
    assert_eq!(on("minecraft:torch"), Err(Refusal::Denied));
}

/// `Level.setBlock` writes nothing past the last chunk, on x as on z.
#[test]
fn nothing_is_placed_past_the_last_chunk() {
    let last = 2_097_061 * 16 + 15;
    for (x, z, placed) in [
        (last, 0, true),
        (0, -last + 15, true),
        (last + 1, 0, false),
        (0, -last + 14, false),
        (40_000_000, 0, false),
    ] {
        let used = Use {
            item: item("minecraft:stone"),
            clicked: [x, 63, z],
            face: Direction::Up,
            cursor: [0.5, 1.0, 0.5],
            sneaking: false,
            yaw: 0.0,
            pitch: 0.0,
            heights: HEIGHTS,
            entities: &[],
        };
        let world = World::with(&[([x, 63, z], block("minecraft:stone"))]);
        assert_eq!(place(&world, &used).is_ok(), placed, "{x} {z}");
    }
}

#[test]
fn a_chunk_that_is_not_there_refuses() {
    struct Nothing;
    impl BlockView for Nothing {
        fn block_state(&self, _: i32, _: i32, _: i32) -> Option<BlockState> {
            None
        }
    }
    let used = Use {
        item: item("minecraft:stone"),
        clicked: [0, 63, 0],
        face: Direction::Up,
        cursor: [0.5, 1.0, 0.5],
        sneaking: false,
        yaw: 0.0,
        pitch: 0.0,
        heights: HEIGHTS,
        entities: &[],
    };
    assert_eq!(place(&Nothing, &used), Err(Refusal::Denied));
}

/// `halves.txt` comes from vanilla's own `updateShape`, on the same three cells.
#[test]
fn a_pitcher_crop_and_a_small_dripleaf_follow_update_shape_as_vanilla_does() {
    struct Cells(u8, World);
    impl BlockView for Cells {
        fn block_state(&self, x: i32, y: i32, z: i32) -> Option<BlockState> {
            self.1.block_state(x, y, z)
        }
        fn brightness(&self, _: i32, _: i32, _: i32) -> u8 {
            self.0
        }
    }
    let state = |id: u16| BlockState::from_id(id).expect("state");
    let lines = include_str!("halves.txt").lines();
    let mut cases = 0;
    for line in lines.filter(|line| !line.starts_with('#')) {
        let numbers: Vec<u16> = line.split(' ').map(|n| n.parse().unwrap()).collect();
        let [light, block, below, above] = numbers[..4] else {
            panic!("{line}");
        };
        let at = [0, 64, 0];
        let cells = [(at, block), ([0, 63, 0], below), ([0, 65, 0], above)];
        let cells = cells.map(|(pos, id)| (pos, state(id)));
        let world = Cells(light as u8, World::with(&cells));
        for (side, &expected) in numbers[4..].iter().enumerate() {
            let towards = direction(&side.to_string());
            let [x, y, z] = towards.from(at);
            let next = world.block_state(x, y, z).unwrap();
            let got = update::update_shape(&world, HEIGHTS, at, state(block), towards, next);
            assert_eq!(got, state(expected), "{line}: side {side}");
            cases += 1;
        }
    }
    assert!(cases > 3000, "{cases}");
}

/// `planting.txt`: vanilla's `BlockItem.place` of every plant, on an in-memory world.
#[test]
fn plants_are_placed_as_vanilla_places_them() {
    let (mut cases, mut placed, mut differences) = (0, 0, Vec::new());
    let lines = include_str!("planting.txt").lines();
    for line in lines.filter(|line| !line.starts_with('#')) {
        cases += 1;
        let same = match replay(line) {
            (None, ours) => ours == Err(Refusal::Denied),
            (Some(mut written), Ok(ours)) => {
                placed += 1;
                let [x, y, z] = ours.pos;
                let above = ours.above.map(|state| ([x, y + 1, z], state));
                written.sort();
                let both = [Some((ours.pos, ours.state)), above];
                written == both.into_iter().flatten().collect::<Vec<_>>()
            }
            (Some(_), Err(_)) => false,
        };
        if !same {
            differences.push((line, replay(line)));
        }
    }
    let first: Vec<_> = differences.iter().take(5).collect();
    assert!(
        differences.is_empty(),
        "{} differences: {first:#?}",
        differences.len()
    );
    assert!(cases > 900 && placed > 300, "{placed}/{cases}");
}

/// `plants.txt`: vanilla's `canSurvive` and `updateShape` of every plant, over the states of
/// `pool` below it.
#[test]
fn plants_hold_and_break_as_vanilla_says() {
    struct Cells(u8, World);
    impl BlockView for Cells {
        fn block_state(&self, x: i32, y: i32, z: i32) -> Option<BlockState> {
            self.1.block_state(x, y, z)
        }
        fn brightness(&self, _: i32, _: i32, _: i32) -> u8 {
            self.0
        }
    }
    let state = |id: &str| BlockState::from_id(id.parse().expect("id")).expect("state");
    let mut lines = include_str!("plants.txt")
        .lines()
        .filter(|line| !line.starts_with('#'));
    let pool = lines.next().expect("pool");
    let pool: Vec<BlockState> = pool.split(' ').skip(1).map(state).collect();
    let (mut cases, mut differences) = (0, Vec::new());
    for line in lines {
        let [plant, light, above, around, mut codes] = line.split(' ').collect::<Vec<_>>()[..]
        else {
            panic!("{line}");
        };
        let (plant, above, around) = (state(plant), state(above), state(around));
        let at = [0, 64, 0];
        for &below in &pool {
            let mut cells = vec![(at, plant), ([0, 63, 0], below), ([0, 65, 0], above)];
            let beside = [[1, 64, 0], [-1, 64, 0], [0, 64, 1], [0, 64, -1]];
            cells.extend(beside.map(|pos| (pos, around)));
            let world = Cells(light.parse().unwrap(), World::with(&cells));
            // Vanilla's answer: whether it holds, then the state after a change on each side.
            let (code, rest) = codes.split_at(1);
            codes = rest;
            let (holds, sides) = match code {
                "1" => (true, [plant; 6]),
                "0" => (false, [Block::AIR.default_state(); 6]),
                _ => {
                    let sides = std::array::from_fn(|_| {
                        let (side, rest) = codes.split_at(1);
                        codes = rest;
                        match side {
                            "=" => plant,
                            "." => Block::AIR.default_state(),
                            _ => {
                                let (id, rest) = codes.split_once(')').expect("state");
                                codes = rest;
                                state(id)
                            }
                        }
                    });
                    (code == "y", sides)
                }
            };
            let view = context::World {
                view: &world,
                heights: HEIGHTS,
            };
            let ours = attach::survives(&view, at, plant);
            if ours != Ok(holds) {
                differences.push(format!("{plant:?} on {below:?} {line:.30}: {ours:?}"));
            }
            for (side, expected) in sides.into_iter().enumerate() {
                let towards = direction(&side.to_string());
                let [x, y, z] = towards.from(at);
                let next = world.block_state(x, y, z).unwrap();
                let got = update::update_shape(&world, HEIGHTS, at, plant, towards, next);
                if got != expected {
                    differences.push(format!(
                        "{plant:?} on {below:?} {line:.30}, side {side}: {got:?}"
                    ));
                }
                cases += 1;
            }
        }
        assert!(codes.is_empty(), "{line:.30}");
    }
    let first: Vec<_> = differences.iter().take(8).collect();
    assert!(
        differences.is_empty(),
        "{} differences in {cases}: {first:#?}",
        differences.len()
    );
    assert!(cases > 300_000, "{cases}");
}

/// A bamboo stalk takes its age from the one below it, or above.
#[test]
fn a_bamboo_takes_the_age_of_its_stalk() {
    let stalk = |age| {
        let bamboo = block("minecraft:bamboo");
        bamboo.set(properties::AGE, age).expect("age")
    };
    let dirt = block("minecraft:dirt");
    for age in [0, 1] {
        let below = World::with(&[([0, 63, 0], stalk(age))]);
        let placed = put(&below, "minecraft:bamboo").map(|placed| placed.state);
        assert_eq!(placed, Ok(stalk(age)));
        let above = World::with(&[([0, 63, 0], dirt), ([0, 65, 0], stalk(age))]);
        let placed = put(&above, "minecraft:bamboo").map(|placed| placed.state);
        assert_eq!(placed, Ok(stalk(age)));
    }
}

#[test]
fn a_tall_plant_needs_room_under_the_build_limit() {
    let grass = block("minecraft:grass_block");
    for (soil_at, placed) in [(317, true), (318, false)] {
        let clicked = [0, soil_at, 0];
        let world = World::with(&[(clicked, grass)]);
        let used = Use {
            item: item("minecraft:sunflower"),
            clicked,
            face: Direction::Up,
            cursor: [0.5, 1.0, 0.5],
            sneaking: false,
            yaw: 0.0,
            pitch: 0.0,
            heights: HEIGHTS,
            entities: &[],
        };
        assert_eq!(place(&world, &used).is_ok(), placed, "{soil_at}");
    }
}

/// `canSurvive` reads the fluid which is in the plant's own cell.
#[test]
fn a_plant_on_or_under_water_reads_its_own_cell() {
    let flowing = block("minecraft:water").set(properties::LEVEL, 1);
    let flowing = flowing.expect("level");
    let water = block("minecraft:water");
    let cases = [
        ("minecraft:tall_seagrass", "minecraft:stone", water, true),
        ("minecraft:tall_seagrass", "minecraft:stone", flowing, false),
        (
            "minecraft:lily_pad",
            "minecraft:ice",
            block("minecraft:air"),
            true,
        ),
        ("minecraft:lily_pad", "minecraft:ice", water, false),
        (
            "minecraft:frogspawn",
            "minecraft:water",
            block("minecraft:air"),
            true,
        ),
        ("minecraft:frogspawn", "minecraft:water", water, false),
    ];
    for (plant, below, here, holds) in cases {
        let at = [0, 64, 0];
        let world = World::with(&[([0, 63, 0], block(below)), (at, here)]);
        let view = context::World {
            view: &world,
            heights: HEIGHTS,
        };
        let got = attach::survives(&view, at, block(plant));
        assert_eq!(got, Ok(holds), "{plant} on {below} in {here:?}");
    }
}

/// A world with the same raw brightness everywhere.
struct Lit(u8, World);

impl BlockView for Lit {
    fn block_state(&self, x: i32, y: i32, z: i32) -> Option<BlockState> {
        self.1.block_state(x, y, z)
    }

    fn brightness(&self, _: i32, _: i32, _: i32) -> u8 {
        self.0
    }

    fn block_light(&self, _: i32, _: i32, _: i32) -> u8 {
        self.0
    }
}

/// The blocks of a line of vectors, around the one at `0,64,0`, with the flags of those written.
fn cells(cells: &str) -> Vec<([i32; 3], BlockState, u16)> {
    let cells = cells.split(';').filter(|cell| *cell != "-");
    let cells = cells.map(|cell| {
        let mut numbers = cell.split(',').map(|n| n.parse::<i32>().unwrap());
        let mut next = || numbers.next();
        let [x, y, z, state] = std::array::from_fn(|_| next().unwrap());
        let state = BlockState::from_id(state.try_into().unwrap()).unwrap();
        // Vanilla's 260 tells nobody, which is no flag here.
        let flags = next().map_or(0, |flags| if flags == 260 { 0 } else { flags });
        ([x, y + 64, z], state, flags.try_into().unwrap())
    });
    cells.collect()
}

/// `growth.txt`, `bamboo.txt` and `speleothem.txt`: vanilla's `randomTick` of the growing
/// blocks, on an in-memory level.
#[test]
fn growing_blocks_tick_at_random_as_vanilla_does() {
    let lines = include_str!("growth.txt").lines();
    let lines = lines.chain(include_str!("bamboo.txt").lines());
    let lines = lines.chain(include_str!("mushrooms.txt").lines());
    let lines = lines.chain(include_str!("speleothem.txt").lines());
    let mut differences = Vec::new();
    for line in lines.filter(|line| !line.starts_with('#')) {
        let fields: Vec<&str> = line.split(' ').collect();
        let [light, seed, cells, writes] = fields[..] else {
            panic!("{line}");
        };
        let cells: Vec<_> = self::cells(cells)
            .iter()
            .map(|&(at, s, _)| (at, s))
            .collect();
        let world = Lit(light.parse().unwrap(), World::with(&cells));
        let state = world.block_state(0, 64, 0).unwrap();
        let mut random = LegacyRandom::new(seed.parse().unwrap());
        let ours = random_tick(
            &world,
            HEIGHTS,
            [0, 64, 0],
            state,
            &mut random,
            Sky::default(),
        );
        if ours != self::cells(writes) {
            differences.push(format!("{state:?} {line:.20}: {ours:?} not {writes}"));
        }
    }
    let first: Vec<_> = differences.iter().take(6).collect();
    assert!(
        differences.is_empty(),
        "{} differences: {first:#?}",
        differences.len()
    );
}

/// `speleothem_shape.txt`: vanilla's `updateShape` of the speleothems and the tick it asks for.
#[test]
fn speleothems_change_shape_as_vanilla_does() {
    let lines = include_str!("speleothem_shape.txt").lines();
    let mut differences = Vec::new();
    for line in lines.filter(|line| !line.starts_with('#')) {
        let fields: Vec<&str> = line.split(' ').collect();
        let [blocks, towards, result, delay] = fields[..] else {
            panic!("{line}");
        };
        let blocks: Vec<_> = cells(blocks).iter().map(|&(at, s, _)| (at, s)).collect();
        let world = World::with(&blocks);
        let state = world.block_state(0, 64, 0).unwrap();
        let towards = match towards {
            "down" => Direction::Down,
            "up" => Direction::Up,
            "north" => Direction::North,
            "south" => Direction::South,
            "west" => Direction::West,
            _ => Direction::East,
        };
        let [x, y, z] = towards.from([0, 64, 0]);
        let next = world.block_state(x, y, z).unwrap();
        let ours = update_shape(&world, HEIGHTS, [0, 64, 0], state, towards, next);
        let asked = match asks_tick(&world, HEIGHTS, [0, 64, 0], state, towards, next) {
            true => tick_delay(state),
            false => 0,
        };
        if (ours.id().to_string().as_str(), asked.to_string().as_str()) != (result, delay) {
            differences.push(format!("{state:?} {line}: {ours:?} {asked}"));
        }
    }
    let first: Vec<_> = differences.iter().take(6).collect();
    assert!(
        differences.is_empty(),
        "{} differences: {first:#?}",
        differences.len()
    );
}

/// Vanilla's `randomTick` of the heads of kelp and of vine strands, of budding amethyst, of
/// chorus flowers, of speleothems and of the vine.
#[test]
fn kelp_vines_crystals_and_chorus_grow_at_random_as_vanilla_does() {
    let lines = include_str!("vines.txt").lines();
    let lines = lines.chain(include_str!("amethyst.txt").lines());
    let lines = lines.chain(include_str!("chorus.txt").lines());
    let lines = lines.chain(include_str!("vine_block.txt").lines());
    let mut differences = Vec::new();
    for line in lines.filter(|line| !line.starts_with('#')) {
        let fields: Vec<&str> = line.split(' ').collect();
        let [seed, blocks, writes] = fields[..] else {
            panic!("{line}");
        };
        let blocks: Vec<_> = cells(blocks).iter().map(|&(at, s, _)| (at, s)).collect();
        let world = World::with(&blocks);
        let state = world.block_state(0, 64, 0).unwrap();
        let mut random = LegacyRandom::new(seed.parse().unwrap());
        // A grown head does not tick at random at all.
        let ours = match state.random_ticks() {
            true => random_tick(
                &world,
                HEIGHTS,
                [0, 64, 0],
                state,
                &mut random,
                Sky::default(),
            ),
            false => Vec::new(),
        };
        if ours != cells(writes) {
            differences.push(format!("{state:?} {seed}: {ours:?} not {writes}"));
        }
    }
    let first: Vec<_> = differences.iter().take(6).collect();
    assert!(
        differences.is_empty(),
        "{} differ: {first:#?}",
        differences.len()
    );
}

/// At the top of the world, a draw upwards goes on to the block below, though the cell past
/// the top reads as air.
#[test]
fn a_vine_at_the_top_of_the_world_spreads_downwards() {
    let vine = Block::VINE.default_state();
    let vine = vine.set(properties::NORTH, true).expect("north");
    let world = World::with(&[([0, 64, 0], vine)]);
    let (mut upwards, mut below) = (0, 0);
    // One generator: the first draws of small seeds are all alike.
    let mut seeds = LegacyRandom::new(1);
    for _ in 0..2000 {
        let seed = seeds.next_int_bounded(1_000_000).into();
        let mut draws = LegacyRandom::new(seed);
        // The one tick in four, towards `UP`.
        if draws.next_int_bounded(4) != 0 || draws.next_int_bounded(6) != 1 {
            continue;
        }
        let mut random = LegacyRandom::new(seed);
        let writes = random_tick(
            &world,
            -64..=64,
            [0, 64, 0],
            vine,
            &mut random,
            Sky::default(),
        );
        upwards += 1;
        below += u32::from(writes.iter().any(|write| write.0 == [0, 63, 0]));
    }
    assert!(upwards > 0 && below > 0, "{below} of {upwards}");
}

/// The seeds whose tick of a vine draws the direction `direction`, in the order of vanilla's.
fn seeds_towards(direction: i32) -> impl Iterator<Item = i64> {
    // One generator: the first draws of small seeds are all alike.
    let mut seeds = LegacyRandom::new(1);
    let seeds = (0..4000).map(move |_| seeds.next_int_bounded(1_000_000).into());
    seeds.filter(move |&seed| {
        let mut draws = LegacyRandom::new(seed);
        draws.next_int_bounded(4) == 0 && draws.next_int_bounded(6) == direction
    })
}

/// The box which counts the vines around reaches four blocks to a side.
#[test]
fn a_vine_four_blocks_away_counts_in_the_crowd() {
    let vine = Block::VINE.default_state();
    let vine = vine.set(properties::NORTH, true).expect("north");
    let stone = Block::STONE.default_state();
    // A wall to the north of the vine and of the cell to its east, which it can spread to.
    let mut cells = vec![
        ([0, 64, 0], vine),
        ([0, 64, -1], stone),
        ([1, 64, -1], stone),
        ([2, 63, 2], vine),
        ([-2, 65, -2], vine),
        ([3, 64, 3], vine),
    ];
    let spreads = |cells: &[([i32; 3], BlockState)]| {
        let world = World::with(cells);
        // `EAST`.
        let spread = seeds_towards(5).filter(|&seed| {
            let mut random = LegacyRandom::new(seed);
            let writes = random_tick(
                &world,
                -64..=128,
                [0, 64, 0],
                vine,
                &mut random,
                Sky::default(),
            );
            !writes.is_empty()
        });
        spread.count()
    };
    assert!(spreads(&cells) > 0);
    cells.push(([-4, 64, 0], vine));
    assert_eq!(spreads(&cells), 0);
}

/// At the bottom of the world nothing is below to spread to: no coin is tossed.
#[test]
fn a_vine_at_the_bottom_of_the_world_draws_nothing_downwards() {
    let vine = Block::VINE.default_state();
    let vine = vine.set(properties::NORTH, true).expect("north");
    let world = World::with(&[([0, -64, 0], vine)]);
    let mut tried = 0;
    // `DOWN`.
    for seed in seeds_towards(0).take(20) {
        let mut random = LegacyRandom::new(seed);
        let writes = random_tick(
            &world,
            -64..=64,
            [0, -64, 0],
            vine,
            &mut random,
            Sky::default(),
        );
        assert!(writes.is_empty(), "{writes:?}");
        let mut expected = LegacyRandom::new(seed);
        expected.next_int_bounded(4);
        expected.next_int_bounded(6);
        assert_eq!(random.next_long(), expected.next_long());
        tried += 1;
    }
    assert_eq!(tried, 20);
}

/// `vine_shape.txt`: vanilla's `updateShape` and `canSurvive` of the vine.
#[test]
fn a_vine_holds_and_loses_its_faces_as_in_vanilla() {
    let lines = include_str!("vine_shape.txt").lines();
    let mut differences = Vec::new();
    for line in lines.filter(|line| !line.starts_with('#')) {
        let fields: Vec<&str> = line.split(' ').collect();
        let [blocks, towards, result, survives] = fields[..] else {
            panic!("{line}");
        };
        let blocks: Vec<_> = cells(blocks).iter().map(|&(at, s, _)| (at, s)).collect();
        let world = World::with(&blocks);
        let state = world.block_state(0, 64, 0).unwrap();
        let towards = named_direction(towards);
        let [x, y, z] = towards.from([0, 64, 0]);
        let next = world.block_state(x, y, z).unwrap();
        let ours = update_shape(&world, HEIGHTS, [0, 64, 0], state, towards, next);
        let held = can_survive(&world, HEIGHTS, [0, 64, 0], state);
        if (ours.id().to_string().as_str(), held.to_string().as_str()) != (result, survives) {
            differences.push(format!("{state:?} {line}: {ours:?} {held}"));
        }
    }
    let first: Vec<_> = differences.iter().take(6).collect();
    assert!(
        differences.is_empty(),
        "{} differences: {first:#?}",
        differences.len()
    );
}

/// `vine_placement.txt`: vanilla's placement of a vine by hand.
#[test]
fn a_vine_is_placed_as_vanilla_places_it() {
    let lines = include_str!("vine_placement.txt").lines();
    let mut differences = Vec::new();
    for line in lines.filter(|line| !line.starts_with('#')) {
        let fields: Vec<&str> = line.split(' ').collect();
        let [blocks, face, yaw, pitch, result] = fields[..] else {
            panic!("{line}");
        };
        let blocks: Vec<_> = cells(blocks).iter().map(|&(at, s, _)| (at, s)).collect();
        let world = World::with(&blocks);
        let used = Use {
            item: item("minecraft:vine"),
            clicked: [0, 64, 0],
            face: named_direction(face),
            cursor: [0.5, 0.5, 0.5],
            sneaking: false,
            yaw: yaw.parse().unwrap(),
            pitch: pitch.parse().unwrap(),
            heights: HEIGHTS,
            entities: &[],
        };
        let ours = place(&world, &used).ok().map(|p| (p.pos, p.state));
        let expected = (result != "no").then(|| {
            let (pos, state, _) = cells(result)[0];
            (pos, state)
        });
        if ours != expected {
            differences.push(format!("{line}: {ours:?} not {expected:?}"));
        }
    }
    let first: Vec<_> = differences.iter().take(6).collect();
    assert!(
        differences.is_empty(),
        "{} differences: {first:#?}",
        differences.len()
    );
}

fn named_direction(name: &str) -> Direction {
    match name {
        "down" => Direction::Down,
        "up" => Direction::Up,
        "north" => Direction::North,
        "south" => Direction::South,
        "west" => Direction::West,
        _ => Direction::East,
    }
}

/// `bonemeal.txt`: vanilla's `performBonemeal`, on an in-memory level.
#[test]
fn bone_meal_grows_as_vanilla_does() {
    let lines = include_str!("bonemeal.txt").lines();
    let mut differences = Vec::new();
    for line in lines.filter(|line| !line.starts_with('#')) {
        let fields: Vec<&str> = line.split(' ').collect();
        let [seed, blocks, writes] = fields[..] else {
            panic!("{line}");
        };
        let blocks: Vec<_> = cells(blocks).iter().map(|&(at, s, _)| (at, s)).collect();
        let world = Lit(15, World::with(&blocks));
        let state = world.block_state(0, 64, 0).unwrap();
        let mut random = LegacyRandom::new(seed.parse().unwrap());
        let ours = bonemeal(&world, HEIGHTS, [0, 64, 0], state, &mut random);
        let expected = (writes != "no").then(|| Grown {
            writes: cells(writes),
            pops: None,
        });
        if ours != expected {
            differences.push(format!("{state:?} {seed}: {ours:?} not {writes}"));
        }
    }
    let first: Vec<_> = differences.iter().take(6).collect();
    assert!(
        differences.is_empty(),
        "{} differ: {first:#?}",
        differences.len()
    );
}

/// What the vectors, all in full light, do not refuse.
#[test]
fn bone_meal_is_refused_in_the_dark_under_cover_and_out_of_water() {
    let at = [0, 64, 0];
    let above = [0, 65, 0];
    let below = [0, 63, 0];
    let target = |light, cells: &[([i32; 3], BlockState)]| {
        let world = Lit(light, World::with(cells));
        let state = world.block_state(0, 64, 0).unwrap();
        let mut random = LegacyRandom::new(1);
        bonemeal(&world, HEIGHTS, at, state, &mut random).is_some()
    };
    let pitcher = [(at, Block::PITCHER_CROP.default_state())];
    assert!(target(8, &pitcher) && !target(7, &pitcher));
    let netherrack = [
        (at, Block::NETHERRACK.default_state()),
        ([1, 64, 0], Block::WARPED_NYLIUM.default_state()),
    ];
    assert!(target(15, &netherrack));
    let covered = [
        netherrack[0],
        netherrack[1],
        (above, Block::STONE.default_state()),
    ];
    assert!(!target(15, &covered));
    let pickle = Block::SEA_PICKLE.default_state();
    let coral = (below, Block::BRAIN_CORAL_BLOCK.default_state());
    assert!(target(15, &[(at, pickle), coral]));
    let dry = pickle.set(properties::WATERLOGGED, false).unwrap();
    assert!(!target(15, &[(at, dry), coral]));
}

/// Ice and snow melt by the light of blocks alone, ice earlier since it dims what comes in, and
/// nylium dies under what hides it.
#[test]
fn ice_snow_and_nylium_change_at_their_thresholds() {
    struct Glow(u8, World);
    impl BlockView for Glow {
        fn block_state(&self, x: i32, y: i32, z: i32) -> Option<BlockState> {
            self.1.block_state(x, y, z)
        }

        fn block_light(&self, _: i32, _: i32, _: i32) -> u8 {
            self.0
        }
    }
    let tick = |light, state: BlockState, over: Block| {
        let cells = [([0, 64, 0], state), ([0, 65, 0], over.default_state())];
        let world = Glow(light, World::with(&cells));
        let mut random = LegacyRandom::new(1);
        let writes = random_tick(
            &world,
            HEIGHTS,
            [0, 64, 0],
            state,
            &mut random,
            Sky::default(),
        );
        writes.first().map(|&(_, new, _)| new.block())
    };
    let ice = Block::ICE.default_state();
    assert_eq!(tick(10, ice, Block::AIR), None);
    assert_eq!(tick(11, ice, Block::AIR), Some(Block::WATER));
    let snow = Block::SNOW.default_state();
    assert_eq!(tick(11, snow, Block::AIR), None);
    assert_eq!(tick(12, snow, Block::AIR), Some(Block::AIR));
    let nylium = Block::CRIMSON_NYLIUM.default_state();
    for over in [Block::AIR, Block::GLASS, Block::WATER] {
        assert_eq!(tick(0, nylium, over), None, "{over:?}");
    }
    assert_eq!(tick(0, nylium, Block::STONE), Some(Block::NETHERRACK));
    // A slab and a layer of snow cover its whole upper face.
    for over in [Block::OAK_SLAB, Block::SNOW] {
        assert_eq!(tick(0, nylium, over), Some(Block::NETHERRACK), "{over:?}");
    }
}

/// `SnowyBlock.getStateForPlacement`.
#[test]
fn grass_podzol_and_mycelium_placed_under_snow_are_snowy() {
    for name in [
        "minecraft:grass_block",
        "minecraft:podzol",
        "minecraft:mycelium",
    ] {
        for (over, snowy) in [("minecraft:snow", true), ("minecraft:stone", false)] {
            let floor = ([0, 63, 0], block("minecraft:dirt"));
            let world = World::with(&[floor, ([0, 65, 0], block(over))]);
            let placed = put(&world, name).expect("placed").state;
            assert_eq!(placed.get(properties::SNOWY), Some(snowy), "{name} {over}");
        }
    }
}

#[test]
fn a_crystal_holds_on_a_full_face_behind_it() {
    let cluster = Block::AMETHYST_CLUSTER.default_state();
    let east = cluster.set(properties::FACING, properties::Facing::East);
    let east = east.expect("facing");
    let at = [0, 64, 0];
    let held = [([-1, 64, 0], Block::STONE.default_state()), (at, east)];
    let world = World::with(&held);
    let view = context::World {
        view: &world,
        heights: HEIGHTS,
    };
    assert_eq!(attach::survives(&view, at, east), Ok(true));
    assert_eq!(attach::survives(&view, at, cluster), Ok(false));
    // Placed on a face, it points away from it, and is wet in a source.
    let stone = Block::STONE.default_state();
    let water = Block::WATER.default_state();
    for (here, wet) in [(Block::AIR.default_state(), false), (water, true)] {
        let world = World::with(&[([0, 63, 0], stone), ([0, 64, 0], here)]);
        let placed = put(&world, "minecraft:small_amethyst_bud").expect("placed");
        let bud = Block::SMALL_AMETHYST_BUD.default_state();
        let bud = bud.set(properties::WATERLOGGED, wet).expect("wet");
        assert_eq!((placed.pos, placed.state), (at, bud), "{wet}");
    }
    // The support goes: so does the crystal, whatever else changes.
    let air = Block::AIR.default_state();
    let gone = World::with(&[(at, east)]);
    let after = update_shape(&gone, HEIGHTS, at, east, Direction::West, air);
    assert_eq!(after, air);
    let other = update_shape(&gone, HEIGHTS, at, east, Direction::Up, air);
    assert_eq!(other, east);
}

/// Ice crystals are crystals too: placed on a face, gone without it.
#[test]
fn an_ice_crystal_is_placed_and_falls_as_the_others() {
    let placed = put(&floor(), "minecraft:ice_crystal").expect("placed");
    assert_eq!(placed.state, Block::ICE_CRYSTAL.default_state());
    let air = Block::AIR.default_state();
    let gone = World::with(&[([0, 64, 0], placed.state)]);
    let at = [0, 64, 0];
    let after = update_shape(&gone, HEIGHTS, at, placed.state, Direction::Down, air);
    assert_eq!(after, air);
}

#[test]
fn a_speleothem_points_away_from_the_look_and_joins_the_one_it_meets() {
    use properties::{Thickness, VerticalDirection};
    let stone = Block::STONE.default_state();
    let dripstone = Block::POINTED_DRIPSTONE.default_state();
    let piece = |block: Block, tip, thickness| {
        let state = block
            .default_state()
            .set(properties::VERTICAL_DIRECTION, tip);
        let state = state.and_then(|state| state.set(properties::THICKNESS, thickness));
        state.expect("speleothem")
    };
    let (up, down) = (VerticalDirection::Up, VerticalDirection::Down);
    let at = |world: &World, name: &str, pitch, sneaking| {
        let used = Use {
            item: item(name),
            clicked: [0, 63, 0],
            face: Direction::Up,
            cursor: [0.5, 1.0, 0.5],
            sneaking,
            yaw: 0.0,
            pitch,
            heights: HEIGHTS,
            entities: &[],
        };
        place(world, &used).map(|placed| placed.state)
    };
    let name = "minecraft:pointed_dripstone";
    // Looking down on a floor: a stalagmite. Looking up, only the floor still holds it.
    for pitch in [30.0, -30.0] {
        let placed = at(&floor(), name, pitch, false);
        assert_eq!(
            placed,
            Ok(piece(Block::POINTED_DRIPSTONE, up, Thickness::Tip))
        );
    }
    // Under a stalactite: the two tips join, unless sneaking.
    let hanging = piece(Block::POINTED_DRIPSTONE, down, Thickness::Tip);
    let ceiling = World::with(&[
        ([0, 63, 0], stone),
        ([0, 65, 0], hanging),
        ([0, 66, 0], stone),
    ]);
    let joined = piece(Block::POINTED_DRIPSTONE, up, Thickness::TipMerge);
    assert_eq!(at(&ceiling, name, 30.0, false), Ok(joined));
    let apart = piece(Block::POINTED_DRIPSTONE, up, Thickness::Tip);
    assert_eq!(at(&ceiling, name, 30.0, true), Ok(apart));
    // Looking up with both, the stalactite wins and lengthens the one above.
    let longer = at(&ceiling, name, -30.0, false);
    assert_eq!(longer, Ok(hanging));
    // Nothing to hold on to.
    let nothing = World::with(&[]);
    assert_eq!(at(&nothing, name, 30.0, false), Err(Refusal::Denied));
    // In a source it is wet.
    let water = Block::WATER.default_state();
    let pond = World::with(&[([0, 63, 0], stone), ([0, 64, 0], water)]);
    let wet = apart.set(properties::WATERLOGGED, true).expect("wet");
    assert_eq!(at(&pond, name, 30.0, false), Ok(wet));
    // An icicle keeps whether it is the one the others hang from.
    let icicle = at(&floor(), "minecraft:icicle", 30.0, false).expect("placed");
    assert_eq!(icicle.get(properties::ATTACHED), Some(true));
    let more = World::with(&[([0, 63, 0], dripstone), ([0, 63, 0], icicle)]);
    let on = at(&more, "minecraft:icicle", 30.0, false).expect("placed");
    assert_eq!(on.get(properties::ATTACHED), Some(false));
}

#[test]
fn chorus_is_held_and_joins_as_vanilla_says() {
    let soil = Block::END_STONE.default_state();
    let air = Block::AIR.default_state();
    let plant = Block::CHORUS_PLANT.default_state();
    let flower = Block::CHORUS_FLOWER.default_state();
    let at = [0, 64, 0];
    let holds = |cells: &[([i32; 3], BlockState)], state: BlockState| {
        let mut cells = cells.to_vec();
        cells.push((at, state));
        let world = World::with(&cells);
        let view = context::World {
            view: &world,
            heights: HEIGHTS,
        };
        attach::survives(&view, at, state).expect("known")
    };
    let under = [0, 63, 0];
    let west = [-1, 64, 0];
    let east = [1, 64, 0];
    let above = [0, 65, 0];
    let stone = Block::STONE.default_state();
    for (state, cells, held) in [
        (flower, vec![(under, soil)], true),
        (flower, vec![(under, plant)], true),
        (flower, vec![(under, stone)], false),
        // In the air, beside one plant and nothing else.
        (flower, vec![(west, plant)], true),
        (flower, vec![(west, plant), (east, plant)], false),
        (flower, vec![(west, plant), (east, stone)], false),
        (flower, vec![], false),
        (plant, vec![(under, soil)], true),
        (plant, vec![(under, stone)], false),
        // A branch holds on a neighbour which stands, unless it is closed in.
        (plant, vec![(west, plant), ([-1, 63, 0], plant)], true),
        (plant, vec![(west, plant)], false),
        (
            plant,
            vec![(west, plant), (under, soil), (above, stone)],
            false,
        ),
    ] {
        assert_eq!(holds(&cells, state), held, "{state:?} {cells:?}");
    }
    // A plant reaches to flowers and plants, and down to its soil.
    let world = World::with(&[(under, soil), (at, plant), (east, flower)]);
    let joined = |towards, next| update_shape(&world, HEIGHTS, at, plant, towards, next);
    let arm = |property| plant.set(property, true).expect("arm");
    assert_eq!(joined(Direction::Down, soil), arm(properties::DOWN));
    assert_eq!(joined(Direction::East, flower), arm(properties::EAST));
    assert_eq!(joined(Direction::East, soil), plant);
    let placed = put(&World::with(&[(under, soil)]), "minecraft:chorus_plant");
    assert_eq!(placed.map(|placed| placed.state), Ok(arm(properties::DOWN)));
    // Unheld, it stays as it is until its tick.
    let lost = World::with(&[(at, plant)]);
    let after = update_shape(&lost, HEIGHTS, at, plant, Direction::Down, air);
    assert_eq!(after, plant);
    let asks = ticking::asks_tick(&lost, HEIGHTS, at, plant, Direction::Down, air);
    let ticked = ticking::tick(&lost, HEIGHTS, at, plant);
    assert!(asks && matches!(ticked, ticking::Ticked::Destroyed));
}

/// An in-memory world which keeps what a fire writes and asks for, in order.
struct Burning(World, Vec<String>, bool);

impl BlockView for Burning {
    fn block_state(&self, x: i32, y: i32, z: i32) -> Option<BlockState> {
        self.0.block_state(x, y, z)
    }
}

impl fire::FireWorld for Burning {
    fn set(&mut self, at @ [x, y, z]: [i32; 3], state: BlockState, flags: u16) {
        self.0.0.insert(at, state);
        let write = format!("w{x},{},{z},{},{flags}", y - 64, state.id());
        self.1.push(write);
    }

    /// Where `fire.txt` says so: everywhere east of the fire, if it rains at all.
    fn raining_at(&self, [x, _, _]: [i32; 3]) -> bool {
        self.2 && x > 0
    }

    fn schedule(&mut self, [x, y, z]: [i32; 3], delay: i32) {
        self.1.push(format!("t{x},{},{z},{delay}", y - 64));
    }
}

/// `fire.txt`: vanilla's `FireBlock.tick`, its writes and the ticks it asks for.
#[test]
fn fire_ages_burns_and_spreads_as_vanilla_does() {
    let mut differences = Vec::new();
    for line in include_str!("fire.txt")
        .lines()
        .filter(|line| !line.starts_with('#'))
    {
        let fields: Vec<&str> = line.split(' ').collect();
        let [difficulty, damp, rain, seed, blocks, events] = fields[..] else {
            panic!("{line}");
        };
        let blocks: Vec<_> = cells(blocks).iter().map(|&(at, s, _)| (at, s)).collect();
        let mut world = Burning(World::with(&blocks), Vec::new(), rain == "1");
        let state = world.block_state(0, 64, 0).unwrap();
        let around = fire::Surroundings {
            heights: HEIGHTS,
            difficulty: difficulty.parse().unwrap(),
            damp: damp == "1",
        };
        let mut random = LegacyRandom::new(seed.parse().unwrap());
        // Vanilla asks for the next tick first, which the game does before this.
        let delay = 30 + random.next_int_bounded(10);
        let mut ours = vec![format!("t0,0,0,{delay}")];
        fire::tick(&mut world, &around, [0, 64, 0], state, &mut random);
        ours.append(&mut world.1);
        if ours.join(";") != events {
            differences.push(format!("{seed}: {} not {events}", ours.join(";")));
        }
    }
    let first: Vec<_> = differences.iter().take(3).collect();
    assert!(
        differences.is_empty(),
        "{} differences: {first:#?}",
        differences.len()
    );
}

/// At the top of the world a stalk still moves its leaves and draws whether it is done, at 15
/// blocks too; only the new block is refused.
#[test]
fn bamboo_at_the_build_height_draws_and_moves_its_leaves() {
    for height in [3, 15] {
        let top = *HEIGHTS.end();
        let leafy = Block::BAMBOO.default_state();
        let leafy = leafy.set(properties::LEAVES, properties::Leaves::Small);
        let cells: Vec<_> = (0..height)
            .map(|i| ([0, top - i, 0], leafy.expect("leaves")))
            .collect();
        let world = World::with(&cells);
        // A seed whose first draw lets it grow.
        let seed = (0..).find(|&seed| LegacyRandom::new(seed).next_int_bounded(3) == 0);
        let mut random = LegacyRandom::new(seed.expect("seed"));
        let mut expected = random.clone();
        let writes = random_tick(
            &world,
            HEIGHTS,
            [0, top, 0],
            cells[0].1,
            &mut random,
            Sky::default(),
        );
        let moved: Vec<_> = writes.iter().map(|&(at, ..)| at[1]).collect();
        assert_eq!(moved, [top - 1, top - 2], "{height}");
        expected.next_int_bounded(3);
        if height >= 11 {
            expected.next_float();
        }
        assert_eq!(random.next_int(), expected.next_int(), "{height}");
    }
}

/// `lava.txt`: vanilla's `LavaFluid.randomTick`, the fires it lights and their ticks.
#[test]
fn lava_lights_fires_as_vanilla_does() {
    let mut differences = Vec::new();
    for line in include_str!("lava.txt")
        .lines()
        .filter(|line| !line.starts_with('#'))
    {
        let fields: Vec<&str> = line.split(' ').collect();
        let [seed, blocks, events] = fields[..] else {
            panic!("{line}");
        };
        let blocks: Vec<_> = cells(blocks).iter().map(|&(at, s, _)| (at, s)).collect();
        let mut world = Burning(World::with(&blocks), Vec::new(), false);
        let mut random = LegacyRandom::new(seed.parse().unwrap());
        fire::lava(&mut world, HEIGHTS, [0, 64, 0], &mut random);
        let ours = match world.1.is_empty() {
            true => "-".to_owned(),
            false => world.1.join(";"),
        };
        if ours != events {
            differences.push(format!("{seed}: {ours} not {events}"));
        }
    }
    let first: Vec<_> = differences.iter().take(3).collect();
    assert!(
        differences.is_empty(),
        "{} differences: {first:#?}",
        differences.len()
    );
}

/// Every half degree of yaw and pitch, the exact ties between axes included. The digest is
/// that of the code before its rewrite.
#[test]
fn every_look_keeps_its_order_of_directions() {
    let mut hash = 0xcbf2_9ce4_8422_2325;
    let [mut level, mut upright_x, mut upright_z] = [0, 0, 0];
    for yaw in -720..=720 {
        let yaw = yaw as f32 / 2.0;
        let turn = -yaw * (std::f32::consts::PI / 180.0);
        for pitch in -360..=360 {
            let pitch = pitch as f32 / 2.0;
            let tilt = pitch * (std::f32::consts::PI / 180.0);
            let (x, y, z) = (sin(turn).abs(), sin(tilt).abs(), cos(turn).abs());
            level += u32::from(x == z);
            upright_x += u32::from(y == x * cos(tilt));
            upright_z += u32::from(y == z * cos(tilt));
            for side in context::looking(yaw, pitch) {
                hash = fnv(hash, &format!("{side:?}"));
            }
        }
    }
    let ties = [level, upright_x, upright_z];
    assert!(ties.iter().all(|&ties| ties > 0), "{ties:?}");
    assert_eq!(hash, 0x358d_5c8c_d088_9250, "{hash:#x} {ties:?}");
}

fn fnv(hash: u64, text: &str) -> u64 {
    let step = |hash: u64, byte: u8| (hash ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3);
    text.bytes().fold(hash, step)
}

/// Random blocks around a fire, some of them in a chunk which is not there, and rain in places.
struct Scattered {
    cells: World,
    /// Cells from this `x` on are not loaded.
    edge: i32,
    rain: bool,
    log: u64,
}

impl BlockView for Scattered {
    fn block_state(&self, x: i32, y: i32, z: i32) -> Option<BlockState> {
        if x >= self.edge {
            return None;
        }
        self.cells.block_state(x, y, z)
    }
}

impl fire::FireWorld for Scattered {
    fn set(&mut self, at: [i32; 3], state: BlockState, flags: u16) {
        self.cells.0.insert(at, state);
        self.log = fnv(self.log, &format!("w{at:?},{},{flags};", state.id()));
    }

    fn raining_at(&self, [x, y, z]: [i32; 3]) -> bool {
        self.rain && (x + y + z * 3).rem_euclid(3) == 0
    }

    fn schedule(&mut self, at: [i32; 3], delay: i32) {
        self.log = fnv(self.log, &format!("t{at:?},{delay};"));
    }
}

/// Fires among random blocks: every write, tick asked for and draw, as recorded from the code
/// before its rewrite.
#[test]
fn fires_among_random_blocks_keep_their_writes_and_draws() {
    let leaves = Block::OAK_LEAVES.default_state();
    let wet = leaves.set(properties::WATERLOGGED, true).expect("wet");
    let fire = Block::FIRE.default_state();
    let filling = [
        Block::STONE.default_state(),
        Block::OAK_PLANKS.default_state(),
        Block::BOOKSHELF.default_state(),
        Block::SHORT_GRASS.default_state(),
        Block::TNT.default_state(),
        Block::NETHERRACK.default_state(),
        Block::SOUL_SAND.default_state(),
        Block::WATER.default_state(),
        leaves,
        wet,
        fire,
    ];
    let mut draws = LegacyRandom::new(346);
    let mut hash = 0xcbf2_9ce4_8422_2325;
    for _ in 0..30_000 {
        let mut pick = |bound| draws.next_int_bounded(bound);
        let y = [64, 64, 64, -64, 317, 319][pick(6) as usize];
        // How many cells in eight are air.
        let empty = pick(9);
        let mut cells = World::default();
        for dx in -2..=2 {
            for dz in -2..=2 {
                for dy in -2..=6 {
                    if pick(8) >= empty {
                        let state = filling[pick(filling.len() as i32) as usize];
                        cells.0.insert([dx, y + dy, dz], state);
                    }
                }
            }
        }
        let age = [pick(16), 15, 0, 4][pick(4) as usize] as u8;
        let state = fire.set(properties::AGE, age).expect("age");
        if pick(8) != 0 {
            cells.0.insert([0, y, 0], state);
        }
        let mut world = Scattered {
            cells,
            edge: if pick(8) == 0 { pick(3) } else { i32::MAX },
            rain: pick(3) == 0,
            log: hash,
        };
        let around = fire::Surroundings {
            heights: HEIGHTS,
            difficulty: pick(4),
            damp: pick(3) == 0,
        };
        let mut random = LegacyRandom::new(i64::from(pick(1 << 30)));
        fire::tick(&mut world, &around, [0, y, 0], state, &mut random);
        hash = fnv(world.log, &format!("r{};", random.next_int()));
    }
    assert_eq!(hash, 0xc03b_9383_3d60_90c4, "{hash:#x}");
}

/// Open sky, and a lamp of the light given.
struct Lamp(u8, World);

impl BlockView for Lamp {
    fn block_state(&self, x: i32, y: i32, z: i32) -> Option<BlockState> {
        self.1.block_state(x, y, z)
    }

    fn block_light(&self, _: i32, _: i32, _: i32) -> u8 {
        self.0
    }
}

#[test]
fn a_lamp_lets_grass_spread_at_night() {
    let grass = Block::GRASS_BLOCK.default_state();
    let cells = [
        ([0, 64, 0], grass),
        ([1, 64, 0], Block::DIRT.default_state()),
    ];
    let night = Sky {
        darken: 11,
        ..Sky::default()
    };
    for (lamp, spreads) in [(8, false), (9, true)] {
        let world = Lamp(lamp, World::with(&cells));
        let mut random = LegacyRandom::new(1);
        let spread = (0..200).any(|_| {
            !random_tick(&world, HEIGHTS, [0, 64, 0], grass, &mut random, night).is_empty()
        });
        assert_eq!(spread, spreads, "{lamp}");
    }
}
