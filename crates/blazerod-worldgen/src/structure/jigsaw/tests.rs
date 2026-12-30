use std::sync::Arc;

use blazerod_data::{Block, BlockState, TEMPLATES};
use blazerod_world::{
    ChunkPos,
    chunk::Chunk,
    section::{Biomes, Blocks, Section},
};
use serde_json::json;

use super::*;
use crate::feature::Level;
use crate::random::LegacyRandom;
use crate::region::{ProtoChunk, Region};
use crate::structure::{PieceKind, pool::Placed};

/// As `village_plains.json`, with `key` replaced, or taken away for a null.
fn config(key: &str, value: Value) -> Result<Option<Config>, LoadError> {
    let mut json = json!({
        "max_distance_from_center": 80,
        "project_start_to_heightmap": "WORLD_SURFACE_WG",
        "size": 6,
        "start_height": {"absolute": 0},
        "start_pool": "minecraft:village/plains/town_centers",
        "use_expansion_hack": true,
    });
    let fields = json.as_object_mut().unwrap();
    if value.is_null() {
        fields.remove(key);
    } else {
        fields.insert(key.to_owned(), value);
    }
    Config::from_json(&json, TerrainAdjustment::BeardThin)
}

fn read_with(key: &str, value: Value) -> Config {
    config(key, value).unwrap().unwrap()
}

#[test]
fn a_village_is_read_as_its_file_says() {
    let read = read_with("size", json!(6));
    let expected = Config {
        start_pool: "minecraft:village/plains/town_centers".into(),
        start_jigsaw: None,
        start_height: 0,
        depth: 6,
        expansion_hack: true,
        on_ground: true,
        horizontal: 80,
        vertical: 80,
        padding: [0, 0],
    };
    assert_eq!(read, expected);
    assert_eq!(read_with("size", json!(20)).depth, 20);
    assert_eq!(read_with("size", json!(0)).depth, 0);
    assert_eq!(
        read_with("start_height", json!({"absolute": -7})).start_height,
        -7
    );
    assert!(!read_with("use_expansion_hack", json!(false)).expansion_hack);
    assert!(!read_with("project_start_to_heightmap", Value::Null).on_ground);
    let distance = |value| {
        let read = read_with("max_distance_from_center", value);
        [read.horizontal, read.vertical]
    };
    assert_eq!(distance(json!(116)), [116, 116]);
    assert_eq!(distance(json!({"horizontal": 1})), [1, 4064]);
    assert_eq!(distance(json!({"horizontal": 5, "vertical": 9})), [5, 9]);
    let padding = |value| read_with("dimension_padding", value).padding;
    assert_eq!(padding(json!(3)), [3, 3]);
    assert_eq!(padding(json!({"bottom": 2, "top": 4})), [2, 4]);
    assert_eq!(padding(json!({"top": 4})), [0, 4]);
    let jigsaw = read_with("start_jigsaw_name", json!("bottom"));
    assert_eq!(jigsaw.start_jigsaw.as_deref(), Some("minecraft:bottom"));
}

#[test]
fn a_structure_file_out_of_bounds_is_refused_and_one_unwritten_is_left() {
    for (key, value) in [
        ("start_pool", Value::Null),
        ("size", json!(21)),
        ("size", json!(-1)),
        ("max_distance_from_center", json!(0)),
        ("max_distance_from_center", json!(117)),
        ("max_distance_from_center", json!({"horizontal": 129})),
        (
            "max_distance_from_center",
            json!({"horizontal": 5, "vertical": 4065}),
        ),
        ("dimension_padding", json!(-1)),
        ("use_expansion_hack", Value::Null),
    ] {
        assert!(config(key, value.clone()).is_err(), "{key}: {value}");
    }
    // Without the ground to shape, 128 blocks are allowed.
    let mut json = json!({"start_pool": "a", "size": 1, "use_expansion_hack": false,
        "max_distance_from_center": 128, "start_height": {"absolute": 0}});
    let read = Config::from_json(&json, TerrainAdjustment::None);
    assert_eq!(read.unwrap().unwrap().horizontal, 128);
    for distance in [json!(129), json!({"horizontal": 129})] {
        json["max_distance_from_center"] = distance;
        assert!(Config::from_json(&json, TerrainAdjustment::None).is_err());
    }
    for (key, value) in [
        ("start_height", json!({"type": "minecraft:uniform"})),
        ("start_height", json!({"absolute": i64::MAX})),
        ("project_start_to_heightmap", json!("OCEAN_FLOOR_WG")),
        ("pool_aliases", json!([{"type": "minecraft:direct"}])),
        ("liquid_settings", json!("ignore_waterlogging")),
    ] {
        assert_eq!(config(key, value.clone()).unwrap(), None, "{key}: {value}");
    }
    assert!(config("pool_aliases", json!([])).unwrap().is_some());
    assert!(
        config("liquid_settings", json!("apply_waterlogging"))
            .unwrap()
            .is_some()
    );
}

fn part(element: Named, rotation: Rotation) -> Part {
    Part {
        element,
        projection: Projection::TerrainMatching,
        position: [100, 64, -200],
        rotation,
        ground_delta: -3,
        junctions: vec![Junction {
            source: [1, 2, 3],
            delta_y: -4,
            projection: Projection::Rigid,
        }],
    }
}

fn well(processors: Option<&str>, legacy: bool) -> Named {
    Named::Template {
        location: "minecraft:desert_well/well".into(),
        processors: processors.map(str::to_owned),
        legacy,
    }
}

fn written(part: &Part) -> Compound {
    let mut tag = Compound::new();
    write(&mut tag, part);
    tag
}

#[test]
fn a_piece_is_read_back_whole_turned_each_way() {
    let size = template::by_name("minecraft:desert_well/well")
        .unwrap()
        .size;
    let [x, y, z] = size.map(|size| i32::from(size) - 1);
    for (rotation, min, max) in [
        (Rotation::None, [0, 0, 0], [x, y, z]),
        (Rotation::Quarter, [-z, 0, 0], [0, y, x]),
        (Rotation::Half, [-x, 0, -z], [0, y, 0]),
        (Rotation::ThreeQuarters, [0, 0, -x], [z, y, 0]),
    ] {
        for element in [
            well(Some("minecraft:empty"), true),
            well(None, false),
            Named::Feature("minecraft:pile_hay".into()),
        ] {
            let feature = matches!(element, Named::Feature(_));
            let part = part(element, rotation);
            let tag = written(&part);
            let name = match rotation {
                Rotation::None => "NONE",
                Rotation::Quarter => "CLOCKWISE_90",
                Rotation::Half => "CLOCKWISE_180",
                Rotation::ThreeQuarters => "COUNTERCLOCKWISE_90",
            };
            assert_eq!(tag.get("rotation"), Some(&Tag::String(name.into())));
            let piece = read(&tag).unwrap();
            assert_eq!(piece.kind, PieceKind::Jigsaw(Box::new(part)));
            let (min, max) = if feature {
                ([0; 3], [0; 3])
            } else {
                (min, max)
            };
            let at = [100, 64, -200];
            assert_eq!(piece.bounds.min, std::array::from_fn(|a| at[a] + min[a]));
            assert_eq!(piece.bounds.max, std::array::from_fn(|a| at[a] + max[a]));
        }
    }
}

/// The written piece with one field of it, or of its element, changed.
fn changed(element: bool, key: &str, value: Option<Tag>) -> Option<Piece> {
    let part = part(well(Some("minecraft:empty"), false), Rotation::None);
    let tag = written(&part);
    let change = |tag: &Compound| {
        let mut changed = Compound::new();
        for (name, held) in tag.iter() {
            if name.to_string_lossy() != key {
                changed.insert(name.clone(), held.clone());
            }
        }
        if let Some(value) = value.clone() {
            changed.insert(key, value);
        }
        changed
    };
    if !element {
        return read(&change(&tag));
    }
    let Some(Tag::Compound(held)) = tag.get("pool_element") else {
        panic!("no element");
    };
    let mut whole = tag.clone();
    whole.insert("pool_element", Tag::Compound(change(held)));
    read(&whole)
}

#[test]
fn a_piece_which_cannot_be_built_is_not_read() {
    let string = |text: &str| Some(Tag::String(text.into()));
    assert!(changed(false, "junctions", None).is_some());
    for (element, key, value) in [
        (false, "pool_element", None),
        (false, "PosX", None),
        (false, "PosX", Some(Tag::Int(30_100_001))),
        (false, "PosY", Some(Tag::Int(-4097))),
        (false, "PosZ", Some(Tag::Int(i32::MIN))),
        (false, "rotation", string("SIDEWAYS")),
        (false, "ground_level_delta", None),
        (false, "ground_level_delta", Some(Tag::Int(4097))),
        (false, "ground_level_delta", Some(Tag::Int(i32::MIN))),
        (false, "junctions", Some(Tag::Int(1))),
        (true, "element_type", string("minecraft:list_pool_element")),
        (true, "location", string("minecraft:no/such")),
        (true, "processors", None),
        (true, "processors", Some(Tag::Int(1))),
        (true, "projection", string("floating")),
    ] {
        let found = changed(element, key, value.clone());
        assert!(found.is_none(), "{key}: {value:?}");
    }
    for (key, value) in [
        ("PosX", 30_100_000),
        ("PosY", -4096),
        ("ground_level_delta", -4096),
        ("ground_level_delta", 4096),
    ] {
        assert!(changed(false, key, Some(Tag::Int(value))).is_some());
    }
    // A written-out list which does something is not the empty one.
    let mut list = Compound::new();
    list.insert("processors", Tag::List(vec![Tag::Int(1)]));
    assert!(changed(true, "processors", Some(Tag::Compound(list))).is_none());
    let mut junction = written(&part(well(None, false), Rotation::None));
    let Some(Tag::List(junctions)) = junction.get("junctions").cloned() else {
        panic!("no junctions");
    };
    let most = vec![junctions[0].clone(); MAX_JUNCTIONS];
    junction.insert("junctions", Tag::List(most.clone()));
    assert!(read(&junction).is_some());
    junction.insert("junctions", Tag::List([most, junctions.clone()].concat()));
    assert!(read(&junction).is_none());
    let Tag::Compound(one) = &junctions[0] else {
        panic!("no junction");
    };
    for (delta, taken) in [
        (4096, true),
        (-4096, true),
        (4097, false),
        (i32::MIN, false),
    ] {
        let mut one = one.clone();
        one.insert("delta_y", Tag::Int(delta));
        junction.insert("junctions", Tag::List(vec![Tag::Compound(one)]));
        assert_eq!(read(&junction).is_some(), taken, "{delta}");
    }
}

#[test]
fn a_start_has_from_one_piece_to_those_of_a_layout() {
    let tag = Tag::Compound(written(&part(well(None, false), Rotation::None)));
    let count = |count| read_pieces(&vec![tag.clone(); count]).map(|pieces| pieces.len());
    assert_eq!(count(0), None);
    assert_eq!(count(1), Some(1));
    assert_eq!(count(layout::MAX_PIECES), Some(layout::MAX_PIECES));
    assert_eq!(count(layout::MAX_PIECES + 1), None);
    assert!(read_pieces(&[Tag::Int(1)]).is_none());
}

/// Air, but for some sources of water in the middle chunk.
fn ground(water: &[[i32; 3]]) -> [ProtoChunk; 9] {
    std::array::from_fn(|i| {
        let pos = ChunkPos {
            x: i as i32 % 3 - 1,
            z: i as i32 / 3 - 1,
        };
        let sections = (0..24).map(|_| {
            let air = Block::AIR.default_state().id();
            let blocks = Blocks::new(air, BlockState::COUNT);
            Arc::new(Section::from_parts(blocks, Biomes::new(0, 1)))
        });
        let mut chunk = Chunk::new(pos, -64, sections.collect());
        if i == 4 {
            for &[x, y, z] in water {
                chunk.set_generated_block(x, y, z, Block::WATER.default_state());
            }
        }
        ProtoChunk::new(chunk)
    })
}

/// The flags of `placeInWorld` with a known shape, the water, and the data of a block
/// entity, which the villages of the vectors have no case of.
#[test]
fn a_block_of_a_jigsaw_piece_keeps_water_and_data_and_marks_nothing() {
    let (template, at, data) = TEMPLATES
        .iter()
        .find_map(|(_, template)| template.data.first().map(|d| (template, d.0, d.1)))
        .unwrap();
    let block = |pos, block: Block, held| Placed {
        at,
        pos,
        state: block.default_state(),
        held,
    };
    let mut blocks = vec![
        block([1, 70, 1], Block::MAGMA_BLOCK, None),
        block([3, 70, 3], Block::OAK_FENCE, None),
        block([5, 70, 5], Block::CHEST, Some("")),
        block([7, 70, 7], Block::CAMPFIRE, None),
        block([9, 70, 9], Block::CANDLE, None),
        block([11, 70, 11], Block::CAMPFIRE, None),
    ];
    // Lit as the template has them: two in water and one dry.
    for block in &mut blocks[3..] {
        block.state = block.state.with_property("lit", "true").unwrap();
    }
    let mut protos = ground(&[[3, 70, 3], [7, 70, 7], [9, 70, 9]]);
    let bounds = BoundingBox {
        min: [0, -64, 0],
        max: [15, 319, 15],
    };
    let mut random = LegacyRandom::new(0);
    let region = &mut Region::new(&mut protos);
    PLACER.place_processed(region, template, blocks, bounds, &mut random);
    for (at, lit) in [(7, "false"), (9, "false"), (11, "true")] {
        let fire = region.block([at, 70, at]);
        assert!(fire.properties().any(|p| p == ("lit", lit)), "{fire:?}");
        assert_eq!(fire.fluid_amount() == 8, lit == "false", "{fire:?}");
    }
    let fence = region.block([3, 70, 3]);
    assert_eq!(fence.fluid_amount(), 8, "{fence:?}");
    assert_eq!(protos[4].block_data.get(&[5, 70, 5]), Some(&data));
    assert!(protos[4].post_processing.is_empty());
}
