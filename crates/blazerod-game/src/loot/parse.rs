//! Loot tables and predicates from their JSON, read like vanilla's codecs. Stricter than them:
//! an unknown key refuses the table instead of being ignored.

use std::cell::Cell;
use std::collections::BTreeMap;

use blazerod_data::synced::{ENCHANTMENT, TAGS};
use blazerod_data::{Block, Item, LOOT_TABLES, MobEffect, PREDICATES, Potion, STRUCTURE_TAGS};
use blazerod_protocol::Identifier;
use blazerod_text::json::{self, Json};

use crate::enchantment::{self, Selectable};

use super::{
    Action, COPIED, Chart, Condition, Enchantable, Entry, EntryKind, Formula, Function, Gives, Int,
    ItemPredicate, Pool, Range, Table,
};

/// Named predicates that refer to each other deeper than this are refused, loops included.
const MAX_REFERENCES: usize = 16;

/// A named predicate is expanded at each of its references, which can grow exponentially: a table
/// with more conditions than this is refused. No vanilla table comes close.
const MAX_CONDITIONS: usize = 4096;

/// How a composite entry wraps its children.
type Composite = fn(Vec<Entry>) -> EntryKind;

/// Why a table is refused.
type Result<T> = std::result::Result<T, String>;

/// The tables of a datapack, by full name.
#[derive(Debug, Default)]
pub struct LootTables {
    tables: BTreeMap<String, Table>,
    refused: BTreeMap<String, String>,
}

impl LootTables {
    #[must_use]
    pub fn vanilla() -> Self {
        Self::load(LOOT_TABLES, PREDICATES)
    }

    /// From the name and JSON of each table and named predicate.
    #[must_use]
    pub fn load(tables: &[(&str, &str)], predicates: &[(&str, &str)]) -> Self {
        let reader = Reader {
            tables: tables.iter().copied().collect(),
            predicates: predicates.iter().copied().collect(),
            conditions: Cell::new(0),
            depth: Cell::new(0),
        };
        let mut loaded = Self::default();
        for &(name, text) in tables {
            match parsed(text).and_then(|json| reader.table(&json)) {
                Ok(table) => {
                    loaded.tables.insert(name.to_owned(), table);
                }
                Err(reason) => {
                    loaded.refused.insert(name.to_owned(), reason);
                }
            }
        }
        loaded
    }

    /// The table `name`.
    ///
    /// # Errors
    ///
    /// Why it was refused, or `None` if there is no such table.
    pub fn get(&self, name: &str) -> std::result::Result<&Table, Option<&str>> {
        let refused = || self.refused.get(name).map(String::as_str);
        self.tables.get(name).ok_or_else(refused)
    }

    /// The tables that cannot be rolled, with the reason.
    #[must_use]
    pub fn refused(&self) -> &BTreeMap<String, String> {
        &self.refused
    }
}

pub(super) fn parsed(text: &str) -> Result<Json> {
    json::parse(text).ok_or_else(|| "invalid JSON".to_owned())
}

/// An object whose keys are all among `keys`.
pub(super) struct Object<'a>(&'a Json);

impl<'a> Object<'a> {
    pub(super) fn new(json: &'a Json, keys: &[&str]) -> Result<Self> {
        let Json::Object(entries) = json else {
            return Err("object expected".to_owned());
        };
        match entries.iter().find(|e| !keys.contains(&e.0.as_str())) {
            Some((key, _)) => Err(format!("unsupported key `{key}`")),
            None => Ok(Self(json)),
        }
    }

    pub(super) fn get(&self, key: &str) -> Option<&'a Json> {
        self.0.get(key)
    }

    pub(super) fn need(&self, key: &str) -> Result<&'a Json> {
        self.get(key).ok_or_else(|| format!("missing `{key}`"))
    }

    fn list(&self, key: &str) -> Result<&'a [Json]> {
        match self.get(key) {
            Some(value) => list(value),
            None => Ok(&[]),
        }
    }
}

fn list(json: &Json) -> Result<&[Json]> {
    match json {
        Json::Array(values) => Ok(values),
        _ => Err("list expected".to_owned()),
    }
}

fn string(json: &Json) -> Result<&str> {
    match json {
        Json::String(value) => Ok(value),
        _ => Err("string expected".to_owned()),
    }
}

pub(super) fn identifier(text: &str) -> Result<String> {
    let id = Identifier::parse(text).map_err(|_| format!("invalid name `{text}`"))?;
    Ok(id.as_str().to_owned())
}

pub(super) fn name(json: &Json) -> Result<String> {
    identifier(string(json)?)
}

pub(super) fn int(json: &Json) -> Result<i32> {
    match json {
        Json::Number(text) => text
            .parse()
            .map_err(|_| format!("integer expected: {text}")),
        _ => Err("integer expected".to_owned()),
    }
}

/// A float provider, of which only the constants are handled.
pub(super) fn float(json: &Json) -> Result<f32> {
    match json {
        Json::Number(text) => text.parse().map_err(|_| format!("number expected: {text}")),
        Json::Object(_) => {
            let object = Object::new(json, &["type", "value"])?;
            match name(object.need("type")?)?.as_str() {
                "minecraft:constant" => float(object.need("value")?),
                other => Err(format!("unsupported float provider `{other}`")),
            }
        }
        _ => Err("unsupported float provider reference".to_owned()),
    }
}

pub(super) fn provider(json: &Json) -> Result<Int> {
    if let Json::Number(_) = json {
        return Ok(Int::Constant(int(json)?));
    }
    let object = Object::new(json, &["type", "value", "min", "max", "n", "p", "inputs"])?;
    let part = |key| Ok::<_, String>(Box::new(provider(object.need(key)?)?));
    Ok(match name(object.need("type")?)?.as_str() {
        "minecraft:constant" => Int::Constant(int(object.need("value")?)?),
        "minecraft:uniform" => Int::Uniform(part("min")?, part("max")?),
        "minecraft:add" => {
            let inputs = list(object.need("inputs")?)?.iter().map(provider);
            Int::Add(inputs.collect::<Result<_>>()?)
        }
        "minecraft:binomial" => Int::Binomial(part("n")?, float(object.need("p")?)?),
        other => return Err(format!("unsupported int provider `{other}`")),
    })
}

fn range(json: &Json) -> Result<Range> {
    if let Json::Number(_) = json {
        let value = Some(int(json)?);
        return Ok(Range {
            min: value,
            max: value,
        });
    }
    let object = Object::new(json, &["min", "max"])?;
    let end = |key| object.get(key).map(int).transpose();
    let (min, max) = (end("min")?, end("max")?);
    if min.zip(max).is_some_and(|(min, max)| min > max) {
        return Err("swapped bounds".to_owned());
    }
    Ok(Range { min, max })
}

/// `RegistryCodecs.holderSet`: a name, a `#` tag or a list of names.
pub(super) fn set<T: Clone>(
    json: &Json,
    registry: &str,
    element: impl Fn(&str) -> Option<T>,
    by_id: impl Fn(u16) -> Option<T>,
) -> Result<Vec<T>> {
    let one = |json: &Json| {
        let name = name(json)?;
        element(&name).ok_or_else(|| format!("unknown entry `{name}` of {registry}"))
    };
    match json {
        Json::String(text) if text.starts_with('#') => {
            let tag = identifier(&text[1..])?;
            let tags = TAGS.iter().find(|t| t.registry == registry);
            let found = tags.and_then(|t| t.tags.iter().find(|t| t.0 == tag));
            let ids = found
                .ok_or_else(|| format!("unknown tag `{tag}` of {registry}"))?
                .1;
            Ok(ids.iter().filter_map(|&id| by_id(id)).collect())
        }
        Json::Array(values) => values.iter().map(one).collect(),
        _ => Ok(vec![one(json)?]),
    }
}

fn enchantment(name: &str) -> Option<String> {
    ENCHANTMENT.registry.id(name).map(|_| name.to_owned())
}

fn enchantments(json: &Json) -> Result<Vec<String>> {
    let by_id = |id| Some((*ENCHANTMENT.registry.entries.get(usize::from(id))?).to_owned());
    set(json, "minecraft:enchantment", enchantment, by_id)
}

/// An option of `enchant_randomly`.
fn enchantable(name: &str) -> Result<Enchantable> {
    let found = enchantment::facts(name).and_then(|(id, facts)| {
        let name = *ENCHANTMENT.registry.entries.get(id)?;
        Some(Enchantable { name, facts })
    });
    found.ok_or_else(|| format!("no definition of `{name}`"))
}

/// The options of `enchant_with_levels`, all of the registry by default.
fn selectable_options(options: Option<&Json>) -> Result<Vec<&'static Selectable>> {
    let ids: Vec<u16> = match options {
        Some(options) => {
            let names = enchantments(options)?;
            let id = |name: &String| ENCHANTMENT.registry.id(name);
            names.iter().filter_map(id).collect()
        }
        None => (0..ENCHANTMENT.registry.entries.len() as u16).collect(),
    };
    let one = |id| enchantment::selectable(id).ok_or_else(|| format!("no definition of {id}"));
    ids.into_iter().map(one).collect()
}

fn flag(json: Option<&Json>) -> Result<bool> {
    match json {
        None => Ok(false),
        Some(Json::Bool(flag)) => Ok(*flag),
        Some(_) => Err("boolean expected".to_owned()),
    }
}

/// A float provider, as the two ends it draws between.
fn float_range(json: &Json) -> Result<(f32, f32)> {
    if !matches!(json, Json::Object(_)) {
        let value = float(json)?;
        return Ok((value, value));
    }
    let object = Object::new(json, &["type", "min", "max"])?;
    if name(object.need("type")?)? != "minecraft:uniform" {
        return Err("unsupported number".to_owned());
    }
    Ok((float(object.need("min")?)?, float(object.need("max")?)?))
}

/// How many of these draw what a stack can only hold once, however deep.
fn draws(functions: &[Function]) -> usize {
    let each = functions.iter().map(|function| match &function.action {
        Action::EnchantRandomly { .. }
        | Action::EnchantWithLevels { .. }
        | Action::StewEffect(_)
        | Action::SetEnchantments(_) => 1,
        Action::Sequence(functions) => draws(functions),
        _ => 0,
    });
    each.sum()
}

/// The enchanting functions and `set_stew_effect` are only handled once, in the modifier of the
/// entry of an item: vanilla adds to what the stack already has, which is not kept.
fn no_draws(functions: Vec<Function>) -> Result<Vec<Function>> {
    match draws(&functions) {
        0 => Ok(functions),
        _ => Err("unsupported draw of a component out of the entry of an item".to_owned()),
    }
}

/// The `effects` of `set_stew_effect`, none by default.
fn stew_effects(function: &Object) -> Result<Vec<(MobEffect, Int)>> {
    if function.get("effects").is_none() {
        return Ok(Vec::new());
    }
    let one = |json: &Json| {
        let entry = Object::new(json, &["type", "duration"])?;
        let effect = name(entry.need("type")?)?;
        let effect = MobEffect::from_name(&effect);
        let effect = effect.ok_or_else(|| "unknown effect".to_owned())?;
        Ok((effect, provider(entry.need("duration")?)?))
    };
    let effects = function.list("effects")?.iter().map(one);
    let effects: Vec<(MobEffect, Int)> = effects.collect::<Result<_>>()?;
    let mut seen: Vec<MobEffect> = effects.iter().map(|entry| entry.0).collect();
    seen.sort_unstable();
    seen.dedup();
    if seen.len() != effects.len() {
        return Err("an effect named twice".to_owned());
    }
    Ok(effects)
}

fn item_predicate(json: &Json) -> Result<ItemPredicate> {
    let object = Object::new(json, &["items", "predicates"])?;
    let items = object.get("items");
    let items = items.map(|i| set(i, "minecraft:item", Item::from_name, Item::from_id));
    let mut enchantment_predicates = None;
    if let Some(predicates) = object.get("predicates") {
        let predicates = Object::new(predicates, &["minecraft:enchantments"])?;
        if let Some(all) = predicates.get("minecraft:enchantments") {
            let mut levels = Vec::new();
            for predicate in list(all)? {
                let object = Object::new(predicate, &["enchantments", "levels"])?;
                let names = object.get("enchantments").map(enchantments).transpose()?;
                let range = object.get("levels").map(range).transpose()?;
                levels.push((names, range.unwrap_or_default()));
            }
            enchantment_predicates = Some(levels);
        }
    }
    Ok(ItemPredicate {
        items: items.transpose()?,
        enchantments: enchantment_predicates,
    })
}

pub(super) struct Reader<'a> {
    /// Every table by name, for the entries which name one.
    pub(super) tables: BTreeMap<&'a str, &'a str>,
    pub(super) predicates: BTreeMap<&'a str, &'a str>,
    /// Conditions read for the current table.
    pub(super) conditions: Cell<usize>,
    /// How deep in the tables named by others.
    pub(super) depth: Cell<usize>,
}

impl Reader<'_> {
    fn table(&self, json: &Json) -> Result<Table> {
        self.conditions.set(0);
        self.body(json)
    }

    fn body(&self, json: &Json) -> Result<Table> {
        let object = Object::new(json, &["type", "random_sequence", "pools", "modifier"])?;
        let pools = object.list("pools")?.iter().map(|p| self.pool(p));
        let sequence = object.get("random_sequence").map(name).transpose()?;
        Ok(Table {
            sequence,
            pools: pools.collect::<Result<_>>()?,
            functions: no_draws(self.modifier(object.get("modifier"))?)?,
        })
    }

    fn pool(&self, json: &Json) -> Result<Pool> {
        let keys = ["entries", "condition", "modifier", "rolls", "bonus_rolls"];
        let object = Object::new(json, &keys)?;
        Ok(Pool {
            condition: self.optional_condition(object.get("condition"))?,
            functions: no_draws(self.modifier(object.get("modifier"))?)?,
            rolls: provider(object.need("rolls")?)?,
            bonus_rolls: object
                .get("bonus_rolls")
                .map(float)
                .transpose()?
                .unwrap_or(0.0),
            entries: self.entries(list(object.need("entries")?)?)?,
        })
    }

    fn entries(&self, entries: &[Json]) -> Result<Vec<Entry>> {
        entries.iter().map(|entry| self.entry(entry)).collect()
    }

    /// The table an entry names, read in its place.
    fn nested(&self, name: &str) -> Result<Table> {
        let unsupported = || "unsupported entry `minecraft:loot_table`".to_owned();
        let text = self.tables.get(name).ok_or_else(unsupported)?;
        if self.depth.get() >= MAX_REFERENCES {
            return Err("tables which name each other without end".to_owned());
        }
        self.depth.set(self.depth.get() + 1);
        let table = parsed(text).and_then(|json| self.body(&json));
        self.depth.set(self.depth.get() - 1);
        table
    }

    fn entry(&self, json: &Json) -> Result<Entry> {
        let kind = name(json.get("type").ok_or("missing `type`")?)?;
        let single: &[&str] = &["type", "condition", "modifier", "weight", "quality", "name"];
        let composite: &[&str] = &["type", "condition", "modifier", "children"];
        let (keys, children): (_, Option<Composite>) = match kind.as_str() {
            "minecraft:item" => (single, None),
            "minecraft:empty" => (&single[..5], None),
            "minecraft:dynamic" => (single, None),
            "minecraft:loot_table" => (
                &[
                    "type",
                    "condition",
                    "modifier",
                    "weight",
                    "quality",
                    "value",
                ][..],
                None,
            ),
            "minecraft:alternatives" => (composite, Some(EntryKind::Alternatives)),
            "minecraft:group" => (composite, Some(EntryKind::Group)),
            "minecraft:sequence" => (composite, Some(EntryKind::Sequence)),
            "minecraft:tag" => return self.tag_entry(json),
            _ => return Err(format!("unsupported entry `{kind}`")),
        };
        let object = Object::new(json, keys)?;
        let kind = if let Some(composite) = children {
            composite(self.entries(object.list("children")?)?)
        } else {
            let dynamic = kind == "minecraft:dynamic";
            // The only one in a block table: the four sherds of a decorated pot.
            if dynamic && name(object.need("name")?)? != "minecraft:sherds" {
                return Err("unsupported dynamic drop".to_owned());
            }
            let gives = if kind == "minecraft:item" {
                let name = name(object.need("name")?)?;
                let item = Item::from_name(&name);
                Gives::Item(item.ok_or_else(|| format!("unknown item `{name}`"))?)
            } else if kind == "minecraft:loot_table" {
                // Named, or written in its place.
                let table = match object.need("value")? {
                    written @ Json::Object(_) => self.body(written)?,
                    named => self.nested(&identifier(string(named)?)?)?,
                };
                Gives::Table(Box::new(table))
            } else {
                Gives::Nothing
            };
            EntryKind::Single {
                gives,
                weight: object.get("weight").map(int).transpose()?.unwrap_or(1),
                quality: object.get("quality").map(int).transpose()?.unwrap_or(0),
            }
        };
        let functions = self.modifier(object.get("modifier"))?;
        let item = matches!(
            kind,
            EntryKind::Single {
                gives: Gives::Item(_),
                ..
            }
        );
        Ok(Entry {
            condition: self.optional_condition(object.get("condition"))?,
            functions: match item && draws(&functions) == 1 {
                true => functions,
                false => no_draws(functions)?,
            },
            kind,
        })
    }

    /// A `tag` entry with `expand`: an entry for each of its items, each with the weight and
    /// the quality said, which is a group of them.
    fn tag_entry(&self, json: &Json) -> Result<Entry> {
        let keys = ["type", "condition", "weight", "quality", "items", "expand"];
        let object = Object::new(json, &keys)?;
        if !matches!(object.get("expand"), Some(Json::Bool(true))) {
            return Err("unsupported entry `minecraft:tag`".to_owned());
        }
        let items = object.need("items")?;
        let by_name = |name: &str| Item::from_name(name);
        let items = set(items, "minecraft:item", by_name, Item::from_id)?;
        let weight = object.get("weight").map(int).transpose()?.unwrap_or(1);
        let quality = object.get("quality").map(int).transpose()?.unwrap_or(0);
        let one = |item| Entry {
            condition: None,
            functions: Vec::new(),
            kind: EntryKind::Single {
                gives: Gives::Item(item),
                weight,
                quality,
            },
        };
        Ok(Entry {
            condition: self.optional_condition(object.get("condition"))?,
            functions: Vec::new(),
            kind: EntryKind::Group(items.into_iter().map(one).collect()),
        })
    }

    /// A `modifier`: one function, or a list applied in order.
    pub(super) fn modifier(&self, json: Option<&Json>) -> Result<Vec<Function>> {
        match json {
            None => Ok(Vec::new()),
            Some(Json::Array(functions)) => functions.iter().map(|f| self.function(f)).collect(),
            Some(function) => Ok(vec![self.function(function)?]),
        }
    }

    fn function(&self, json: &Json) -> Result<Function> {
        if let Json::String(reference) = json {
            return Err(format!("unsupported item modifier reference `{reference}`"));
        }
        let kind = name(json.get("type").ok_or("function without `type`")?)?;
        let keys: &[&str] = match kind.as_str() {
            "minecraft:set_count" => &["count", "add"],
            "minecraft:limit_count" => &["limit"],
            "minecraft:explosion_decay" | "minecraft:furnace_smelt" => &[],
            "minecraft:enchanted_count_increase" => &["enchantment", "count"],
            "minecraft:apply_bonus" => &["enchantment", "formula", "parameters"],
            "minecraft:sequence" => &["functions"],
            "minecraft:set_potion" => &["id"],
            "minecraft:set_components" => &["components"],
            "minecraft:set_damage" => &["damage", "add"],
            "minecraft:set_ominous_bottle_amplifier" => &["amplifier"],
            "minecraft:set_enchantments" => &["enchantments", "add"],
            "minecraft:enchant_randomly" => &[
                "options",
                "only_compatible",
                "include_additional_cost_component",
            ],
            "minecraft:enchant_with_levels" => {
                &["levels", "options", "include_additional_cost_component"]
            }
            "minecraft:set_stew_effect" => &["effects"],
            "minecraft:copy_components" => &["source", "include"],
            "minecraft:copy_state" => &["block", "properties"],
            "minecraft:exploration_map" => &[
                "destination",
                "decoration",
                "zoom",
                "search_radius",
                "skip_existing_chunks",
            ],
            "minecraft:filtered" => &["item_filter", "on_fail"],
            _ => return Err(format!("unsupported function `{kind}`")),
        };
        let object = Object::new(json, &[keys, &["type", "condition"]].concat())?;
        let action = match kind.as_str() {
            "minecraft:set_count" => Action::SetCount {
                count: provider(object.need("count")?)?,
                add: flag(object.get("add"))?,
            },
            "minecraft:limit_count" => {
                let limit = Object::new(object.need("limit")?, &["min", "max"])?;
                let end = |key| limit.get(key).map(provider).transpose();
                Action::LimitCount {
                    min: end("min")?,
                    max: end("max")?,
                }
            }
            "minecraft:explosion_decay" => Action::ExplosionDecay,
            "minecraft:furnace_smelt" => Action::Smelt,
            "minecraft:enchanted_count_increase" => {
                let name = name(object.need("enchantment")?)?;
                let count = Object::new(object.need("count")?, &["type", "min", "max"])?;
                if self::name(count.need("type")?)? != "minecraft:uniform" {
                    return Err("unsupported count of an enchantment".to_owned());
                }
                Action::Looting {
                    enchantment: self::enchantment(&name)
                        .ok_or_else(|| format!("unknown enchantment `{name}`"))?,
                    min: float(count.need("min")?)?,
                    max: float(count.need("max")?)?,
                }
            }
            "minecraft:set_components" => {
                let set = Object::new(object.need("components")?, &["minecraft:trim"])?;
                let trim = Object::new(set.need("minecraft:trim")?, &["material", "pattern"])?;
                Action::SetTrim(name(trim.need("material")?)?, name(trim.need("pattern")?)?)
            }
            "minecraft:set_potion" => {
                let id = name(object.need("id")?)?;
                let potion = Potion::from_name(&id);
                Action::SetPotion(
                    potion
                        .ok_or_else(|| format!("unknown potion `{id}`"))?
                        .name(),
                )
            }
            "minecraft:set_damage" => {
                let (min, max) = float_range(object.need("damage")?)?;
                let add = flag(object.get("add"))?;
                Action::SetDamage { min, max, add }
            }
            "minecraft:set_ominous_bottle_amplifier" => {
                Action::SetAmplifier(provider(object.need("amplifier")?)?)
            }
            "minecraft:set_enchantments" => {
                // Nothing is there yet to add to.
                flag(object.get("add"))?;
                let listed = object.get("enchantments");
                let Some(Json::Object(listed)) = listed else {
                    return Err("`enchantments` expected".to_owned());
                };
                let one = |(id, level): &(String, Json)| {
                    let name = enchantable(&identifier(id)?)?.name;
                    Ok((name, provider(level)?))
                };
                Action::SetEnchantments(listed.iter().map(one).collect::<Result<_>>()?)
            }
            "minecraft:enchant_randomly" => {
                let options = enchantments(object.need("options")?)?;
                let options = options.iter().map(|name| enchantable(name));
                Action::EnchantRandomly {
                    options: options.collect::<Result<_>>()?,
                    compatible: match object.get("only_compatible") {
                        None => true,
                        given => flag(given)?,
                    },
                    priced: flag(object.get("include_additional_cost_component"))?,
                }
            }
            "minecraft:enchant_with_levels" => Action::EnchantWithLevels {
                levels: provider(object.need("levels")?)?,
                options: selectable_options(object.get("options"))?,
                priced: flag(object.get("include_additional_cost_component"))?,
            },
            "minecraft:set_stew_effect" => Action::StewEffect(stew_effects(&object)?),
            "minecraft:apply_bonus" => {
                let enchantment = name(object.need("enchantment")?)?;
                Action::ApplyBonus {
                    enchantment: self::enchantment(&enchantment)
                        .ok_or_else(|| format!("unknown enchantment `{enchantment}`"))?,
                    formula: formula(&object)?,
                }
            }
            "minecraft:copy_components" => {
                if string(object.need("source")?)? != "block_entity" {
                    return Err("unsupported source of components".to_owned());
                }
                let Some(Json::Array(include)) = object.get("include") else {
                    return Err("`include` expected".to_owned());
                };
                let mut bits = include.iter().map(|included| copied(&name(included)?));
                Action::Copy(bits.try_fold(0, |all, bit| bit.map(|bit| all | bit))?)
            }
            "minecraft:copy_state" => Action::Copy(copied("minecraft:block_state")?),
            "minecraft:exploration_map" => Action::Explore(chart(&object)?),
            "minecraft:filtered" => {
                // The one filter of the tables: what has no map is discarded.
                let filter = Object::new(object.need("item_filter")?, &["predicates"])?;
                let wanted = Object::new(filter.need("predicates")?, &["minecraft:map_id"])?;
                wanted.need("minecraft:map_id")?;
                let failed = Object::new(object.need("on_fail")?, &["type"])?;
                if name(failed.need("type")?)? != "minecraft:discard" {
                    return Err("unsupported filtered item".to_owned());
                }
                Action::Charted
            }
            _ => Action::Sequence(self.modifier(Some(object.need("functions")?))?),
        };
        Ok(Function {
            condition: self.optional_condition(object.get("condition"))?,
            action,
        })
    }

    fn optional_condition(&self, json: Option<&Json>) -> Result<Option<Condition>> {
        json.map(|json| self.condition(json, 0)).transpose()
    }

    fn condition(&self, json: &Json, depth: usize) -> Result<Condition> {
        self.conditions.set(self.conditions.get() + 1);
        if self.conditions.get() > MAX_CONDITIONS {
            return Err("too many conditions".to_owned());
        }
        if let Json::String(reference) = json {
            let name = identifier(reference)?;
            let text = self.predicates.get(name.as_str());
            let text = text.ok_or_else(|| format!("unknown predicate `{name}`"))?;
            if depth == MAX_REFERENCES {
                return Err(format!("predicate loop at `{name}`"));
            }
            return self.condition(&parsed(text)?, depth + 1);
        }
        let kind = name(json.get("type").ok_or("condition without `type`")?)?;
        let keys: &[&str] = match kind.as_str() {
            "minecraft:survives_explosion" | "minecraft:killed_by_player" => &["type"],
            "minecraft:random_chance_with_enchanted_bonus" => &[
                "type",
                "enchantment",
                "unenchanted_chance",
                "enchanted_chance",
            ],
            "minecraft:random_chance" => &["type", "chance"],
            "minecraft:table_bonus" => &["type", "enchantment", "chances"],
            "minecraft:match_tool" => &["type", "predicate"],
            "minecraft:match_block" => &["type", "blocks", "state"],
            "minecraft:entity_properties" => &["type", "entity", "predicate"],
            "minecraft:location_check" => &["type", "predicate", "offsetY"],
            "minecraft:inverted" => &["type", "term"],
            "minecraft:damage_source_properties" => &["type", "predicate"],
            "minecraft:all_of" | "minecraft:any_of" => &["type", "terms"],
            _ => return Err(format!("unsupported condition `{kind}`")),
        };
        let object = Object::new(json, keys)?;
        let terms = || {
            let terms = list(object.need("terms")?)?.iter();
            terms
                .map(|t| self.condition(t, depth))
                .collect::<Result<_>>()
        };
        Ok(match kind.as_str() {
            "minecraft:survives_explosion" => Condition::SurvivesExplosion,
            "minecraft:killed_by_player" => Condition::KilledByPlayer,
            "minecraft:random_chance_with_enchanted_bonus" => {
                let named = name(object.need("enchantment")?)?;
                let more = Object::new(
                    object.need("enchanted_chance")?,
                    &["type", "base", "per_level_above_first"],
                )?;
                if name(more.need("type")?)? != "minecraft:linear" {
                    return Err("unsupported enchanted chance".to_owned());
                }
                Condition::EnchantedChance(
                    enchantment(&named).ok_or_else(|| format!("unknown enchantment `{named}`"))?,
                    float(object.need("unenchanted_chance")?)?,
                    [
                        float(more.need("base")?)?,
                        float(more.need("per_level_above_first")?)?,
                    ],
                )
            }
            "minecraft:random_chance" => Condition::RandomChance(float(object.need("chance")?)?),
            "minecraft:table_bonus" => {
                let name = name(object.need("enchantment")?)?;
                let chances = list(object.need("chances")?)?.iter().map(float);
                let chances: Vec<f32> = chances.collect::<Result<_>>()?;
                if chances.is_empty() {
                    return Err("empty `chances`".to_owned());
                }
                Condition::TableBonus(
                    enchantment(&name).ok_or_else(|| format!("unknown enchantment `{name}`"))?,
                    chances,
                )
            }
            "minecraft:match_tool" => {
                Condition::MatchTool(object.get("predicate").map(item_predicate).transpose()?)
            }
            "minecraft:match_block" => match_block(&object)?,
            "minecraft:entity_properties" => {
                let entity = string(object.need("entity")?)?;
                // Whatever is not one of those handled, for one reason.
                entity_predicate(entity, object.need("predicate")?)
                    .map_err(|_| "unsupported entity predicate".to_owned())?
            }
            "minecraft:location_check" => location_check(&object)?,
            "minecraft:damage_source_properties" => damage_source(object.need("predicate")?)?,
            "minecraft:inverted" => {
                Condition::Inverted(Box::new(self.condition(object.need("term")?, depth)?))
            }
            "minecraft:all_of" => Condition::AllOf(terms()?),
            _ => Condition::AnyOf(terms()?),
        })
    }
}

/// The predicates on an entity which are handled: none, on fire, the enchantments of a weapon.
fn entity_predicate(entity: &str, predicate: &Json) -> Result<Condition> {
    let unsupported = || "unsupported entity predicate".to_owned();
    if entity == "this" && matches!(predicate, Json::Object(e) if e.is_empty()) {
        return Ok(Condition::ThisEntity);
    }
    if entity == "this"
        && let Some(hook) = predicate.get("minecraft:type_specific/fishing_hook")
    {
        Object::new(predicate, &["minecraft:type_specific/fishing_hook"])?;
        return match Object::new(hook, &["in_open_water"])?.need("in_open_water")? {
            Json::Bool(true) => Ok(Condition::OpenWater),
            _ => Err(unsupported()),
        };
    }
    if entity == "this"
        && let Some(cube) = predicate.get("minecraft:type_specific/cube_mob")
    {
        Object::new(predicate, &["minecraft:type_specific/cube_mob"])?;
        let number = |json: &Json| match json {
            Json::Number(size) => size.parse::<u8>().map_err(|_| unsupported()),
            _ => Err(unsupported()),
        };
        // One size, or those from `min` to `max`.
        return match Object::new(cube, &["size"])?.need("size")? {
            size @ Json::Number(_) => {
                let size = number(size)?;
                Ok(Condition::CubeSize(size, size))
            }
            range => {
                let range = Object::new(range, &["min", "max"])?;
                let end = |key, or| range.get(key).map_or(Ok(or), number);
                Ok(Condition::CubeSize(end("min", 0)?, end("max", u8::MAX)?))
            }
        };
    }
    if entity == "this"
        && let Some(components) = predicate.get("minecraft:components")
        && let Some(look) = components.get("minecraft:chicken/variant")
    {
        Object::new(predicate, &["minecraft:components"])?;
        Object::new(components, &["minecraft:chicken/variant"])?;
        return Ok(Condition::Chicken(identifier(string(look)?)?));
    }
    // A sheep of one colour with its wool: the two are asked together.
    if entity == "this"
        && let Json::Object(entries) = predicate
        && entries.iter().any(|e| e.0 == "minecraft:components")
    {
        let keys = ["minecraft:components", "minecraft:type_specific/sheep"];
        let known = Object::new(predicate, &keys)?;
        let components = known.need("minecraft:components")?;
        let components = Object::new(components, &["minecraft:sheep/color"])?;
        let color = string(components.need("minecraft:sheep/color")?)?;
        let sheep = known.need("minecraft:type_specific/sheep")?;
        return match Object::new(sheep, &["sheared"])?.need("sheared")? {
            Json::Bool(false) => Ok(Condition::Wool(color.to_owned())),
            _ => Err(unsupported()),
        };
    }
    if entity == "this" {
        let known = Object::new(predicate, &["minecraft:flags", "minecraft:vehicle"])?;
        // No entity of this server rides another.
        if known.get("minecraft:vehicle").is_some() {
            return Ok(Condition::Never);
        }
        let flags = Object::new(known.need("minecraft:flags")?, &["is_on_fire", "is_baby"])?;
        return match (flags.get("is_on_fire"), flags.get("is_baby")) {
            (Some(Json::Bool(true)), None) => Ok(Condition::OnFire),
            (None, Some(Json::Bool(true))) => Ok(Condition::Baby),
            _ => Err(unsupported()),
        };
    }
    if entity == "attacker" {
        let known = Object::new(predicate, &["minecraft:entity_type"])?;
        return match known.need("minecraft:entity_type")? {
            Json::String(tag) if tag == "#minecraft:skeletons" => Ok(Condition::BySkeleton),
            _ => Err(unsupported()),
        };
    }
    if entity != "direct_attacker" {
        return Err(unsupported());
    }
    let equipment = Object::new(predicate, &["minecraft:equipment"])?;
    let slots = Object::new(equipment.need("minecraft:equipment")?, &["mainhand"])?;
    let held = item_predicate(slots.need("mainhand")?)?;
    match (held.items, held.enchantments.as_deref()) {
        (None, Some([(Some(names), levels)])) if levels.is_any() => {
            Ok(Condition::AttackerEnchanted(names.clone()))
        }
        _ => Err(unsupported()),
    }
}

/// The predicates on a damage source which are handled: a frog's, and there is none, and a
/// large fireball which deals the blow itself, which is a projectile.
fn damage_source(predicate: &Json) -> Result<Condition> {
    let kind = |end: &str| {
        let entity = predicate.get(end)?.get("minecraft:entity_type")?;
        match entity {
            Json::String(kind) => Some(kind.as_str()),
            _ => None,
        }
    };
    match (kind("source_entity"), kind("direct_entity")) {
        (Some("minecraft:frog"), _) => Ok(Condition::Never),
        (None, Some("minecraft:fireball")) => Ok(Condition::ByFireball),
        _ => Err("unsupported condition `minecraft:damage_source_properties`".to_owned()),
    }
}

fn match_block(object: &Object) -> Result<Condition> {
    let blocks = object.get("blocks");
    let blocks = blocks.map(|b| set(b, "minecraft:block", Block::from_name, Block::from_id));
    let state = match object.get("state") {
        None => Vec::new(),
        Some(Json::Object(entries)) => {
            let exact =
                |(key, value): &(String, Json)| Ok((key.clone(), string(value)?.to_owned()));
            entries.iter().map(exact).collect::<Result<_>>()?
        }
        Some(_) => return Err("object expected".to_owned()),
    };
    Ok(Condition::MatchBlock {
        blocks: blocks.transpose()?,
        state,
    })
}

/// Only what the vanilla block tables use: a block predicate one block above or below.
fn location_check(object: &Object) -> Result<Condition> {
    let predicate = object.need("predicate")?;
    // A tag of biomes, or one alone, is left to the refusal below.
    if let Some(Json::Array(biomes)) = predicate.get("biomes")
        && object.get("offsetY").is_none()
    {
        Object::new(predicate, &["biomes"])?;
        let names = biomes.iter().map(|one| identifier(string(one)?));
        return Ok(Condition::InBiome(names.collect::<Result<_>>()?));
    }
    let above = match object.get("offsetY").map(int).transpose()? {
        Some(1) => true,
        Some(-1) => false,
        _ => return Err("unsupported location offset".to_owned()),
    };
    let predicate = Object::new(object.need("predicate")?, &["block"])?;
    let block = Object::new(predicate.need("block")?, &["blocks", "state"])?;
    let Condition::MatchBlock { blocks, state } = match_block(&block)? else {
        return Err("block predicate expected".to_owned());
    };
    Ok(Condition::LocationCheck {
        above,
        blocks,
        state,
    })
}

fn formula(function: &Object) -> Result<Formula> {
    let parameters = |keys: &[&str]| Object::new(function.need("parameters")?, keys);
    Ok(match name(function.need("formula")?)?.as_str() {
        "minecraft:ore_drops" => Formula::Ore,
        "minecraft:uniform_bonus_count" => {
            let object = parameters(&["bonusMultiplier"])?;
            Formula::Uniform {
                multiplier: int(object.need("bonusMultiplier")?)?,
            }
        }
        "minecraft:binomial_with_bonus_count" => {
            let object = parameters(&["extra", "probability"])?;
            let Json::Number(probability) = object.need("probability")? else {
                return Err("number expected".to_owned());
            };
            Formula::Binomial {
                extra: int(object.need("extra")?)?,
                probability: probability.parse().map_err(|_| "number expected")?,
            }
        }
        other => return Err(format!("unsupported formula `{other}`")),
    })
}

/// The bit of a component in [`COPIED`].
fn copied(name: &str) -> Result<u32> {
    let bit = COPIED.iter().position(|&known| known == name);
    bit.map(|bit| 1 << bit)
        .ok_or_else(|| format!("unsupported component `{name}`"))
}

/// The marks of the maps of the tables handled, by their id in `map_decoration_type`.
const MARKS: [(&str, i32); 1] = [("minecraft:red_x", 26)];

/// `ExplorationMapFunction`, with its defaults.
fn chart(object: &Object) -> Result<Chart> {
    let destination = string(object.need("destination")?)?;
    let tag = destination.strip_prefix('#');
    let structures = tag
        .and_then(|tag| STRUCTURE_TAGS.iter().find(|(name, _)| *name == tag))
        .map(|&(_, structures)| structures)
        .ok_or_else(|| format!("unsupported destination `{destination}`"))?;
    let mark = match object.get("decoration") {
        None => "minecraft:woodland_mansion".to_owned(),
        Some(mark) => name(mark)?,
    };
    let mark = MARKS
        .iter()
        .find(|(name, _)| *name == mark)
        .map(|&(_, id)| id)
        .ok_or_else(|| format!("unsupported decoration `{mark}`"))?;
    // Marking structures as referred to, to skip those which have their map, is not handled.
    if !matches!(object.get("skip_existing_chunks"), Some(Json::Bool(false))) {
        return Err("unsupported skip of known structures".to_owned());
    }
    let number = |key, without: f32| object.get(key).map_or(Ok(without), float);
    Ok(Chart {
        structures,
        mark,
        scale: (number("zoom", 2.0)? as u8).min(4),
        radius: (number("search_radius", 50.0)? as i32).clamp(0, 100),
    })
}
