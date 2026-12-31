//! `blazerod_data::recipes::BOOK`: every recipe the recipe book can hold, each with its
//! `RecipeDisplayEntry`s written as the client reads them, without their ID. The values of a
//! display are those of `Recipe.display`, `recipeBookCategory` and `placementInfo`.

use std::{
    collections::{BTreeMap, HashMap},
    fmt::Write,
};

use serde_json::Value;

use crate::{
    Result,
    recipes::{Items, material_count, trimmed},
};

/// `Recipe.isSpecial`: what the book never holds.
const SPECIAL: [&str; 10] = [
    "minecraft:brewing",
    "minecraft:crafting_decorated_pot",
    "minecraft:crafting_special_bannerduplicate",
    "minecraft:crafting_special_bookcloning",
    "minecraft:crafting_special_firework_rocket",
    "minecraft:crafting_special_firework_star",
    "minecraft:crafting_special_firework_star_fade",
    "minecraft:crafting_special_mapextending",
    "minecraft:crafting_special_repairitem",
    "minecraft:crafting_special_shielddecoration",
];

/// What the displays name, as numbers of the registries.
struct Names<'a> {
    registries: &'a HashMap<&'a str, Vec<&'a str>>,
    tags: &'a Value,
    patterns: Vec<&'a str>,
}

/// Bytes of a packet.
#[derive(Default)]
struct Out(Vec<u8>);

impl Out {
    fn var_int(&mut self, value: usize) {
        let mut value = value as u32;
        while value >= 0x80 {
            self.0.push(value as u8 | 0x80);
            value >>= 7;
        }
        self.0.push(value as u8);
    }

    fn string(&mut self, value: &str) {
        self.var_int(value.len());
        self.0.extend_from_slice(value.as_bytes());
    }
}

impl Names<'_> {
    fn id(&self, registry: &str, name: &str) -> Result<usize> {
        let entries = self.registries.get(registry).ok_or("registry absent")?;
        let found = entries.iter().position(|entry| *entry == name);
        Ok(found.ok_or_else(|| format!("unknown {registry}: {name}"))?)
    }

    /// The type of a slot display, then what follows it.
    fn slot(&self, out: &mut Out, kind: &str) -> Result {
        out.var_int(self.id("minecraft:slot_display", kind)?);
        Ok(())
    }

    fn item(&self, out: &mut Out, name: &str) -> Result {
        out.var_int(self.id("minecraft:item", name)?);
        Ok(())
    }

    /// The `item` slot display, for the station of a recipe.
    fn station(&self, out: &mut Out, name: &str) -> Result {
        self.slot(out, "minecraft:item")?;
        self.item(out, name)
    }

    /// A `HolderSet` of items: 0 and the name of a tag, or the number plus one and the items.
    fn holders(&self, out: &mut Out, ingredient: &Value) -> Result {
        let list = match ingredient {
            Value::String(name) => match name.strip_prefix('#') {
                Some(tag) => {
                    out.var_int(0);
                    out.string(tag);
                    return Ok(());
                }
                None => vec![name.as_str()],
            },
            Value::Array(names) => {
                let names: Option<Vec<&str>> = names.iter().map(Value::as_str).collect();
                names.ok_or("item name expected")?
            }
            _ => return Err(format!("unreadable ingredient: {ingredient}").into()),
        };
        out.var_int(list.len() + 1);
        list.iter().try_for_each(|name| self.item(out, name))
    }

    /// `Ingredient.display`, or the empty display without one.
    fn ingredient(&self, out: &mut Out, ingredient: Option<&Value>) -> Result {
        let Some(ingredient) = ingredient else {
            return self.slot(out, "minecraft:empty");
        };
        self.slot(out, "minecraft:tag")?;
        self.holders(out, ingredient)
    }

    /// The `item_stack` slot display of a result (`ItemStackTemplate`).
    fn stack(&self, out: &mut Out, result: &Value, item: &str, count: usize) -> Result {
        self.slot(out, "minecraft:item_stack")?;
        self.item(out, item)?;
        out.var_int(count);
        let patch = result.get("components").and_then(Value::as_object);
        out.var_int(patch.map_or(0, serde_json::Map::len));
        // Nothing removed.
        out.var_int(0);
        for (name, value) in patch.into_iter().flatten() {
            if name != "minecraft:suspicious_stew_effects" {
                return Err(format!("a result with a component we cannot write: {name}").into());
            }
            out.var_int(self.id("minecraft:data_component_type", name)?);
            let effects = value.as_array().ok_or("list expected")?;
            out.var_int(effects.len());
            for effect in effects {
                let id = effect["id"].as_str().ok_or("effect expected")?;
                out.var_int(self.id("minecraft:mob_effect", id)?);
                // `SuspiciousStewEffects.Entry`: 160 ticks without a duration.
                out.var_int(effect["duration"].as_u64().unwrap_or(160) as usize);
            }
        }
        Ok(())
    }

    /// The result of `recipe`, one of its own item.
    fn result(&self, out: &mut Out, recipe: &Value) -> Result {
        let result = &recipe["result"];
        let item = result.as_str().or_else(|| result["id"].as_str());
        let count = result["count"].as_u64().unwrap_or(1) as usize;
        self.stack(out, result, item.ok_or("result expected")?, count)
    }

    /// The displays of `recipe`, each from the type of the recipe display to before the group.
    fn displays(&self, kind: &str, recipe: &Value) -> Result<Vec<Out>> {
        let mut out = Out::default();
        let display = |out: &mut Out, name: &str| -> Result {
            out.var_int(self.id("minecraft:recipe_display", name)?);
            Ok(())
        };
        let table = "minecraft:crafting_table";
        match kind {
            "minecraft:crafting_shaped" => {
                display(&mut out, "minecraft:crafting_shaped")?;
                let (width, height, cells) = trimmed(recipe)?;
                out.var_int(width);
                out.var_int(height);
                out.var_int(cells.len());
                for cell in cells {
                    self.ingredient(&mut out, cell)?;
                }
                self.result(&mut out, recipe)?;
                self.station(&mut out, table)?;
            }
            "minecraft:crafting_shapeless" => {
                display(&mut out, "minecraft:crafting_shapeless")?;
                let list = recipe["ingredients"].as_array().ok_or("list expected")?;
                out.var_int(list.len());
                for ingredient in list {
                    self.ingredient(&mut out, Some(ingredient))?;
                }
                self.result(&mut out, recipe)?;
                self.station(&mut out, table)?;
            }
            // A 3 by 3 pattern whose middle holds any potion.
            "minecraft:crafting_imbue" => {
                display(&mut out, "minecraft:crafting_shaped")?;
                for value in [3, 3, 9] {
                    out.var_int(value);
                }
                for cell in 0..9 {
                    if cell == 4 {
                        self.slot(&mut out, "minecraft:with_any_potion")?;
                        self.ingredient(&mut out, Some(&recipe["source"]))?;
                    } else {
                        self.ingredient(&mut out, Some(&recipe["material"]))?;
                    }
                }
                self.slot(&mut out, "minecraft:with_any_potion")?;
                self.result(&mut out, recipe)?;
                self.station(&mut out, table)?;
            }
            "minecraft:crafting_dye" => {
                let dye = |out: &mut Out| -> Result {
                    self.slot(out, "minecraft:only_with_component")?;
                    self.ingredient(out, Some(&recipe["dye"]))?;
                    out.var_int(self.id("minecraft:data_component_type", "minecraft:dye")?);
                    Ok(())
                };
                display(&mut out, "minecraft:crafting_shapeless")?;
                out.var_int(2);
                self.ingredient(&mut out, Some(&recipe["target"]))?;
                dye(&mut out)?;
                self.slot(&mut out, "minecraft:dyed")?;
                dye(&mut out)?;
                self.ingredient(&mut out, Some(&recipe["target"]))?;
                self.station(&mut out, table)?;
            }
            "minecraft:crafting_transmute" => return self.transmute(recipe),
            "minecraft:smelting"
            | "minecraft:blasting"
            | "minecraft:smoking"
            | "minecraft:campfire_cooking" => {
                let station = match kind {
                    "minecraft:smelting" => "minecraft:furnace",
                    "minecraft:blasting" => "minecraft:blast_furnace",
                    "minecraft:smoking" => "minecraft:smoker",
                    _ => "minecraft:campfire",
                };
                display(&mut out, "minecraft:furnace")?;
                self.ingredient(&mut out, Some(&recipe["ingredient"]))?;
                self.slot(&mut out, "minecraft:any_fuel")?;
                self.result(&mut out, recipe)?;
                self.station(&mut out, station)?;
                let time = recipe["cookingtime"].as_u64().ok_or("time expected")?;
                out.var_int(time as usize);
                let experience = recipe["experience"].as_f64().unwrap_or(0.0) as f32;
                out.0.extend_from_slice(&experience.to_be_bytes());
            }
            "minecraft:stonecutting" => {
                display(&mut out, "minecraft:stonecutter")?;
                self.ingredient(&mut out, Some(&recipe["ingredient"]))?;
                self.result(&mut out, recipe)?;
                self.station(&mut out, "minecraft:stonecutter")?;
            }
            "minecraft:smithing_transform" => {
                display(&mut out, "minecraft:smithing")?;
                for field in ["template", "base", "addition"] {
                    self.ingredient(&mut out, recipe.get(field))?;
                }
                self.result(&mut out, recipe)?;
                self.station(&mut out, "minecraft:smithing_table")?;
            }
            "minecraft:smithing_trim" => {
                display(&mut out, "minecraft:smithing")?;
                for field in ["template", "base", "addition"] {
                    self.ingredient(&mut out, Some(&recipe[field]))?;
                }
                self.slot(&mut out, "minecraft:smithing_trim")?;
                self.ingredient(&mut out, Some(&recipe["base"]))?;
                self.ingredient(&mut out, Some(&recipe["addition"]))?;
                let pattern = recipe["pattern"].as_str().ok_or("pattern expected")?;
                let id = self.patterns.iter().position(|entry| *entry == pattern);
                // A `Holder`: zero is a value written in place.
                out.var_int(id.ok_or_else(|| format!("unknown pattern: {pattern}"))? + 1);
                self.station(&mut out, "minecraft:smithing_table")?;
            }
            _ => return Err(format!("unknown recipe type: {kind}").into()),
        }
        Ok(vec![out])
    }

    /// `TransmuteRecipe.display`: one for each number of materials.
    fn transmute(&self, recipe: &Value) -> Result<Vec<Out>> {
        let (min, max) = material_count(&recipe["material_count"]);
        let result = &recipe["result"];
        let count = result["count"].as_u64().unwrap_or(1);
        let add = recipe["add_material_count_to_result"].as_bool() == Some(true);
        let mut displays = Vec::new();
        for materials in min..=max {
            let mut out = Out::default();
            let shapeless = "minecraft:crafting_shapeless";
            out.var_int(self.id("minecraft:recipe_display", shapeless)?);
            out.var_int(materials as usize + 1);
            self.ingredient(&mut out, Some(&recipe["input"]))?;
            for _ in 0..materials {
                self.ingredient(&mut out, Some(&recipe["material"]))?;
            }
            let count = (count + if add { materials } else { 0 }) as usize;
            match result["id"].as_str() {
                Some(item) => self.stack(&mut out, result, item, count)?,
                // The result is the input's item: one stack for each.
                None => {
                    self.slot(&mut out, "minecraft:composite")?;
                    let input = &recipe["input"];
                    let members = self.members(input)?;
                    out.var_int(members.len());
                    for item in members {
                        self.stack(&mut out, result, item, count)?;
                    }
                }
            }
            self.station(&mut out, "minecraft:crafting_table")?;
            displays.push(out);
        }
        Ok(displays)
    }

    /// The items of an ingredient, in its order.
    fn members<'a>(&'a self, ingredient: &'a Value) -> Result<Vec<&'a str>> {
        match ingredient {
            Value::String(name) => match name.strip_prefix('#') {
                Some(tag) => {
                    let ids = self.tags[tag].as_array().ok_or("unknown tag")?;
                    let items = &self.registries["minecraft:item"];
                    let name = |id: &Value| items.get(id.as_u64()? as usize).copied();
                    let names: Option<Vec<&str>> = ids.iter().map(name).collect();
                    Ok(names.ok_or("unknown item in a tag")?)
                }
                None => Ok(vec![name]),
            },
            Value::Array(names) => {
                let names: Option<Vec<&str>> = names.iter().map(Value::as_str).collect();
                Ok(names.ok_or("item name expected")?)
            }
            _ => Err(format!("unreadable ingredient: {ingredient}").into()),
        }
    }

    /// `PlacementInfo.ingredients`: what the client counts to say whether it can be made.
    fn requirements(&self, wanted: &[&Value]) -> Result<Out> {
        let mut out = Out(vec![1]);
        out.var_int(wanted.len());
        for ingredient in wanted {
            self.holders(&mut out, ingredient)?;
        }
        Ok(out)
    }

    fn wanted<'a>(kind: &str, recipe: &'a Value) -> Result<Vec<&'a Value>> {
        Ok(match kind {
            "minecraft:crafting_shaped" => trimmed(recipe)?.2.into_iter().flatten().collect(),
            "minecraft:crafting_shapeless" => {
                let list = recipe["ingredients"].as_array().ok_or("list expected")?;
                list.iter().collect()
            }
            "minecraft:crafting_imbue" => {
                let mut list = vec![&recipe["material"]; 9];
                list[4] = &recipe["source"];
                list
            }
            "minecraft:crafting_dye" => vec![&recipe["target"], &recipe["dye"]],
            "minecraft:crafting_transmute" => {
                let (_, max) = material_count(&recipe["material_count"]);
                let mut list = vec![&recipe["material"]; max as usize + 1];
                list[0] = &recipe["input"];
                list
            }
            "minecraft:smithing_transform" | "minecraft:smithing_trim" => {
                ["template", "base", "addition"]
                    .iter()
                    .filter_map(|field| recipe.get(*field))
                    .collect()
            }
            _ => vec![&recipe["ingredient"]],
        })
    }
}

/// `recipeBookCategory`.
fn category(kind: &str, recipe: &Value) -> String {
    let own = recipe["category"].as_str();
    let name = match kind {
        "minecraft:smelting" => match own {
            Some(own @ ("blocks" | "food")) => format!("furnace_{own}"),
            _ => "furnace_misc".to_owned(),
        },
        "minecraft:blasting" => match own {
            Some("blocks") => "blast_furnace_blocks".to_owned(),
            _ => "blast_furnace_misc".to_owned(),
        },
        "minecraft:smoking" => "smoker_food".to_owned(),
        "minecraft:campfire_cooking" => "campfire".to_owned(),
        "minecraft:stonecutting" => "stonecutter".to_owned(),
        "minecraft:smithing_transform" | "minecraft:smithing_trim" => "smithing".to_owned(),
        _ => match own {
            Some("building") => "crafting_building_blocks".to_owned(),
            own => format!("crafting_{}", own.unwrap_or("misc")),
        },
    };
    format!("minecraft:{name}")
}

pub fn generate(
    datapack: &Value,
    synced: &Value,
    registries: &HashMap<&str, Vec<&str>>,
) -> Result<String> {
    let patterns = synced["registries"].as_array().ok_or("list expected")?;
    let patterns = patterns
        .iter()
        .find(|registry| registry["name"] == "minecraft:trim_pattern")
        .and_then(|registry| registry["entries"].as_array())
        .ok_or("trim patterns expected")?;
    let patterns: Option<Vec<&str>> = patterns.iter().map(|e| e["name"].as_str()).collect();
    let names = Names {
        registries,
        tags: &synced["tags"]["minecraft:item"],
        patterns: patterns.ok_or("name expected")?,
    };
    let items = Items {
        names: &registries["minecraft:item"],
        tags: names.tags,
    };
    let recipes = datapack["recipe"].as_object().ok_or("registry expected")?;
    let sorted: BTreeMap<&String, &Value> = recipes.iter().collect();
    let mut groups = HashMap::new();
    let mut code = String::from("pub static BOOK: &[BookRecipe] = &[\n");
    let mut first = 0;
    let mut book = Vec::new();
    for (name, json) in sorted {
        let recipe: Value = serde_json::from_str(json.as_str().ok_or("JSON expected")?)?;
        let kind = recipe["type"].as_str().ok_or("type expected")?;
        if SPECIAL.contains(&kind) {
            continue;
        }
        let group = match recipe["group"].as_str() {
            Some(group) if !group.is_empty() && kind != "minecraft:stonecutting" => {
                let next = groups.len();
                // An `OptionalInt`: the number plus one, zero without a group.
                *groups.entry(group.to_owned()).or_insert(next) + 1
            }
            _ => 0,
        };
        let category = names.id("minecraft:recipe_book_category", &category(kind, &recipe))?;
        let wanted = Names::wanted(kind, &recipe)?;
        let requirements = names.requirements(&wanted)?;
        let displays = names.displays(kind, &recipe)?;
        book.push(name);
        let count = displays.len();
        let notification = recipe["show_notification"].as_bool() != Some(false);
        writeln!(
            code,
            "BookRecipe {{ name: {name:?}, notification: {notification}, first_display: {first}, \
             displays: &["
        )?;
        // What stands before the group is the display alone, which the ghost recipe shows.
        let shown: Vec<usize> = displays.iter().map(|entry| entry.0.len()).collect();
        for mut entry in displays {
            entry.var_int(group);
            entry.var_int(category);
            entry.0.extend_from_slice(&requirements.0);
            writeln!(code, "&{:?},", entry.0)?;
        }
        let station = match kind {
            "minecraft:smelting"
            | "minecraft:blasting"
            | "minecraft:smoking"
            | "minecraft:campfire_cooking" => "Cooking",
            kind if kind.starts_with("minecraft:crafting_") => "Crafting",
            _ => "Other",
        };
        let pattern = if kind == "minecraft:crafting_shaped" {
            let (width, height, cells) = trimmed(&recipe)?;
            let mut filled = 0_u16;
            for (cell, _) in cells.iter().enumerate().filter(|(_, c)| c.is_some()) {
                filled |= 1 << cell;
            }
            format!("Some(({width}, {height}, {filled}))")
        } else {
            "None".to_owned()
        };
        writeln!(
            code,
            "], shown: &{shown:?}, station: Station::{station}, pattern: {pattern}, ingredients: &["
        )?;
        for ingredient in wanted {
            writeln!(code, "&{:?},", items.ids(ingredient)?)?;
        }
        writeln!(code, "] }},")?;
        first = u16::try_from(usize::from(first) + count)?;
    }
    writeln!(code, "];")?;
    code += &crate::unlocks::generate(datapack, &items, &book)?;
    Ok(code)
}
