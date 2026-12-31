//! `simple_block`, `block_column` and the selectors against vanilla 26.4.1:
//! `data/plant.json` comes from a Java program, outside the repository, which runs
//! vanilla's features over vanilla's `WorldGenRegion` and `ProtoChunk`s, filled with
//! a made-up terrain (`features::places_as_vanilla`).

use serde_json::{Value, json};

mod common;
mod features;
use features::{places_as_vanilla, refused, with};

/// The same blocks, heightmaps, marks, ticks and random draws as vanilla: every kind of
/// provider, every survival rule and every selector, with vanilla's own features.
#[test]
fn plants_match_vanilla() {
    places_as_vanilla("plant");
}

/// What a datapack could nest, repeat or enlarge without end is refused when read.
#[test]
fn hostile_plants_are_refused() {
    let nested = |feature: &Value| json!({"feature": feature, "placement": []});
    let simple = json!({"type": "simple_block", "to_place": "minecraft:stone_block"});
    refused(&[], simple, "unknown block state provider");
    let stone = json!({"type": "simple_block", "to_place": {"id": "minecraft:stone"}});

    // A selector which places itself, by name.
    let again = json!({"type": "sequence", "features": "minecraft:again"});
    let named = json!({"type": "simple_random_selector", "features": "minecraft:again"});
    let added = [
        ("worldgen/feature", "minecraft:again", again),
        (
            "worldgen/placed_feature",
            "minecraft:again",
            nested(&json!("minecraft:again")),
        ),
    ];
    refused(&added, named, "too deeply");

    let mut deep = stone.clone();
    for _ in 0..16 {
        deep = json!({"type": "sequence", "features": [nested(&deep)]});
    }
    assert!(with(&[], deep.clone()).is_ok());
    let deeper = json!({"type": "sequence", "features": [nested(&deep)]});
    refused(&[], deeper, "too deeply");

    let filtered = json!({"feature": stone, "placement": [{"type": "biome"}]});
    let filtering = json!({"type": "sequence", "features": [filtered]});
    refused(&[], filtering, "may not filter on biomes");

    // Each level places the one below many times over, by name.
    let names: Vec<String> = (0..10).map(|i| format!("minecraft:wide_{i}")).collect();
    let mut levels = vec![
        ("worldgen/feature", names[0].as_str(), stone.clone()),
        (
            "worldgen/placed_feature",
            names[0].as_str(),
            nested(&json!(names[0])),
        ),
    ];
    for i in 1..names.len() {
        let below = vec![names[i - 1].as_str(); 8];
        let feature = json!({"type": "sequence", "features": below});
        levels.push(("worldgen/feature", names[i].as_str(), feature));
        let placed = nested(&json!(names[i]));
        levels.push(("worldgen/placed_feature", names[i].as_str(), placed));
    }
    refused(&levels, json!(names[9]), "too long");

    let column = |height: i64| {
        json!({"type": "block_column", "direction": "up", "prioritize_tip": false,
            "allowed_placement": {"type": "true"},
            "layers": [{"height": height, "provider": {"id": "minecraft:stone"}}]})
    };
    assert!(with(&[], column(1000)).is_ok());
    refused(&[], column(i64::from(i32::MAX)), "too long");
    refused(&[], column(-1), "invalid height");

    // A provider which names itself, and one which names another many times over.
    let rules = |then: &str, count: usize| {
        let rule = json!({"if_true": {"type": "true"}, "then": then});
        json!({"type": "rule_based", "rules": vec![rule; count]})
    };
    let block = |provider: &str| json!({"type": "simple_block", "to_place": provider});
    let cycle = [(
        "worldgen/block_state_provider",
        "minecraft:a",
        rules("minecraft:a", 1),
    )];
    refused(&cycle, block("minecraft:a"), "nested too deeply");
    let wide = [
        (
            "worldgen/block_state_provider",
            "minecraft:a",
            rules("minecraft:b", 100),
        ),
        (
            "worldgen/block_state_provider",
            "minecraft:b",
            rules("minecraft:c", 100),
        ),
        (
            "worldgen/block_state_provider",
            "minecraft:c",
            json!({"id": "minecraft:stone"}),
        ),
    ];
    refused(&wide, block("minecraft:a"), "or too many");
}

/// A block whose survival rule is not written leaves the kind unwritten, as any other.
#[test]
fn a_block_without_a_rule_is_not_placed() {
    // No feature places a ladder, so its rule is not soon written.
    let ladder = json!({"type": "simple_block", "to_place": {"id": "minecraft:ladder"}});
    let features = with(&[], ladder).unwrap();
    assert_eq!(features.unwritten(), ["minecraft:simple_block"]);
}
