use std::{fs, path::Path};

use serde_json::Value;

use super::*;
use crate::{
    density::Registries,
    random::{LegacyRandom, Random, WorldgenRandom},
};

/// The ground of the vectors.
fn ground(x: i32, z: i32) -> i32 {
    64 + (x.div_euclid(7) * 3 + z.div_euclid(5) * 5).rem_euclid(11) - 5
}

const KINDS: [&str; 5] = ["desert", "plains", "savanna", "snowy", "taiga"];

fn villages() -> Pools {
    villages_with(None)
}

/// The pools of the villages, with every element of one projection if one is given.
fn villages_with(projection: Option<&str>) -> Pools {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/generated");
    let path = path.join("datapack_entries.json");
    let text = fs::read(path).expect("run `cargo xtask vanilla`");
    let mut entries: Value = serde_json::from_slice(&text).unwrap();
    if let Some(projection) = projection {
        let pools = entries["worldgen/template_pool"].as_object_mut().unwrap();
        for pool in pools.values_mut() {
            let text = pool.as_str().unwrap();
            let text = text.replace("rigid", projection);
            *pool = Value::String(text);
        }
    }
    let registries = Registries::from_entries(&entries).unwrap();
    let starts = KINDS.map(|kind| format!("village/{kind}/town_centers"));
    Pools::load(&registries, &starts.each_ref().map(String::as_str)).unwrap()
}

/// As `village_plains.json` and its likes.
fn config(pools: &Pools, kind: &str) -> Config {
    let start = format!("minecraft:village/{kind}/town_centers");
    Config {
        start_pool: pools.get(&start).unwrap().0,
        start_jigsaw: None,
        depth: 6,
        expansion_hack: true,
        on_ground: true,
        horizontal: 80,
        vertical: 4064,
        padding: [0, 0],
        aliases: Vec::new(),
    }
}

/// The layout as the program which drives vanilla's writes it.
fn written(pools: &Pools, layout: &Layout) -> String {
    let [x, y, z] = layout.center;
    let mut text = format!("{x},{y},{z};");
    for piece in &layout.pieces {
        let name = match &pools.pool(piece.pool).elements[usize::from(piece.element)] {
            Element::Template(piece) => piece.name.as_str(),
            _ => "feature",
        };
        let [x, y, z] = piece.position;
        let (min, max) = (piece.bounds.min, piece.bounds.max);
        text += &format!(
            "{name},{x},{y},{z},{},{},{},{},{},{},{},{}",
            piece.rotation as usize,
            min[0],
            min[1],
            min[2],
            max[0],
            max[1],
            max[2],
            piece.ground_delta
        );
        for junction in &piece.junctions {
            let [x, y, z] = junction.source;
            let projection = match junction.projection {
                Projection::Rigid => "rigid",
                Projection::TerrainMatching => "terrain_matching",
            };
            text += &format!(",{x}/{y}/{z}/{}/{projection}", junction.delta_y);
        }
        text.push(';');
    }
    text
}

const WORLD: [i32; 2] = [-64, 319];

/// The random a structure which starts in `chunk` draws its layout from.
fn random(seed: i64, chunk: [i32; 2]) -> WorldgenRandom {
    let mut random = WorldgenRandom::new(Random::Legacy(LegacyRandom::new(0)));
    random.set_large_feature_seed(seed, chunk[0], chunk[1]);
    random
}

fn lay_out(pools: &Pools, config: &Config, seed: i64, chunk: [i32; 2]) -> (Layout, i32) {
    let mut random = random(seed, chunk);
    let position = [chunk[0] * 16, 0, chunk[1] * 16];
    let all = |_| true;
    let layout = assemble(pools, config, position, WORLD, &mut random, ground, all).unwrap();
    (layout, random.next_int())
}

fn hash(text: &str) -> i64 {
    text.bytes().fold(0, |hash: i64, byte| {
        hash.wrapping_mul(31).wrapping_add(i64::from(byte))
    })
}

/// `vectors.txt`: 60 starts of each village by vanilla's own `JigsawStructure` over
/// [`ground`]: how many pieces, a hash of all of them with their junctions, and the
/// next number of the random.
#[test]
fn villages_are_laid_out_as_vanilla_lays_them_out() {
    let pools = villages();
    let mut checked = 0;
    for line in include_str!("vectors.txt").lines() {
        let words: Vec<&str> = line.split(' ').collect();
        let number = |i: usize| words[i].parse::<i64>().unwrap();
        let kind = words[1].trim_start_matches("minecraft:village_");
        let chunk = [number(3) as i32, number(4) as i32];
        let (layout, next) = lay_out(&pools, &config(&pools, kind), number(2), chunk);
        let text = written(&pools, &layout);
        let found = (layout.pieces.len() as i64, hash(&text), i64::from(next));
        assert_eq!(found, (number(5), number(6), number(7)), "{line}\n{text}");
        checked += 1;
    }
    assert_eq!(checked, 300);
}

/// `variants.txt`: `JigsawPlacement.addPieces` with what no village changes: no
/// expansion hack, sizes of 0, 2 and 20, a small box, a start jigsaw which is or is not
/// there, no ground to start on, the padding and one block past each end of it.
/// A line: pool; jigsaw; size; hack; ground; y; the two distances; the two paddings.
/// The lines which start with `T` have every element of every pool terrain-matching.
#[test]
fn other_settings_are_followed_as_vanilla_follows_them() {
    let pools = villages();
    let terrain = villages_with(Some("terrain_matching"));
    let mut checked = 0;
    for line in include_str!("variants.txt").lines() {
        let words: Vec<&str> = line.split(' ').collect();
        let number = |i: usize| words[i].parse::<i64>().unwrap();
        let pools = if words[0] == "T" { &terrain } else { &pools };
        let set: Vec<&str> = words[1].split(';').collect();
        let small = |i: usize| set[i].parse::<i32>().unwrap();
        let config = Config {
            start_pool: pools.get(set[0]).unwrap().0,
            start_jigsaw: (set[1] != "-").then(|| set[1].to_owned()),
            depth: small(2) as u32,
            expansion_hack: small(3) == 1,
            on_ground: small(4) == 1,
            horizontal: small(6),
            vertical: small(7),
            padding: [small(8), small(9)],
            aliases: Vec::new(),
        };
        let chunk = [number(3) as i32, number(4) as i32];
        let mut random = random(number(2), chunk);
        let position = [chunk[0] * 16, small(5), chunk[1] * 16];
        let layout = assemble(pools, &config, position, WORLD, &mut random, ground, |_| {
            true
        });
        let text = layout.as_ref().map(|layout| written(pools, layout));
        let (heights, tries) = layout
            .as_ref()
            .map_or((0, 0), |layout| (layout.cost.heights, layout.cost.tries));
        let count = layout.map_or(0, |layout| layout.pieces.len() as i64);
        let found = (count, hash(&text.unwrap_or_default()), random.next_int());
        let theirs = (number(5), number(6), number(7) as i32);
        assert_eq!(found, theirs, "{line}");
        eprintln!("COST {} {heights} {tries} {count}", set[0]);
        checked += 1;
    }
    assert_eq!(checked, 128);
}

#[test]
fn a_layout_stops_at_the_most_pieces_and_tries() {
    let pools = villages();
    let config = config(&pools, "plains");
    let within = |pieces, tries| {
        let limits = Limits { pieces, tries };
        let random = &mut random(1, [0, 0]);
        let all = |_| true;
        let (position, at) = ([0; 3], WORLD);
        assemble_within(limits, &pools, &config, position, at, random, ground, all).unwrap()
    };
    let whole = within(MAX_PIECES, MAX_TRIES);
    let all = (whole.pieces.len(), whole.cost.tries);
    assert!(all.0 > 50 && all.1 > 1000, "{all:?}");
    assert_eq!(within(20, MAX_TRIES).pieces.len(), 20);
    let few = within(MAX_PIECES, 100);
    assert_eq!(few.cost.tries, 100);
    assert!(few.pieces.len() < all.0);
}

fn joint() -> Joint {
    Joint {
        pos: [0; 3],
        front: "north",
        top: "up",
        rollable: false,
        name: Some("a:in"),
        target: "a:in",
        pool: "a:p",
        placement_priority: 0,
        selection_priority: 0,
    }
}

#[test]
fn a_jigsaw_takes_one_which_faces_it() {
    let source = joint();
    let other = Joint {
        front: "south",
        ..joint()
    };
    assert!(source.takes(&other));
    assert!(!source.takes(&joint()));
    let named = Joint {
        name: Some("a:other"),
        ..other
    };
    assert!(!source.takes(&named));
    assert!(source.takes(&Joint {
        name: None,
        ..other
    }));
    // A jigsaw which is not rollable keeps its top.
    let turned = Joint {
        top: "east",
        ..other
    };
    assert!(!source.takes(&turned));
    let rollable = Joint {
        rollable: true,
        ..source
    };
    assert!(rollable.takes(&turned));
    for (front, opposite, faced) in [
        ("down", "up", [0, -1, 0]),
        ("up", "down", [0, 1, 0]),
        ("north", "south", [0, 0, -1]),
        ("south", "north", [0, 0, 1]),
        ("west", "east", [-1, 0, 0]),
        ("east", "west", [1, 0, 0]),
    ] {
        let source = Joint { front, ..joint() };
        let other = Joint {
            front: opposite,
            ..joint()
        };
        assert!(source.takes(&other), "{front}");
        assert_eq!(source.faced(), faced);
        assert_eq!(source.rise(), faced[1]);
    }
}

#[test]
fn room_is_made_in_pieces_of_16_blocks_and_under() {
    let pools = villages();
    let mut config = config(&pools, "plains");
    assert!(makes_room(&config, 16));
    assert!(!makes_room(&config, 17));
    config.expansion_hack = false;
    assert!(!makes_room(&config, 1));
}

/// A jigsaw which names an alias takes its pieces from the pool this stands for, and
/// room is made for their height.
#[test]
fn a_jigsaw_is_joined_to_the_pool_its_alias_stands_for() {
    let pools = villages();
    let alias = |from: &str, to: &str| {
        let name = |kind: &str| format!("minecraft:village/{kind}");
        (name(from), name(to))
    };
    let names = |config: &Config| {
        let mut all = String::new();
        for seed in 0..5 {
            all += &written(&pools, &lay_out(&pools, config, seed, [0, 0]).0);
        }
        all
    };
    let plain = config(&pools, "plains");
    let aliased = Config {
        aliases: vec![alias("plains/streets", "desert/streets")],
        ..plain.clone()
    };
    let (before, after) = (names(&plain), names(&aliased));
    assert!(before.contains("village/plains/streets/"));
    assert!(!before.contains("village/desert/streets/"));
    assert!(after.contains("village/desert/streets/"));
    assert!(!after.contains("village/plains/streets/"));

    // The jigsaw of `joint` names `a:p`, and looks north from the middle of the box.
    let box_ = BoundingBox {
        min: [-1; 3],
        max: [1; 3],
    };
    let expansion = |aliases: Vec<(String, String)>| {
        let config = Config {
            aliases,
            ..plain.clone()
        };
        let assembly = Assembly {
            pools: &pools,
            config: &config,
            random: &mut LegacyRandom::new(0),
            height: ground,
            pieces: Vec::new(),
            free: Vec::new(),
            queue: Queue::default(),
            cost: Cost::default(),
            limits: LIMITS,
        };
        assembly.expansion(&[joint()], &box_)
    };
    let houses = pools.get("minecraft:village/plains/houses").unwrap().1;
    let fallback = pools.pool(houses.fallback).max_height;
    let tallest = houses.max_height.max(fallback);
    assert!(tallest > 0);
    let named = ("a:p".to_owned(), houses.name.clone());
    assert_eq!(expansion(vec![named]), tallest);
    assert_eq!(expansion(Vec::new()), 0);
}

#[test]
fn jigsaws_and_pieces_are_taken_by_priority() {
    let with = |selection_priority, placement_priority| Joint {
        selection_priority,
        placement_priority,
        ..joint()
    };
    let mut joints = [with(0, 1), with(5, 2), with(-1, 3), with(5, 4)];
    by_priority(&mut joints);
    assert_eq!(joints.map(|joint| joint.placement_priority), [2, 4, 1, 3]);

    let mut queue = Queue::default();
    assert!(queue.pop().is_none());
    for (piece, priority) in [(0, 0), (1, 2), (2, -1), (3, 2), (4, 0)] {
        queue.add((piece, 0, 0), priority);
    }
    let pop = |queue: &mut Queue| queue.pop().map(|entry| entry.0);
    assert_eq!(pop(&mut queue), Some(1));
    queue.add((5, 0, 0), 3);
    for piece in [5, 3, 0, 4, 2] {
        assert_eq!(pop(&mut queue), Some(piece));
    }
    assert_eq!(pop(&mut queue), None);
    // As vanilla's `SequencedPriorityIterator`: after another priority, it does not go
    // back to the smallest number there is.
    queue.add((6, 0, 0), i32::MIN);
    queue.add((7, 0, 0), 0);
    assert_eq!(pop(&mut queue), Some(7));
    assert_eq!(pop(&mut queue), None);
}

/// The padding of the world holds for what is joined as for the first piece, at both
/// ends: a limit at the lowest or highest block of a village leaves it as it is, and one
/// block further in leaves no piece past it.
#[test]
fn joined_pieces_stay_within_the_padding() {
    let pools = villages();
    let plains = config(&pools, "plains");
    let lay = |padding, seed| {
        let config = Config {
            padding,
            ..plains.clone()
        };
        let random = &mut random(seed, [0, 0]);
        assemble(&pools, &config, [0; 3], WORLD, random, ground, |_| true)
    };
    let low = |layout: &Layout| layout.pieces.iter().map(|p| p.bounds.min[1]).min();
    let high = |layout: &Layout| layout.pieces.iter().map(|p| p.bounds.max[1]).max();
    // A village which goes below and above its first piece.
    let (seed, free) = (0..200)
        .find_map(|seed| {
            let free = lay([0, 0], seed)?;
            let start = free.pieces[0].bounds;
            let beyond = low(&free)? < start.min[1] && high(&free)? > start.max[1];
            beyond.then_some((seed, free))
        })
        .unwrap();
    let (bottom, top) = (low(&free).unwrap(), high(&free).unwrap());
    let whole = written(&pools, &free);
    let (under, over) = (bottom - WORLD[0], WORLD[1] - top);
    assert_eq!(written(&pools, &lay([under, over], seed).unwrap()), whole);
    let raised = lay([under + 1, 0], seed).unwrap();
    assert!(low(&raised).unwrap() > bottom);
    let lowered = lay([0, over + 1], seed).unwrap();
    assert!(high(&lowered).unwrap() < top);
}

/// A template of the outposts, by the last part of its name.
fn outpost_piece(name: &str) -> crate::structure::pool::Piece {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/generated");
    let text = fs::read(path.join("datapack_entries.json")).expect("run `cargo xtask vanilla`");
    let entries: Value = serde_json::from_slice(&text).unwrap();
    let registries = Registries::from_entries(&entries).unwrap();
    let start = ["minecraft:pillager_outpost/base_plates"];
    let pools = Pools::load(&registries, &start).unwrap();
    let name = format!("minecraft:pillager_outpost/{name}");
    let both = ["base_plates", "features"].map(|pool| {
        let (_, pool) = pools
            .get(&format!("minecraft:pillager_outpost/{pool}"))
            .unwrap();
        pool
    });
    let mut pieces = both
        .iter()
        .flat_map(|pool| &pool.elements)
        .flat_map(Element::templates);
    pieces
        .find(|piece| piece.name == name)
        .expect("a template")
        .clone()
}

/// Of the templates of a list, the first alone gives the jigsaws; its box is the most
/// of them along each side.
#[test]
fn a_list_joins_by_its_first_template_and_covers_them_all() {
    let [first, second] = ["feature_cage1", "base_plate"].map(outpost_piece);
    let sizes = [first.template.size, second.template.size];
    let list = Element::List(Box::new([first, second]));
    let alone = Element::Template(Box::new(outpost_piece("feature_cage1")));
    let places = |element: &Element| {
        let mut random = Random::Legacy(LegacyRandom::new(1));
        let joints = joints(element, [0; 3], Rotation::None, &mut random);
        joints.iter().map(|joint| joint.pos).collect::<Vec<_>>()
    };
    assert_eq!(places(&list), places(&alone));
    assert!(!places(&list).is_empty());

    let most: [i32; 3] = std::array::from_fn(|a| i32::from(sizes[0][a].max(sizes[1][a])) - 1);
    let covered = bounds(&list, [0; 3], Rotation::None);
    assert_eq!(covered.max, most);
    assert_ne!(covered.max, bounds(&alone, [0; 3], Rotation::None).max);
}
