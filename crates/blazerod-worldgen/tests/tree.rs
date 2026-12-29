//! `tree` against vanilla 26.4.1: `data/tree.json` comes from the same Java program as
//! `data/plant.json` (see `plant.rs`), over a made-up terrain with more room.

use std::sync::Arc;

use blazerod_data::Block;
use blazerod_world::{ChunkPos, chunk::Chunk, section::Section};
use blazerod_worldgen::{
    feature::{Features, Level},
    random::{Random, XoroshiroRandom},
    region::{ProtoChunk, Region},
};
use serde_json::{Value, json};

mod common;
mod features;
use features::{refused, state, with};

/// The same trunks, leaves, distances, updated neighbours, ticks and random draws as
/// vanilla, with vanilla's own trees without decorators and written ones.
#[test]
fn trees_match_vanilla() {
    features::places_as_vanilla("tree");
}

/// An oak with `value` in place of what `part` holds under `key`.
fn oak(part: &str, key: &str, value: Value) -> Value {
    let provider = |name: &str| json!({"id": format!("minecraft:{name}")});
    let mut tree = json!({
        "type": "tree",
        "decorators": [],
        "trunk_placer": {"type": "straight_trunk_placer", "base_height": 4,
            "height_rand_a": 2, "height_rand_b": 0},
        "foliage_placer": {"type": "blob_foliage_placer", "radius": 2, "offset": 0, "height": 3},
        "minimum_size": {"type": "two_layers_feature_size"},
        "trunk_provider": provider("oak_log"),
        "foliage_provider": provider("oak_leaves"),
        "below_trunk_provider": provider("dirt"),
    });
    tree[part][key] = value;
    tree
}

/// Numbers out of the ranges of vanilla's codecs, and a trunk too wide to be built,
/// are refused when read. A placer which is not written leaves the tree unwritten.
#[test]
fn hostile_trees_are_refused() {
    assert!(with(&[], oak("trunk_placer", "base_height", json!(4))).is_ok());
    for (part, key, value) in [
        ("trunk_placer", "base_height", json!(33)),
        ("trunk_placer", "height_rand_a", json!(-1)),
        ("trunk_placer", "trunk_width", json!(0)),
        ("foliage_placer", "radius", json!(17)),
        ("foliage_placer", "height", json!(2_000_000_000)),
        ("minimum_size", "upper_size", json!(17)),
    ] {
        refused(&[], oak(part, key, value), "invalid");
    }
    // The heights which the pines and the spruce draw are bounded too.
    for (name, key) in [
        ("spruce_foliage_placer", "trunk_height"),
        ("pine_foliage_placer", "height"),
        ("mega_pine_foliage_placer", "crown_height"),
    ] {
        for (value, ok) in [(24, true), (25, false), (-1, false)] {
            let mut tree = oak("foliage_placer", "type", json!(name));
            tree["foliage_placer"][key] = json!(value);
            if ok {
                assert!(with(&[], tree).is_ok(), "{name}");
            } else {
                refused(&[], tree, "invalid");
            }
        }
    }
    let wide = oak("trunk_placer", "trunk_width", json!(2_000_000_000));
    refused(&[], wide, "too long");
    refused(
        &[],
        oak("trunk_placer", "type", json!("bent_trunk_placer")),
        "unknown",
    );
    let bent = oak("trunk_placer", "type", json!("bending_trunk_placer"));
    assert_eq!(with(&[], bent).unwrap().unwritten(), ["minecraft:tree"]);
}

/// The numbers of the cherry placers are bounded as vanilla's codecs do.
#[test]
fn hostile_cherry_trees_are_refused() {
    let cherry = |part: &str, key: &str, value: Value| {
        let mut tree = oak("trunk_placer", "base_height", json!(7));
        tree["trunk_placer"] = json!({"type": "cherry_trunk_placer", "base_height": 7,
            "height_rand_a": 1, "height_rand_b": 0, "branch_count": 3,
            "branch_horizontal_length": 4, "branch_end_offset_from_top": 0,
            "branch_start_offset_from_top": {"min_inclusive": -4, "max_inclusive": -3}});
        tree["foliage_placer"] = json!({"type": "cherry_foliage_placer", "radius": 4, "offset": 0,
            "height": 5, "wide_bottom_layer_hole_chance": 0.25, "corner_hole_chance": 0.25,
            "hanging_leaves_chance": 0.2, "hanging_leaves_extension_chance": 0.3});
        tree[part][key] = value;
        tree
    };
    let range = |min: i32, max: i32| json!({"min_inclusive": min, "max_inclusive": max});
    assert!(with(&[], cherry("trunk_placer", "branch_count", json!(1))).is_ok());
    for (part, key, value) in [
        ("trunk_placer", "branch_count", json!(0)),
        ("trunk_placer", "branch_count", json!(4)),
        ("trunk_placer", "branch_horizontal_length", json!(1)),
        ("trunk_placer", "branch_horizontal_length", json!(17)),
        (
            "trunk_placer",
            "branch_horizontal_length",
            json!(2_000_000_000),
        ),
        (
            "trunk_placer",
            "branch_start_offset_from_top",
            range(-3, -3),
        ),
        (
            "trunk_placer",
            "branch_start_offset_from_top",
            range(-17, 0),
        ),
        ("trunk_placer", "branch_start_offset_from_top", range(-1, 1)),
        ("trunk_placer", "branch_end_offset_from_top", json!(17)),
        ("trunk_placer", "branch_end_offset_from_top", json!(-17)),
        ("foliage_placer", "height", json!(3)),
        ("foliage_placer", "height", json!(17)),
        ("foliage_placer", "corner_hole_chance", json!(1.5)),
        ("foliage_placer", "hanging_leaves_chance", json!(-0.5)),
    ] {
        refused(&[], cherry(part, key, value), "invalid");
    }
}

/// The numbers of the poplar placers are bounded as vanilla's codecs do.
#[test]
fn hostile_poplar_trees_are_refused() {
    let poplar = |part: &str, key: &str, value: Value| {
        let mut tree = oak("trunk_placer", "base_height", json!(7));
        tree["trunk_placer"] = json!({"type": "poplar_trunk_placer", "base_height": 7,
            "height_rand_a": 4, "height_rand_b": 0, "trunk_height_above_branches": 4,
            "branch_amount": 2});
        tree["foliage_placer"] = json!({"type": "poplar_foliage_placer", "radius": 6,
            "offset": 0, "height": 5, "side_hole_chance": 0.15});
        tree[part][key] = value;
        tree
    };
    assert!(with(&[], poplar("trunk_placer", "branch_amount", json!(4))).is_ok());
    for (part, key, value) in [
        ("trunk_placer", "trunk_height_above_branches", json!(-1)),
        ("trunk_placer", "trunk_height_above_branches", json!(9)),
        ("trunk_placer", "branch_amount", json!(0)),
        ("trunk_placer", "branch_amount", json!(2_000_000_000)),
        ("foliage_placer", "height", json!(4)),
        ("foliage_placer", "height", json!(17)),
        ("foliage_placer", "side_hole_chance", json!(1.5)),
    ] {
        refused(&[], poplar(part, key, value), "invalid");
    }
}

/// A decorator's numbers are bounded as vanilla's codecs do, or more tightly, and its
/// tries are counted as work. One which is not written leaves the tree unwritten.
#[test]
fn hostile_decorators_are_refused() {
    let with_one = |decorator: Value| {
        let mut tree = oak("trunk_placer", "base_height", json!(4));
        tree["decorators"] = json!([decorator]);
        tree
    };
    let on_ground = |key: &str, value: Value| {
        let mut decorator = json!({"type": "place_on_ground",
            "block_state_provider": {"id": "minecraft:poppy"}});
        decorator[key] = value;
        with_one(decorator)
    };
    assert!(with(&[], on_ground("radius", json!(64))).is_ok());
    for (key, value) in [("radius", 65), ("height", -1), ("tries", 0)] {
        refused(&[], on_ground(key, json!(value)), "invalid");
    }
    refused(&[], on_ground("tries", json!(2_000_000_000)), "too long");
    // A provider whose cost fills 64 bits makes no sum overflow.
    let mut test = json!({"type": "true"});
    for _ in 0..5 {
        test = json!({"type": "volume_match", "min": [-16, -16, -16], "max": [16, 16, 16],
            "match": test});
    }
    let costly = json!({"type": "rule_based",
        "rules": [{"if_true": test, "then": {"id": "minecraft:poppy"}}]});
    let decorators = [
        json!({"type": "alter_ground", "provider": costly}),
        json!({"type": "place_on_ground", "tries": 1_000_000, "block_state_provider": costly}),
        json!({"type": "attached_to_logs", "probability": 1.0, "directions": ["up"],
            "block_provider": costly}),
        json!({"type": "attached_to_leaves", "probability": 1.0, "directions": ["down"],
            "block_provider": costly, "exclusion_radius_xz": 1, "exclusion_radius_y": 1,
            "required_empty_blocks": 1}),
    ];
    let mut trees: Vec<_> = decorators.map(with_one).into();
    for key in ["trunk_provider", "foliage_provider"] {
        let mut tree = oak("trunk_placer", "base_height", json!(4));
        tree[key] = costly.clone();
        trees.push(tree);
    }
    trees.push(
        json!({"type": "fallen_tree", "trunk_provider": costly, "log_length": 4,
        "stump_decorators": [], "log_decorators": []}),
    );
    for tree in trees {
        let placed = json!({"type": "sequence",
            "features": [{"feature": tree, "placement": []}]});
        refused(&[], placed, "too long");
    }
    for kind in ["cocoa", "leave_vine", "beehive", "shelf_mushroom"] {
        for probability in [-0.5, 1.5] {
            let decorator = json!({"type": kind, "probability": probability});
            refused(&[], with_one(decorator), "invalid");
        }
    }
    refused(&[], with_one(json!({"type": "garland"})), "unknown");
    let moss = with_one(json!({"type": "pale_moss"}));
    assert_eq!(with(&[], moss).unwrap().unwritten(), ["minecraft:tree"]);
}

/// The numbers of a fallen tree and of the attached decorators are bounded as vanilla's
/// codecs do, and their work is counted.
#[test]
fn hostile_fallen_trees_are_refused() {
    let fallen = |length: Value, decorator: Value| {
        json!({"type": "fallen_tree", "trunk_provider": {"id": "minecraft:oak_log"},
            "log_length": length, "stump_decorators": [], "log_decorators": [decorator]})
    };
    let attached = |kind: &str, key: &str, value: Value| {
        let mut decorator = json!({"type": kind, "probability": 1.0, "directions": ["up"],
            "block_provider": {"id": "minecraft:poppy"}, "exclusion_radius_xz": 16,
            "exclusion_radius_y": 16, "required_empty_blocks": 16});
        decorator[key] = value;
        decorator
    };
    let logs = |key: &str, value: Value| attached("attached_to_logs", key, value);
    let ok = logs("probability", json!(0.5));
    assert!(with(&[], fallen(json!(16), ok.clone())).is_ok());
    for length in [json!(17), json!(-1)] {
        refused(&[], fallen(length, ok.clone()), "invalid log_length");
    }
    for directions in [json!([]), json!(["sideways"]), json!(vec!["up"; 65])] {
        let decorator = logs("directions", directions);
        refused(&[], fallen(json!(4), decorator), "invalid directions");
    }
    for (key, value) in [
        ("exclusion_radius_xz", 17),
        ("exclusion_radius_y", -1),
        ("required_empty_blocks", 0),
    ] {
        let decorator = attached("attached_to_leaves", key, json!(value));
        refused(&[], fallen(json!(4), decorator), "invalid");
    }
    let tries = json!({"type": "place_on_ground", "tries": 2_000_000_000,
        "block_state_provider": {"id": "minecraft:poppy"}});
    let endless = json!({"type": "sequence", "features": [{"feature": fallen(json!(4), tries),
        "placement": []}]});
    refused(&[], endless, "too long");
    // Decorators with nothing to decorate count too: a fallen tree has no leaves.
    let mut idle = fallen(json!(4), ok);
    idle["log_decorators"] = json!(vec![
        json!({"type": "leave_vine", "probability": 1.0});
        20_000
    ]);
    let often = |feature: Value| {
        json!({"type": "sequence", "features": [{"feature": feature,
            "placement": [{"type": "count", "count": 256}]}]})
    };
    assert!(with(&[], idle.clone()).is_ok());
    refused(&[], often(often(idle)), "too long");
    let fungi = fallen(json!(4), json!({"type": "pale_moss"}));
    let features = with(&[], fungi).unwrap();
    assert_eq!(features.unwritten(), ["minecraft:fallen_tree"]);
}

/// A vine beside a new trunk keeps its upper face where the block over it has a full
/// top, whatever its underside: the block vanilla looks at from there.
#[test]
fn a_vine_beside_a_trunk_holds_above_by_the_top_of_the_block() {
    let mut tree = oak("trunk_placer", "base_height", json!(8));
    tree["minimum_size"]["upper_size"] = json!(0);
    let features = with(&[], tree).unwrap();
    for (half, held) in [("top", "true"), ("bottom", "false")] {
        let mut chunks: [ProtoChunk; 9] = std::array::from_fn(|i| {
            let pos = ChunkPos {
                x: i as i32 % 3 - 1,
                z: i as i32 / 3 - 1,
            };
            let sections = (0..24).map(|_| Arc::new(Section::new(0, 1))).collect();
            ProtoChunk::new(Chunk::new(pos, -64, sections))
        });
        let mut region = Region::new(&mut chunks);
        let vine = state("vine").with_property("west", "true").unwrap();
        let vine = vine.with_property("up", "true").unwrap();
        region.set_block([9, 1, 8], vine, 2);
        let slab = state("oak_slab").with_property("type", half).unwrap();
        region.set_block([9, 2, 8], slab, 2);
        let mut random = Random::Xoroshiro(XoroshiroRandom::new(1));
        let kind = features.kind(features.steps()[0][0]);
        assert!(kind.place(&mut region, &mut random, [8, 0, 8]));
        let expected = vine.with_property("up", held).unwrap();
        assert_eq!(region.block([9, 1, 8]), expected, "{half}");
    }
}

/// A shelf mushroom grows on a trunk, but not where water is beside its place.
#[test]
fn no_shelf_mushroom_grows_by_water() {
    let mut tree = oak("trunk_placer", "base_height", json!(8));
    tree["minimum_size"]["upper_size"] = json!(0);
    tree["decorators"] = json!([{"type": "shelf_mushroom", "probability": 1.0}]);
    let features = with(&[], tree).unwrap();
    let mut mushrooms = [0, 0];
    for (wet, found) in mushrooms.iter_mut().enumerate() {
        for seed in 0..16 {
            let mut chunks: [ProtoChunk; 9] = std::array::from_fn(|i| {
                let pos = ChunkPos {
                    x: i as i32 % 3 - 1,
                    z: i as i32 / 3 - 1,
                };
                let sections = (0..24).map(|_| Arc::new(Section::new(0, 1))).collect();
                ProtoChunk::new(Chunk::new(pos, -64, sections))
            });
            let mut region = Region::new(&mut chunks);
            let around = || (6..=10).flat_map(|x| (6..=10).map(move |z| [x, z]));
            let ring = around().filter(|[x, z]| (x - 8_i32).abs() == 2 || (z - 8_i32).abs() == 2);
            for [x, z] in ring.filter(|_| wet == 1) {
                for y in 0..5 {
                    region.set_block([x, y, z], state("water"), 2);
                }
            }
            let mut random = Random::Xoroshiro(XoroshiroRandom::new(seed));
            let kind = features.kind(features.steps()[0][0]);
            assert!(kind.place(&mut region, &mut random, [8, 0, 8]));
            for [x, z] in around() {
                let here = |y| region.block([x, y, z]).block() == Block::SHELF_MUSHROOM;
                *found += (0..8).filter(|&y| here(y)).count();
            }
        }
    }
    assert!(mushrooms[0] > 0 && mushrooms[1] == 0, "{mushrooms:?}");
}

/// The blocks one tree of this file looks at, built in the open from `y` 0.
fn visits(tree: Value) -> u64 {
    looked_at(&with(&[], tree).unwrap())
}

fn looked_at(features: &Features) -> u64 {
    let mut chunks: [ProtoChunk; 9] = std::array::from_fn(|i| {
        let pos = ChunkPos {
            x: i as i32 % 3 - 1,
            z: i as i32 / 3 - 1,
        };
        let sections = (0..24).map(|_| Arc::new(Section::new(0, 1))).collect();
        ProtoChunk::new(Chunk::new(pos, -64, sections))
    });
    let mut region = Region::new(&mut chunks);
    let mut random = Random::Xoroshiro(XoroshiroRandom::new(1));
    let kind = features.kind(features.steps()[0][0]);
    assert!(kind.place(&mut region, &mut random, [8, 0, 8]));
    region.tree_visits()
}

/// The columns and the rows of one tree are bounded together. The widest trunk of
/// this height which is accepted stays under the limit of 524,288 blocks.
#[test]
fn the_widest_tree_accepted_stays_under_the_limit() {
    let wide = |width: i32| {
        let mut tree = oak("trunk_placer", "base_height", json!(32));
        tree["trunk_placer"]["height_rand_a"] = json!(0);
        tree["trunk_placer"]["trunk_width"] = json!(width);
        tree
    };
    let looked = visits(wide(125));
    assert!((500_000..=1 << 19).contains(&looked), "{looked}");
    for width in [126, 400, 2100] {
        refused(&[], wide(width), "too long");
    }
    // One placed feature may build only a few of them in a chunk.
    let many = |count: u32| {
        with(
            &[],
            json!({"type": "sequence", "features": [{"feature": wide(125),
                "placement": [{"type": "count", "count": count}]}]}),
        )
    };
    assert!(many(10).is_ok());
    assert!(many(11).is_err());
}

/// The limit is one for all placers: for every trunk with every foliage, the largest
/// of a few sizes which is accepted stays under it. The debug assertion of the tree
/// holds what each looked at under its own bound.
#[test]
fn every_placer_stays_under_the_limit() {
    let trunks = [
        "straight",
        "fancy",
        "forking",
        "dark_oak",
        "giant",
        "mega_jungle",
        "cherry",
        "poplar",
    ];
    let crowns = [
        "blob",
        "fancy",
        "bush",
        "spruce",
        "pine",
        "acacia",
        "dark_oak",
        "jungle",
        "mega_pine",
        "cherry",
        "poplar",
    ];
    for trunk in trunks {
        for crown in crowns {
            // The tallest trunk and the widest foliage which vanilla's codecs read,
            // then smaller ones.
            let accepted =
                [(32, 24, 16), (20, 4, 6), (6, 0, 2)]
                    .iter()
                    .find_map(|&(base, random, radius)| {
                        let mut tree = oak(
                            "trunk_placer",
                            "type",
                            json!(format!("{trunk}_trunk_placer")),
                        );
                        tree["trunk_placer"]["base_height"] = json!(base);
                        tree["trunk_placer"]["height_rand_a"] = json!(random);
                        tree["trunk_placer"]["height_rand_b"] = json!(random);
                        tree["foliage_placer"] = json!({
                            "type": format!("{crown}_foliage_placer"), "radius": radius,
                            "offset": 0, "height": radius, "trunk_height": 1,
                            "crown_height": radius,
                        });
                        // What the cherry placers read besides.
                        for (key, value) in [
                            ("branch_count", json!(3)),
                            ("branch_horizontal_length", json!(16)),
                            (
                                "branch_start_offset_from_top",
                                json!({"min_inclusive": -16, "max_inclusive": 0}),
                            ),
                            ("branch_end_offset_from_top", json!(16)),
                            ("trunk_height_above_branches", json!(8)),
                            ("branch_amount", json!(4)),
                        ] {
                            tree["trunk_placer"][key] = value;
                        }
                        if crown == "poplar" {
                            tree["foliage_placer"]["height"] = json!(radius.max(5));
                            tree["foliage_placer"]["side_hole_chance"] = json!(0.0);
                        }
                        if crown == "cherry" {
                            tree["foliage_placer"]["height"] = json!(radius.max(4));
                            for key in [
                                "wide_bottom_layer_hole_chance",
                                "corner_hole_chance",
                                "hanging_leaves_chance",
                                "hanging_leaves_extension_chance",
                            ] {
                                tree["foliage_placer"][key] = json!(1.0);
                            }
                        }
                        with(&[], tree).ok()
                    });
            let features = accepted.unwrap_or_else(|| panic!("{trunk} {crown}: none"));
            let looked = looked_at(&features);
            assert!(looked <= 1 << 19, "{trunk} {crown}: {looked}");
        }
    }
}
