//! The cooking recipes and the values of the fuels for `blazerod_data::recipes`.

use std::{collections::BTreeSet, fmt::Write};

use serde_json::Value;

use crate::{Result, recipes::Items};

const KINDS: [(&str, &str); 4] = [
    ("minecraft:smelting", "SMELTING"),
    ("minecraft:blasting", "BLASTING"),
    ("minecraft:smoking", "SMOKING"),
    ("minecraft:campfire_cooking", "CAMPFIRE_COOKING"),
];

/// Fields that are read, or have no effect on cooking. Any other one makes the generation fail.
const KNOWN: [&str; 8] = [
    "type",
    "category",
    "group",
    "show_notification",
    "ingredient",
    "result",
    "experience",
    "cookingtime",
];

/// The predicate which the fuel providers ask about: `evaluate` answers it by itself.
const FAST: &str = "minecraft:block/fast_cooking";

/// The JSON of each entry of `registry` in `datapack_entries.json`.
fn entries(datapack: &Value, registry: &str) -> Result<Vec<(String, Value)>> {
    let entries = datapack[registry].as_object().ok_or("registry expected")?;
    let parse = |(name, json): (&String, &Value)| {
        let json = serde_json::from_str(json.as_str().ok_or("JSON expected")?)?;
        Ok((name.clone(), json))
    };
    entries.iter().map(parse).collect()
}

/// A number provider, for a block which `fast` says is one of [`FAST`]. Only what the fuels use.
fn evaluate(providers: &[(String, Value)], value: &Value, fast: bool) -> Result<f64> {
    let get = |value| evaluate(providers, value, fast);
    Ok(match value {
        Value::Number(number) => number.as_f64().ok_or("number expected")?,
        Value::String(name) => {
            let found = providers.iter().find(|(known, _)| known == name);
            get(&found.ok_or_else(|| format!("unknown provider: {name}"))?.1)?
        }
        _ => match value["type"].as_str() {
            // `Math.divideExact`: only used by the integers.
            Some("minecraft:div") => (get(&value["left"])? as i64)
                .checked_div(get(&value["right"])? as i64)
                .ok_or("division by zero")? as f64,
            Some("minecraft:conditional") if value["condition"] == FAST => {
                get(&value[if fast { "on_true" } else { "on_false" }])?
            }
            _ => return Err(format!("unknown provider: {value}").into()),
        },
    })
}

fn values(code: &mut String, datapack: &Value, registry: &str, table: &str, kind: &str) -> Result {
    let providers = entries(datapack, registry)?;
    writeln!(code, "static {table}: &[(&str, [{kind}; 2])] = &[")?;
    for (name, value) in &providers {
        if !name.starts_with("minecraft:cooking/") {
            continue;
        }
        let slow = evaluate(&providers, value, false)?;
        let fast = evaluate(&providers, value, true)?;
        writeln!(code, "({name:?}, [{slow}{kind}, {fast}{kind}]),")?;
    }
    writeln!(code, "];")?;
    Ok(())
}

pub fn generate(datapack: &Value, tags: &Value, names: &[&str]) -> Result<String> {
    let items = Items { names, tags };
    let predicates = entries(datapack, "predicate")?;
    let fast = predicates.iter().find(|(name, _)| name == FAST);
    let fast = &fast.ok_or("fast_cooking expected")?.1;
    let blocks = serde_json::json!(["minecraft:smoker", "minecraft:blast_furnace"]);
    if fast["type"] != "minecraft:match_block" || fast["blocks"] != blocks {
        return Err(format!("another fast_cooking: {fast}").into());
    }
    let mut code = String::new();
    let recipes = entries(datapack, "recipe")?;
    for (kind, table) in KINDS {
        writeln!(code, "pub static {table}: &[CookingRecipe] = &[")?;
        // Vanilla takes the first match in an order which an overlap would make matter.
        let mut taken = BTreeSet::new();
        for (name, recipe) in recipes.iter().filter(|(_, recipe)| recipe["type"] == kind) {
            let fields = recipe.as_object().ok_or("object expected")?;
            let result = recipe["result"].as_object().ok_or("result expected")?;
            if fields.keys().any(|key| !KNOWN.contains(&key.as_str()))
                || result.keys().any(|key| key != "id")
            {
                return Err(format!("{name}: unknown field").into());
            }
            let ingredient = items.ingredient(&recipe["ingredient"])?;
            let listed = ingredient.trim_matches(['&', '[', ']']).split(',');
            if !listed.map(str::to_owned).all(|item| taken.insert(item)) {
                return Err(format!("{name}: an ingredient of two recipes").into());
            }
            let result = recipe["result"]["id"].as_str().ok_or("name expected")?;
            let experience = recipe["experience"].as_f64().unwrap_or(0.0) as f32;
            let time = recipe["cookingtime"].as_i64().ok_or("time expected")?;
            writeln!(
                code,
                "CookingRecipe {{ name: {name:?}, ingredient: {ingredient}, result: Item({}), \
                 experience: {experience}f32, time: {time} }},",
                items.id(result)?
            )?;
        }
        writeln!(code, "];")?;
    }
    values(
        &mut code,
        datapack,
        "context_int_provider",
        "BURN_TIMES",
        "i32",
    )?;
    let registry = "context_float_provider";
    values(&mut code, datapack, registry, "SPEED_MULTIPLIERS", "f32")?;
    Ok(code)
}
