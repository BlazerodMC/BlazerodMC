//! `lake` against vanilla 26.4.1: `data/lake.json` comes from the same Java program as
//! `data/plant.json` (see `plant.rs`), over the same made-up terrain.

mod common;
mod features;

use features::refused;
use serde_json::json;

/// The same pools, walls, ice, marks, ticks and random draws as vanilla, with vanilla's
/// own lakes and written ones.
#[test]
fn lakes_match_vanilla() {
    features::places_as_vanilla("lake");
}

/// A lake whose work fills the limit is refused.
#[test]
fn hostile_lakes_are_refused() {
    let water = json!({"id": "minecraft:water"});
    let all = json!({"type": "true"});
    let mut lake = json!({"type": "lake", "fluid": water, "barrier": water,
        "can_place_feature": all, "can_replace_with_air_or_fluid": all,
        "can_replace_with_barrier": all});
    assert!(features::with(&[], lake.clone()).is_ok());
    lake["can_place_feature"] = json!({"type": "all_of", "predicates": vec![all; 100_000]});
    let often = |feature: serde_json::Value| {
        json!({"type": "sequence", "features": [{"feature": feature,
            "placement": [{"type": "count", "count": 256}]}]})
    };
    refused(&[], often(lake), "too long");
}
