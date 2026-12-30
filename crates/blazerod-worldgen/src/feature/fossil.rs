//! `fossil`: a skeleton buried under the lowest ground above it, some of its blocks
//! rotted away, and over it another template which gives it its ore.

use std::sync::LazyLock;

use blazerod_data::{Block, Template};
use serde_json::Value;

use super::{Heightmap, Level, invalid, offset_by, predicate::tag};
use crate::{
    density::{LoadError, Registries},
    random::RandomSource,
    region::Region,
    structure::{
        BoundingBox,
        template::{Mirror, Placer, Processor, Rotation, Settings, by_name},
    },
};

/// The shapes a template can have are those of blocks of vanilla: its tags cannot lack.
static PLACER: LazyLock<Placer> = LazyLock::new(|| Placer::load().expect("vanilla block tags"));

fn bad<T>(name: &str) -> Result<T, LoadError> {
    invalid(format!("fossil: invalid {name}"))
}

#[derive(Debug)]
pub struct Fossil {
    /// Each skeleton with what goes over it.
    pairs: Vec<[&'static Template; 2]>,
    processors: [Vec<Processor>; 2],
    empty_corners: u32,
}

/// One processor, `None` if it is not written.
fn processor(json: &Value) -> Result<Option<Processor>, LoadError> {
    let kind = |of: &Value, key: &str| of[key].as_str().map(super::qualified);
    let blocks = |value: &Value| match value.as_str().and_then(|name| name.strip_prefix('#')) {
        Some(name) => tag("minecraft:block", name).map(Some),
        None => Ok(None),
    };
    Ok(match kind(json, "processor_type").as_deref() {
        Some("minecraft:block_rot") => {
            let integrity = json["integrity"].as_f64().map(|value| value as f32);
            let Some(integrity) = integrity.filter(|value| (0.0..=1.0).contains(value)) else {
                return bad("integrity");
            };
            let rottable = match json.get("rottable_blocks") {
                None => None,
                Some(value) => match blocks(value)? {
                    Some(tag) => Some(tag),
                    None => return Ok(None),
                },
            };
            Some(Processor::Rot {
                integrity,
                rottable,
            })
        }
        Some("minecraft:protected_blocks") => blocks(&json["value"])?.map(Processor::Protected),
        Some("minecraft:rule") => rule(&json["rules"]),
        _ => None,
    })
}

/// The one rule written: the blocks of a kind become those of another.
fn rule(rules: &Value) -> Option<Processor> {
    let [rule] = rules.as_array()?.as_slice() else {
        return None;
    };
    let kind = |of: &Value, key: &str| of[key].as_str().map(super::qualified);
    let is = |of: &Value, key: &str, name: &str| kind(of, key).as_deref() == Some(name);
    let input = &rule["input_predicate"];
    let written = is(input, "predicate_type", "minecraft:block_match")
        && is(
            &rule["location_predicate"],
            "predicate_type",
            "minecraft:always_true",
        )
        && rule.get("position_predicate").is_none()
        && rule.get("block_entity_modifier").is_none();
    let from = Block::from_name(&kind(input, "block")?)?;
    let output = &rule["output_state"];
    let name = output.as_str().or_else(|| output["id"].as_str())?;
    // A state with properties would have to be turned with the template.
    let plain = output.get("properties").is_none();
    let to = Block::from_name(&super::qualified(name))?.default_state();
    (written && plain).then_some(Processor::Replace { from, to })
}

/// A list of processors, by name or written there. `None` if one is not written.
fn processors(json: &Value, registries: &Registries) -> Result<Option<Vec<Processor>>, LoadError> {
    let list = match json.as_str() {
        Some(name) => match registries.processor_list(&super::qualified(name)) {
            Some(list) => list,
            None => return bad("processor list"),
        },
        None => json,
    };
    let list = list.get("processors").unwrap_or(list);
    let Some(list) = list.as_array() else {
        return bad("processor list");
    };
    let read: Result<Option<Vec<_>>, _> = list
        .iter()
        .map(|one| processor(one).transpose())
        .collect::<Option<Result<_, _>>>()
        .transpose();
    read
}

/// The templates of a list of names; `None` for a name no template has.
fn templates(json: &Value) -> Result<Option<Vec<&'static Template>>, LoadError> {
    let names = json.as_array().filter(|names| !names.is_empty());
    let Some(names) = names else {
        return bad("structures");
    };
    let mut found = Vec::with_capacity(names.len());
    for name in names {
        let Some(name) = name.as_str() else {
            return bad("structures");
        };
        let Some(template) = by_name(&super::qualified(name)) else {
            return Ok(None);
        };
        found.push(template);
    }
    Ok(Some(found))
}

impl Fossil {
    /// `None` for processors or templates which are not written.
    pub(super) fn from_json(
        json: &Value,
        registries: &Registries,
    ) -> Result<Option<Self>, LoadError> {
        let base = templates(&json["fossil_structures"])?;
        let over = templates(&json["overlay_structures"])?;
        let lengths = ["fossil_structures", "overlay_structures"]
            .map(|key| json[key].as_array().map_or(0, Vec::len));
        if lengths[0] != lengths[1] {
            return bad("structures: the two lists differ in length");
        }
        let empty_corners = json["max_empty_corners_allowed"].as_u64();
        let Some(empty_corners) = empty_corners.filter(|&count| count <= 7) else {
            return bad("max_empty_corners_allowed");
        };
        let first = processors(&json["fossil_processors"], registries)?;
        let second = processors(&json["overlay_processors"], registries)?;
        let (Some(base), Some(over), Some(first), Some(second)) = (base, over, first, second)
        else {
            return Ok(None);
        };
        Ok(Some(Self {
            pairs: base.into_iter().zip(over).map(<[_; 2]>::from).collect(),
            processors: [first, second],
            empty_corners: empty_corners as u32,
        }))
    }

    /// The columns under the largest skeleton, and each block of its two templates,
    /// which is asked of every processor, written and looked at from its six sides.
    pub(super) fn cost(&self) -> u64 {
        let count = |length: usize| u64::try_from(length).unwrap_or(u64::MAX);
        let listed = self.processors.iter().map(Vec::len).sum::<usize>();
        let each = count(listed).saturating_add(16);
        let most = self.pairs.iter().map(|pair| {
            let [x, _, z] = pair[0].size.map(u64::from);
            let blocks = count(pair.iter().map(|template| template.blocks.len()).sum());
            each.saturating_mul(blocks).saturating_add(x * z)
        });
        most.max().unwrap_or(0)
    }

    pub(super) fn place(
        &self,
        region: &mut Region<'_>,
        random: &mut impl RandomSource,
        origin: [i32; 3],
    ) -> bool {
        const TURNS: [Rotation; 4] = [
            Rotation::None,
            Rotation::Quarter,
            Rotation::Half,
            Rotation::ThreeQuarters,
        ];
        let rotation = TURNS[random.next_int_bounded(4) as usize];
        let count = i32::try_from(self.pairs.len()).unwrap_or(i32::MAX);
        let pair = self.pairs[random.next_int_bounded(count) as usize];
        // The chunk of the origin and those around it, over the whole height.
        let [chunk_x, chunk_z] = [origin[0] >> 4, origin[2] >> 4].map(|chunk| chunk * 16);
        let bounds = BoundingBox {
            min: [chunk_x - 16, region.min_y(), chunk_z - 16],
            max: [chunk_x + 31, region.max_y(), chunk_z + 31],
        };
        let [size_x, size_z] = [0, 2].map(|axis| i32::from(pair[0].size[axis]));
        let [wide, deep] = match rotation {
            Rotation::None | Rotation::Half => [size_x, size_z],
            Rotation::Quarter | Rotation::ThreeQuarters => [size_z, size_x],
        };
        let low = offset_by(origin, [-(wide / 2), 0, -(deep / 2)]);
        let mut lowest = origin[1];
        for x in 0..wide {
            for z in 0..deep {
                let [x, z] = [low[0].wrapping_add(x), low[2].wrapping_add(z)];
                lowest = lowest.min(region.height(Heightmap::OceanFloorWg, x, z));
            }
        }
        let target = lowest
            .saturating_sub(15 + random.next_int_bounded(10))
            .max(region.min_y() + 10);
        // Where the corner of the turned template is, for it to cover the area from `low`.
        let [dx, dz] = match rotation {
            Rotation::None => [0, 0],
            Rotation::Quarter => [size_z - 1, 0],
            Rotation::Half => [size_x - 1, size_z - 1],
            Rotation::ThreeQuarters => [0, size_x - 1],
        };
        let mut settings = Settings {
            mirror: Mirror::None,
            rotation,
            pivot: [0; 3],
            position: offset_by([low[0], target, low[2]], [dx, 0, dz]),
            ignored: &[],
            own_random: true,
            archaeology: None,
            processors: &[],
            waterlogging: true,
        };
        let covered = settings.bounds(pair[0]);
        let corners = (0..8).map(|corner| {
            let at = |axis: usize| match corner >> axis & 1 {
                0 => covered.min[axis],
                _ => covered.max[axis],
            };
            region.block([at(0), at(1), at(2)])
        });
        let empty = corners.filter(|state| {
            state.air() || state.block() == Block::LAVA || state.block() == Block::WATER
        });
        if empty.count() > self.empty_corners as usize {
            return false;
        }
        for (template, processors) in pair.into_iter().zip(&self.processors) {
            settings.processors = processors;
            // None of vanilla's fossils has a block which connects.
            let connect = &|_: &Region<'_>, _, state, _, _| state;
            PLACER.place(region, template, &settings, Some(bounds), random, connect);
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn registries() -> Registries {
        let list = json!({"processors": [{"processor_type": "minecraft:block_rot",
            "integrity": 0.5}]});
        let entries = json!({
            "worldgen/density_function": {},
            "worldgen/noise_settings": {},
            "worldgen/noise": {},
            "worldgen/processor_list": {"minecraft:half": list.to_string()},
        });
        Registries::from_entries(&entries).unwrap()
    }

    fn fossil() -> Value {
        json!({
            "fossil_structures": ["minecraft:fossil/skull_4", "minecraft:fossil/spine_1"],
            "overlay_structures":
                ["minecraft:fossil/skull_4_coal", "minecraft:fossil/spine_1_coal"],
            "fossil_processors": "minecraft:half",
            "overlay_processors": [
                {"processor_type": "minecraft:protected_blocks",
                    "value": "#minecraft:features_cannot_replace"},
                {"processor_type": "minecraft:rule", "rules": [{
                    "input_predicate": {"predicate_type": "minecraft:block_match",
                        "block": "minecraft:coal_ore"},
                    "location_predicate": {"predicate_type": "minecraft:always_true"},
                    "output_state": "minecraft:deepslate_diamond_ore"}]}],
            "max_empty_corners_allowed": 4,
        })
    }

    fn read(json: &Value) -> Result<Option<Fossil>, LoadError> {
        Fossil::from_json(json, &registries())
    }

    fn with(pointer: &str, value: Value) -> Value {
        let mut json = fossil();
        *json.pointer_mut(pointer).unwrap() = value;
        json
    }

    /// The largest pair counts, and every processor of both lists for each block.
    #[test]
    fn the_largest_pair_is_counted() {
        let size = |name: &str| by_name(&format!("minecraft:fossil/{name}")).unwrap();
        let cost = |name: &str| {
            let (base, over) = (size(name), size(&format!("{name}_coal")));
            let [x, _, z] = base.size.map(u64::from);
            19 * (base.blocks.len() + over.blocks.len()) as u64 + x * z
        };
        let both = read(&fossil()).unwrap().unwrap().cost();
        assert_eq!(both, cost("skull_4").max(cost("spine_1")));
        assert_ne!(cost("skull_4"), cost("spine_1"));
    }

    #[test]
    fn settings_out_of_range_are_refused() {
        assert!(read(&fossil()).unwrap().is_some());
        let rot = |integrity: f64| {
            let list = json!([{"processor_type": "block_rot", "integrity": integrity}]);
            read(&with("/fossil_processors", list))
        };
        assert!(rot(0.0).is_ok() && rot(1.0).is_ok());
        assert!(rot(-0.1).is_err() && rot(1.1).is_err());
        let corners = |count: i32| read(&with("/max_empty_corners_allowed", json!(count)));
        assert!(corners(0).is_ok() && corners(7).is_ok());
        assert!(corners(-1).is_err() && corners(8).is_err());
        for (pointer, value) in [
            ("/fossil_structures", json!([])),
            (
                "/overlay_structures",
                json!(["minecraft:fossil/skull_4_coal"]),
            ),
            ("/fossil_structures/0", json!(4)),
            ("/fossil_processors", json!("minecraft:no_such_list")),
            ("/overlay_processors", json!(4)),
        ] {
            assert!(read(&with(pointer, value)).is_err(), "{pointer}");
        }
    }

    /// What is not written leaves the whole feature unwritten.
    #[test]
    fn other_processors_and_templates_are_not_written() {
        for (pointer, value) in [
            (
                "/fossil_structures/0",
                json!("minecraft:fossil/no_such_thing"),
            ),
            (
                "/overlay_structures/1",
                json!("minecraft:fossil/no_such_thing"),
            ),
            (
                "/overlay_processors/0/processor_type",
                json!("minecraft:gravity"),
            ),
            ("/overlay_processors/0/value", json!("minecraft:stone")),
            (
                "/overlay_processors/1/rules/0/input_predicate/predicate_type",
                json!("minecraft:tag_match"),
            ),
            (
                "/overlay_processors/1/rules/0/location_predicate/predicate_type",
                json!("minecraft:block_match"),
            ),
            (
                "/overlay_processors/1/rules/0/output_state",
                json!({"id": "minecraft:oak_log", "properties": {"axis": "x"}}),
            ),
            ("/overlay_processors/1/rules", json!([])),
        ] {
            assert!(read(&with(pointer, value)).unwrap().is_none(), "{pointer}");
        }
        let rot = json!([{"processor_type": "block_rot", "integrity": 1,
            "rottable_blocks": "minecraft:stone"}]);
        assert!(read(&with("/fossil_processors", rot)).unwrap().is_none());
    }
}
