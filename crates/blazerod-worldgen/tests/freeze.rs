//! `freeze_top_layer` against vanilla 26.4.1: `data/freeze.json` comes from the same Java
//! program as `data/plant.json` (see `plant.rs`), over the same made-up terrain, one
//! biome to a world.

mod common;
mod features;

use serde_json::json;

/// The same ice, snow and snowy ground as vanilla, by biome and by height.
#[test]
fn freezing_matches_vanilla() {
    features::places_as_vanilla("freeze");
}

/// A biome which does not say whether anything falls there is refused, as vanilla
/// refuses it.
#[test]
fn a_biome_without_precipitation_is_refused() {
    let mut entries = features::entries();
    let biome = &mut entries["worldgen/biome"]["minecraft:the_void"];
    let mut json: serde_json::Value = serde_json::from_str(biome.as_str().unwrap()).unwrap();
    json.as_object_mut().unwrap().remove("has_precipitation");
    json["features"] = json!([[{"feature": {"type": "freeze_top_layer"}, "placement": []}]]);
    *biome = json.to_string().into();
    let error = features::load_entries(&entries, "minecraft:the_void").unwrap_err();
    let error = error.to_string();
    assert!(error.contains("invalid has_precipitation"), "{error}");
}
