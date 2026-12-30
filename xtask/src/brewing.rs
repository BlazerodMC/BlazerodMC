//! The brewing recipes and the values of the brewing fuels for `blazerod_data::recipes`.

use std::{collections::BTreeMap, fmt::Write};

use serde_json::Value;

use crate::{Result, recipes::Items};

const KIND: &str = "minecraft:brewing";
/// The tag of the bottles which go in a stand without being the input of a recipe.
const INPUTS_TAG: &str = "minecraft:brewing_potion_inputs";

/// `uses` or `speed_multiplier` providers of the fuels, which are constants.
fn values(code: &mut String, datapack: &Value, registry: &str, table: &str, kind: &str) -> Result {
    let providers = datapack[registry].as_object().ok_or("registry expected")?;
    writeln!(code, "static {table}: &[(&str, {kind})] = &[")?;
    for (name, json) in providers {
        if name.starts_with("minecraft:brewing/") {
            let json = json.as_str().ok_or("JSON expected")?;
            let value: Value = serde_json::from_str(json)?;
            let value = value
                .as_f64()
                .ok_or_else(|| format!("{name}: not a constant"))?;
            writeln!(code, "({name:?}, {value}{kind}),")?;
        }
    }
    writeln!(code, "];")?;
    Ok(())
}

pub fn generate(
    datapack: &Value,
    tags: &Value,
    names: &[&str],
    potions: &[&str],
) -> Result<String> {
    let items = Items { names, tags };
    let potion = |name: &str| -> Result<usize> {
        let found = potions.iter().position(|known| *known == name);
        Ok(found.ok_or_else(|| format!("unknown potion: {name}"))?)
    };
    // By what the search is made on: reagent, bottle, potion.
    let mut recipes = BTreeMap::new();
    let all = datapack["recipe"].as_object().ok_or("registry expected")?;
    for (name, json) in all {
        let recipe: Value = serde_json::from_str(json.as_str().ok_or("JSON expected")?)?;
        if recipe["type"] != KIND {
            continue;
        }
        let input = recipe["input"]["item"]
            .as_str()
            .ok_or("item name expected")?;
        let held = recipe["input"]["potion_contents"]["potions"]
            .as_str()
            .ok_or("potion name expected")?;
        let output = &recipe["output"];
        let result = output["id"].as_str().ok_or("item name expected")?;
        let given = output["components"]["minecraft:potion_contents"]["potion"]
            .as_str()
            .ok_or("potion name expected")?;
        let reagent = recipe["reagent"].as_object().ok_or("reagent expected")?;
        // Anything else would change what matches or what comes out.
        let plain = recipe["input"]
            .as_object()
            .is_some_and(|input| input.len() == 2)
            && reagent.len() == 1
            && output.as_object().is_some_and(|output| output.len() == 2)
            && output["components"]
                .as_object()
                .is_some_and(|c| c.len() == 1);
        if !plain {
            return Err(format!("{name}: unknown field").into());
        }
        let reagent = reagent["item"].as_str().ok_or("item name expected")?;
        let key = (items.id(reagent)?, items.id(input)?, potion(held)?);
        let value = (items.id(result)?, potion(given)?);
        if recipes.insert(key, value).is_some() {
            return Err(format!("{name}: two recipes of the same things").into());
        }
    }
    let mut code = String::from("pub static BREWING: &[BrewingRecipe] = &[\n");
    for (&(reagent, input, held), &(result, given)) in &recipes {
        writeln!(
            code,
            "BrewingRecipe {{ reagent: Item({reagent}), input: Item({input}), \
             potion: Potion({held}), output: Item({result}), result: Potion({given}) }},"
        )?;
    }
    writeln!(code, "];")?;
    let tagged = items.ingredient(&Value::String(format!("#{INPUTS_TAG}")))?;
    let tagged = tagged.trim_matches(['&', '[', ']']).split(',');
    let mut inputs: Vec<usize> = tagged
        .map(|item| {
            item.trim_start_matches("Item(")
                .trim_end_matches(')')
                .parse()
        })
        .collect::<std::result::Result<_, _>>()?;
    inputs.extend(recipes.keys().map(|&(_, input, _)| input));
    inputs.sort_unstable();
    inputs.dedup();
    let inputs: Vec<String> = inputs.iter().map(|id| format!("Item({id})")).collect();
    writeln!(
        code,
        "static BREWING_INPUTS: &[Item] = &[{}];",
        inputs.join(",")
    )?;
    values(
        &mut code,
        datapack,
        "context_int_provider",
        "BREWING_USES",
        "i32",
    )?;
    let registry = "context_float_provider";
    values(&mut code, datapack, registry, "BREWING_SPEEDS", "f32")?;
    Ok(code)
}
