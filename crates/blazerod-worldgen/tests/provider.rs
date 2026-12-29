//! Value providers against vanilla 26.4.1: the digests come from a Java program,
//! outside the repository, which reads the same JSON with vanilla's codecs and draws
//! 4000 values from the same generator.

use blazerod_worldgen::{
    provider::{Anchors, FloatProvider, HeightProvider, IntProvider},
    random::{LegacyRandom, Random, RandomSource, WorldgenRandom},
};
use serde_json::Value;

mod common;
use common::Digest;

/// The digest of the draws of one case, or `refused`.
fn draw(case: &Value) -> String {
    let seed = case["seed"].as_i64().unwrap();
    let mut random = WorldgenRandom::new(Random::Legacy(LegacyRandom::new(seed)));
    let number = |key: &str| case[key].as_i64().unwrap() as i32;
    let json = &case["json"];
    let mut digest = Digest::new();
    let mut add = |value: i64| digest.add(value as u64);
    let read = match case["kind"].as_str().unwrap() {
        "int" => IntProvider::from_json(json).map(|provider| {
            provider
                .bounds()
                .iter()
                .for_each(|&bound| add(bound.into()));
            (0..4000).for_each(|_| add(provider.sample(&mut random).into()));
        }),
        "float" => FloatProvider::from_json(json).map(|provider| {
            let bits = |value: f32| i64::from(value.to_bits() as i32);
            provider.bounds().iter().for_each(|&bound| add(bits(bound)));
            (0..4000).for_each(|_| add(bits(provider.sample(&mut random))));
        }),
        _ => {
            let anchors = Anchors {
                min_y: number("min_y"),
                height: number("height"),
                sea_level: number("sea_level"),
            };
            HeightProvider::from_json(json, anchors).map(|provider| {
                (0..4000).for_each(|_| add(provider.sample(&mut random).into()));
            })
        }
    };
    if read.is_none() {
        return "refused".into();
    }
    // Both have drawn as much from the generator.
    add(random.next_long());
    format!("{:x}", digest.0)
}

#[test]
fn providers_draw_what_vanilla_draws() {
    let cases: Vec<Value> = serde_json::from_str(include_str!("data/provider.json")).unwrap();
    let differences: Vec<String> = cases
        .iter()
        .filter(|case| draw(case) != case["digest"].as_str().unwrap())
        .map(|case| format!("{} {}: {}", case["kind"], case["json"], draw(case)))
        .collect();
    assert!(cases.len() > 80, "{} cases", cases.len());
    assert!(differences.is_empty(), "differ: {differences:#?}");
}

#[test]
fn providers_which_vanilla_would_fail_to_draw_are_refused() {
    use serde_json::json;
    let anchors = |sea_level| Anchors {
        min_y: -64,
        height: 384,
        sea_level,
    };
    // Ranges whose size is not an `int`, plateaus which leave nothing to draw from,
    // infinite numbers: vanilla reads them, then throws as it draws.
    for int in [
        json!({"type": "uniform", "min_inclusive": i32::MIN, "max_inclusive": i32::MAX}),
        json!({"type": "biased_to_bottom", "min_inclusive": -1, "max_inclusive": i32::MAX}),
        json!({"type": "trapezoid", "min": 0, "max": 5, "plateau": -50}),
        json!({"type": "trapezoid", "min": 0, "max": 5, "plateau": i32::MIN}),
        json!({"type": "weighted_list", "distribution": [
            {"data": 1, "weight": i32::MAX}, {"data": 2, "weight": 1}]}),
        json!({"type": "weighted_list", "distribution": [
            {"data": 1, "weight": -1}, {"data": 2, "weight": 5}]}),
        // Its width wraps below the plateau.
        json!({"type": "trapezoid", "min": -8, "max": i32::MAX - 1, "plateau": -3}),
        json!({"type": "trapezoid", "min": -(i32::MAX - 1), "max": i32::MAX - 1, "plateau": 0}),
    ] {
        assert!(IntProvider::from_json(&int).is_none(), "{int}");
    }
    let infinite = json!({"type": "uniform", "min_inclusive": 0.0, "max_exclusive": 1e39});
    assert!(FloatProvider::from_json(&infinite).is_none());
    let far = json!({"type": "uniform",
        "min_inclusive": {"relative_to_sea_level": 0}, "max_inclusive": {"absolute": 10}});
    assert!(HeightProvider::from_json(&far, anchors(i32::MIN)).is_none());
    let hollow = json!({"type": "trapezoid", "plateau": -100,
        "min_inclusive": {"absolute": 0}, "max_inclusive": {"absolute": 10}});
    assert!(HeightProvider::from_json(&hollow, anchors(63)).is_none());
}

/// Extreme values which are accepted never panic.
#[test]
fn extreme_providers_can_be_drawn() {
    use serde_json::json;
    let mut random = LegacyRandom::new(5);
    let top = i32::MAX - 1;
    for int in [
        json!({"type": "uniform", "min_inclusive": 1, "max_inclusive": i32::MAX}),
        json!({"type": "very_biased_to_bottom", "min_inclusive": i32::MIN, "max_inclusive": -2}),
        json!({"type": "trapezoid", "min": -(top / 2), "max": top / 2, "plateau": 0}),
        json!({"type": "trapezoid", "min": 0, "max": top, "plateau": 0}),
        json!({"type": "clamped_normal", "mean": 3e38, "deviation": 3e38,
            "min_inclusive": i32::MIN, "max_inclusive": i32::MAX}),
    ] {
        let provider = IntProvider::from_json(&int).unwrap();
        (0..100).for_each(|_| {
            provider.sample(&mut random);
        });
    }
    let anchors = Anchors {
        min_y: -64,
        height: 384,
        sea_level: i32::MAX - 100,
    };
    for kind in ["biased_to_bottom", "very_biased_to_bottom"] {
        let height = json!({"type": kind, "inner": i32::MAX,
            "min_inclusive": {"absolute": -2032}, "max_inclusive": {"relative_to_sea_level": 0}});
        if let Some(provider) = HeightProvider::from_json(&height, anchors) {
            (0..100).for_each(|_| {
                provider.sample(&mut random);
            });
        }
        let narrow = json!({"type": kind, "inner": 2,
            "min_inclusive": {"relative_to_sea_level": 0},
            "max_inclusive": {"relative_to_sea_level": 100}});
        let provider = HeightProvider::from_json(&narrow, anchors).unwrap();
        (0..100).for_each(|_| assert!(provider.sample(&mut random) >= anchors.sea_level));
    }
}

/// `most` bounds the draws, which `bounds`, vanilla's, does not always.
#[test]
fn the_largest_value_drawn_is_told() {
    use serde_json::json;
    let int = |json| IntProvider::from_json(&json).unwrap();
    let above = json!({"type": "clamped", "min_inclusive": 100, "max_inclusive": 200,
        "source": {"type": "uniform", "min_inclusive": 0, "max_inclusive": 10}});
    assert_eq!(int(above.clone()).bounds(), [100, 10]);
    assert_eq!(int(above.clone()).most(), 100);
    let list = json!({"type": "weighted_list", "distribution": [
        {"data": above, "weight": 1}, {"data": 1000, "weight": 0}]});
    assert_eq!(int(list).most(), 100);
    let float = |min: f32, max: f32, plateau: f32| {
        let json = json!({"type": "trapezoid", "min": min, "max": max, "plateau": plateau});
        FloatProvider::from_json(&json).unwrap().most()
    };
    assert_eq!(float(0.0, 16.0, 4.0), 16.0);
    assert_eq!(float(0.0, 2.0, -8.0), 5.0);
    assert_eq!(float(-3e38, 3e38, 0.0), f32::INFINITY);
}
