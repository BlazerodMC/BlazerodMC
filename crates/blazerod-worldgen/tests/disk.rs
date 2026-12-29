//! `disk` against vanilla 26.4.1: `data/disk.json` comes from the same Java program as
//! `data/plant.json` (see `plant.rs`), over the same made-up terrain.

use serde_json::{Value, json};

mod common;
mod features;
use features::{refused, with};

/// The same blocks, marks and random draws as vanilla, with vanilla's own disks and
/// written ones.
#[test]
fn disks_match_vanilla() {
    features::places_as_vanilla("disk");
}

/// Numbers out of the ranges of vanilla's codec are refused, and the work of a disk is
/// counted.
#[test]
fn hostile_disks_are_refused() {
    let disk = |key: &str, value: Value| {
        let mut disk = json!({"type": "disk", "state_provider": {"id": "minecraft:sand"},
            "target": {"type": "true"}, "radius": 8, "half_height": 4});
        disk[key] = value;
        disk
    };
    assert!(with(&[], disk("radius", json!(0))).is_ok());
    for (key, value) in [("radius", 9), ("radius", -1), ("half_height", 5)] {
        refused(&[], disk(key, json!(value)), "invalid");
    }
    // A test whose cost fills 64 bits.
    let mut target = json!({"type": "true"});
    for _ in 0..5 {
        target = json!({"type": "volume_match", "min": [-16, -16, -16], "max": [16, 16, 16],
            "match": target});
    }
    let placed = json!({"type": "sequence",
        "features": [{"feature": disk("target", target), "placement": []}]});
    refused(&[], placed, "too long");
}
