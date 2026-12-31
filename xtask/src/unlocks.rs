//! Which recipes the advancements of `recipe/` reward, turned round: by what the player does.
//! The server has no advancements yet and looks these tables up in their place.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

use serde_json::Value;

use crate::Result;
use crate::recipes::Items;

/// `recipes` are the names of `recipes::BOOK`, in its order, which is that of the names.
pub fn generate(datapack: &Value, items: &Items, recipes: &[&String]) -> Result<String> {
    let advancements = datapack["advancement/recipes"].as_object();
    let advancements = advancements.ok_or("registry expected")?;
    let mut by_item: BTreeMap<u16, BTreeSet<u16>> = BTreeMap::new();
    let mut in_water = BTreeSet::new();
    let mut at_once = BTreeSet::new();
    let mut by_slots = BTreeSet::new();
    let mut of_recipe = BTreeMap::new();
    for (name, json) in advancements {
        let advancement: Value = serde_json::from_str(json.as_str().ok_or("JSON expected")?)?;
        // The root of the tab rewards nothing.
        let Some(rewards) = advancement["rewards"]["recipes"].as_array() else {
            continue;
        };
        let mut rewarded = Vec::new();
        for reward in rewards {
            let reward = reward.as_str().ok_or("recipe name expected")?;
            let index = recipes.binary_search_by_key(&reward, |name| name.as_str());
            let index = index.map_err(|_| format!("{name} rewards {reward}, not in the book"))?;
            rewarded.push(u16::try_from(index)?);
        }
        // Each rewards one recipe, and each recipe has one: the file of a player is read and
        // written by it.
        let (namespace, path) = name.split_once(':').ok_or("name without a namespace")?;
        let id = format!("{namespace}:recipes/{path}");
        let [recipe] = rewarded[..] else {
            return Err(format!("{name}: not one reward").into());
        };
        if of_recipe.insert(recipe, id).is_some() {
            return Err(format!("{name}: a second advancement for its recipe").into());
        }
        // One criterion is enough: the tables have one row each.
        if advancement["requirements"].as_array().map(Vec::len) != Some(1) {
            return Err(format!("{name}: more than one requirement").into());
        }
        let criteria = advancement["criteria"].as_object();
        for criterion in criteria.ok_or("criteria expected")?.values() {
            let trigger = criterion["trigger"].as_str().ok_or("trigger expected")?;
            let conditions = &criterion["conditions"];
            let unknown = || format!("{name}: unsupported {trigger}: {conditions}");
            match trigger {
                // What the reward itself sets off.
                "minecraft:recipe_unlocked" => {}
                "minecraft:tick" if conditions.is_null() => at_once.extend(&rewarded),
                "minecraft:enter_block" if conditions["blocks"] == "minecraft:water" => {
                    in_water.extend(&rewarded);
                }
                "minecraft:inventory_changed" => {
                    let conditions = conditions.as_object().ok_or_else(unknown)?;
                    if let Some(predicates) = conditions.get("items") {
                        let predicate = predicates.as_array().filter(|list| list.len() == 1);
                        let predicate = predicate.and_then(|list| list[0].as_object());
                        let predicate = predicate.filter(|fields| fields.len() == 1);
                        let wanted = predicate.and_then(|fields| fields.get("items"));
                        for item in items.ids(wanted.ok_or_else(unknown)?)? {
                            by_item.entry(item).or_default().extend(&rewarded);
                        }
                    } else {
                        let least = criterion["conditions"]["slots"]["occupied"]["min"].as_u64();
                        let least = u8::try_from(least.ok_or_else(unknown)?)?;
                        by_slots.extend(rewarded.iter().map(|&recipe| (least, recipe)));
                    }
                }
                _ => return Err(unknown().into()),
            }
        }
    }
    let mut code = String::from("pub static ADVANCEMENTS: &[(u16, &str)] = &[\n");
    for (recipe, id) in of_recipe {
        writeln!(code, "({recipe}, {id:?}),")?;
    }
    writeln!(code, "];")?;
    writeln!(code, "pub static UNLOCKED_BY_ITEM: &[(u16, &[u16])] = &[")?;
    for (item, recipes) in by_item {
        let recipes: Vec<u16> = recipes.into_iter().collect();
        writeln!(code, "({item}, &{recipes:?}),")?;
    }
    writeln!(code, "];")?;
    let in_water: Vec<u16> = in_water.into_iter().collect();
    writeln!(
        code,
        "pub static UNLOCKED_IN_WATER: &[u16] = &{in_water:?};"
    )?;
    let at_once: Vec<u16> = at_once.into_iter().collect();
    writeln!(code, "pub static UNLOCKED_AT_ONCE: &[u16] = &{at_once:?};")?;
    let by_slots: Vec<(u8, u16)> = by_slots.into_iter().collect();
    writeln!(
        code,
        "pub static UNLOCKED_BY_SLOTS: &[(u8, u16)] = &{by_slots:?};"
    )?;
    Ok(code)
}
