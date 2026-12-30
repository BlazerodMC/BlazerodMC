use blazerod_data::{BlockState, properties};

use super::segment;
use crate::block::tests::{World, block, item};
use crate::block::{Direction, Refusal, Use, can_survive, place, update_shape};

const AT: [i32; 3] = [0, 64, 0];
const HEIGHTS: std::ops::RangeInclusive<i32> = -64..=319;

#[test]
fn a_sign_turns_to_its_player_as_vanillas_does() {
    let mut cases = 0;
    let lines = include_str!("vectors.txt").lines();
    for line in lines.filter(|line| !line.starts_with('#')) {
        let (yaw, turn) = line.split_once(' ').unwrap();
        let yaw: f32 = yaw.parse().unwrap();
        assert_eq!(segment(yaw + 180.0), turn.parse::<u8>().unwrap(), "{line}");
        cases += 1;
    }
    assert_eq!(cases, 17);
}

/// `name` used on the face `face` of the block next to `AT` which it points out of.
fn put(
    world: &World,
    name: &str,
    face: Direction,
    yaw: f32,
    sneaking: bool,
) -> Result<BlockState, Refusal> {
    let used = Use {
        item: item(name),
        clicked: face.opposite().from(AT),
        face,
        cursor: [0.5, 0.5, 0.5],
        sneaking,
        yaw,
        pitch: 0.0,
        heights: HEIGHTS,
        entities: &[],
    };
    place(world, &used).map(|placed| {
        assert_eq!(placed.pos, AT, "{name}");
        placed.state
    })
}

fn set(name: &str, turn: Option<u8>, facing: Option<Direction>) -> BlockState {
    let mut state = block(name);
    if let Some(turn) = turn {
        state = state.set(properties::ROTATION, turn).unwrap();
    }
    if let Some(facing) = facing {
        state = state.set(properties::FACING, facing.facing()).unwrap();
    }
    state
}

const SIDES: [(Direction, f32); 4] = [
    (Direction::South, 180.0),
    (Direction::West, 270.0),
    (Direction::North, 0.0),
    (Direction::East, 90.0),
];

#[test]
fn a_sign_stands_on_a_solid_block_and_hangs_on_a_solid_wall() {
    let floor = World::with(&[([0, 63, 0], block("minecraft:stone"))]);
    for (yaw, turn) in [(0.0, 8), (90.0, 12), (180.0, 0), (-90.0, 4)] {
        let placed = put(&floor, "minecraft:oak_sign", Direction::Up, yaw, false);
        assert_eq!(placed, Ok(set("minecraft:oak_sign", Some(turn), None)));
    }
    let torch = World::with(&[([0, 63, 0], block("minecraft:torch"))]);
    let placed = put(&torch, "minecraft:oak_sign", Direction::Up, 0.0, false);
    assert_eq!(placed, Err(Refusal::Denied));

    for (face, yaw) in SIDES {
        let behind = face.opposite().from(AT);
        let wall = World::with(&[(behind, block("minecraft:stone"))]);
        let placed = put(&wall, "minecraft:oak_sign", face, yaw, false);
        let sign = set("minecraft:oak_wall_sign", None, Some(face));
        assert_eq!(placed, Ok(sign), "{face:?}");
        assert!(can_survive(&wall, HEIGHTS, AT, sign));
        assert!(!can_survive(&World::default(), HEIGHTS, AT, sign));
    }

    let water = [
        (AT, block("minecraft:water")),
        ([0, 63, 0], block("minecraft:stone")),
    ];
    let water = World::with(&water);
    let placed = put(&water, "minecraft:oak_sign", Direction::Up, 0.0, false).unwrap();
    assert_eq!(placed.get(properties::WATERLOGGED), Some(true));
}

#[test]
fn a_sign_falls_with_what_holds_it() {
    let air = block("minecraft:air");
    for (sign, support) in [
        (set("minecraft:oak_sign", Some(3), None), Direction::Down),
        (
            set("minecraft:oak_wall_sign", None, Some(Direction::West)),
            Direction::East,
        ),
        (
            set("minecraft:oak_hanging_sign", Some(3), None),
            Direction::Up,
        ),
    ] {
        let world = World::default();
        let gone = update_shape(&world, HEIGHTS, AT, sign, support, air);
        assert_eq!(gone, air, "{sign:?}");
        let kept = update_shape(&world, HEIGHTS, AT, sign, support.opposite(), air);
        assert_eq!(kept, sign, "{sign:?}");
    }
}

#[test]
fn a_hanging_sign_hangs_from_chains_or_from_the_middle() {
    let above = |state: BlockState| World::with(&[([0, 65, 0], state)]);
    let hang = |world: &World, yaw: f32, sneaking: bool| {
        let placed = put(
            world,
            "minecraft:oak_hanging_sign",
            Direction::Down,
            yaw,
            sneaking,
        );
        placed.map(|state| {
            let turn = state.get(properties::ROTATION).unwrap();
            (state.get(properties::ATTACHED).unwrap(), turn)
        })
    };
    let stone = above(block("minecraft:stone"));
    // A full face: two chains, square to the quarter looked at.
    for (yaw, turn) in [(10.0, 8), (100.0, 12), (190.0, 0), (280.0, 4)] {
        assert_eq!(hang(&stone, yaw, false), Ok((false, turn)), "{yaw}");
    }
    assert_eq!(hang(&stone, 30.0, true), Ok((true, 9)));
    // A thin one: from the middle, turned as the player.
    let fence = above(block("minecraft:oak_fence"));
    assert_eq!(hang(&fence, 30.0, false), Ok((true, 9)));
    assert_eq!(hang(&World::default(), 0.0, false), Err(Refusal::Denied));

    // Under a hanging sign in line with the player, two chains, whichever way it faces.
    for (turn, yaw, aligned) in [
        (0, 0.0, true),
        (8, 0.0, true),
        (4, 0.0, false),
        (12, 90.0, true),
        (4, 90.0, true),
        (0, 90.0, false),
        (1, 0.0, false),
    ] {
        let over = above(set("minecraft:oak_hanging_sign", Some(turn), None));
        let attached = hang(&over, yaw, false).unwrap().0;
        assert_eq!(attached, !aligned, "{turn} {yaw}");
        assert!(hang(&over, yaw, true).unwrap().0);
    }
    for (facing, aligned) in [(Direction::North, true), (Direction::East, false)] {
        let over = above(set("minecraft:oak_wall_hanging_sign", None, Some(facing)));
        assert_eq!(hang(&over, 0.0, false).unwrap().0, !aligned, "{facing:?}");
    }
}

#[test]
fn a_hanging_sign_beside_a_block_goes_across_the_clicked_face() {
    let name = "minecraft:oak_hanging_sign";
    let wall = "minecraft:oak_wall_hanging_sign";
    for (face, _) in SIDES {
        let behind = face.opposite().from(AT);
        let world = World::with(&[(behind, block("minecraft:stone"))]);
        // The player looks at one end of the plank or the other.
        for side in [face.clockwise(), face.counter_clockwise()] {
            let yaw = SIDES.iter().find(|(d, _)| *d == side).unwrap().1;
            let placed = put(&world, name, face, yaw, false);
            assert_eq!(placed, Ok(set(wall, None, Some(side))), "{face:?} {side:?}");
        }
    }
    // Nothing beside it.
    let floor = World::with(&[([0, 63, 0], block("minecraft:stone"))]);
    assert_eq!(
        put(&floor, name, Direction::Up, 0.0, false),
        Err(Refusal::Denied)
    );

    // Only across the clicked face: a wall at the other end of it holds nothing.
    // The torch is clicked: it holds nothing and is not replaced.
    let east = World::with(&[
        ([0, 64, 1], block("minecraft:torch")),
        ([1, 64, 0], block("minecraft:stone")),
    ]);
    assert_eq!(
        put(&east, name, Direction::North, 0.0, false),
        Err(Refusal::Denied)
    );

    // From another plank in line, not from one across.
    for (facing, held) in [(Direction::North, true), (Direction::East, false)] {
        let next = set(wall, None, Some(facing));
        let world = World::with(&[([1, 64, 0], next), ([0, 63, 0], block("minecraft:stone"))]);
        let placed = put(&world, name, Direction::Up, 0.0, false);
        assert_eq!(placed.is_ok(), held, "{facing:?}");
    }
}

#[test]
fn every_kind_of_sign_holds_water() {
    let water = block("minecraft:water");
    for (name, face, support, yaw) in [
        ("minecraft:oak_sign", Direction::South, [0, 64, -1], 180.0),
        (
            "minecraft:oak_hanging_sign",
            Direction::Down,
            [0, 65, 0],
            0.0,
        ),
        (
            "minecraft:oak_hanging_sign",
            Direction::South,
            [0, 64, -1],
            90.0,
        ),
    ] {
        let blocks = [(AT, water), (support, block("minecraft:stone"))];
        let placed = put(&World::with(&blocks), name, face, yaw, false).unwrap();
        let wet = placed.get(properties::WATERLOGGED);
        assert_eq!(wet, Some(true), "{name} {face:?}");
    }
}
