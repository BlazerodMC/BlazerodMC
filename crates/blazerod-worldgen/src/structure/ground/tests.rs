use super::super::{
    Piece,
    jigsaw::{Named, Part},
    layout::Junction,
    template::Rotation,
};
use super::*;

/// A start of pieces only: nothing else of one shapes the ground.
fn start(pieces: Vec<Piece>) -> Start {
    Start {
        structure: 0,
        chunk: [0, 0],
        references: 0,
        pieces,
    }
}

fn piece(
    [min, max]: [[i32; 3]; 2],
    projection: Projection,
    ground_delta: i32,
    junctions: &[[i32; 3]],
) -> Piece {
    let junction = |&source: &[i32; 3]| Junction {
        source,
        delta_y: 0,
        projection,
    };
    let part = Part {
        element: Named::Feature("minecraft:pile_hay".into()),
        projection,
        position: min,
        rotation: Rotation::None,
        ground_delta,
        junctions: junctions.iter().map(junction).collect(),
        waterlogging: true,
    };
    Piece::jigsaw(part, BoundingBox { min, max })
}

/// `vectors.txt` holds what vanilla's `Beardifier` adds, asked of the class itself: a
/// chunk and its adaptation (`C`), its rigid pieces (`R`) and junctions (`J`), then
/// blocks with the bits of the value there (`P`).
#[test]
fn the_ground_is_shaped_as_vanilla_shapes_it() {
    let mut adaptation = TerrainAdjustment::None;
    let mut chunk = [0, 0];
    let (mut rigid, mut junctions) = (Vec::new(), Vec::new());
    let mut ground = None;
    let [mut cases, mut checked, mut changed] = [0; 3];
    for line in include_str!("vectors.txt").lines() {
        let mut words = line.split(' ');
        let kind = words.next().unwrap();
        let numbers: Vec<i32> = words.clone().map_while(|w| w.parse().ok()).collect();
        match kind {
            "C" => {
                cases += 1;
                (rigid, junctions, ground) = (Vec::new(), Vec::new(), None);
                chunk = [numbers[0], numbers[1]];
                adaptation = match words.nth(2).unwrap() {
                    "bury" => TerrainAdjustment::Bury,
                    "beard_thin" => TerrainAdjustment::BeardThin,
                    "beard_box" => TerrainAdjustment::BeardBox,
                    "encapsulate" => TerrainAdjustment::Encapsulate,
                    other => panic!("{other}"),
                };
            }
            "R" => {
                let n = |i: usize| numbers[i];
                let bounds = [[n(0), n(1), n(2)], [n(3), n(4), n(5)]];
                rigid.push(piece(bounds, Projection::Rigid, n(6), &[]));
            }
            "J" => junctions.push([numbers[0], numbers[1], numbers[2]]),
            "P" => {
                let ground = ground.get_or_insert_with(|| {
                    // Junctions come with a piece; this one is no rigid one.
                    let mut pieces = rigid.clone();
                    if !junctions.is_empty() {
                        let [x, z] = chunk.map(|c| c * 16);
                        let bounds = [[x, 0, z], [x, 0, z]];
                        let matching = Projection::TerrainMatching;
                        pieces.push(piece(bounds, matching, 1, &junctions));
                    }
                    Ground::new([(&start(pieces), adaptation)], chunk).unwrap()
                });
                let block = [numbers[0], numbers[1], numbers[2]];
                let wanted = u32::from_str_radix(words.nth(3).unwrap(), 16).unwrap();
                let found = ground.density(block);
                assert_eq!(
                    found.to_bits(),
                    wanted,
                    "{found} at {block:?}, case {cases}"
                );
                checked += 1;
                changed += usize::from(wanted != 0);
            }
            other => panic!("{other}"),
        }
    }
    assert_eq!((cases, checked), (48, 48 * 64));
    assert!(changed > checked / 3, "{changed}");
}

/// A block which a piece close to the chunk changes, asked with the piece at `offset`
/// from the north west corner of the chunk `[2, -3]`.
fn kept(offset: [i32; 2], projection: Projection, junctions: &[[i32; 2]]) -> Option<Ground> {
    let [x, z] = [32 + offset[0], -48 + offset[1]];
    let junctions: Vec<_> = junctions
        .iter()
        .map(|[dx, dz]| [32 + dx, 70, -48 + dz])
        .collect();
    let bounds = [[x, 64, z], [x, 66, z]];
    let start = start(vec![piece(bounds, projection, 1, &junctions)]);
    Ground::new([(&start, TerrainAdjustment::BeardThin)], [2, -3])
}

#[test]
fn pieces_and_junctions_are_taken_from_twelve_blocks_around() {
    let rigid = Projection::Rigid;
    for (near, far) in [
        ([-12, 0], [-13, 0]),
        ([27, 0], [28, 0]),
        ([0, -12], [0, -13]),
        ([0, 27], [0, 28]),
    ] {
        assert!(kept(near, rigid, &[]).is_some(), "{near:?}");
        assert!(kept(far, rigid, &[]).is_none(), "{far:?}");
    }
    // Junctions, of a piece which is near: one block less on every side.
    let matching = Projection::TerrainMatching;
    for (near, far) in [
        ([-11, 0], [-12, 0]),
        ([26, 0], [27, 0]),
        ([0, -11], [0, -12]),
        ([0, 26], [0, 27]),
    ] {
        assert!(kept([0, 0], matching, &[near]).is_some(), "{near:?}");
        assert!(kept([0, 0], matching, &[far]).is_none(), "{far:?}");
    }
}

#[test]
fn only_rigid_pieces_of_adapting_structures_shape_the_ground() {
    assert!(kept([0, 0], Projection::TerrainMatching, &[]).is_none());
    let rigid = piece(
        [[0, 64, 0], [4, 66, 4]],
        Projection::Rigid,
        1,
        &[[2, 65, 2]],
    );
    let start = start(vec![rigid]);
    assert!(Ground::new([(&start, TerrainAdjustment::None)], [0, 0]).is_none());
    assert!(Ground::new([], [0, 0]).is_none());
    // Ground under the floor, air over it, nothing 24 blocks away.
    let ground = Ground::new([(&start, TerrainAdjustment::BeardThin)], [0, 0]).unwrap();
    assert!(ground.density([2, 63, 2]) > 0.0);
    assert!(ground.density([2, 67, 2]) < 0.0);
    assert_eq!(ground.density([2, 90, 2]), 0.0);
}
