//! `template`: one of several structure templates, turned at random and centred on the
//! origin: desert wells and sulfur springs.

use std::sync::LazyLock;

use blazerod_data::{Block, Template};
use serde_json::Value;

use super::{invalid, offset_by};
use crate::{
    density::LoadError,
    provider::Weighted,
    random::RandomSource,
    region::Region,
    structure::template::{Archaeology, Mirror, Placer, Rotation, Settings, by_name},
};

/// The shapes a template can have are those of blocks of vanilla: its tags cannot lack.
static PLACER: LazyLock<Placer> = LazyLock::new(|| Placer::load().expect("vanilla block tags"));

/// The tables a suspicious block of a template may be given.
const ARCHAEOLOGY: [&str; 1] = ["minecraft:archaeology/desert_well"];

fn bad<T>(name: &str) -> Result<T, LoadError> {
    invalid(format!("template: invalid {name}"))
}

#[derive(Debug)]
struct Entry {
    /// `None` for a name no template has: nothing is placed.
    template: Option<&'static Template>,
    rotations: Vec<Rotation>,
}

#[derive(Debug)]
pub struct Stamp {
    entries: Weighted<Entry>,
    loot: Option<(Block, &'static str)>,
}

fn entry(json: &Value) -> Option<Entry> {
    let name = super::qualified(json["id"].as_str()?);
    let all = [
        ("none", Rotation::None),
        ("clockwise_90", Rotation::Quarter),
        ("180", Rotation::Half),
        ("counterclockwise_90", Rotation::ThreeQuarters),
    ];
    let rotations = match &json["rotations"] {
        Value::Null => all.map(|(_, rotation)| rotation).to_vec(),
        list => {
            let named = |name: &Value| all.iter().find(|known| Some(known.0) == name.as_str());
            let turns = list.as_array()?.iter().map(|name| Some(named(name)?.1));
            turns.collect::<Option<Vec<_>>>()?
        }
    };
    (!rotations.is_empty()).then(|| Entry {
        template: by_name(&name),
        rotations,
    })
}

/// The one rule written: the blocks of a kind take a table of loot. `None` for processors
/// which do anything else.
fn loot_rule(processors: &Value) -> Option<Option<(Block, &'static str)>> {
    if processors.is_null() {
        return Some(None);
    }
    let list = processors.get("processors").unwrap_or(processors);
    let [processor] = list.as_array()?.as_slice() else {
        return None;
    };
    let [rule] = processor["rules"].as_array()?.as_slice() else {
        return None;
    };
    let kind = |of: &Value, key: &str| of[key].as_str().map(super::qualified);
    let is = |of: &Value, key: &str, name: &str| kind(of, key).as_deref() == Some(name);
    let (input, modifier) = (&rule["input_predicate"], &rule["block_entity_modifier"]);
    let written = is(processor, "processor_type", "minecraft:rule")
        && is(input, "predicate_type", "minecraft:block_match")
        && is(
            &rule["location_predicate"],
            "predicate_type",
            "minecraft:always_true",
        )
        && rule.get("position_predicate").is_none()
        && is(modifier, "type", "minecraft:append_loot");
    let block = Block::from_name(&kind(input, "block")?)?;
    // The state written is the default one of the block itself.
    let output = &rule["output_state"];
    let state = output.as_str().or_else(|| output["id"].as_str())?;
    let same = super::qualified(state) == block.name() && output.get("properties").is_none();
    let table = kind(modifier, "loot_table")?;
    let table = ARCHAEOLOGY.into_iter().find(|&known| known == table)?;
    (written && same).then_some(Some((block, table)))
}

impl Stamp {
    /// `None` for processors which are not written.
    pub(super) fn from_json(json: &Value) -> Result<Option<Self>, LoadError> {
        let Some(entries) = Weighted::from_json(&json["templates"], entry) else {
            return bad("templates");
        };
        let Some(loot) = loot_rule(&json["processors"]) else {
            return Ok(None);
        };
        Ok(Some(Self { entries, loot }))
    }

    /// Each block of the largest template is written and looked at from its six sides.
    pub(super) fn cost(&self) -> u64 {
        let sizes = self.entries.values().filter_map(|entry| entry.template);
        let most = sizes.map(|template| template.blocks.len()).max();
        16 * u64::try_from(most.unwrap_or(0)).unwrap_or(u64::MAX / 16)
    }

    pub(super) fn place(
        &self,
        region: &mut Region<'_>,
        random: &mut impl RandomSource,
        origin: [i32; 3],
    ) -> bool {
        let entry = self.entries.pick(random);
        let count = i32::try_from(entry.rotations.len()).unwrap_or(i32::MAX);
        let rotation = entry.rotations[random.next_int_bounded(count) as usize];
        let Some(template) = entry.template else {
            return false;
        };
        // Half of the size west and north, as they are turned.
        let [half_x, half_z] = [0, 2].map(|axis| i32::from(template.size[axis]) / 2);
        let [west, north] = match rotation {
            Rotation::None => [[-1, 0], [0, -1]],
            Rotation::Quarter => [[0, -1], [1, 0]],
            Rotation::Half => [[1, 0], [0, 1]],
            Rotation::ThreeQuarters => [[0, 1], [-1, 0]],
        };
        let [dx, dz] = [0, 1].map(|axis| west[axis] * half_x + north[axis] * half_z);
        let settings = Settings {
            mirror: Mirror::None,
            rotation,
            pivot: [0; 3],
            position: offset_by(origin, [dx, 0, dz]),
            ignored: &[],
            own_random: true,
            processors: &[],
            waterlogging: true,
            archaeology: self.loot.map(|(block, table)| Archaeology {
                from: block,
                to: block,
                table,
                limit: usize::MAX,
                seed: 0,
            }),
        };
        // None of vanilla's templates for features has a block which connects.
        let connect = &|_: &Region<'_>, _, state, _, _| state;
        PLACER.place(region, template, &settings, None, random, connect);
        true
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use blazerod_world::{ChunkPos, chunk::Chunk, section::Section};
    use serde_json::json;

    use super::*;
    use crate::{
        random::{LegacyRandom, Random, WorldgenRandom, XoroshiroRandom, position_seed},
        region::ProtoChunk,
    };

    fn rule() -> Value {
        json!({"processors": [{"processor_type": "minecraft:rule", "rules": [{
            "input_predicate": {"predicate_type": "minecraft:block_match",
                "block": "minecraft:suspicious_sand"},
            "location_predicate": {"predicate_type": "minecraft:always_true"},
            "output_state": "minecraft:suspicious_sand",
            "block_entity_modifier": {"type": "minecraft:append_loot",
                "loot_table": "minecraft:archaeology/desert_well"}}]}]})
    }

    fn well(processors: Value) -> Value {
        json!({"templates": [{"data": {"id": "minecraft:desert_well/suspicious_sand"},
            "weight": 1}], "processors": processors})
    }

    #[test]
    fn suspicious_sand_takes_its_loot_from_its_position() {
        let stamp = Stamp::from_json(&well(rule())).unwrap().unwrap();
        let air = Block::AIR.default_state().id();
        let mut chunks: [ProtoChunk; 9] = std::array::from_fn(|i| {
            let sections = (0..4).map(|_| Arc::new(Section::new(air, 1)));
            let pos = ChunkPos {
                x: i as i32 % 3 - 1,
                z: i as i32 / 3 - 1,
            };
            ProtoChunk::new(Chunk::new(pos, 0, sections.collect()))
        });
        let mut region = Region::new(&mut chunks);
        let source = Random::Xoroshiro(XoroshiroRandom::new(1));
        let mut random = WorldgenRandom::new(source);
        assert!(stamp.place(&mut region, &mut random, [3, 20, 5]));
        let loot: Vec<_> = chunks.iter().flat_map(|chunk| &chunk.loot).collect();
        assert!(!loot.is_empty());
        for (&[x, y, z], loot) in loot {
            assert_eq!(loot.table, "minecraft:archaeology/desert_well");
            let seed = LegacyRandom::new(position_seed(x, y, z)).next_long();
            assert_eq!(loot.seed, seed);
        }
    }

    /// Any other processor leaves the feature unwritten, and bad entries are refused.
    #[test]
    fn only_the_loot_rule_is_written() {
        let written = |processors| Stamp::from_json(&well(processors)).unwrap().is_some();
        assert!(written(Value::Null));
        assert!(written(rule()));
        for (at, value) in [
            ("/processor_type", json!("minecraft:block_rot")),
            (
                "/rules/0/input_predicate/predicate_type",
                json!("minecraft:tag_match"),
            ),
            ("/rules/0/input_predicate/block", json!("minecraft:sand")),
            (
                "/rules/0/location_predicate/predicate_type",
                json!("minecraft:block_match"),
            ),
            ("/rules/0/output_state", json!("minecraft:sand")),
            (
                "/rules/0/block_entity_modifier/type",
                json!("minecraft:clear"),
            ),
            (
                "/rules/0/block_entity_modifier/loot_table",
                json!("minecraft:chests/igloo_chest"),
            ),
        ] {
            let mut processors = rule();
            *processors
                .pointer_mut(&format!("/processors/0{at}"))
                .unwrap() = value;
            assert!(!written(processors), "{at}");
        }
        let mut positioned = rule();
        positioned["processors"][0]["rules"][0]["position_predicate"] = json!({});
        assert!(!written(positioned));
        let mut turned = rule();
        turned["processors"][0]["rules"][0]["output_state"] =
            json!({"id": "minecraft:suspicious_sand", "properties": {"dusted": "1"}});
        assert!(!written(turned));
        let two = json!([rule()["processors"][0], rule()["processors"][0]]);
        assert!(!written(json!({"processors": two})));
        for templates in [
            json!([]),
            json!([{"data": {"id": "minecraft:desert_well/well", "rotations": []}, "weight": 1}]),
            json!([{"data": {"id": "minecraft:desert_well/well", "rotations": ["90"]},
                "weight": 1}]),
        ] {
            assert!(Stamp::from_json(&json!({"templates": templates})).is_err());
        }
    }

    /// The work is that of the largest template of the list.
    #[test]
    fn the_largest_template_is_counted() {
        let json = json!({"templates": [
            {"data": {"id": "minecraft:spring/sulfur_spring_small_1"}, "weight": 1},
            {"data": {"id": "minecraft:spring/sulfur_spring_extra_large_1"}, "weight": 1},
            {"data": {"id": "minecraft:desert_well/well"}, "weight": 1}]});
        let stamp = Stamp::from_json(&json).unwrap().unwrap();
        let largest = by_name("minecraft:spring/sulfur_spring_extra_large_1").unwrap();
        assert_eq!(stamp.cost(), 16 * largest.blocks.len() as u64);
    }
}
