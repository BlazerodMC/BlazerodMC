//! What a villager offers (`TradeSet`, `VillagerTrade`): the trades of the data pack, their
//! items made by the functions of the loot tables, from the draws of vanilla.

use std::cell::Cell;
use std::collections::BTreeMap;
use std::sync::LazyLock;

use blazerod_data::synced::ENCHANTMENT;
use blazerod_data::{Item, Potion, TRADE_SETS, TRADE_TAGS, VILLAGER_TRADES};
use blazerod_nbt::{Compound, Tag};
use blazerod_text::json::Json;
use blazerod_worldgen::random::RandomSource;

use super::parse::{Object, Reader, float, int, name, parsed, provider, set};
use super::{Context, Drop, Function, Int, Roll};
use crate::inventory::Stack;

type Result<T> = std::result::Result<T, String>;

/// One side of the price.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Cost {
    pub(crate) item: Item,
    pub(crate) count: i32,
    /// What the item paid must have, as written.
    pub(crate) components: Option<Tag>,
}

impl Cost {
    /// `TradeCost.toItemCost`: the count never exceeds a stack; `None` below one.
    fn priced(&self, additional: i32) -> Option<Self> {
        let max = i32::from(self.item.defaults().max_stack_size);
        let count = self.count.saturating_add(additional).clamp(0, max);
        (count >= 1).then(|| Self {
            count,
            ..self.clone()
        })
    }

    /// Whether `stack` is this item with these components (`ItemCost.test`).
    pub(crate) fn takes(&self, stack: &Stack) -> bool {
        let fits = |wanted: &Compound| {
            wanted.iter().all(|(name, value)| {
                let name = name.to_string_lossy();
                let name = name.strip_prefix("minecraft:").unwrap_or(&name);
                stack.component(name) == Some(value)
            })
        };
        stack.kind.item == self.item
            && match &self.components {
                Some(Tag::Compound(wanted)) => fits(wanted),
                _ => true,
            }
    }

    /// The entry of a price, as written; `None` if it names no item.
    fn load(tag: &Tag) -> Option<Self> {
        let Tag::Compound(entry) = tag else {
            return None;
        };
        let Some(Tag::String(id)) = entry.get("id") else {
            return None;
        };
        let count = entry.get("count").and_then(Tag::as_int).unwrap_or(1);
        Some(Self {
            item: Item::from_name(&id.to_string_lossy())?,
            // A price of nothing or less would give items away.
            count: (count > 0).then_some(count)?,
            components: entry.get("components").cloned(),
        })
    }

    fn save(&self) -> Tag {
        let mut saved = Compound::new();
        saved.insert("id", Tag::String(self.item.name().into()));
        saved.insert("count", Tag::Int(self.count));
        if let Some(components) = &self.components {
            saved.insert("components", components.clone());
        }
        Tag::Compound(saved)
    }
}

/// `MerchantOffer`. A new one is not used, and has no demand nor special price.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Offer {
    pub(crate) buy: Cost,
    pub(crate) buy_b: Option<Cost>,
    pub(crate) sell: Stack,
    pub(crate) uses: i32,
    pub(crate) max_uses: i32,
    pub(crate) xp: i32,
    pub(crate) price_multiplier: f32,
    pub(crate) demand: i32,
    pub(crate) special_price: i32,
    /// `rewardExp`: whether a trade drops an orb.
    pub(crate) reward_xp: bool,
}

impl Offer {
    /// An entry of `Recipes`; `None` for one which names no item.
    pub(crate) fn load(tag: &Tag) -> Option<Self> {
        let Tag::Compound(entry) = tag else {
            return None;
        };
        let Some(Tag::Compound(sell)) = entry.get("sell") else {
            return None;
        };
        let Some(Tag::String(id)) = sell.get("id") else {
            return None;
        };
        let item = Item::from_name(&id.to_string_lossy())?;
        let number = |key, default| entry.get(key).and_then(Tag::as_int).unwrap_or(default);
        let count = sell.get("count").and_then(Tag::as_int).unwrap_or(1);
        let max = i32::from(item.defaults().max_stack_size);
        let mut raw = sell.clone();
        raw.insert("count", Tag::Int(count));
        let price_multiplier = match entry.get("priceMultiplier") {
            Some(Tag::Float(value)) => *value,
            _ => 0.0,
        };
        Some(Self {
            buy: Cost::load(entry.get("buy")?)?,
            buy_b: match entry.get("buyB") {
                Some(cost) => Some(Cost::load(cost)?),
                None => None,
            },
            sell: Stack::new(item, count.clamp(1, max), raw),
            uses: number("uses", 0),
            max_uses: number("maxUses", 4),
            xp: number("xp", 1),
            price_multiplier,
            demand: number("demand", 0),
            special_price: number("specialPrice", 0),
            reward_xp: number("rewardExp", 1) != 0,
        })
    }

    pub(crate) fn out_of_stock(&self) -> bool {
        self.uses >= self.max_uses
    }

    /// `getModifiedCostCount`: the count of the first price with demand and special price.
    pub(crate) fn cost(&self) -> i32 {
        let base = self.buy.count;
        let asked = (base.saturating_mul(self.demand) as f32 * self.price_multiplier).floor();
        let max = i32::from(self.buy.item.defaults().max_stack_size);
        base.saturating_add((asked as i32).max(0))
            .saturating_add(self.special_price)
            .clamp(1, max.max(1))
    }

    /// `satisfiedBy`: these two stacks pay for it.
    pub(crate) fn paid_by(&self, first: Option<&Stack>, second: Option<&Stack>) -> bool {
        let pays = |cost: &Cost, count, stack: Option<&Stack>| {
            stack.is_some_and(|stack| cost.takes(stack) && stack.count >= count)
        };
        pays(&self.buy, self.cost(), first)
            && match &self.buy_b {
                Some(cost) => pays(cost, cost.count, second),
                None => second.is_none(),
            }
    }

    /// As `MerchantOffer.CODEC` writes it: what has its default value is left out.
    pub(crate) fn save(&self) -> Tag {
        let mut saved = Compound::new();
        saved.insert("buy", self.buy.save());
        if let Some(cost) = &self.buy_b {
            saved.insert("buyB", cost.save());
        }
        saved.insert("sell", Tag::Compound(self.sell.entry()));
        if self.max_uses != 4 {
            saved.insert("maxUses", Tag::Int(self.max_uses));
        }
        if self.price_multiplier != 0.0 {
            saved.insert("priceMultiplier", Tag::Float(self.price_multiplier));
        }
        if self.xp != 1 {
            saved.insert("xp", Tag::Int(self.xp));
        }
        if !self.reward_xp {
            saved.insert("rewardExp", Tag::Byte(0));
        }
        Tag::Compound(saved)
    }
}

/// What the modifier of a trade does to what is given.
#[derive(Debug, Clone)]
enum Given {
    /// Loot functions; whether it is discarded without an enchantment.
    Functions(Vec<Function>, bool),
    /// `set_random_dyes`: how many.
    Dyes(Int),
    /// `set_random_potion`: the potions to draw from.
    Potion(Vec<&'static str>),
    /// `exploration_map`: nothing is searched for, so the trade gives nothing, as vanilla's
    /// without a structure.
    Map,
}

#[derive(Debug, Clone)]
struct Trade {
    wants: Cost,
    additional: Option<Cost>,
    gives: (Item, i32),
    max_uses: i32,
    xp: i32,
    discount: f32,
    /// `merchant_predicate`: the kinds of villager which offer it.
    variants: Option<Vec<String>>,
    given: Given,
    /// `double_trade_price_enchantments`.
    double: Vec<String>,
}

impl Trade {
    /// `VillagerTrade.getOffer`.
    fn offer(&self, variant: &str, random: &mut dyn RandomSource) -> Option<Offer> {
        let kinds = self.variants.as_ref();
        if kinds.is_some_and(|kinds| !kinds.iter().any(|kind| kind == variant)) {
            return None;
        }
        let (item, count) = self.gives;
        let context = Context::default();
        let mut roll = Roll::new(&context, random);
        roll.trade = true;
        let mut made = Drop::new(item);
        made.count = count;
        let mut dyes = [None; 9];
        match &self.given {
            Given::Functions(functions, enchanted) => {
                made = roll.modified(made, &[functions]);
                if *enchanted && made.enchantments.is_empty() {
                    return None;
                }
            }
            Given::Dyes(number) => {
                let number = usize::try_from(roll.int(number)).unwrap_or(0);
                for dye in dyes.iter_mut().take(number) {
                    *dye = u8::try_from(roll.random.next_int_bounded(16)).ok();
                }
            }
            Given::Potion(potions) => {
                let bound = i32::try_from(potions.len()).ok().filter(|&all| all > 0)?;
                let drawn = roll.random.next_int_bounded(bound);
                made.potion = potions.get(usize::try_from(drawn).ok()?).copied();
            }
            Given::Map => return None,
        }
        if made.count <= 0 {
            return None;
        }
        let mut additional = roll.surcharge;
        let stored = made.item == Item::ENCHANTED_BOOK;
        if stored
            && made.enchantments.iter().any(|one| {
                let mut doubled = self.double.iter();
                doubled.any(|name| name == one.0)
            })
        {
            additional = additional.saturating_mul(2);
        }
        let mut raw = Compound::new();
        raw.insert("id", Tag::String(made.item.name().into()));
        if let Some(components) = made.components() {
            raw.insert("components", Tag::Compound(components));
        }
        let mut sell = Stack::new(made.item, made.count, raw);
        if dyes[0].is_some() {
            sell = crate::crafting::dyed(sell.clone(), &sell, dyes);
        }
        let buy = self.wants.priced(additional)?;
        let buy_b = match &self.additional {
            Some(cost) => Some(cost.priced(0)?),
            None => None,
        };
        Some(Offer {
            buy,
            buy_b,
            sell,
            uses: 0,
            demand: 0,
            special_price: 0,
            reward_xp: true,
            max_uses: self.max_uses.max(1),
            xp: self.xp.max(0),
            price_multiplier: self.discount.max(0.0),
        })
    }
}

/// `TradeSet`: how many of which trades a villager gets at a level.
#[derive(Debug)]
pub(crate) struct TradeSet {
    /// The random sequence which all its draws come from.
    pub(crate) sequence: String,
    amount: usize,
    trades: Vec<Trade>,
}

impl TradeSet {
    /// `addOffersFromItemListingsWithoutDuplicates`: one of those left is drawn until there are
    /// enough, one which gives nothing being left out too. No set of vanilla allows duplicates.
    pub(crate) fn offers(&self, variant: &str, random: &mut dyn RandomSource) -> Vec<Offer> {
        let taken = self.taken(variant, random).into_iter();
        taken.map(|(_, offer)| offer).collect()
    }

    /// The offers, each with the place of its trade in the set.
    fn taken(&self, variant: &str, random: &mut dyn RandomSource) -> Vec<(usize, Offer)> {
        let mut left: Vec<(usize, &Trade)> = self.trades.iter().enumerate().collect();
        let mut offers = Vec::new();
        while offers.len() < self.amount && !left.is_empty() {
            let bound = i32::try_from(left.len()).unwrap_or(i32::MAX);
            let drawn = usize::try_from(random.next_int_bounded(bound)).unwrap_or(0);
            let (place, trade) = left.remove(drawn);
            offers.extend(trade.offer(variant, random).map(|offer| (place, offer)));
        }
        offers
    }
}

static SETS: LazyLock<BTreeMap<String, TradeSet>> = LazyLock::new(|| {
    load().unwrap_or_else(|error| {
        log::error!("Failed to load the trades of villagers: {error}");
        BTreeMap::new()
    })
});

/// Reads the trades now, rather than at the first click on a villager.
pub(crate) fn read_trades() {
    LazyLock::force(&SETS);
}

/// The trades of a profession at a level, if it has some.
pub(crate) fn trade_set(profession: &str, level: i32) -> Option<&'static TradeSet> {
    let path = profession.strip_prefix("minecraft:").unwrap_or(profession);
    SETS.get(&format!("minecraft:{path}/level_{level}"))
}

/// The sets of the villagers; that of the wandering trader is not read.
fn load() -> Result<BTreeMap<String, TradeSet>> {
    let reader = Reader {
        tables: BTreeMap::new(),
        predicates: BTreeMap::new(),
        conditions: Cell::new(0),
        depth: Cell::new(0),
    };
    let trades: BTreeMap<&str, &str> = VILLAGER_TRADES.iter().copied().collect();
    let mut sets = BTreeMap::new();
    for &(named, text) in TRADE_SETS {
        if named.starts_with("minecraft:wandering_trader/") {
            continue;
        }
        let json = parsed(text)?;
        let object = Object::new(&json, &["amount", "random_sequence", "trades"])?;
        let tag = name_of_tag(object.need("trades")?)?;
        let listed = TRADE_TAGS.iter().find(|one| one.0 == tag);
        let listed = listed.ok_or_else(|| format!("unknown tag `{tag}`"))?.1;
        let one = |listed: &&str| {
            let text = trades.get(listed);
            let text = text.ok_or_else(|| format!("unknown trade `{listed}`"))?;
            trade(&reader, &parsed(text)?).map_err(|error| format!("{listed}: {error}"))
        };
        let set = TradeSet {
            sequence: name(object.need("random_sequence")?)?,
            amount: usize::try_from(int(object.need("amount")?)?).map_err(|e| e.to_string())?,
            trades: listed.iter().map(one).collect::<Result<_>>()?,
        };
        sets.insert(named.to_owned(), set);
    }
    Ok(sets)
}

fn name_of_tag(json: &Json) -> Result<String> {
    match json {
        Json::String(text) => match text.strip_prefix('#') {
            Some(tag) => Ok(tag.to_owned()),
            None => Err("a tag of trades expected".to_owned()),
        },
        _ => Err("a tag of trades expected".to_owned()),
    }
}

fn item(json: &Json) -> Result<Item> {
    let name = name(json)?;
    Item::from_name(&name).ok_or_else(|| format!("unknown item `{name}`"))
}

/// The strings and objects of the components of a price.
fn tag(json: &Json) -> Result<Tag> {
    match json {
        Json::String(text) => Ok(Tag::String(text.as_str().into())),
        Json::Object(entries) => {
            let mut compound = Compound::new();
            for (key, value) in entries {
                compound.insert(key.as_str(), tag(value)?);
            }
            Ok(Tag::Compound(compound))
        }
        _ => Err("unsupported component of a price".to_owned()),
    }
}

/// An item and how many, one without a `count`.
fn counted(json: &Json, keys: &[&str]) -> Result<Cost> {
    let object = Object::new(json, keys)?;
    Ok(Cost {
        item: item(object.need("id")?)?,
        count: object.get("count").map(int).transpose()?.unwrap_or(1),
        components: object.get("components").map(tag).transpose()?,
    })
}

fn trade(reader: &Reader, json: &Json) -> Result<Trade> {
    let keys = [
        "wants",
        "additional_wants",
        "gives",
        "max_uses",
        "xp",
        "reputation_discount",
        "merchant_predicate",
        "given_item_modifier",
        "double_trade_price_enchantments",
    ];
    let object = Object::new(json, &keys)?;
    let cost = ["id", "count", "components"];
    let gives = counted(object.need("gives")?, &cost[..2])?;
    let double = object.get("double_trade_price_enchantments").map(|json| {
        let by_id = |id| Some((*ENCHANTMENT.registry.entries.get(usize::from(id))?).to_owned());
        let named = |name: &str| ENCHANTMENT.registry.id(name).map(|_| name.to_owned());
        set(json, "minecraft:enchantment", named, by_id)
    });
    let number = |key, default| object.get(key).map(int).unwrap_or(Ok(default));
    Ok(Trade {
        wants: counted(object.need("wants")?, &cost)?,
        additional: object
            .get("additional_wants")
            .map(|json| counted(json, &cost))
            .transpose()?,
        gives: (gives.item, gives.count),
        max_uses: number("max_uses", 4)?,
        xp: number("xp", 1)?,
        discount: object
            .get("reputation_discount")
            .map(float)
            .transpose()?
            .unwrap_or(0.0),
        variants: object.get("merchant_predicate").map(variants).transpose()?,
        given: given(reader, object.get("given_item_modifier"))?,
        double: double.transpose()?.unwrap_or_default(),
    })
}

/// The one predicate of the trades: the variant of the villager.
fn variants(json: &Json) -> Result<Vec<String>> {
    let object = Object::new(json, &["type", "entity", "predicate"])?;
    let predicate = Object::new(object.need("predicate")?, &["minecraft:predicates"])?;
    let parts = Object::new(
        predicate.need("minecraft:predicates")?,
        &["minecraft:villager/variant"],
    )?;
    match parts.need("minecraft:villager/variant")? {
        Json::Array(all) => all.iter().map(name).collect(),
        one => Ok(vec![name(one)?]),
    }
}

fn given(reader: &Reader, json: Option<&Json>) -> Result<Given> {
    let all: Vec<&Json> = match json {
        None => Vec::new(),
        Some(Json::Array(all)) => all.iter().collect(),
        Some(one) => vec![one],
    };
    let kind = |json: &Json| name(json.get("type").ok_or("function without `type`")?);
    let mut functions = Vec::new();
    let mut enchanted = false;
    for one in all {
        match kind(one)?.as_str() {
            "minecraft:exploration_map" => return Ok(Given::Map),
            "minecraft:set_random_dyes" => {
                let object = Object::new(one, &["type", "number_of_dyes"])?;
                return Ok(Given::Dyes(provider(object.need("number_of_dyes")?)?));
            }
            "minecraft:set_random_potion" => {
                let object = Object::new(one, &["type", "options"])?;
                let named = |name: &str| Potion::from_name(name).map(Potion::name);
                let by_id = |id| Potion::from_id(id).map(Potion::name);
                let options = object.need("options")?;
                return Ok(Given::Potion(set(
                    options,
                    "minecraft:potion",
                    named,
                    by_id,
                )?));
            }
            // Nothing left to discard but an item which no enchantment fitted.
            "minecraft:filtered" => {
                let wanted = one.get("item_filter").and_then(|f| f.get("predicates"));
                let wanted = wanted.ok_or("unsupported filter")?;
                let held = ["minecraft:enchantments", "minecraft:stored_enchantments"];
                enchanted |= held.iter().any(|key| wanted.get(key).is_some());
            }
            _ => functions.extend(reader.modifier(Some(one))?),
        }
    }
    Ok(Given::Functions(functions, enchanted))
}

#[cfg(test)]
mod tests;
