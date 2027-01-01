use std::{fs, path::Path};

use serde_json::json;

use super::*;
use crate::feature::Level;

/// The ground of the vectors: a height and three blocks in turn.
struct Ground;

impl Level for Ground {
    fn block(&self, [x, y, z]: [i32; 3]) -> BlockState {
        match (x + 2 * z + y).rem_euclid(3) {
            0 => Block::WATER.default_state(),
            1 => Block::GRASS_BLOCK.default_state(),
            _ => Block::AIR.default_state(),
        }
    }

    fn height(&self, _: Heightmap, x: i32, z: i32) -> i32 {
        60 + (x * 3 + z * 7).rem_euclid(5)
    }

    fn biome(&self, _: [i32; 3]) -> u16 {
        0
    }

    fn min_y(&self) -> i32 {
        -64
    }

    fn max_y(&self) -> i32 {
        319
    }
}

const ROTATIONS: [Rotation; 4] = [
    Rotation::None,
    Rotation::Quarter,
    Rotation::Half,
    Rotation::ThreeQuarters,
];

fn entries() -> Value {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/generated");
    let path = path.join("datapack_entries.json");
    let text = fs::read(path).expect("run `cargo xtask vanilla`");
    serde_json::from_slice(&text).unwrap()
}

fn villages() -> Pools {
    let registries = Registries::from_entries(&entries()).unwrap();
    let starts = ["desert", "plains", "savanna", "snowy", "taiga"]
        .map(|kind| format!("village/{kind}/town_centers"));
    Pools::load(&registries, &starts.each_ref().map(String::as_str)).unwrap()
}

/// `vectors.txt`: every element of the village pools through vanilla's own
/// `processBlockInfos`, over [`Ground`]: how many blocks are left, and a hash of their
/// places and states.
#[test]
fn every_piece_of_a_village_is_processed_as_vanilla_processes_it() {
    let pools = villages();
    let mut checked = 0;
    for line in include_str!("vectors.txt").lines() {
        let words: Vec<&str> = line.split(' ').collect();
        let number = |i: usize| words[i].parse::<i64>().unwrap();
        let (_, pool) = pools.get(words[1]).unwrap_or_else(|| panic!("{line}"));
        let Element::Template(piece) = &pool.elements[number(2) as usize] else {
            panic!("{line}");
        };
        let position = [4, 5, 6].map(|i| number(i) as i32);
        let blocks = piece.blocks(position, ROTATIONS[number(3) as usize], &Ground);
        let mut hash = 0_i64;
        for block in &blocks {
            let [x, y, z] = block.pos;
            for value in [x, y, z, i32::from(block.state.id())] {
                hash = hash.wrapping_mul(31).wrapping_add(i64::from(value));
            }
        }
        assert_eq!(
            (blocks.len() as i64, hash),
            (number(7), number(8)),
            "{line}"
        );
        checked += 1;
    }
    assert_eq!(checked, 769);
}

#[test]
fn a_pool_keeps_its_elements_as_often_as_they_weigh() {
    let pools = villages();
    let (_, pool) = pools.get("minecraft:village/plains/town_centers").unwrap();
    assert_eq!(pool.weighted.len(), 204);
    assert_eq!(pool.weighted[49], 0);
    assert_eq!(pool.weighted[50], 1);
    assert_eq!(pools.pool(pool.fallback).name, "minecraft:empty");
    assert!(pools.pool(pool.fallback).elements.is_empty());
    let (_, streets) = pools.get("minecraft:village/plains/streets").unwrap();
    let ends = "minecraft:village/plains/terminators";
    assert_eq!(pools.pool(streets.fallback).name, ends);
    let (_, decor) = pools.get("minecraft:village/plains/decor").unwrap();
    let feature = |element: &Element| matches!(element, Element::Feature { .. });
    assert!(decor.elements.iter().any(feature));
}

/// The rules' outputs turn as the templates' own states, which were turned by vanilla's
/// classes, one block at a time, when they were extracted.
#[test]
fn an_output_state_turns_as_vanillas_states_do() {
    let mut turned = 0;
    for (name, template) in blazerod_data::TEMPLATES {
        for palette in template.palettes {
            for ids in *palette {
                let state = BlockState::from_id(ids[0]).unwrap();
                assert_eq!(turns(state)[..], ids[..4], "{name} {state:?}");
                turned += u32::from(turns(state)[1] != ids[0]);
            }
        }
    }
    assert!(turned > 1000, "{turned}");
}

/// Over all states: a turn keeps the block and four of them change nothing. Fire and the
/// chorus plant have sides and vanilla does not turn them; rails and signs it does.
#[test]
fn every_state_turns_as_its_block_does() {
    let mut kept = std::collections::BTreeSet::new();
    for id in 0..BlockState::COUNT {
        let state = BlockState::from_id(id).unwrap();
        let quarter = state.turned();
        assert_eq!(quarter.block(), state.block(), "{state:?}");
        assert_eq!(turns(quarter)[3], id, "{state:?}");
        let sided = ["north", "east", "south", "west"].iter().any(|side| {
            state
                .properties()
                .any(|p| p.0 == *side && !matches!(p.1, "false" | "none"))
        });
        if sided && quarter == state {
            kept.insert(state.block());
        }
    }
    for block in [Block::FIRE, Block::CHORUS_PLANT] {
        assert!(kept.contains(&block));
        for id in 0..BlockState::COUNT {
            let state = BlockState::from_id(id).unwrap();
            if state.block() == block {
                assert_eq!(turns(state), [id; 4], "{state:?}");
            }
        }
    }
    let with = |block: Block, property: &str, value: &str| {
        let state = block.default_state().with_property(property, value);
        state.unwrap()
    };
    for (block, property, value, turned) in [
        (Block::OAK_FENCE, "north", "true", ("east", "true")),
        (
            Block::RAIL,
            "shape",
            "ascending_south",
            ("shape", "ascending_west"),
        ),
        (Block::RAIL, "shape", "north_east", ("shape", "south_east")),
        (Block::OAK_SIGN, "rotation", "15", ("rotation", "3")),
        (
            Block::JIGSAW,
            "orientation",
            "up_north",
            ("orientation", "up_east"),
        ),
        (Block::OAK_LOG, "axis", "x", ("axis", "z")),
    ] {
        let state = with(block, property, value).turned();
        assert!(state.properties().any(|p| p == turned), "{state:?}");
    }
}

/// The registries of a pack with these pools, processor lists and features.
fn pack(pools: Value, lists: Value) -> Registries {
    let text = |map: Value| {
        let map = map.as_object().unwrap().clone();
        map.into_iter()
            .map(|(name, json)| (name, Value::String(json.to_string())))
            .collect::<serde_json::Map<_, _>>()
    };
    let entries = json!({
        "worldgen/density_function": {},
        "worldgen/noise_settings": {},
        "worldgen/noise": {},
        "worldgen/template_pool": text(pools),
        "worldgen/processor_list": text(lists),
        "worldgen/placed_feature": text(json!({"a:flower": {}})),
    });
    Registries::from_entries(&entries).unwrap()
}

fn single(location: &str, processors: Value) -> Value {
    json!({"element_type": "minecraft:single_pool_element", "location": location,
        "projection": "rigid", "processors": processors})
}

const WELL: &str = "minecraft:desert_well/well";

fn pool(fallback: &str, elements: &[(Value, i64)]) -> Value {
    let elements: Vec<Value> = elements
        .iter()
        .map(|(element, weight)| json!({"element": element, "weight": weight}))
        .collect();
    json!({"fallback": fallback, "elements": elements})
}

/// Why a pool of this one element, or with this processor list, is refused.
fn refused(element: Value, list: Value) -> String {
    let registries = pack(
        json!({"a:p": pool("a:p", &[(element, 1)])}),
        json!({"a:l": list}),
    );
    Pools::load(&registries, &["a:p"]).unwrap_err().to_string()
}

#[test]
fn pools_which_name_themselves_and_each_other_are_read_once() {
    // The plains fountain names village pools which this pack does not have.
    let fountain = single(
        "minecraft:village/plains/town_centers/plains_fountain_01",
        json!([]),
    );
    let registries = pack(
        json!({
            "a:p": pool("a:q", &[(fountain.clone(), 2)]),
            "a:q": pool("a:p", &[]),
            "minecraft:village/common/cats": pool("minecraft:village/common/cats", &[(fountain, 1)]),
        }),
        json!({}),
    );
    let pools = Pools::load(&registries, &["a:p", "a:p"]).unwrap();
    let (first, p) = pools.get("a:p").unwrap();
    let (second, q) = pools.get("a:q").unwrap();
    assert_eq!((p.fallback, q.fallback), (second, first));
    assert!(pools.get("minecraft:village/common/cats").is_some());
    assert!(pools.get("minecraft:village/common/iron_golem").is_none());
    assert_eq!(pools.pools.len(), 3);
}

#[test]
fn a_pack_out_of_bounds_is_refused() {
    let empty = json!({"element_type": "minecraft:empty_pool_element"});
    let load = |elements: &[(Value, i64)]| {
        let registries = pack(json!({"a:p": pool("a:p", elements)}), json!({}));
        Pools::load(&registries, &["a:p"]).map(|pools| pools.pool(0).weighted.len())
    };
    assert_eq!(load(&[(empty.clone(), 1)]).unwrap(), 1);
    assert_eq!(load(&[(empty.clone(), 150)]).unwrap(), 150);
    for weight in [0, -1, 151, i64::MAX] {
        assert!(load(&[(empty.clone(), weight)]).is_err(), "{weight}");
    }
    let mut heavy: Vec<(Value, i64)> = vec![(empty.clone(), 150); 27];
    heavy.push((empty.clone(), 46));
    assert_eq!(load(&heavy).unwrap(), MAX_WEIGHT);
    heavy.push((empty.clone(), 1));
    assert!(load(&heavy).is_err());

    for json in [
        json!({"elements": []}),
        json!({"fallback": "a:none", "elements": []}),
        json!({"fallback": "a:p"}),
        json!({"fallback": "a:p", "elements": [{"element": empty}]}),
    ] {
        let registries = pack(json!({"a:p": json}), json!({}));
        assert!(Pools::load(&registries, &["a:p"]).is_err(), "{json}");
    }
    let registries = pack(json!({}), json!({}));
    assert!(Pools::load(&registries, &["a:p"]).is_err());
}

#[test]
fn a_chain_of_too_many_pools_is_refused() {
    let chain = |length: usize| {
        let pools: serde_json::Map<String, Value> = (0..length)
            .map(|i| {
                (
                    format!("a:{i}"),
                    pool(&format!("a:{}", (i + 1) % length), &[]),
                )
            })
            .collect();
        Pools::load(&pack(Value::Object(pools), json!({})), &["a:0"]).is_ok()
    };
    assert!(chain(MAX_POOLS));
    assert!(!chain(MAX_POOLS + 1));
}

/// The file of a chunk names the processor list of an element: rules which a pool writes
/// out in itself could not be said there.
#[test]
fn a_list_with_rules_written_out_in_its_pool_cannot_be_saved() {
    let rule = json!({"input_predicate": {"predicate_type": "always_true"},
        "location_predicate": {"predicate_type": "always_true"},
        "output_state": "minecraft:stone"});
    let list =
        |rules: Vec<Value>| json!({"processors": [{"processor_type": "rule", "rules": rules}]});
    let saved = |processors: Value| {
        let element = (single(WELL, processors), 1);
        let registries = pack(
            json!({"a:p": pool("a:p", &[element])}),
            json!({"a:l": list(vec![rule.clone()])}),
        );
        Pools::load(&registries, &["a:p"]).unwrap().can_be_saved()
    };
    assert!(saved(json!("a:l")));
    assert!(saved(list(Vec::new())));
    assert!(!saved(list(vec![rule.clone()])));
}

#[test]
fn what_is_not_written_is_refused() {
    let well = |processors| single(WELL, processors);
    let with = |key: &str, value: Value| {
        let mut element = well(json!([]));
        element[key] = value;
        element
    };
    let rule = json!({"input_predicate": {"predicate_type": "always_true"},
        "location_predicate": {"predicate_type": "always_true"},
        "output_state": "minecraft:stone"});
    let list =
        |rules: Vec<Value>| json!({"processors": [{"processor_type": "rule", "rules": rules}]});
    let changed = |key: &str, value: Value| {
        let mut rule = rule.clone();
        rule[key] = value;
        list(vec![rule])
    };
    let of = |key: &str, value: Value| {
        let mut list = json!({"processors": [capped(1, "sandstone")]});
        list["processors"][0][key] = value;
        list
    };
    let state = json!({"processor_type": "rule", "rules": [{"input_predicate":
        {"predicate_type": "blockstate_match", "block_state": {"id": "minecraft:stone"}},
        "location_predicate": {"predicate_type": "always_true"},
        "output_state": "minecraft:stone"}]});
    let mut unknown = capped(1, "sandstone");
    unknown["delegate"]["rules"][0]["block_entity_modifier"]["loot_table"] = json!("a:none");
    for (list, why) in [
        (of("limit", json!(0)), "limit"),
        (of("limit", json!({"type": "uniform"})), "limit"),
        (of("delegate", capped(1, "sandstone")), "anything but rules"),
        (of("delegate", state), "for a state"),
        (json!({"processors": [unknown]}), "unknown loot"),
    ] {
        let refused = refused(well(json!("a:l")), list);
        assert!(refused.contains(why), "{why}: {refused}");
    }
    let listed = |held: Vec<Value>| json!({"element_type": "list_pool_element", "projection": "rigid", "elements": held});
    let mut liquid = listed(vec![well(json!([]))]);
    liquid["override_liquid_settings"] = json!("apply_waterlogging");
    let why = refused(liquid, json!({}));
    assert!(why.contains("is not supported"), "{why}");
    for (element, why) in [
        (listed(Vec::new()), "a list holds"),
        (
            listed(vec![well(json!([])); MAX_LISTED + 1]),
            "a list holds",
        ),
        (
            listed(vec![listed(vec![well(json!([]))])]),
            "anything but templates",
        ),
        (
            listed(vec![json!({"element_type": "empty_pool_element"})]),
            "anything but templates",
        ),
    ] {
        let refused = refused(element, json!({}));
        assert!(refused.contains(why), "{why}: {refused}");
    }
    for (element, processors, why) in [
        (
            json!({"element_type": "a_pool_element"}),
            json!({}),
            "unknown element",
        ),
        (
            with("corner_constraint", json!({})),
            json!({}),
            "corner_constraint",
        ),
        (
            with("override_liquid_settings", json!("apply_waterlogging")),
            json!({}),
            "override",
        ),
        (with("projection", json!("flat")), json!({}), "projection"),
        (
            with("location", json!("a:none")),
            json!({}),
            "unknown template",
        ),
        (
            json!({"element_type": "feature_pool_element", "projection": "rigid", "feature": "a:none"}),
            json!({}),
            "unknown placed feature",
        ),
        (well(json!("a:none")), json!({}), "unknown processor list"),
        (well(json!("a:l")), json!({}), "no processors"),
        (
            well(json!("a:l")),
            list(vec![rule.clone(); MAX_RULES + 1]),
            "rules",
        ),
        // The limit is that of all the processors of a list together.
        (
            well(json!("a:l")),
            json!({"processors": vec![
                list(vec![rule.clone(); MAX_RULES / 2 + 1])["processors"][0].clone();
                2]}),
            "rules",
        ),
        (
            well(json!("a:l")),
            json!({"processors": [{"processor_type": "gravity"}]}),
            "not supported",
        ),
        (
            well(json!("a:l")),
            json!({"processors": [{"processor_type": "block_rot"}]}),
            "integrity",
        ),
        (
            well(json!("a:l")),
            json!({"processors": [{"processor_type": "block_rot", "integrity": 1.5}]}),
            "integrity",
        ),
        (
            well(json!("a:l")),
            json!({"processors": [{"processor_type": "block_rot", "integrity": 0.5, "rottable_blocks": "a:none"}]}),
            "unknown blocks",
        ),
        (
            well(json!("a:l")),
            json!({"processors": [{"processor_type": "protected_blocks", "value": "#a:none"}]}),
            "unknown tag",
        ),
        (
            well(json!("a:l")),
            json!({"processors": vec![json!({"processor_type": "rule", "rules": []});
                MAX_PROCESSORS + 1]}),
            "processors",
        ),
        (
            well(json!("a:l")),
            changed(
                "position_predicate",
                json!({"predicate_type": "linear_pos"}),
            ),
            "position",
        ),
        (
            well(json!("a:l")),
            changed("block_entity_modifier", json!({"type": "clear"})),
            "block entity",
        ),
        (
            well(json!("a:l")),
            changed("output_state", json!("a:none")),
            "unknown block state",
        ),
        (
            well(json!("a:l")),
            changed("input_predicate", json!({"predicate_type": "height_match"})),
            "unknown predicate",
        ),
        (
            well(json!("a:l")),
            changed(
                "input_predicate",
                json!({"predicate_type": "block_match", "block": "a:none"}),
            ),
            "unknown block",
        ),
        (
            well(json!("a:l")),
            changed(
                "location_predicate",
                json!({"predicate_type": "tag_match", "tag": "a:none"}),
            ),
            "unknown tag",
        ),
        (
            well(json!("a:l")),
            changed(
                "input_predicate",
                json!({"predicate_type": "random_block_match", "block": "stone"}),
            ),
            "no probability",
        ),
    ] {
        let error = refused(element, processors);
        assert!(error.contains(why), "{why}: {error}");
    }
    let taken = pack(
        json!({"a:p": pool("a:p", &[(well(json!("a:l")), 1)])}),
        json!({"a:l": list(vec![rule; MAX_RULES])}),
    );
    assert!(Pools::load(&taken, &["a:p"]).is_ok());
}

/// The blocks of the well through `processors`, over [`Ground`].
fn processed(processors: Value) -> Vec<Placed> {
    let element = (single(WELL, processors), 1);
    let registries = pack(json!({"a:p": pool("a:p", &[element])}), json!({}));
    let pools = Pools::load(&registries, &["a:p"]).unwrap();
    let Element::Template(piece) = &pools.pool(0).elements[0] else {
        panic!("not a template");
    };
    piece.blocks([3, 62, -7], Rotation::None, &Ground)
}

#[test]
fn processors_apply_one_after_another() {
    let change = |from: &str, to: &str| {
        json!({"processor_type": "rule", "rules": [{
            "input_predicate": {"predicate_type": "block_match", "block": from},
            "location_predicate": {"predicate_type": "always_true"},
            "output_state": to}]})
    };
    let count =
        |blocks: &[Placed], of: Block| blocks.iter().filter(|one| one.state.block() == of).count();
    let plain = processed(json!([]));
    let sandstone = count(&plain, Block::SANDSTONE);
    assert!(sandstone > 0);
    // The second sees what the first left.
    let both = json!([change("sandstone", "stone"), change("stone", "dirt"),]);
    assert_eq!(count(&processed(both), Block::DIRT), sandstone);
}

#[test]
fn protected_blocks_are_not_written_over() {
    // `replaceable` holds the air and the water of the ground, not its grass blocks.
    let kept = processed(json!([{"processor_type": "protected_blocks", "value": "#replaceable"}]));
    let under = |one: &Placed| Ground.block(one.pos).block() != Block::GRASS_BLOCK;
    let plain = processed(json!([]));
    assert!(plain.iter().any(under));
    assert!(!kept.iter().any(under));
    assert_eq!(kept.len(), plain.iter().filter(|one| !under(one)).count());
}

#[test]
fn a_block_rots_by_the_draw_of_its_place() {
    let rot = |integrity: f32| json!([{"processor_type": "block_rot", "integrity": integrity}]);
    let plain = processed(json!([]));
    let stays = |one: &&Placed| {
        let [x, y, z] = one.pos;
        LegacyRandom::new(position_seed(x, y, z)).next_float() <= 0.5
    };
    let left: Vec<Placed> = plain.iter().filter(stays).copied().collect();
    assert!(!left.is_empty() && left.len() < plain.len());
    assert_eq!(processed(rot(0.5)), left);
    // Each processor draws from a source of its own, seeded by the place: a second of the
    // same draws the same value and takes nothing more.
    let half = json!({"processor_type": "block_rot", "integrity": 0.5});
    assert_eq!(processed(json!([half.clone(), half])), left);
    assert_eq!(processed(rot(1.0)), plain);
    // What is not among the rottable blocks stays whatever the draw.
    let only = json!([{"processor_type": "block_rot", "integrity": 0.0,
        "rottable_blocks": ["sandstone"]}]);
    let others = plain
        .iter()
        .filter(|one| one.state.block() != Block::SANDSTONE);
    assert_eq!(processed(only), others.copied().collect::<Vec<_>>());
    // Those of a tag, too.
    let slabs = json!([{"processor_type": "block_rot", "integrity": 0.0,
        "rottable_blocks": "#slabs"}]);
    let left = processed(slabs);
    assert!(left.len() < plain.len());
    let others = plain
        .iter()
        .filter(|one| one.state.block() != Block::SANDSTONE_SLAB);
    assert_eq!(left, others.copied().collect::<Vec<_>>());
}

/// The well through `processors`, what is asked of the whole piece included, as written
/// within `x` of 0 to `east` in a world of `seed`.
fn written(processors: Value, east: i32, seed: i64) -> Vec<Placed> {
    let element = (single(WELL, processors), 1);
    let registries = pack(json!({"a:p": pool("a:p", &[element])}), json!({}));
    let pools = Pools::load(&registries, &["a:p"]).unwrap();
    let Element::Template(piece) = &pools.pool(0).elements[0] else {
        panic!("not a template");
    };
    let bounds = BoundingBox {
        min: [-64, -64, -64],
        max: [east, 319, 64],
    };
    piece.written_blocks(
        [3, 62, -7],
        Rotation::Quarter,
        &Ground,
        bounds,
        seed,
        [3, 62, -7],
    )
}

/// A `capped` processor which turns up to `limit` blocks `from` into suspicious gravel.
fn capped(limit: i64, from: &str) -> Value {
    json!({"processor_type": "capped", "limit": limit, "delegate": {
        "processor_type": "rule", "rules": [{
            "input_predicate": {"predicate_type": "block_match", "block": from},
            "location_predicate": {"predicate_type": "always_true"},
            "output_state": "minecraft:suspicious_gravel",
            "block_entity_modifier": {"type": "append_loot",
                "loot_table": "minecraft:archaeology/trail_ruins_common"}}]}})
}

/// `capped` changes as many blocks as its limit, taken over the whole piece in an order
/// of the seed and the place, each with loot whose seed is drawn at its own place.
#[test]
fn a_capped_processor_changes_so_many_blocks_of_the_whole_piece() {
    let gravel = |blocks: &[Placed]| {
        let found = blocks
            .iter()
            .filter(|one| one.state.block() == Block::SUSPICIOUS_GRAVEL);
        found.copied().collect::<Vec<_>>()
    };
    let plain = written(json!([]), 64, 5);
    let sandstone = plain
        .iter()
        .filter(|one| one.state.block() == Block::SANDSTONE)
        .count();
    assert!(sandstone > 6);
    let whole = written(json!([capped(3, "sandstone")]), 64, 5);
    let taken = gravel(&whole);
    assert_eq!((whole.len(), taken.len()), (plain.len(), 3));
    for one in &taken {
        let [x, y, z] = one.pos;
        let seed = LegacyRandom::new(position_seed(x, y, z)).next_long();
        let table = "minecraft:archaeology/trail_ruins_common";
        assert_eq!(one.loot, Some(Loot { table, seed }));
    }
    assert!(whole.iter().filter(|one| one.loot.is_some()).count() == 3);
    // Another world takes others.
    assert_ne!(
        gravel(&written(json!([capped(3, "sandstone")]), 64, 6)),
        taken
    );
    // A chunk which holds only part of the piece has the same blocks of it: the choice is
    // that of the whole.
    let east = taken.iter().map(|one| one.pos[0]).min().unwrap();
    let cut = written(json!([capped(3, "sandstone")]), east, 5);
    assert!(cut.len() < whole.len());
    let expected = whole.iter().filter(|one| one.pos[0] <= east);
    assert_eq!(cut, expected.copied().collect::<Vec<_>>());
    // A second takes what the first left, and a limit over what there is takes it all.
    let both = json!([capped(3, "sandstone"), capped(2, "sandstone")]);
    assert_eq!(gravel(&written(both, 64, 5)).len(), 5);
    let all = written(json!([capped(1000, "sandstone")]), 64, 5);
    assert_eq!(gravel(&all).len(), sandstone);
}

/// The blocks taken are the first that match in the order in which vanilla's
/// `Util.toShuffledList` puts the 127 of the piece, with the random `CappedProcessor`
/// takes at the piece's place: its first indices for two worlds, printed by vanilla's
/// own classes.
#[test]
fn a_capped_processor_takes_the_blocks_vanillas_takes() {
    let orders: [(i64, [usize; 32]); 2] = [
        (
            5,
            [
                126, 24, 40, 120, 17, 103, 31, 2, 10, 14, 33, 68, 81, 0, 29, 109, 121, 70, 11, 102,
                48, 53, 123, 73, 119, 115, 43, 76, 16, 83, 110, 75,
            ],
        ),
        (
            -4023,
            [
                16, 95, 47, 126, 7, 94, 63, 104, 92, 106, 72, 90, 62, 54, 111, 11, 3, 1, 69, 80,
                79, 118, 22, 27, 93, 36, 34, 38, 78, 110, 125, 108,
            ],
        ),
    ];
    for (seed, order) in orders {
        let plain = written(json!([]), 64, seed);
        assert_eq!(plain.len(), 127);
        let sandstone = |&i: &usize| plain[i].state.block() == Block::SANDSTONE;
        let mut first: Vec<usize> = order.into_iter().filter(sandstone).take(6).collect();
        assert_eq!(first.len(), 6);
        first.sort_unstable();
        let taken = written(json!([capped(6, "sandstone")]), 64, seed);
        let taken = taken
            .iter()
            .filter(|one| one.state.block() == Block::SUSPICIOUS_GRAVEL);
        let taken: Vec<_> = taken.map(|one| one.pos).collect();
        let expected: Vec<_> = first.iter().map(|&i| plain[i].pos).collect();
        assert_eq!(taken, expected, "seed {seed}");
    }
}

#[test]
fn the_trail_ruins_are_read_whole_from_the_prepared_data() {
    let registries = Registries::from_entries(&entries()).unwrap();
    let pools = Pools::load(&registries, &["minecraft:trail_ruins/tower"]).unwrap();
    assert!(pools.can_be_saved());
    let mut templates = std::collections::BTreeSet::new();
    let mut lists = std::collections::BTreeSet::new();
    for element in pools.pools.iter().flat_map(|pool| &pool.elements) {
        let Element::Template(piece) = element else {
            assert!(matches!(element, Element::Empty));
            continue;
        };
        templates.insert(piece.name.as_str());
        lists.extend(piece.processors.as_deref());
    }
    assert_eq!(templates.len(), 84);
    assert_eq!(
        lists.into_iter().collect::<Vec<_>>(),
        [
            "minecraft:trail_ruins_houses_archaeology",
            "minecraft:trail_ruins_roads_archaeology",
            "minecraft:trail_ruins_tower_top_archaeology",
        ]
    );
}

/// The watchtower of an outpost is a list: the tower, and the same overgrown, rotted
/// down to one block in twenty.
#[test]
fn the_pillager_outposts_are_read_whole_from_the_prepared_data() {
    let registries = Registries::from_entries(&entries()).unwrap();
    let start = ["minecraft:pillager_outpost/base_plates"];
    let pools = Pools::load(&registries, &start).unwrap();
    assert!(pools.can_be_saved());
    let elements = pools.pools.iter().flat_map(|pool| &pool.elements);
    let templates: std::collections::BTreeSet<_> = elements
        .flat_map(Element::templates)
        .map(|piece| piece.name.as_str())
        .collect();
    assert_eq!(templates.len(), 11);
    let (_, towers) = pools.get("minecraft:pillager_outpost/towers").unwrap();
    let [tower @ Element::List(held)] = towers.elements.as_slice() else {
        panic!("{:?}", towers.elements);
    };
    let held: Vec<_> = held
        .iter()
        .map(|one| (one.name.as_str(), one.processors.as_deref(), one.legacy))
        .collect();
    assert_eq!(
        held,
        [
            ("minecraft:pillager_outpost/watchtower", None, true),
            (
                "minecraft:pillager_outpost/watchtower_overgrown",
                Some("minecraft:outpost_rot"),
                true
            ),
        ]
    );
    // As high as the higher of the two.
    assert_eq!(tower.height(), 23);
}

/// The villages have only legacy elements: the two kinds on a template with a data marker.
#[test]
fn a_single_element_keeps_the_air_and_neither_keeps_a_structure_block() {
    let template = template::by_name("minecraft:igloo/bottom").unwrap();
    let count = |block: Block| {
        let of = |index: u8| BlockState::from_id(template.palettes[0][usize::from(index)][0]);
        let found = template.blocks.iter();
        found
            .filter(|one| of(one.1).unwrap().block() == block)
            .count()
    };
    let (air, markers) = (count(Block::AIR), count(Block::STRUCTURE_BLOCK));
    assert!(air > 0 && markers > 0);
    let left = |kind: &str| {
        let element = json!({"element_type": kind, "location": "minecraft:igloo/bottom",
            "projection": "rigid", "processors": []});
        let registries = pack(json!({"a:p": pool("a:p", &[(element, 1)])}), json!({}));
        let pools = Pools::load(&registries, &["a:p"]).unwrap();
        let Element::Template(piece) = &pools.pool(0).elements[0] else {
            panic!("{kind}");
        };
        let blocks = piece.blocks([0, 0, 0], Rotation::None, &Ground);
        let marked = |one: &Placed| one.state.block() == Block::STRUCTURE_BLOCK;
        assert!(!blocks.iter().any(marked), "{kind}");
        blocks.len()
    };
    let whole = template.blocks.len() - markers;
    assert_eq!(left("minecraft:single_pool_element"), whole);
    assert_eq!(left("minecraft:legacy_single_pool_element"), whole - air);
}

#[test]
fn a_saved_element_is_found_only_whole() {
    let pools = villages();
    let found = pools.pools.iter().flat_map(|pool| &pool.elements);
    let piece = found
        .filter_map(|element| match element {
            Element::Template(piece) if piece.legacy => Some(&**piece),
            _ => None,
        })
        .find(|piece| piece.projection == Projection::Rigid)
        .unwrap();
    let (name, list) = (&piece.name, piece.processors.as_deref());
    let other = Projection::TerrainMatching;
    assert!(pools.element(name, list, Projection::Rigid, true).is_some());
    assert!(pools.element(name, list, other, true).is_none());
    assert!(
        pools
            .element(name, list, Projection::Rigid, false)
            .is_none()
    );
    assert!(
        pools
            .element(name, Some("none"), Projection::Rigid, true)
            .is_none()
    );
}

/// The final state of a jigsaw is written without what the jigsaw itself held.
#[test]
fn what_a_jigsaw_held_is_gone_with_it() {
    let pools = villages();
    let mut checked = 0;
    let elements = pools.pools.iter().flat_map(|pool| &pool.elements);
    for element in elements {
        let Element::Template(piece) = element else {
            continue;
        };
        let template = piece.template;
        let blocks = piece.blocks([0, 64, 0], Rotation::None, &Ground);
        for jigsaw in template.jigsaws {
            let holds = |&(at, _, held): &([u8; 3], u8, u8)| at == jigsaw.at && held != 0;
            if !template.blocks.iter().any(holds) {
                continue;
            }
            for block in blocks.iter().filter(|block| block.at == jigsaw.at) {
                assert_eq!(block.held, None, "{}", piece.name);
                checked += 1;
            }
        }
    }
    assert!(checked > 0);
}

/// The pools of the ancient city, one of which names a template vanilla does not have.
#[test]
fn the_ancient_city_is_read_whole_from_the_prepared_data() {
    let registries = Registries::from_entries(&entries()).unwrap();
    let start = ["minecraft:ancient_city/city_center"];
    let pools = Pools::load(&registries, &start).unwrap();
    assert!(pools.can_be_saved());
    let elements = pools.pools.iter().flat_map(|pool| &pool.elements);
    let (empty, held): (Vec<_>, Vec<_>) = elements
        .flat_map(Element::templates)
        .partition(|piece| piece.template.size == [0; 3]);
    let empty: Vec<_> = empty.iter().map(|piece| piece.name.as_str()).collect();
    let absent = "minecraft:ancient_city/walls/intact_horizontal_wall_stairs_5";
    assert_eq!(empty, [absent]);
    assert!(!held.is_empty());
}

/// The pools of the four bastions: their processors, and the pools of their creatures.
#[test]
fn the_bastions_are_read_whole_from_the_prepared_data() {
    let registries = Registries::from_entries(&entries()).unwrap();
    let pools = Pools::load(&registries, &["minecraft:bastion/starts"]).unwrap();
    assert!(pools.can_be_saved());
}

/// `axis_aligned_linear_pos`: the chance goes with the distance from the pivot along its
/// axis alone, from none where it starts to certain where it ends, and stays there.
#[test]
fn a_position_test_draws_by_the_distance_along_its_axis() {
    let along = Along {
        chances: [0.0, 1.0],
        distances: [10, 50],
        axis: 1,
    };
    let pivot = [0, 64, 0];
    let held = |pos: [i32; 3]| {
        let mut random = LegacyRandom::new(7);
        (0..200)
            .filter(|_| along.holds(pos, pivot, &mut random))
            .count()
    };
    assert_eq!(held([1000, 64, 1000]), 0);
    assert_eq!(held([0, 74, 0]), 0);
    assert_eq!(held([0, 114, 0]), 200);
    assert_eq!(held([0, -200, 0]), 200);
    let half = held([0, 94, 0]);
    assert!((70..130).contains(&half), "{half}");
}
