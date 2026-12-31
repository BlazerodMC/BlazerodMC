//! The crafting table recipes as tables for `blazerod_data::recipes`: tags resolved, patterns
//! trimmed, in the order vanilla tries them. Special recipes and the other types are left aside.

use std::fmt::Write;

use serde_json::{Map, Value};

use crate::Result;

/// Fields that are read, or have no effect on crafting. Any other one makes the generation fail.
const KNOWN: [&str; 27] = [
    "type",
    "category",
    "group",
    "show_notification",
    "key",
    "pattern",
    "ingredients",
    "input",
    "source",
    "material",
    "material_count",
    "add_material_count_to_result",
    "result",
    "dye",
    "target",
    "banner",
    "back",
    "left",
    "right",
    "front",
    "map",
    "shell",
    "star",
    "fuel",
    "shapes",
    "trail",
    "twinkle",
];

pub(crate) struct Items<'a> {
    pub(crate) names: &'a [&'a str],
    pub(crate) tags: &'a Value,
}

impl Items<'_> {
    pub(crate) fn id(&self, name: &str) -> Result<usize> {
        let found = self.names.iter().position(|item| *item == name);
        Ok(found.ok_or_else(|| format!("unknown item: {name}"))?)
    }

    /// `Ingredient.CODEC`: an item, a `#…` tag or a list of items.
    pub(crate) fn ingredient(&self, value: &Value) -> Result<String> {
        let ids = self.ids(value)?;
        let ids: Vec<String> = ids.iter().map(|id| format!("Item({id})")).collect();
        Ok(format!("&[{}]", ids.join(",")))
    }

    /// The items of an ingredient, sorted: what [`Self::ingredient`] writes.
    pub(crate) fn ids(&self, value: &Value) -> Result<Vec<u16>> {
        let mut ids = Vec::new();
        match value {
            Value::String(name) => match name.strip_prefix('#') {
                Some(tag) => {
                    let members = self.tags[tag].as_array();
                    for id in members.ok_or_else(|| format!("unknown tag: {tag}"))? {
                        ids.push(id.as_u64().ok_or("identifier expected")? as usize);
                    }
                }
                None => ids.push(self.id(name)?),
            },
            Value::Array(names) => {
                for name in names {
                    ids.push(self.id(name.as_str().ok_or("item name expected")?)?);
                }
            }
            _ => return Err(format!("unreadable ingredient: {value}").into()),
        }
        ids.sort_unstable();
        ids.dedup();
        // `air` has ID 0.
        if ids.first().is_none_or(|&id| id == 0) {
            return Err(format!("ingredient empty or with air: {value}").into());
        }
        let ids = ids.into_iter().map(u16::try_from);
        Ok(ids.collect::<std::result::Result<_, _>>()?)
    }
}

/// The width, the height and the cells, row by row, of a pattern.
type Trimmed<'a> = (usize, usize, Vec<Option<&'a Value>>);

/// `ShapedRecipePattern.unpack`: the pattern without its empty rows and columns.
pub(crate) fn trimmed(recipe: &Value) -> Result<Trimmed<'_>> {
    let key = recipe["key"].as_object().ok_or("key expected")?;
    let rows = recipe["pattern"].as_array().ok_or("pattern expected")?;
    let rows: Option<Vec<Vec<char>>> = rows
        .iter()
        .map(|row| Some(row.as_str()?.chars().collect()))
        .collect();
    let rows = rows.ok_or("unreadable pattern line")?;
    let filled = |x: usize, y: usize| rows[y].get(x).is_some_and(|&c| c != ' ');
    let columns = 0..rows.iter().map(Vec::len).max().unwrap_or(0);
    let columns: Vec<usize> = columns
        .filter(|&x| (0..rows.len()).any(|y| filled(x, y)))
        .collect();
    let lines: Vec<usize> = (0..rows.len())
        .filter(|&y| columns.iter().any(|&x| filled(x, y)))
        .collect();
    let (Some(&left), Some(&right)) = (columns.first(), columns.last()) else {
        return Err("empty pattern".into());
    };
    let (top, bottom) = (lines[0], lines[lines.len() - 1]);
    let (width, height) = (right - left + 1, bottom - top + 1);
    if width > 3 || height > 3 {
        return Err("pattern too large".into());
    }
    let mut cells = Vec::new();
    for row in &rows[top..=bottom] {
        for x in left..=right {
            let symbol = row.get(x).copied().unwrap_or(' ');
            cells.push(if symbol == ' ' {
                None
            } else {
                Some(key.get(&symbol.to_string()).ok_or("symbol without a key")?)
            });
        }
    }
    Ok((width, height, cells))
}

fn shaped(items: &Items, recipe: &Value) -> Result<String> {
    let (width, height, cells) = trimmed(recipe)?;
    let cell = |value: &Option<&Value>| match value {
        Some(value) => Ok(format!("Some({})", items.ingredient(value)?)),
        None => Ok("None".to_owned()),
    };
    let cells: Result<Vec<String>> = cells.iter().map(cell).collect();
    Ok(format!(
        "Pattern::Shaped {{ width: {width}, height: {height}, cells: &[{}] }}",
        cells?.join(",")
    ))
}

/// A pattern of two ingredients, in the fields `names`.
fn two(items: &Items, recipe: &Value, pattern: &str, names: [&str; 2]) -> Result<String> {
    let [first, second] = names.map(|name| items.ingredient(&recipe[name]));
    let [a, b] = names;
    Ok(format!(
        "Pattern::{pattern} {{ {a}: {}, {b}: {} }}",
        first?, second?
    ))
}

fn firework_star(items: &Items, recipe: &Value) -> Result<String> {
    let shapes = recipe["shapes"].as_object().ok_or("shapes expected")?;
    if shapes.len() != 4 {
        return Err("four shapes expected".into());
    }
    let shaped = ["large_ball", "star", "creeper", "burst"]
        .map(|shape| items.ingredient(&recipe["shapes"][shape]));
    let [large_ball, star, creeper, burst] = shaped;
    let [dye, fuel, trail, twinkle] =
        ["dye", "fuel", "trail", "twinkle"].map(|name| items.ingredient(&recipe[name]));
    Ok(format!(
        "Pattern::Star {{ dye: {}, fuel: {}, trail: {}, twinkle: {}, shapes: [{}, {}, {}, {}] }}",
        dye?, fuel?, trail?, twinkle?, large_ball?, star?, creeper?, burst?
    ))
}

/// The two bounds of `material_count`, 1 and 1 if it is missing.
pub(crate) fn material_count(value: &Value) -> (u64, u64) {
    match value {
        Value::Null => (1, 1),
        Value::Number(_) => {
            let count = value.as_u64().unwrap_or(1);
            (count, count)
        }
        bounds => (
            bounds["min"].as_u64().unwrap_or(1),
            bounds["max"].as_u64().unwrap_or(8),
        ),
    }
}

pub fn generate(
    recipes: &Map<String, Value>,
    tags: &Value,
    remainders: &Value,
    names: &[&str],
) -> Result<String> {
    let items = Items { names, tags };
    // `ResourceManagerRegistryLoadTask`: per file, `Identifier.compareTo` on the path then the
    // namespace.
    let mut sorted: Vec<(String, &str, &str, Value)> = Vec::new();
    for (name, json) in recipes {
        let (namespace, path) = name.split_once(':').ok_or("name without a namespace")?;
        let json = serde_json::from_str(json.as_str().ok_or("JSON expected")?)?;
        sorted.push((format!("{path}.json"), namespace, name, json));
    }
    sorted.sort_by(|a, b| (&a.0, a.1).cmp(&(&b.0, b.1)));

    let mut code = String::from("// Generated by `cargo xtask vanilla`, do not edit.\n");
    code.push_str("pub static CRAFTING: &[CraftingRecipe] = &[\n");
    for (_, _, name, recipe) in &sorted {
        let kind = recipe["type"].as_str().ok_or("type expected")?;
        let pattern = match kind {
            "minecraft:crafting_shaped" => shaped(&items, recipe)?,
            "minecraft:crafting_shapeless" => {
                let list = recipe["ingredients"].as_array().ok_or("list expected")?;
                if !(1..=9).contains(&list.len()) {
                    return Err(format!("{name}: number of ingredients").into());
                }
                let list: Result<Vec<String>> =
                    list.iter().map(|value| items.ingredient(value)).collect();
                format!("Pattern::Shapeless(&[{}])", list?.join(","))
            }
            "minecraft:crafting_imbue" => format!(
                "Pattern::Imbue {{ source: {}, material: {} }}",
                items.ingredient(&recipe["source"])?,
                items.ingredient(&recipe["material"])?,
            ),
            "minecraft:crafting_transmute" => {
                let (min, max) = material_count(&recipe["material_count"]);
                let add = recipe["add_material_count_to_result"].as_bool();
                let input = items.ingredient(&recipe["input"])?;
                format!(
                    "Pattern::Transmute {{ input: {input}, material: {}, min: {min}, max: {max}, \
                     add_material_count: {} }}",
                    items.ingredient(&recipe["material"])?,
                    add.unwrap_or(false),
                )
            }
            "minecraft:crafting_special_repairitem" => "Pattern::Repair".to_owned(),
            "minecraft:crafting_dye" => two(&items, recipe, "Dye", ["target", "dye"])?,
            "minecraft:crafting_special_bookcloning" => {
                two(&items, recipe, "CloneBook", ["source", "material"])?
            }
            "minecraft:crafting_special_shielddecoration" => {
                two(&items, recipe, "DecorateShield", ["banner", "target"])?
            }
            "minecraft:crafting_special_mapextending" => {
                two(&items, recipe, "ExtendMap", ["map", "material"])?
            }
            "minecraft:crafting_special_bannerduplicate" => format!(
                "Pattern::CopyBanner {{ banner: {} }}",
                items.ingredient(&recipe["banner"])?
            ),
            "minecraft:crafting_decorated_pot" => {
                let mut sides = Vec::new();
                for side in ["back", "left", "right", "front"] {
                    sides.push(items.ingredient(&recipe[side])?);
                }
                format!("Pattern::Pot([{}])", sides.join(","))
            }
            "minecraft:crafting_special_firework_rocket" => {
                let [shell, fuel, star] = ["shell", "fuel", "star"];
                format!(
                    "Pattern::Rocket {{ shell: {}, fuel: {}, star: {} }}",
                    items.ingredient(&recipe[shell])?,
                    items.ingredient(&recipe[fuel])?,
                    items.ingredient(&recipe[star])?,
                )
            }
            "minecraft:crafting_special_firework_star" => firework_star(&items, recipe)?,
            "minecraft:crafting_special_firework_star_fade" => {
                two(&items, recipe, "StarFade", ["dye", "target"])?
            }
            kind if kind.starts_with("minecraft:crafting_") => {
                return Err(format!("{name}: unknown workstation type {kind}").into());
            }
            _ => continue,
        };
        let fields = recipe.as_object().ok_or("object expected")?;
        if let Some(field) = fields.keys().find(|key| !KNOWN.contains(&key.as_str())) {
            return Err(format!("{name}: unknown field {field}").into());
        }
        let result = &recipe["result"];
        let id = result.as_str().or_else(|| result["id"].as_str());
        let item = match id {
            Some(id) => format!("Some(Item({}))", items.id(id)?),
            // The item of the input, or for a repair that of the two which are worn.
            None if [
                "minecraft:crafting_transmute",
                "minecraft:crafting_special_mapextending",
                "minecraft:crafting_special_repairitem",
            ]
            .contains(&kind) =>
            {
                "None".to_owned()
            }
            None => return Err(format!("{name}: result without an item").into()),
        };
        let count = result["count"].as_u64().unwrap_or(1);
        // No result component is written: a recipe that has any is refused. The engine bounds the
        // count by the input's stack: beyond one copy, a transmutation must keep its item.
        let several = count > 1 || recipe["add_material_count_to_result"] == true;
        if kind == "minecraft:crafting_transmute" && several && id.is_some() {
            return Err(format!("{name}: several copies of another item").into());
        }
        let output = if result.get("components").is_some() {
            "None".to_owned()
        } else {
            format!("Some(Output {{ item: {item}, count: {count} }})")
        };
        writeln!(
            code,
            "CraftingRecipe {{ name: {name:?}, pattern: {pattern}, output: {output} }},"
        )?;
    }
    code.push_str("];\n");

    let mut pairs = Vec::new();
    let remainders = remainders.as_object().ok_or("object expected")?;
    for (item, remainder) in remainders {
        let remainder = remainder.as_str().ok_or("name expected")?;
        pairs.push((items.id(item)?, items.id(remainder)?));
    }
    pairs.sort_unstable();
    code.push_str("static REMAINDERS: &[(Item, Item)] = &[\n");
    for (item, remainder) in pairs {
        writeln!(code, "(Item({item}), Item({remainder})),")?;
    }
    code.push_str("];\n");
    stonecutting(&mut code, &sorted, &items)?;
    smithing(&mut code, &sorted, &items)?;
    Ok(code)
}

/// The `stonecutting` recipes, in the same order. An ingredient given by a tag is refused: the
/// packet of the recipes would have to name it.
fn stonecutting(
    code: &mut String,
    recipes: &[(String, &str, &str, Value)],
    items: &Items,
) -> Result {
    code.push_str("pub static STONECUTTING: &[StonecuttingRecipe] = &[\n");
    for (_, _, name, recipe) in recipes {
        if recipe["type"] != "minecraft:stonecutting" {
            continue;
        }
        let fields = recipe.as_object().ok_or("object expected")?;
        let result = recipe["result"].as_object().ok_or("result expected")?;
        let tag = recipe["ingredient"]
            .as_str()
            .is_some_and(|name| name.starts_with('#'));
        if tag
            || fields
                .keys()
                .any(|key| !["type", "ingredient", "result"].contains(&key.as_str()))
            || result.keys().any(|key| key != "id" && key != "count")
        {
            return Err(format!("{name}: a stonecutting recipe of another shape").into());
        }
        let ingredient = items.ingredient(&recipe["ingredient"])?;
        let id = recipe["result"]["id"].as_str().ok_or("name expected")?;
        let count = recipe["result"]["count"].as_u64().unwrap_or(1);
        writeln!(
            code,
            "StonecuttingRecipe {{ name: {name:?}, ingredient: {ingredient}, result: Item({}), \
             count: {count} }},",
            items.id(id)?
        )?;
    }
    code.push_str("];\n");
    Ok(())
}

/// The `smithing_transform` and `smithing_trim` recipes, in the same order. Vanilla's all have
/// their three ingredients and results without components: anything else is refused.
fn smithing(code: &mut String, recipes: &[(String, &str, &str, Value)], items: &Items) -> Result {
    code.push_str("pub static SMITHING: &[SmithingRecipe] = &[\n");
    for (_, _, name, recipe) in recipes {
        let (last, output) = match recipe["type"].as_str() {
            Some("minecraft:smithing_transform") => {
                let result = recipe["result"].as_object().ok_or("result expected")?;
                if result.keys().any(|key| key != "id" && key != "count") {
                    return Err(format!("{name}: result of another shape").into());
                }
                let id = recipe["result"]["id"].as_str().ok_or("name expected")?;
                let count = recipe["result"]["count"].as_u64().unwrap_or(1);
                let id = items.id(id)?;
                let output = format!("Transform {{ item: Item({id}), count: {count} }}");
                ("result", output)
            }
            Some("minecraft:smithing_trim") => {
                let pattern = recipe["pattern"].as_str().ok_or("pattern expected")?;
                ("pattern", format!("Trim {{ pattern: {pattern:?} }}"))
            }
            _ => continue,
        };
        let fields = recipe.as_object().ok_or("object expected")?;
        let known = ["type", "template", "base", "addition", last];
        if fields.keys().any(|key| !known.contains(&key.as_str())) {
            return Err(format!("{name}: a smithing recipe of another shape").into());
        }
        let [template, base, addition] =
            ["template", "base", "addition"].map(|field| items.ingredient(&recipe[field]));
        writeln!(
            code,
            "SmithingRecipe {{ name: {name:?}, template: {}, base: {}, addition: {}, \
             output: SmithingOutput::{output} }},",
            template?, base?, addition?
        )?;
    }
    code.push_str("];\n");
    Ok(())
}
