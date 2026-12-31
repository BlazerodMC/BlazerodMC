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

/// Bending trunks under leaves spread at random, and the root systems which place them from
/// a hollow below: the same blocks and draws as vanilla.
#[test]
fn azaleas_match_vanilla() {
    features::places_as_vanilla("azalea");
}

/// Mangroves: branching trunks held up by their roots, with what hangs from and lies under
/// them.
#[test]
fn mangroves_match_vanilla() {
    features::places_as_vanilla("mangrove");
}

/// Pale oaks with their hanging moss, the moss at their feet and their hearts, and the
/// patches of pale moss.
#[test]
fn pale_gardens_match_vanilla() {
    features::places_as_vanilla("pale");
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
    // Without the numbers of its own.
    let branching = oak(
        "trunk_placer",
        "type",
        json!("upwards_branching_trunk_placer"),
    );
    refused(&[], branching, "invalid");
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

/// The numbers of the bending trunk and of the leaves spread at random are bounded as
/// vanilla's codecs do; a radius of 0 drawn in, which vanilla fails on, is refused.
#[test]
fn hostile_azalea_trees_are_refused() {
    let azalea = |part: &str, key: &str, value: Value| {
        let mut tree = oak("trunk_placer", "base_height", json!(4));
        tree["trunk_placer"] = json!({"type": "bending_trunk_placer", "base_height": 5,
            "height_rand_a": 1, "height_rand_b": 2, "bend_length": 3});
        tree["foliage_placer"] = json!({"type": "random_spread_foliage_placer", "radius": 2,
            "offset": 1, "foliage_height": 3, "leaf_placement_attempts": 35});
        tree[part][key] = value;
        tree
    };
    let any = json!(2_000_000_000);
    assert!(with(&[], azalea("trunk_placer", "min_height_for_leaves", any)).is_ok());
    for (part, key, value) in [
        ("trunk_placer", "min_height_for_leaves", json!(0)),
        ("trunk_placer", "bend_length", json!(0)),
        ("trunk_placer", "bend_length", json!(65)),
        ("foliage_placer", "radius", json!(0)),
        ("foliage_placer", "radius", json!(17)),
        ("foliage_placer", "foliage_height", json!(0)),
        ("foliage_placer", "foliage_height", json!(513)),
        ("foliage_placer", "leaf_placement_attempts", json!(-1)),
        ("foliage_placer", "leaf_placement_attempts", json!(257)),
    ] {
        refused(&[], azalea(part, key, value), "invalid");
    }
    // With no attempt, a radius of 0 is never drawn in.
    let mut none = azalea("foliage_placer", "leaf_placement_attempts", json!(0));
    none["foliage_placer"]["radius"] = json!(0);
    assert!(with(&[], none).is_ok());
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
    let moss = |ground: f64| {
        with_one(json!({"type": "pale_moss", "leaves_probability": 0.5,
            "trunk_probability": 0.5, "ground_probability": ground}))
    };
    assert!(with(&[], moss(1.0)).is_ok());
    refused(&[], moss(1.5), "invalid");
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
        "bending",
        "upwards_branching",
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
        "random_spread",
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
                            ("bend_length", json!(64)),
                            // A branch at every log, of as many steps as the height.
                            ("extra_branch_steps", json!(2_000_000_000)),
                            ("extra_branch_length", json!(0)),
                            ("place_branch_per_log_probability", json!(1.0)),
                            (
                                "can_grow_through",
                                json!("#minecraft:mangrove_logs_can_grow_through"),
                            ),
                        ] {
                            tree["trunk_placer"][key] = value;
                        }
                        if crown == "random_spread" {
                            tree["foliage_placer"]["radius"] = json!(radius.max(1));
                            tree["foliage_placer"]["foliage_height"] = json!(512);
                            tree["foliage_placer"]["leaf_placement_attempts"] = json!(256);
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

/// A root system around `feature`, in numbers of our own.
fn root_system(feature: Value) -> Value {
    json!({
        "type": "root_system", "feature": feature,
        "allowed_tree_position": {"type": "matching_blocks", "blocks": "minecraft:air"},
        "allowed_vertical_water_for_tree": 1, "required_vertical_space_for_tree": 2,
        "level_test_distance": 0, "max_level_deviation": 1, "root_radius": 2,
        "root_placement_attempts": 1, "root_column_max_height": 7,
        "root_replaceable": "#minecraft:dirt",
        "root_state_provider": {"id": "minecraft:coarse_dirt"}, "hanging_root_radius": 4,
        "hanging_roots_vertical_span": 3, "hanging_root_placement_attempts": 1,
        "hanging_root_state_provider": {"id": "minecraft:hanging_roots"},
    })
}

/// A feature placed by another one, where it is.
fn here(feature: Value) -> Value {
    json!({"feature": feature, "placement": []})
}

#[test]
fn hostile_root_systems_are_refused() {
    let rooted = |key: &str, value: Value| {
        let mut json = root_system(here(json!({"type": "no_op"})));
        json[key] = value;
        json
    };
    assert!(with(&[], rooted("root_radius", json!(3))).is_ok());
    for (key, value) in [
        ("required_vertical_space_for_tree", 65),
        ("allowed_vertical_water_for_tree", 0),
        ("level_test_distance", 17),
        ("max_level_deviation", -1),
        ("root_radius", 0),
        ("root_placement_attempts", 257),
        ("root_column_max_height", 4097),
        ("hanging_root_radius", 0),
        ("hanging_roots_vertical_span", 17),
        ("hanging_root_placement_attempts", 0),
    ] {
        refused(&[], rooted(key, json!(value)), &format!("invalid {key}"));
    }
}

/// What it places may be tried at every height it climbs, and counts as much.
#[test]
fn a_root_system_counts_the_work_of_every_height() {
    let many = json!({"type": "count", "count": 256});
    let pumpkin = json!({"type": "simple_block", "to_place": {"id": "minecraft:pumpkin"}});
    let costly = json!({"feature": pumpkin,
        "placement": [many, many, {"type": "count", "count": 4}]});
    let mut json = root_system(costly);
    assert!(with(&[], json.clone()).is_ok());
    json["root_column_max_height"] = json!(4096);
    refused(&[], json, "too long");
}

/// Root systems around one another by their names, which are read once: the depth is that
/// of the kinds, not of the reading.
#[test]
fn a_root_system_is_one_deeper_than_what_it_places() {
    let names: Vec<String> = (1..=16).map(|i| format!("minecraft:rooted_{i}")).collect();
    let added: Vec<_> = (0..names.len())
        .map(|i| {
            let below = match i {
                0 => here(json!({"type": "no_op"})),
                _ => json!(names[i - 1]),
            };
            // One height each, or the work of fifteen of them is refused first.
            let mut system = root_system(below);
            system["root_column_max_height"] = json!(1);
            let json = here(system);
            ("worldgen/placed_feature", names[i].as_str(), json)
        })
        .collect();
    let all = |count: usize| json!({"type": "sequence", "features": names[..count]});
    assert!(with(&added, all(15)).is_ok());
    refused(&added, all(16), "too deeply");
}

/// Vanilla ends the climb over lava, and over what has no firm floor; no state is both lava
/// and solid, so here the second rule holds too.
#[test]
fn a_floor_of_lava_ends_the_climb() {
    let pumpkin = json!({"type": "simple_block", "to_place": {"id": "minecraft:pumpkin"}});
    let features = with(&[], root_system(here(pumpkin))).unwrap();
    let system = features.kind(features.steps()[0][0]);
    for (floor, grows) in [("stone", true), ("lava", false)] {
        let [air, stone, floor] = [state("air"), state("stone"), state(floor)];
        let mut chunks: [ProtoChunk; 9] = std::array::from_fn(|i| {
            let pos = ChunkPos {
                x: i as i32 % 3 - 1,
                z: i as i32 / 3 - 1,
            };
            // A hollow at 10, the floor over it, air, and a ceiling far up.
            features::chunk(pos, -64, 384, air, [0, 1], |_, y, _| match y {
                11 => floor,
                10 | 12..=29 => air,
                ..=9 | 30 => stone,
                _ => air,
            })
        });
        let mut region = Region::new(&mut chunks);
        let mut random = Random::Xoroshiro(XoroshiroRandom::new(1));
        assert!(system.place(&mut region, &mut random, [0, 10, 0]));
        let pumpkin = region.block([0, 12, 0]) == state("pumpkin");
        assert_eq!(pumpkin, grows);
    }
}

#[test]
fn hostile_mangroves_are_refused() {
    let entries = features::entries();
    let text = entries["worldgen/feature"]["minecraft:mangrove"]
        .as_str()
        .unwrap();
    let mangrove: Value = serde_json::from_str(text).unwrap();
    for (at, value) in [
        ("/root_placer/type", json!("other_root_placer")),
        (
            "/root_placer/mangrove_root_placement/max_root_width",
            json!(13),
        ),
        (
            "/root_placer/mangrove_root_placement/max_root_length",
            json!(65),
        ),
        (
            "/root_placer/mangrove_root_placement/random_skew_chance",
            json!(1.5),
        ),
        (
            "/root_placer/above_root_placement/above_root_placement_chance",
            json!(-0.5),
        ),
        ("/trunk_placer/extra_branch_steps", json!(0)),
        ("/trunk_placer/extra_branch_length", json!(-1)),
        ("/trunk_placer/place_branch_per_log_probability", json!(2)),
    ] {
        let mut tree = mangrove.clone();
        *tree.pointer_mut(at).unwrap() = value;
        assert!(with(&[], tree).is_err(), "{at}");
    }
    assert!(with(&[], mangrove).is_ok());
}

/// The patches of lush caves: moss on floors and ceilings, and clay with or without a pool.
#[test]
fn lush_cave_patches_match_vanilla() {
    features::places_as_vanilla("clay");
}

/// A heart is hidden among logs, so the shape update around the tree reaches it only from
/// a log which is not of the tree: there it asks for a tick (`CreakingHeartBlock`).
#[test]
fn a_heart_beside_a_log_of_the_world_asks_for_a_tick() {
    let mut tree = oak("trunk_placer", "base_height", json!(6));
    tree["decorators"] = json!([{"type": "creaking_heart", "probability": 1.0}]);
    let features = with(&[], tree).unwrap();
    let [air, log, dirt] = [state("air"), state("oak_log"), state("dirt")];
    let mut chunks: [ProtoChunk; 9] = std::array::from_fn(|i| {
        let pos = ChunkPos {
            x: i as i32 % 3 - 1,
            z: i as i32 / 3 - 1,
        };
        // Logs all around the one column the trunk grows in.
        features::chunk(pos, -64, 384, air, [0, 1], |x, y, z| match y {
            ..=9 => dirt,
            10..=30 if [x, z] != [0, 0] && x.abs() <= 1 && z.abs() <= 1 => log,
            _ => air,
        })
    });
    let mut region = Region::new(&mut chunks);
    let mut random = Random::Xoroshiro(XoroshiroRandom::new(1));
    let tree = features.kind(features.steps()[0][0]);
    assert!(tree.place(&mut region, &mut random, [0, 10, 0]));
    let heart = (10..30).find(|&y| region.block([0, y, 0]).block() == Block::CREAKING_HEART);
    let asked = chunks[4].block_ticks.iter();
    let asked: Vec<_> = asked
        .filter(|tick| tick.1 == Block::CREAKING_HEART)
        .collect();
    assert_eq!(asked.len(), 1);
    assert_eq!(Some(asked[0].0[1]), heart);
}

/// A patch of moss around `plant`, in numbers of our own.
fn patch(plant: Value) -> Value {
    json!({"type": "vegetation_patch", "surface": "floor", "depth": 2, "xz_radius": 3,
        "vertical_range": 4, "vegetation_chance": 0.4, "extra_edge_column_chance": 0.6,
        "extra_bottom_block_chance": 0.1, "ground_state": {"id": "minecraft:clay"},
        "replaceable": "#minecraft:dirt", "vegetation_feature": plant})
}

#[test]
fn hostile_vegetation_patches_are_refused() {
    let with_key = |key: &str, value: Value| {
        let mut json = patch(here(json!({"type": "no_op"})));
        json[key] = value;
        json
    };
    assert!(with(&[], with_key("xz_radius", json!(64))).is_ok());
    for (key, value) in [
        ("surface", json!("wall")),
        ("depth", json!(0)),
        ("depth", json!(129)),
        ("xz_radius", json!(65)),
        ("xz_radius", json!(-1)),
        ("vertical_range", json!(0)),
        ("vertical_range", json!(257)),
        ("vegetation_chance", json!(1.5)),
        ("extra_edge_column_chance", json!(-0.5)),
        ("extra_bottom_block_chance", json!(2)),
    ] {
        refused(&[], with_key(key, value), &format!("invalid {key}"));
    }
    // What grows on it may be tried in every column.
    let many = json!({"type": "count", "count": 256});
    let pumpkin = json!({"type": "simple_block", "to_place": {"id": "minecraft:pumpkin"}});
    let costly = json!({"feature": pumpkin,
        "placement": [many, many, {"type": "count", "count": 4}]});
    let mut wide = patch(costly);
    wide["xz_radius"] = json!(0);
    assert!(with(&[], wide.clone()).is_ok());
    wide["xz_radius"] = json!(64);
    refused(&[], wide, "too long");
}

/// The patch a tree lays at its foot counts in its depth, and a patch whose plant is that
/// tree again ends at loading.
#[test]
fn a_tree_is_deeper_than_the_patch_of_its_moss() {
    let mut tree = oak("trunk_placer", "base_height", json!(4));
    tree["decorators"] = json!([{"type": "pale_moss", "leaves_probability": 0.0,
        "trunk_probability": 0.0, "ground_probability": 1.0}]);
    // By their names, which are read once: the depth is that of the kinds.
    let names: Vec<String> = (0..=14).map(|i| format!("minecraft:mossy_{i}")).collect();
    let added: Vec<_> = (0..names.len())
        .map(|i| {
            let feature = match i {
                0 => tree.clone(),
                _ => json!({"type": "sequence", "features": [names[i - 1]]}),
            };
            ("worldgen/placed_feature", names[i].as_str(), here(feature))
        })
        .collect();
    let all = |count: usize| json!({"type": "sequence", "features": names[..count]});
    assert!(with(&added, all(14)).is_ok());
    refused(&added, all(15), "too deeply");
    // The patch of the data whose plant is a tree which lays the patch.
    let again = patch(here(tree.clone()));
    let added = [("worldgen/feature", "minecraft:pale_moss_patch", again)];
    refused(&added, tree, "too deeply");
}

/// The rooms with a spawner, their chests and the loot seeds of those, in stone with
/// narrow caves.
#[test]
fn monster_rooms_match_vanilla() {
    features::places_as_vanilla("dungeon");
}

/// Where the centre of a room cannot be replaced, there is a room without a spawner,
/// and nothing is drawn for what it would hold.
#[test]
fn a_room_around_bedrock_has_no_spawner() {
    let features = with(&[], json!({"type": "monster_room"})).unwrap();
    let room = features.kind(features.steps()[0][0]);
    for (centre, spawns) in [("stone", true), ("bedrock", false)] {
        let [air, stone, centre] = [state("air"), state("stone"), state(centre)];
        let mut chunks: [ProtoChunk; 9] = std::array::from_fn(|i| {
            let pos = ChunkPos {
                x: i as i32 % 3 - 1,
                z: i as i32 / 3 - 1,
            };
            // Rock, with a passage through the west wall of the room.
            features::chunk(pos, -64, 384, air, [0, 1], |x, y, z| match (x, y, z) {
                (..=0, 10 | 11, 0) if x < 0 => air,
                (0, 10, 0) => centre,
                _ => stone,
            })
        });
        let mut region = Region::new(&mut chunks);
        let mut random = Random::Xoroshiro(XoroshiroRandom::new(1));
        assert!(room.place(&mut region, &mut random, [0, 10, 0]));
        assert_eq!(!chunks[4].spawners.is_empty(), spawns);
    }
}

/// Amethyst geodes, and geodes of settings of our own.
#[test]
fn geodes_match_vanilla() {
    features::places_as_vanilla("geode");
}

/// Sizes which would reach past the neighbours of the chunk, or draw nothing.
#[test]
fn hostile_geodes_are_refused() {
    let stone = json!({"id": "minecraft:stone"});
    let geode = |key: &str, value: Value| {
        let mut geode = json!({"type": "geode", "invalid_blocks_threshold": 1, "blocks": {
            "filling_provider": stone, "inner_layer_provider": stone,
            "alternate_inner_layer_provider": stone, "middle_layer_provider": stone,
            "outer_layer_provider": stone, "inner_placements": [stone],
            "cannot_replace": [], "invalid_blocks": []}, "layers": {}, "crack": {}});
        geode[key] = value;
        geode
    };
    assert!(with(&[], geode("max_gen_offset", json!(32))).is_ok());
    for (key, value) in [
        ("max_gen_offset", json!(33)),
        ("min_gen_offset", json!(-2_000_000_000)),
        ("min_gen_offset", json!(17)),
        ("distribution_points", json!(21)),
        ("outer_wall_distance", json!(0)),
        ("noise_multiplier", json!(2.0)),
    ] {
        refused(&[], geode(key, value), "invalid");
    }
}

/// A geode looks at every block of its cube against every point, and that is counted: as
/// wide as allowed it may not be placed 256 times, as narrow as this it may.
#[test]
fn a_geode_too_often_is_refused() {
    let stone = json!({"id": "minecraft:stone"});
    let often = |reach: i32| {
        let geode = json!({"type": "geode", "invalid_blocks_threshold": 1,
            "min_gen_offset": -reach, "max_gen_offset": reach, "blocks": {
            "filling_provider": stone, "inner_layer_provider": stone,
            "alternate_inner_layer_provider": stone, "middle_layer_provider": stone,
            "outer_layer_provider": stone, "inner_placements": [stone],
            "cannot_replace": [], "invalid_blocks": []}, "layers": {}, "crack": {}});
        let placed = json!({"feature": geode,
            "placement": [{"type": "count", "count": 256}]});
        json!({"type": "sequence", "features": [placed]})
    };
    assert!(with(&[], often(1)).is_ok());
    refused(&[], often(32), "too long");
}

/// The corals of warm oceans, and both shapes drawn with features of our own.
#[test]
fn corals_match_vanilla() {
    features::places_as_vanilla("coral");
}

/// A shape of shapes costs as many times more, and is refused before it is placed.
#[test]
fn corals_of_corals_are_refused() {
    let block = json!({"type": "simple_block", "to_place": {"id": "minecraft:pumpkin"}});
    let coral =
        |of: &Value| json!({"type": "coral_tree", "feature": {"feature": of, "placement": []}});
    let mut shape = coral(&block);
    assert!(with(&[], shape.clone()).is_ok());
    for _ in 0..8 {
        shape = coral(&shape);
    }
    refused(&[], shape, "too");
}

/// A feature which does nothing still takes a call: shapes of it, and lists of those,
/// multiply the calls all the same.
#[test]
fn features_over_nothing_are_refused() {
    let placed = |of: Value| json!({"feature": of, "placement": []});
    let tree = |of: &str| json!({"type": "coral_tree", "feature": of});
    let claw = |of: &str| json!({"type": "coral_claw", "feature": of});
    let many = |of: &str| json!({"type": "sequence", "features": vec![of; 64]});
    for wrap in [&tree as &dyn Fn(&str) -> Value, &claw, &many] {
        // Each level by name, so that the data does not grow with the levels.
        let names: Vec<String> = (0..13).map(|i| format!("minecraft:nothing_{i}")).collect();
        let added: Vec<_> = (0..13)
            .map(|i| {
                let feature = match i {
                    0 => json!({"type": "no_op"}),
                    _ => wrap(&names[i - 1]),
                };
                (
                    "worldgen/placed_feature",
                    names[i].as_str(),
                    placed(feature),
                )
            })
            .collect();
        assert!(with(&added, wrap(&names[0])).is_ok());
        refused(&added, wrap(&names[12]), "too");
    }
}

/// A coral counts as one feature more in a chain of features which place each other.
#[test]
fn a_coral_too_deep_is_refused() {
    let names: Vec<String> = (0..16).map(|i| format!("minecraft:link_{i}")).collect();
    let added: Vec<_> = (0..16)
        .map(|i| {
            let feature = match i {
                0 => json!({"type": "no_op"}),
                _ => json!({"type": "sequence", "features": [names[i - 1]]}),
            };
            let placed = json!({"feature": feature, "placement": []});
            ("worldgen/placed_feature", names[i].as_str(), placed)
        })
        .collect();
    // The links are read in turn, then a coral placing the one of depth `over`.
    let chain = |over: usize| {
        let coral = json!({"type": "coral_tree", "feature": names[over]});
        let mut features: Vec<Value> = names[..=over].iter().map(|n| json!(n)).collect();
        features.push(json!({"feature": coral, "placement": []}));
        json!({"type": "sequence", "features": features})
    };
    assert!(with(&added, chain(14)).is_ok());
    refused(&added, chain(15), "too deeply");
}

#[test]
fn underwater_magma_matches_vanilla() {
    features::places_as_vanilla("magma");
}

/// The numbers have vanilla's bounds, and a wide cube laid often is too much work.
#[test]
fn odd_underwater_magma_is_refused() {
    let magma = |search: i32, radius: i32, chance: f64| {
        json!({"type": "underwater_magma", "floor_search_range": search,
            "placement_radius_around_floor": radius,
            "placement_probability_per_valid_position": chance})
    };
    assert!(with(&[], magma(512, 8, 1.0)).is_ok());
    refused(&[], magma(513, 1, 0.5), "floor_search_range");
    refused(&[], magma(5, 65, 0.5), "radius");
    refused(&[], magma(5, 1, 1.5), "probability");
    let often = |of: Value| {
        let placed = json!({"feature": of, "placement": [{"type": "count", "count": 256}]});
        json!({"type": "sequence", "features": [placed]})
    };
    assert!(with(&[], often(magma(5, 8, 0.5))).is_ok());
    refused(&[], often(magma(5, 64, 0.5)), "too long");
}

#[test]
fn multiface_growths_match_vanilla() {
    features::places_as_vanilla("multiface");
}

/// Only lichen and veins spread, and the numbers have vanilla's bounds.
#[test]
fn odd_multiface_growths_are_refused() {
    let growth = |name: &str, value: Value| {
        let mut json = json!({"type": "multiface_growth", "block": "minecraft:glow_lichen",
            "can_be_placed_on": ["minecraft:stone"]});
        json[name] = value;
        json
    };
    for (name, value) in [
        ("search_range", json!(64)),
        ("chance_of_spreading", json!(1.0)),
    ] {
        assert!(with(&[], growth(name, value)).is_ok());
    }
    for (name, value) in [
        ("block", json!("minecraft:vine")),
        ("search_range", json!(0)),
        ("search_range", json!(65)),
        ("chance_of_spreading", json!(1.5)),
        ("can_place_on_floor", json!(1)),
    ] {
        refused(&[], growth(name, value), name);
    }
}

/// A room is counted as the blocks it looks at.
#[test]
fn a_dungeon_too_often_is_refused() {
    let often = |of: Value| {
        let placed = json!({"feature": of, "placement": [{"type": "count", "count": 256}]});
        json!({"type": "sequence", "features": [placed]})
    };
    let rooms = often(often(json!({"type": "monster_room"})));
    assert!(with(&[], rooms.clone()).is_ok());
    refused(&[], often(rooms), "too long");
}

/// A patch is counted as the blocks it looks at.
#[test]
fn a_multiface_growth_too_often_is_refused() {
    let often = |of: Value| {
        let placed = json!({"feature": of, "placement": [{"type": "count", "count": 256}]});
        json!({"type": "sequence", "features": [placed]})
    };
    let growth = json!({"type": "multiface_growth", "block": "minecraft:glow_lichen",
        "can_be_placed_on": ["minecraft:stone"]});
    let patches = often(often(growth));
    assert!(with(&[], patches.clone()).is_ok());
    refused(&[], often(patches), "too long");
}

#[test]
fn speleothems_match_vanilla() {
    features::places_as_vanilla("speleothem");
}

/// Only blocks which grow as dripstone does may be grown, and a column is counted as the
/// blocks it looks at.
#[test]
fn odd_speleothems_are_refused() {
    let single = |pointed: &str| {
        json!({"type": "speleothem", "base_block": "minecraft:stone", "pointed_block": pointed,
            "replaceable_blocks": []})
    };
    refused(&[], single("minecraft:stone"), "pointed_block");
    let often = |of: Value, count: u32| {
        let placed = json!({"feature": of, "placement": [{"type": "count", "count": count}]});
        json!({"type": "sequence", "features": [placed]})
    };
    let thrice = |of: Value| often(often(often(of, 256), 256), 256);
    let column = thrice(single("minecraft:pointed_dripstone"));
    assert!(with(&[], often(column.clone(), 2)).is_ok());
    refused(&[], often(column, 4), "too long");
    let cluster = json!({"type": "speleothem_cluster", "base_block": "minecraft:stone",
        "pointed_block": "minecraft:pointed_dripstone", "replaceable_blocks": [],
        "floor_to_ceiling_search_range": 512, "height": 1, "radius": 128,
        "max_stalagmite_stalactite_height_diff": 0, "height_deviation": 1,
        "speleothem_block_layer_thickness": 0, "density": 1.0, "wetness": 0.0,
        "chance_of_speleothem_at_max_distance_from_center": 0.0,
        "max_distance_from_edge_affecting_chance_of_speleothem": 1,
        "max_distance_from_center_affecting_height_bias": 1});
    assert!(with(&[], cluster.clone()).is_ok());
    refused(&[], often(cluster, 256), "too long");
}

/// A pool never takes the place of the base block, nor of a pointed one.
#[test]
fn speleothem_pools_spare_their_blocks() {
    features::places_as_vanilla("speleothem_pool");
}

fn cluster_with(changes: &[(&str, Value)]) -> Value {
    let mut json = json!({"type": "speleothem_cluster", "base_block": "minecraft:stone",
        "pointed_block": "minecraft:pointed_dripstone", "replaceable_blocks": [],
        "floor_to_ceiling_search_range": 1, "height": 1, "radius": 10,
        "max_stalagmite_stalactite_height_diff": 0, "height_deviation": 1,
        "speleothem_block_layer_thickness": 0, "density": 1.0, "wetness": 0.0,
        "chance_of_speleothem_at_max_distance_from_center": 0.0,
        "max_distance_from_edge_affecting_chance_of_speleothem": 1,
        "max_distance_from_center_affecting_height_bias": 1});
    for (name, value) in changes {
        json[*name] = value.clone();
    }
    json
}

/// The layers and the heights of a cluster weigh, each on its own.
#[test]
fn a_thick_or_tall_cluster_is_counted() {
    let often = |changes: &[(&str, Value)]| {
        let placed = json!({"feature": cluster_with(changes), "placement": [{"type": "count", "count": 256}]});
        let inner = json!({"type": "sequence", "features": [placed]});
        let placed = json!({"feature": inner, "placement": [{"type": "count", "count": 64}]});
        json!({"type": "sequence", "features": [placed]})
    };
    assert!(with(&[], often(&[])).is_ok());
    for (name, value) in [
        ("speleothem_block_layer_thickness", 128),
        ("height", 128),
        ("max_stalagmite_stalactite_height_diff", 64),
    ] {
        refused(&[], often(&[(name, json!(value))]), "too long");
    }
}

/// Every setting has vanilla's bounds, at both ends.
#[test]
fn speleothem_settings_out_of_range_are_refused() {
    for (name, outside) in [
        ("floor_to_ceiling_search_range", [json!(0), json!(513)]),
        ("height", [json!(0), json!(129)]),
        ("radius", [json!(0), json!(129)]),
        (
            "max_stalagmite_stalactite_height_diff",
            [json!(-1), json!(65)],
        ),
        ("height_deviation", [json!(0), json!(65)]),
        ("speleothem_block_layer_thickness", [json!(-1), json!(129)]),
        ("density", [json!(-0.1), json!(2.1)]),
        ("wetness", [json!(-0.1), json!(2.1)]),
        (
            "chance_of_speleothem_at_max_distance_from_center",
            [json!(-0.1), json!(1.1)],
        ),
        (
            "max_distance_from_edge_affecting_chance_of_speleothem",
            [json!(0), json!(65)],
        ),
        (
            "max_distance_from_center_affecting_height_bias",
            [json!(0), json!(65)],
        ),
    ] {
        for value in outside {
            refused(
                &[],
                cluster_with(&[(name, value)]),
                &format!("invalid {name}"),
            );
        }
    }
    for name in [
        "chance_of_taller_generation",
        "chance_of_directional_spread",
        "chance_of_spread_radius2",
        "chance_of_spread_radius3",
    ] {
        for value in [-0.1, 1.1] {
            let mut json = json!({"type": "speleothem", "base_block": "minecraft:stone",
                "pointed_block": "minecraft:pointed_dripstone", "replaceable_blocks": []});
            json[name] = json!(value);
            refused(&[], json, &format!("invalid {name}"));
        }
    }
}

/// The column under an origin is counted, up to its whole search range.
#[test]
fn a_deep_magma_search_is_counted() {
    let often = |of: Value, count: u32| {
        let placed = json!({"feature": of, "placement": [{"type": "count", "count": count}]});
        json!({"type": "sequence", "features": [placed]})
    };
    let magma = json!({"type": "underwater_magma", "floor_search_range": 512,
        "placement_radius_around_floor": 0, "placement_probability_per_valid_position": 0.5});
    let many = often(often(magma, 256), 256);
    assert!(with(&[], many.clone()).is_ok());
    refused(&[], often(many, 64), "too long");
}

#[test]
fn large_speleothems_match_vanilla() {
    features::places_as_vanilla("large_speleothem");
}

fn large_with(changes: &[(&str, Value)]) -> Value {
    let mut json = json!({"type": "large_speleothem", "base_block": "minecraft:stone",
        "replaceable_blocks": [], "floor_to_ceiling_search_range": 1, "column_radius": 4,
        "height_scale": 1.0, "max_column_radius_to_cave_height_ratio": 0.5,
        "stalactite_bluntness": 1.0, "stalagmite_bluntness": 1.0, "wind_speed": 0.0,
        "min_radius_for_wind": 0, "min_bluntness_for_wind": 0.0});
    for (name, value) in changes {
        json[*name] = value.clone();
    }
    json
}

/// Every setting has vanilla's bounds, at both ends.
#[test]
fn large_speleothem_settings_out_of_range_are_refused() {
    for (name, inside, outside) in [
        (
            "floor_to_ceiling_search_range",
            [json!(1), json!(512)],
            [json!(0), json!(513)],
        ),
        (
            "column_radius",
            [json!(1), json!(16)],
            [json!(0), json!(17)],
        ),
        (
            "height_scale",
            [json!(0.0), json!(20.0)],
            [json!(-0.1), json!(20.1)],
        ),
        (
            "max_column_radius_to_cave_height_ratio",
            [json!(0.1), json!(1.0)],
            [json!(0.09), json!(1.1)],
        ),
        (
            "stalactite_bluntness",
            [json!(0.1), json!(10.0)],
            [json!(0.09), json!(10.1)],
        ),
        (
            "stalagmite_bluntness",
            [json!(0.1), json!(10.0)],
            [json!(0.09), json!(10.1)],
        ),
        (
            "wind_speed",
            [json!(0.0), json!(2.0)],
            [json!(-0.1), json!(2.1)],
        ),
        (
            "min_radius_for_wind",
            [json!(0), json!(100)],
            [json!(-1), json!(101)],
        ),
        (
            "min_bluntness_for_wind",
            [json!(0.0), json!(5.0)],
            [json!(-0.1), json!(5.1)],
        ),
    ] {
        for value in inside {
            assert!(with(&[], large_with(&[(name, value)])).is_ok(), "{name}");
        }
        for value in outside {
            refused(
                &[],
                large_with(&[(name, value)]),
                &format!("invalid {name}"),
            );
        }
    }
}

/// The cones weigh by the widest, the longest and the sharpest they can be, the search by
/// both ways. Each term of the settings below is far above one.
#[test]
fn large_speleothems_are_counted() {
    let often = |[first, second]: [u32; 2], changes: &[(&str, Value)]| {
        let placed = json!({"feature": large_with(changes), "placement": [{"type": "count", "count": first}]});
        let inner = json!({"type": "sequence", "features": [placed]});
        let placed = json!({"feature": inner, "placement": [{"type": "count", "count": second}]});
        json!({"type": "sequence", "features": [placed]})
    };
    // 2,068 of these cones are under the limit of the work and 2,070 over it.
    let uniform = |least: f64, most: f64| json!({"type": "uniform", "min_inclusive": least, "max_exclusive": most});
    let wide = json!({"type": "uniform", "min_inclusive": 1, "max_inclusive": 16});
    let base = [
        ("column_radius", wide),
        ("height_scale", uniform(0.5, 4.0)),
        ("stalactite_bluntness", uniform(0.5, 2.0)),
        ("stalagmite_bluntness", uniform(1.0, 2.0)),
        ("floor_to_ceiling_search_range", json!(512)),
    ];
    assert!(with(&[], often([44, 47], &base)).is_ok());
    refused(&[], often([90, 23], &base), "too long");
}

#[test]
fn templates_match_vanilla() {
    features::places_as_vanilla("template");
}

#[test]
fn icebergs_and_blue_ice_match_vanilla() {
    features::places_as_vanilla("iceberg");
}

/// An iceberg is counted as its two halves and holes, blue ice as its 200 tries.
#[test]
fn icebergs_and_blue_ice_are_counted() {
    let often = |of: &Value, [first, second]: [u32; 2]| {
        let placed = json!({"feature": of, "placement": [{"type": "count", "count": first}]});
        let inner = json!({"type": "sequence", "features": [placed]});
        let placed = json!({"feature": inner, "placement": [{"type": "count", "count": second}]});
        json!({"type": "sequence", "features": [placed]})
    };
    let iceberg = json!({"type": "iceberg", "state": "minecraft:packed_ice"});
    assert!(with(&[], often(&iceberg, [103, 104])).is_ok());
    refused(&[], often(&iceberg, [104, 104]), "too long");
    let blue = json!({"type": "blue_ice"});
    assert!(with(&[], often(&blue, [256, 256])).is_ok());
    let blue = often(&blue, [256, 256]);
    refused(&[], often(&blue, [6, 2]), "too long");
}

#[test]
fn fossils_match_vanilla() {
    features::places_as_vanilla("fossil");
}

#[test]
fn blobs_and_spikes_match_vanilla() {
    features::places_as_vanilla("blob");
}

#[test]
fn sculk_patches_match_vanilla() {
    features::places_as_vanilla("sculk");
}

fn sculk_patch(charges: i32, amount: i32, attempts: i32, growth: i32, spread: i32) -> Value {
    json!({"type": "sculk_patch", "charge_count": charges, "amount_per_charge": amount,
        "spread_attempts": attempts, "growth_rounds": growth, "spread_rounds": spread})
}

#[test]
fn hostile_sculk_patches_are_refused() {
    for ends in [[1, 1, 1, 0, 0], [32, 500, 64, 8, 8]] {
        let [charges, amount, attempts, growth, spread] = ends;
        let patch = sculk_patch(charges, amount, attempts, growth, spread);
        assert!(with(&[], patch).is_ok(), "{ends:?}");
    }
    let good = [1, 1, 1, 0, 0];
    for (part, past) in [[0, 33], [0, 501], [0, 65], [-1, 9], [-1, 9]]
        .iter()
        .enumerate()
    {
        for value in past {
            let mut ends = good;
            ends[part] = *value;
            let [charges, amount, attempts, growth, spread] = ends;
            let patch = sculk_patch(charges, amount, attempts, growth, spread);
            refused(&[], patch, "invalid");
        }
    }
}

#[test]
fn a_sculk_patch_counts_every_step_of_every_charge() {
    let many = |count: u32| {
        with(
            &[],
            json!({"type": "sequence", "features": [{"feature": sculk_patch(32, 500, 64, 8, 8),
                "placement": [{"type": "count", "count": count}]}]}),
        )
    };
    assert!(many(31).is_ok());
    assert!(many(32).is_err());
}

#[test]
fn crevasses_match_vanilla() {
    features::places_as_vanilla("crevasse");
}

/// A crevasse with every number at the given end.
fn crevasse(end: [f64; 10]) -> Value {
    let [
        width,
        length,
        footprint,
        cursor,
        column,
        twist,
        taper,
        turn,
        carve,
        fill,
    ] = end;
    let tag = |name: &str| json!({"type": "matching_block_tag", "tag": name});
    json!({"type": "crevasse", "max_width": width as i32, "max_length": length as i32,
        "min_footprint": footprint as i32, "cursor_surface_search_range": cursor as i32,
        "column_surface_search_range": column as i32, "twistiness": twist, "tapering": taper,
        "turn_factor": turn, "carve_depth": carve as i32, "fill_depth": fill as i32,
        "surface_block": {"id": "minecraft:ice"}, "fill_block": {"id": "minecraft:water"},
        "carvable_blocks": tag("minecraft:ice_crevasse_replaceables"),
        "acceptable_barrier": tag("minecraft:blocks_fluid_flow")})
}

const LEAST_CREVASSE: [f64; 10] = [2.0, 4.0, 1.0, 1.0, 1.0, 0.0, 0.0, 0.0, 1.0, 1.0];
const MOST_CREVASSE: [f64; 10] = [8.0, 16.0, 32.0, 64.0, 64.0, 16.0, 1.0, 1.0, 64.0, 64.0];

#[test]
fn hostile_crevasses_are_refused() {
    for ends in [LEAST_CREVASSE, MOST_CREVASSE] {
        assert!(with(&[], crevasse(ends)).is_ok(), "{ends:?}");
    }
    let below = [1.0, 3.0, 0.0, 0.0, 0.0, -0.5, -0.5, -0.5, 0.0, 0.0];
    let above = [9.0, 17.0, 33.0, 65.0, 65.0, 16.5, 1.5, 1.5, 65.0, 65.0];
    for past in [below, above] {
        for (part, value) in past.into_iter().enumerate() {
            let mut ends = LEAST_CREVASSE;
            ends[part] = value;
            let why = if part < 8 {
                "crevasse: invalid"
            } else {
                "invalid"
            };
            refused(&[], crevasse(ends), why);
        }
    }
}

#[test]
fn a_crevasse_counts_the_work_of_its_widest_cracks() {
    let many = |[first, second]: [u32; 2]| {
        let count = |count| json!({"type": "count", "count": count});
        with(
            &[],
            json!({"type": "sequence", "features": [{"feature": crevasse(MOST_CREVASSE),
                "placement": [count(first), count(second)]}]}),
        )
    };
    assert!(many([17, 17]).is_ok());
    assert!(many([29, 10]).is_err());
}

#[test]
fn huge_mushrooms_match_vanilla() {
    features::places_as_vanilla("mushroom");
}

fn mushroom(kind: &str, radius: i64) -> Value {
    let stem = json!({"id": "minecraft:mushroom_stem"});
    json!({"type": format!("huge_{kind}_mushroom"), "foliage_radius": radius,
        "cap_provider": stem, "stem_provider": stem,
        "can_place_on": {"type": "matching_block_tag", "tag": "minecraft:dirt"}})
}

#[test]
fn hostile_mushrooms_are_refused() {
    for kind in ["brown", "red"] {
        for radius in [0, 16] {
            assert!(with(&[], mushroom(kind, radius)).is_ok(), "{radius}");
        }
        for radius in [-1, 17] {
            refused(
                &[],
                mushroom(kind, radius),
                "huge mushroom: invalid foliage_radius",
            );
        }
    }
}

#[test]
fn a_huge_mushroom_counts_the_work_of_its_widest_cap() {
    let many = |[first, second]: [u32; 2]| {
        let count = |count| json!({"type": "count", "count": count});
        with(
            &[],
            json!({"type": "sequence", "features": [{"feature": mushroom("red", 16),
                "placement": [count(first), count(second)]}]}),
        )
    };
    assert!(many([256, 100]).is_ok());
    assert!(many([256, 256]).is_err());
}
