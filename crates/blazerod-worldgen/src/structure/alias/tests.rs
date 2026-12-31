use std::{fs, path::Path};

use serde_json::{Value, json};

use super::*;

/// `vectors.txt`: the four aliases of the trial chambers as vanilla's own `PoolAliasLookup`
/// gives them, for a seed and a start each.
#[test]
fn the_aliases_of_a_trial_chamber_are_drawn_as_vanilla_draws_them() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"));
    let path = path.join("../../data/generated/datapack_entries.json");
    let text = fs::read(path).expect("run `cargo xtask vanilla`");
    let entries: Value = serde_json::from_slice(&text).unwrap();
    let registries = crate::density::Registries::from_entries(&entries).unwrap();
    let mut structures = registries.structures().into_iter();
    let chambers = structures.find(|one| one.0 == "minecraft:trial_chambers");
    let bindings = read(chambers.unwrap().1.get("pool_aliases")).unwrap();
    let mut checked = 0;
    for line in include_str!("vectors.txt").lines() {
        let words: Vec<&str> = line.split(' ').collect();
        let number = |i: usize| words[i].parse::<i32>().unwrap();
        let seed = words[0].parse().unwrap();
        let drawn = resolve(&bindings, seed, [1, 2, 3].map(number));
        let names = ["ranged", "slow_ranged", "melee", "small_melee"];
        for (name, target) in names.iter().zip(&words[4..]) {
            let alias = format!("minecraft:trial_chambers/spawner/contents/{name}");
            let found = drawn.iter().find(|one| one.0 == alias);
            let expected = format!("minecraft:trial_chambers/spawner/{target}");
            assert_eq!(found.map(|one| one.1.as_str()), Some(&*expected), "{line}");
        }
        checked += 1;
    }
    assert_eq!(checked, 12);
}

fn direct(alias: &str, target: &str) -> Value {
    json!({"type": "minecraft:direct", "alias": alias, "target": target})
}

fn choice(weights: &[i64]) -> Value {
    let target = |(at, weight): (usize, &i64)| json!({"data": at.to_string(), "weight": weight});
    let targets: Vec<Value> = weights.iter().enumerate().map(target).collect();
    json!({"type": "minecraft:random", "alias": "a", "targets": targets})
}

#[test]
fn a_list_of_aliases_out_of_its_bounds_is_refused() {
    let read = |json: Value| super::read(Some(&json));
    assert_eq!(super::read(None).unwrap(), []);
    let most = vec![direct("a", "b"); MAX_BINDINGS];
    assert_eq!(
        read(Value::Array(most.clone())).unwrap().len(),
        MAX_BINDINGS
    );
    let more = vec![direct("a", "b"); MAX_BINDINGS + 1];
    assert!(read(Value::Array(more)).is_err());
    // Those of a group count with those around it.
    let group = |inner: Vec<Value>| json!({"type": "minecraft:random_group", "groups": [{"data": inner, "weight": 1}]});
    assert!(read(json!([group(most[1..].to_vec())])).is_ok());
    assert!(read(json!([group(most.clone())])).is_err());
    assert!(read(json!([choice(&[1; MAX_BINDINGS])])).is_ok());
    assert!(read(json!([choice(&[1; MAX_BINDINGS + 1])])).is_err());
    let max = i64::from(i32::MAX);
    assert!(read(json!([choice(&[max])])).is_ok());
    assert!(read(json!([choice(&[0, 1])])).is_ok());
    for weights in [&[][..], &[0, 0], &[max, 1], &[max + 1], &[-1, 2]] {
        assert!(read(json!([choice(weights)])).is_err(), "{weights:?}");
    }
    for wrong in [
        json!([{"type": "minecraft:direct", "target": "b"}]),
        json!([{"type": "minecraft:direct", "alias": "a"}]),
        json!([{"type": "minecraft:other", "alias": "a", "target": "b"}]),
        json!([{"type": "minecraft:random", "alias": "a",
            "targets": [{"data": 3, "weight": 1}]}]),
        json!([group(vec![json!({})])]),
    ] {
        assert!(read(wrong.clone()).is_err(), "{wrong}");
    }
}

/// `WeightedList`: the draw is one number below the sum of the weights, and each choice
/// takes as many of them as it weighs.
#[test]
fn an_alias_is_drawn_by_its_weight() {
    let list = vec![("a", 2), ("never", 0), ("b", 3)];
    let mut seen = Vec::new();
    for seed in 0..100 {
        let number = LegacyRandom::new(seed).next_int_bounded(5);
        let wanted = if number < 2 { "a" } else { "b" };
        let found = drawn(&list, &mut LegacyRandom::new(seed));
        assert_eq!(found, Some(&wanted), "seed {seed}: {number}");
        seen.push(number);
    }
    assert!((0..5).all(|number| seen.contains(&number)));
}
