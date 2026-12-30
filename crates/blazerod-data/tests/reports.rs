//! Exhaustive comparison with the vanilla reports and the extractor.

use std::{fs, path::Path};

use blazerod_data::{Aabb, Block, BlockState, EntityType, Item, REGISTRIES, packets, properties};
use serde_json::Value;

fn load(name: &str) -> Value {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../data/generated")
        .join(name);
    let text = fs::read(path).expect("run `cargo xtask vanilla`");
    serde_json::from_slice(&text).unwrap()
}

#[test]
fn states_match_blocks_report() {
    let report = load("blocks.json");
    let mut count = 0;
    for (name, expected) in report.as_object().unwrap() {
        let block = Block::from_name(name).unwrap();
        let states = expected["states"].as_array().unwrap();
        assert_eq!(block.states().count(), states.len(), "{name}");
        for (state, expected) in block.states().zip(states) {
            count += 1;
            let id = u64::from(state.id());
            assert_eq!(expected["id"], id, "{name}");
            assert_eq!(BlockState::from_id(state.id()), Some(state));
            assert_eq!(state.block(), block);
            assert_eq!(expected["default"] == true, state == block.default_state());
            let ours: serde_json::Map<String, Value> = state
                .properties()
                .map(|(k, v)| (k.to_owned(), v.into()))
                .collect();
            let theirs = expected["properties"]
                .as_object()
                .cloned()
                .unwrap_or_default();
            assert_eq!(ours, theirs, "{name} {id}");
        }
    }
    assert_eq!(count, 37_840);
    assert_eq!(BlockState::from_id(37_840), None);
}

#[test]
fn every_property_round_trips_by_name() {
    let report = load("blocks.json");
    for (name, block) in report.as_object().unwrap() {
        let default = Block::from_name(name).unwrap().default_state();
        assert_eq!(default.with_property("missing", "true"), None);
        let Some(all) = block["properties"].as_object() else {
            continue;
        };
        for state in default.block().states() {
            for (property, values) in all {
                for value in values.as_array().unwrap() {
                    let value = value.as_str().unwrap();
                    let changed = state.with_property(property, value).unwrap();
                    let expected: Vec<_> = state
                        .properties()
                        .map(|(k, v)| (k, if k == property { value } else { v }))
                        .collect();
                    assert_eq!(changed.properties().collect::<Vec<_>>(), expected);
                }
                assert_eq!(state.with_property(property, "missing"), None);
            }
        }
    }
}

#[test]
fn chest_and_piston_head_use_properties_sorted_by_name() {
    use properties::{Facing, Type};
    let chest = Block::CHEST.default_state();
    let changed = chest
        .set(properties::FACING, Facing::East)
        .and_then(|s| s.set(properties::TYPE, Type::Right))
        .and_then(|s| s.set(properties::WATERLOGGED, true))
        .unwrap();
    assert_eq!(changed.get(properties::FACING), Some(Facing::East));
    assert_eq!(changed.get(properties::TYPE), Some(Type::Right));
    assert_eq!(changed.get(properties::WATERLOGGED), Some(true));
    // facing comes first by name: it varies slowest.
    let north = chest.set(properties::FACING, Facing::North).unwrap();
    let south = chest.set(properties::FACING, Facing::South).unwrap();
    assert_eq!(south.id() - north.id(), 6);
    assert_eq!(chest.set(properties::TYPE, Type::Sticky), None);
    assert_eq!(chest.set(properties::LIT, true), None);

    let head = Block::PISTON_HEAD.default_state();
    let sticky = head.set(properties::TYPE, Type::Sticky).unwrap();
    assert_eq!(sticky.id() - head.id(), 1);
}

#[test]
fn attributes_match_extracted_properties() {
    let data = load("block_properties.json");
    let shapes: Vec<Vec<Aabb>> = data["shapes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|shape| {
            let values: Vec<f64> = shape.as_array().unwrap().iter().map(float).collect();
            values.chunks(6).map(|b| b.try_into().unwrap()).collect()
        })
        .collect();
    for (name, expected) in data["blocks"].as_object().unwrap() {
        let block = Block::from_name(name).unwrap();
        assert_eq!(expected["class"], block.class());
        assert_eq!(expected["dynamic_shape"], block.dynamic_shape());
        for (key, value) in [
            ("explosion_resistance", block.explosion_resistance()),
            ("friction", block.friction()),
            ("speed_factor", block.speed_factor()),
            ("jump_factor", block.jump_factor()),
            ("bounce_restitution", block.bounce_restitution()),
            ("fall_distance_reduction", block.fall_distance_reduction()),
        ] {
            assert_eq!(float(&expected[key]) as f32, value, "{name} {key}");
        }
        for (state, expected) in block.states().zip(expected["states"].as_array().unwrap()) {
            let ours = [
                ("id", Value::from(state.id())),
                ("light_emission", state.light_emission().into()),
                ("light_dampening", state.light_dampening().into()),
                ("map_color", state.map_color().into()),
                ("fluid", state.fluid().name().into()),
                ("fluid_amount", state.fluid_amount().into()),
                ("sturdy_faces", state.sturdy_faces().into()),
                (
                    "propagates_skylight_down",
                    state.propagates_skylight_down().into(),
                ),
                (
                    "shape_light_occlusion",
                    state.shape_light_occlusion().into(),
                ),
                ("air", state.air().into()),
                (
                    "blocks_motion_in_heightmap",
                    state.blocks_motion_in_heightmap().into(),
                ),
                (
                    "blocks_motion_in_heightmap_no_leaves",
                    state.blocks_motion_in_heightmap_no_leaves().into(),
                ),
                ("legacy_solid", state.legacy_solid().into()),
                ("legacy_liquid", state.legacy_liquid().into()),
                ("solid_render", state.solid_render().into()),
                ("can_occlude", state.can_occlude().into()),
                ("replaceable", state.replaceable().into()),
                ("ignited_by_lava", state.ignited_by_lava().into()),
                ("requires_tool", state.requires_tool().into()),
                ("random_ticks", state.random_ticks().into()),
                ("block_entity", state.block_entity().into()),
                ("offset", state.offset().into()),
                ("redstone_conductor", state.redstone_conductor().into()),
                ("suffocating", state.suffocating().into()),
                ("signal_source", state.signal_source().into()),
                ("analog_output", state.analog_output().into()),
                ("fluid_falling", state.fluid_falling().into()),
                ("collision_offset", state.collision_offset().into()),
                ("outline_offset", state.outline_offset().into()),
                ("support_offset", state.support_offset().into()),
                (
                    "possible_to_respawn_in",
                    state.possible_to_respawn_in().into(),
                ),
                ("loot_container", state.loot_container().into()),
                ("pathfindable_land", state.pathfindable_land().into()),
                ("turned", state.turned().id().into()),
                ("valid_spawn", state.valid_spawn().into()),
            ];
            // All the extractor fields are compared, here or just after.
            assert_eq!(expected.as_object().unwrap().len(), ours.len() + 8);
            for (key, value) in ours {
                assert_eq!(expected[key], value, "{name} {key}");
            }
            assert_eq!(
                float(&expected["destroy_speed"]) as f32,
                state.destroy_speed()
            );
            let push = format!("{:?}", state.push_reaction()).to_uppercase();
            let theirs = expected["push_reaction"].as_str().unwrap().replace('_', "");
            assert_eq!(push, theirs);
            assert_eq!(
                expected["instrument"],
                state.instrument().name().to_uppercase()
            );
            // The grid: full block, then per axis the number of planes and the planes.
            let grid = state.collision_grid();
            let mut flat = vec![f64::from(u8::from(grid.full_block))];
            for planes in grid.planes {
                flat.push(planes.len() as f64);
                flat.extend_from_slice(planes);
            }
            let index = expected["collision_grid"].as_u64().unwrap() as usize;
            let theirs = data["grids"][index].as_array().unwrap();
            assert_eq!(
                theirs.iter().map(float).collect::<Vec<_>>(),
                flat,
                "{name} collision_grid"
            );
            for (key, shape) in [
                ("collision", state.collision_shape()),
                ("outline", state.outline_shape()),
                ("support", state.support_shape()),
                ("occlusion", state.occlusion_shape()),
            ] {
                let index = expected[key].as_u64().unwrap() as usize;
                assert_eq!(shapes[index], shape, "{name} {key}");
            }
        }
    }
}

fn float(value: &Value) -> f64 {
    value.as_f64().unwrap()
}

#[test]
fn registries_match_report() {
    let report = load("registries.json");
    let report = report.as_object().unwrap();
    assert_eq!(report.len(), REGISTRIES.len());
    for registry in REGISTRIES {
        let entries = report[registry.name]["entries"].as_object().unwrap();
        assert_eq!(entries.len(), registry.entries.len(), "{}", registry.name);
        for (name, entry) in entries {
            let id = registry.id(name).unwrap();
            assert_eq!(entry["protocol_id"], id, "{name}");
            assert_eq!(registry.entries[usize::from(id)], name);
        }
        assert_eq!(registry.id("minecraft:missing"), None);
    }
    assert_eq!(Item::from_name("minecraft:air"), Some(Item::AIR));
    assert_eq!(EntityType::PIG.name(), "minecraft:pig");
    assert_eq!(Block::from_id(Block::STONE.id()), Some(Block::STONE));
    assert_eq!(Item::from_id(u16::MAX), None);
}

#[test]
fn packet_ids_match_report() {
    macro_rules! tables {
        ($($phase:ident $direction:ident),*) => {
            [$((stringify!($phase), stringify!($direction), packets::$phase::$direction::NAMES)),*]
        };
    }
    let tables = tables!(
        handshake serverbound,
        status clientbound, status serverbound,
        login clientbound, login serverbound,
        configuration clientbound, configuration serverbound,
        play clientbound, play serverbound
    );
    let report = load("packets.json");
    let phases = report.as_object().unwrap().values();
    let count: usize = phases.map(|p| p.as_object().unwrap().len()).sum();
    assert_eq!(count, tables.len());
    for (phase, direction, names) in tables {
        let entries = report[phase][direction].as_object().unwrap();
        assert_eq!(entries.len(), names.len());
        for (name, entry) in entries {
            let id = entry["protocol_id"].as_u64().unwrap() as usize;
            assert_eq!(names[id], name);
        }
    }
    assert_eq!(
        packets::play::clientbound::NAMES[packets::play::clientbound::LOGIN as usize],
        "minecraft:login"
    );
}
