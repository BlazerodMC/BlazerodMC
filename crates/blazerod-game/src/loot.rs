//! Loot tables (`world/level/storage/loot`): the stacks of vanilla, from the same random draws in
//! the same order. A table that uses something not handled yet is refused as a whole and listed
//! ([`LootTables::refused`]).
//!
//! The functions which copy from the block entity only say what they would copy
//! ([`Drop::copied`]); the components which a table gives itself are in
//! [`Drop::components`].

mod block;
#[cfg(test)]
mod block_tests;
mod fill;
#[cfg(test)]
mod fill_tests;
mod parse;
mod sequences;
#[cfg(test)]
mod tests;
mod trade;

use crate::enchantment::{self, Facts, Selectable};
use blazerod_data::recipes::SMELTING;
use blazerod_data::{Block, BlockState, Item, MobEffect};
use blazerod_nbt::{Compound, Tag};
use blazerod_worldgen::random::RandomSource;

pub use block::{BlockDrops, Broken, Cause, correct_for_drops};
pub use parse::LootTables;
pub use sequences::RandomSequences;
pub(crate) use trade::{Cost, Offer, read_trades, trade_set};

/// The `tool` parameter. An empty hand is `minecraft:air`, without enchantments: the parameter is
/// still there, which `apply_bonus` tells apart from its absence.
#[derive(Debug, Clone, Copy)]
pub struct Tool<'a> {
    pub item: Item,
    /// Full name and level of each enchantment of the `enchantments` component.
    pub enchantments: &'a [(&'a str, i32)],
}

impl Tool<'_> {
    fn level(&self, enchantment: &str) -> i32 {
        let found = self.enchantments.iter().find(|e| e.0 == enchantment);
        found.map_or(0, |e| e.1)
    }
}

/// The parameters of `LootContext` read by what is handled.
#[derive(Debug, Clone, Copy, Default)]
pub struct Context<'a> {
    pub block_state: Option<BlockState>,
    pub tool: Option<Tool<'a>>,
    /// A projectile made the hit: who is behind it holds the tool, but did not hit directly.
    pub through_projectile: bool,
    pub explosion_radius: Option<f32>,
    pub luck: f32,
    /// The `this_entity` parameter is there: nothing handled reads the entity itself.
    pub this_entity: bool,
    /// The entity whose table it is burns.
    pub on_fire: bool,
    /// A player had a part in the death (`last_damage_player`).
    pub killed_by_player: bool,
    /// The entity whose table it is is young.
    pub baby: bool,
    /// Its size, if it is a cube.
    pub size: Option<u8>,
    /// The `attacker` is of the entity type tag `skeletons`.
    pub by_skeleton: bool,
    /// A large fireball itself dealt the blow.
    pub by_fireball: bool,
    /// Its colour, if it is a sheep with its wool.
    pub wool: Option<&'static str>,
    /// The fishing bobber was in open water.
    pub open_water: bool,
    /// The biome at the `origin`, read by `location_check` of biomes.
    pub biome: Option<&'static str>,
    /// Its variant, if it is a chicken.
    pub chicken: Option<&'static str>,
    /// No structure was found for the map of the table: it gives none.
    pub unfound_map: bool,
    /// The blocks above and below the `origin` parameter, read by `location_check`. `None` is a
    /// chunk that is not loaded.
    pub above: Option<BlockState>,
    pub below: Option<BlockState>,
}

/// Why nothing can be given.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    /// The block is only known by its block entity: a moving piston.
    BlockEntity,
    /// The table is not handled, with the reason.
    Table(String),
}

/// A generated stack, never empty and never above the maximum size of its item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Drop {
    pub item: Item,
    pub count: i32,
    /// The components to take from the block entity, one bit per name of [`COPIED`].
    pub copied: u32,
    /// `set_potion`.
    pub potion: Option<&'static str>,
    /// The enchantments `enchant_randomly` or `enchant_with_levels` put on it, and their
    /// levels; a book has become an enchanted one, which stores them.
    pub enchantments: Vec<(&'static str, i32)>,
    /// `set_stew_effect`: the effect of a suspicious stew, and its duration in ticks.
    pub stew: Option<(MobEffect, i32)>,
    /// `set_damage`: how worn it comes.
    pub damage: i32,
    /// `set_ominous_bottle_amplifier`.
    pub amplifier: Option<i32>,
    /// The trim which `set_components` gives: its material and its pattern.
    pub trim: Option<(String, String)>,
    /// `exploration_map`: what the map is to lead to. The stack has no map yet: whoever
    /// draws the table searches for the structure.
    pub chart: Option<Chart>,
}

/// What an exploration map leads to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Chart {
    /// The structures looked for, the nearest of which is taken.
    pub structures: &'static [&'static str],
    /// The id of the mark on the map, in `map_decoration_type`.
    pub mark: i32,
    pub scale: u8,
    /// How far to look, in squares of the grid of the structure.
    pub radius: i32,
}

/// The duration of an entry of a stew which says none (`SuspiciousStewEffects.Entry`).
const STEW_DURATION: i32 = 160;

impl Drop {
    /// The components the table gives the stack, `None` without any.
    #[must_use]
    pub fn components(&self) -> Option<Compound> {
        let mut components = Compound::new();
        if let Some(potion) = self.potion {
            let mut contents = Compound::new();
            contents.insert("potion", Tag::String(potion.into()));
            components.insert("minecraft:potion_contents", Tag::Compound(contents));
        }
        if !self.enchantments.is_empty() {
            let mut stored = Compound::new();
            for &(name, level) in &self.enchantments {
                stored.insert(name, Tag::Int(level));
            }
            let held = if self.item == Item::ENCHANTED_BOOK {
                "minecraft:stored_enchantments"
            } else {
                "minecraft:enchantments"
            };
            components.insert(held, Tag::Compound(stored));
        }
        if let Some((effect, duration)) = self.stew {
            let mut entry = Compound::new();
            entry.insert("id", Tag::String(effect.name().into()));
            // As vanilla writes it, so that equal stacks are equal.
            if duration != STEW_DURATION {
                entry.insert("duration", Tag::Int(duration));
            }
            let entries = vec![Tag::Compound(entry)];
            components.insert("minecraft:suspicious_stew_effects", Tag::List(entries));
        }
        if self.damage > 0 {
            components.insert("minecraft:damage", Tag::Int(self.damage));
        }
        if let Some(amplifier) = self.amplifier {
            components.insert("minecraft:ominous_bottle_amplifier", Tag::Int(amplifier));
        }
        if let Some((material, pattern)) = &self.trim {
            let mut trim = Compound::new();
            trim.insert("material", Tag::String(material.as_str().into()));
            trim.insert("pattern", Tag::String(pattern.as_str().into()));
            components.insert("minecraft:trim", Tag::Compound(trim));
        }
        (!components.is_empty()).then_some(components)
    }
}

/// The components which the block tables copy, `block_state` standing for `copy_state`.
pub const COPIED: [&str; 13] = [
    "minecraft:custom_name",
    "minecraft:item_name",
    "minecraft:tooltip_display",
    "minecraft:rarity",
    "minecraft:banner_patterns",
    "minecraft:container",
    "minecraft:lock",
    "minecraft:container_loot",
    "minecraft:bees",
    "minecraft:profile",
    "minecraft:note_block_sound",
    "minecraft:pot_decorations",
    "minecraft:block_state",
];

#[derive(Debug, Clone)]
pub struct Table {
    /// The `random_sequence` of the table.
    sequence: Option<String>,
    pools: Vec<Pool>,
    functions: Vec<Function>,
}

impl Table {
    /// What the map of a draw of this table leads to, if it has one.
    pub(crate) fn chart(&self) -> Option<Chart> {
        fn of(functions: &[Function]) -> Option<Chart> {
            functions
                .iter()
                .find_map(|function| match &function.action {
                    Action::Explore(chart) => Some(*chart),
                    Action::Sequence(functions) => of(functions),
                    _ => None,
                })
        }
        fn within(entry: &Entry) -> Option<Chart> {
            of(&entry.functions).or_else(|| match &entry.kind {
                EntryKind::Alternatives(entries) | EntryKind::Group(entries) => {
                    entries.iter().find_map(within)
                }
                _ => None,
            })
        }
        of(&self.functions).or_else(|| {
            self.pools.iter().find_map(|pool| {
                of(&pool.functions).or_else(|| pool.entries.iter().find_map(within))
            })
        })
    }
}

#[derive(Debug, Clone)]
struct Pool {
    condition: Option<Condition>,
    functions: Vec<Function>,
    rolls: Int,
    bonus_rolls: f32,
    entries: Vec<Entry>,
}

#[derive(Debug, Clone)]
struct Entry {
    condition: Option<Condition>,
    functions: Vec<Function>,
    kind: EntryKind,
}

#[derive(Debug, Clone)]
enum EntryKind {
    /// `item`, `empty` or `loot_table`.
    Single {
        gives: Gives,
        weight: i32,
        quality: i32,
    },
    Alternatives(Vec<Entry>),
    Group(Vec<Entry>),
    Sequence(Vec<Entry>),
}

#[derive(Debug, Clone)]
enum Gives {
    Nothing,
    Item(Item),
    /// All which another table gives, drawn from the same random.
    Table(Box<Table>),
}

#[derive(Debug, Clone)]
enum Int {
    Constant(i32),
    Uniform(Box<Int>, Box<Int>),
    Binomial(Box<Int>, f32),
    /// The sum, drawn in order.
    Add(Vec<Int>),
}

#[derive(Debug, Clone)]
enum Condition {
    SurvivesExplosion,
    RandomChance(f32),
    /// Enchantment and chances by level.
    TableBonus(String, Vec<f32>),
    MatchTool(Option<ItemPredicate>),
    MatchBlock {
        blocks: Option<Vec<Block>>,
        state: Vec<(String, String)>,
    },
    Inverted(Box<Condition>),
    AllOf(Vec<Condition>),
    AnyOf(Vec<Condition>),
    /// `entity_properties` of `this` with an empty predicate.
    ThisEntity,
    /// `entity_properties` of `this` with the flag `is_on_fire`.
    OnFire,
    /// `entity_properties` of `this`: a fishing bobber in open water.
    OpenWater,
    /// `location_check` of the biome.
    InBiome(Vec<String>),
    /// The same with the flag `is_baby`.
    Baby,
    CubeSize(u8, u8),
    /// `entity_properties` of `attacker`: it is a skeleton of some kind.
    BySkeleton,
    /// `entity_properties` of `this`: a sheep of this colour which is not shorn.
    Wool(String),
    /// The same of a chicken of this variant.
    Chicken(String),
    KilledByPlayer,
    /// A predicate which nothing here can satisfy: `this` rides something.
    Never,
    /// `damage_source_properties`: the large fireball of a ghast dealt the blow.
    ByFireball,
    /// `random_chance_with_enchanted_bonus`: the enchantment, the chance without it, then that
    /// of its first level and what each further one adds.
    EnchantedChance(String, f32, [f32; 2]),
    /// `entity_properties` of `direct_attacker`: its weapon has one of these enchantments.
    AttackerEnchanted(Vec<String>),
    /// `location_check` one block above or below, on a block predicate.
    LocationCheck {
        above: bool,
        blocks: Option<Vec<Block>>,
        state: Vec<(String, String)>,
    },
}

/// `MinMaxBounds.Ints`: both ends are included, `None` is unbounded.
#[derive(Debug, Clone, Copy, Default)]
struct Range {
    min: Option<i32>,
    max: Option<i32>,
}

impl Range {
    fn contains(self, value: i32) -> bool {
        self.min.is_none_or(|min| value >= min) && self.max.is_none_or(|max| value <= max)
    }

    fn is_any(self) -> bool {
        self.min.is_none() && self.max.is_none()
    }
}

/// The enchantments looked for, any if `None`, and the accepted levels.
type EnchantmentPredicate = (Option<Vec<String>>, Range);

#[derive(Debug, Clone)]
struct ItemPredicate {
    items: Option<Vec<Item>>,
    /// The `minecraft:enchantments` predicate, if the key is there: each must be satisfied.
    enchantments: Option<Vec<EnchantmentPredicate>>,
}

#[derive(Debug, Clone)]
struct Function {
    condition: Option<Condition>,
    action: Action,
}

#[derive(Debug, Clone)]
enum Action {
    SetCount {
        count: Int,
        add: bool,
    },
    LimitCount {
        min: Option<Int>,
        max: Option<Int>,
    },
    ExplosionDecay,
    /// `enchanted_count_increase`: more for each level of an enchantment of the attacker.
    Looting {
        enchantment: String,
        min: f32,
        max: f32,
    },
    /// `furnace_smelt`.
    Smelt,
    ApplyBonus {
        enchantment: String,
        formula: Formula,
    },
    Sequence(Vec<Function>),
    SetPotion(&'static str),
    /// `set_damage`: the part of its durability left, between two numbers.
    SetDamage {
        min: f32,
        max: f32,
        add: bool,
    },
    SetAmplifier(Int),
    /// `set_components`, of a trim alone: its material and its pattern.
    SetTrim(String, String),
    /// `set_enchantments`: the levels of these.
    SetEnchantments(Vec<(&'static str, Int)>),
    /// `enchant_randomly`: the enchantments to choose from, in the order of the tag.
    EnchantRandomly {
        options: Vec<Enchantable>,
        /// `only_compatible`: of those which fit the item alone, a book apart.
        compatible: bool,
        priced: bool,
    },
    /// `exploration_map`.
    Explore(Chart),
    /// `filtered`, which discards what has no map.
    Charted,
    /// `enchant_with_levels`: what an enchanting table would draw for this many levels, from
    /// the options in their order.
    EnchantWithLevels {
        levels: Int,
        options: Vec<&'static Selectable>,
        priced: bool,
    },
    /// `set_stew_effect`: each effect with its duration in seconds.
    StewEffect(Vec<(MobEffect, Int)>),
    /// `copy_components` from the block entity, and `copy_state`: bits of [`COPIED`].
    Copy(u32),
}

#[derive(Debug, Clone)]
struct Enchantable {
    name: &'static str,
    facts: &'static Facts,
}

#[derive(Debug, Clone, Copy)]
enum Formula {
    Ore,
    Uniform { multiplier: i32 },
    Binomial { extra: i32, probability: f32 },
}

/// An entry that passed its conditions, with a positive weight.
struct Candidate<'a> {
    weight: i32,
    gives: &'a Gives,
    /// The modifiers of the entry and of its parents, the outermost first.
    functions: Vec<&'a [Function]>,
}

impl Table {
    /// The name of the sequence that vanilla draws from for this table.
    #[must_use]
    pub fn sequence(&self) -> Option<&str> {
        self.sequence.as_deref()
    }

    /// `LootTable.getRandomItems`. The `sherds` of a cracked pot are not made here: they are
    /// entries of its block entity.
    pub fn roll(&self, context: &Context, random: &mut dyn RandomSource) -> Vec<Drop> {
        let mut roll = Roll::new(context, random);
        let mut drops = Vec::new();
        self.generate(&mut roll, &mut |_, stack| split(stack, &mut drops));
        drops
    }

    /// `getRandomItemsRaw`: each stack goes to `out` before the next one is drawn.
    fn generate(&self, roll: &mut Roll, out: &mut dyn FnMut(&mut Roll, Drop)) {
        for pool in &self.pools {
            if !roll.passes(pool.condition.as_ref()) {
                continue;
            }
            let rolls = roll.int(&pool.rolls);
            let bonus = (pool.bonus_rolls * roll.context.luck).floor() as i32;
            for _ in 0..rolls.wrapping_add(bonus) {
                let Some(chosen) = roll.choose(&pool.entries) else {
                    continue;
                };
                // Those of the entry and its parents, then of the pool, then of the table.
                let entry = chosen.functions.iter().rev().copied();
                let functions: Vec<&[Function]> =
                    entry.chain([&*pool.functions, &self.functions]).collect();
                match chosen.gives {
                    Gives::Nothing => {}
                    &Gives::Item(item) => {
                        let stack = roll.modified(Drop::new(item), &functions);
                        out(roll, stack);
                    }
                    Gives::Table(table) => table.generate(roll, &mut |roll, stack| {
                        let stack = roll.modified(stack, &functions);
                        out(roll, stack);
                    }),
                }
            }
        }
    }
}

/// `LootTable.createStackSplitter`. Vanilla also discards the items of disabled features: every
/// item of the data is enabled by default.
fn split(mut stack: Drop, drops: &mut Vec<Drop>) {
    let max = i32::from(stack.item.defaults().max_stack_size);
    while stack.count > 0 {
        let count = stack.count.min(max);
        drops.push(Drop {
            count,
            ..stack.clone()
        });
        stack.count -= count;
    }
}

impl Drop {
    /// One of `item`, as an entry makes it.
    fn new(item: Item) -> Self {
        Self {
            item,
            count: 1,
            copied: 0,
            potion: None,
            enchantments: Vec::new(),
            stew: None,
            chart: None,
            damage: 0,
            amplifier: None,
            trim: None,
        }
    }
}

/// What `furnace_smelt` makes of `item`, the item itself without a recipe.
fn smelted(item: Item) -> Item {
    let mut recipes = SMELTING.iter();
    let found = recipes.find(|r| r.ingredient.binary_search(&item).is_ok());
    found.map_or(item, |r| r.result)
}

struct Roll<'a, 'c> {
    chart: Option<Chart>,
    context: &'a Context<'c>,
    random: &'a mut dyn RandomSource,
    /// What the functions of the current entry copy.
    copied: u32,
    potion: Option<&'static str>,
    enchantments: Vec<(&'static str, i32)>,
    /// The book of the entry has become an enchanted one.
    enchanted_book: bool,
    stew: Option<(MobEffect, i32)>,
    damage: i32,
    amplifier: Option<i32>,
    trim: Option<(String, String)>,
    /// The item of the entry.
    item: Item,
    /// The draw is a trade: the only one which has `additional_cost_component_allowed`.
    trade: bool,
    /// `additional_trade_cost`: what an enchantment adds to the price of a trade.
    surcharge: i32,
}

impl<'a, 'c> Roll<'a, 'c> {
    fn new(context: &'a Context<'c>, random: &'a mut dyn RandomSource) -> Self {
        Self {
            context,
            random,
            copied: 0,
            potion: None,
            enchantments: Vec::new(),
            enchanted_book: false,
            stew: None,
            chart: None,
            damage: 0,
            amplifier: None,
            trim: None,
            item: Item::AIR,
            trade: false,
            surcharge: 0,
        }
    }

    /// `stack` once `functions` have run on it.
    fn modified(&mut self, stack: Drop, functions: &[&[Function]]) -> Drop {
        let mut count = stack.count;
        self.item = stack.item;
        (self.copied, self.potion) = (stack.copied, stack.potion);
        (self.enchantments, self.stew) = (stack.enchantments, stack.stew);
        (self.chart, self.amplifier) = (stack.chart, stack.amplifier);
        self.damage = stack.damage;
        self.trim = stack.trim;
        self.enchanted_book = false;
        for functions in functions {
            self.apply(functions, &mut count);
        }
        let item = match self.enchanted_book {
            true => Item::ENCHANTED_BOOK,
            false => self.item,
        };
        Drop {
            item,
            count,
            copied: self.copied,
            potion: self.potion,
            enchantments: std::mem::take(&mut self.enchantments),
            stew: self.stew,
            chart: self.chart,
            damage: self.damage,
            amplifier: self.amplifier,
            trim: self.trim.take(),
        }
    }

    /// `LootPool.addRandomItem`: nothing is drawn for a single candidate.
    fn choose<'t>(&mut self, entries: &'t [Entry]) -> Option<Candidate<'t>> {
        let mut candidates = Vec::new();
        let mut parents = Vec::new();
        for entry in entries {
            self.expand(entry, &mut parents, &mut candidates);
        }
        if candidates.len() == 1 {
            return candidates.pop();
        }
        let total = candidates
            .iter()
            .fold(0, |sum: i32, c| sum.wrapping_add(c.weight));
        // Vanilla throws on a total that overflows; only a datapack can reach it.
        if total <= 0 {
            return None;
        }
        let mut index = self.random.next_int_bounded(total);
        candidates.into_iter().find(|c| {
            index -= c.weight;
            index < 0
        })
    }

    /// `LootPoolEntryContainer.expand`.
    fn expand<'t>(
        &mut self,
        entry: &'t Entry,
        parents: &mut Vec<&'t [Function]>,
        candidates: &mut Vec<Candidate<'t>>,
    ) -> bool {
        if !self.passes(entry.condition.as_ref()) {
            return false;
        }
        let modified = !entry.functions.is_empty();
        if modified {
            parents.push(&entry.functions);
        }
        let expanded = match &entry.kind {
            EntryKind::Single {
                gives,
                weight,
                quality,
            } => {
                let (weight, quality) = (*weight, *quality);
                let weight = (weight as f32 + quality as f32 * self.context.luck).floor() as i32;
                if weight > 0 {
                    candidates.push(Candidate {
                        weight,
                        gives,
                        functions: parents.clone(),
                    });
                }
                true
            }
            EntryKind::Alternatives(children) => children
                .iter()
                .any(|child| self.expand(child, parents, candidates)),
            EntryKind::Group(children) => {
                for child in children {
                    self.expand(child, parents, candidates);
                }
                true
            }
            EntryKind::Sequence(children) => children
                .iter()
                .all(|child| self.expand(child, parents, candidates)),
        };
        if modified {
            parents.pop();
        }
        expanded
    }

    fn int(&mut self, provider: &Int) -> i32 {
        match provider {
            Int::Constant(value) => *value,
            // `Mth.nextInt`.
            Int::Uniform(min, max) => {
                let (min, max) = (self.int(min), self.int(max));
                let bound = max.wrapping_sub(min).wrapping_add(1);
                // A bound that overflows makes vanilla throw.
                if min >= max || bound <= 0 {
                    min
                } else {
                    self.random.next_int_bounded(bound).wrapping_add(min)
                }
            }
            Int::Binomial(n, p) => {
                let n = self.int(n);
                (0..n)
                    .map(|_| i32::from(self.random.next_float() < *p))
                    .sum()
            }
            Int::Add(inputs) => inputs
                .iter()
                .fold(0, |sum: i32, one| sum.wrapping_add(self.int(one))),
        }
    }

    fn passes(&mut self, condition: Option<&Condition>) -> bool {
        condition.is_none_or(|condition| self.test(condition))
    }

    fn test(&mut self, condition: &Condition) -> bool {
        match condition {
            Condition::SurvivesExplosion => self
                .context
                .explosion_radius
                .is_none_or(|radius| self.random.next_float() <= 1.0 / radius),
            Condition::RandomChance(chance) => self.random.next_float() < *chance,
            Condition::TableBonus(enchantment, chances) => {
                let level = self.context.tool.map_or(0, |t| t.level(enchantment));
                let last = chances.len().saturating_sub(1);
                let chance = chances.get(usize::try_from(level).unwrap_or(0).min(last));
                chance.is_some_and(|&chance| self.random.next_float() < chance)
            }
            Condition::MatchTool(predicate) => self
                .context
                .tool
                .is_some_and(|tool| predicate.as_ref().is_none_or(|p| p.matches(&tool))),
            Condition::MatchBlock { blocks, state } => {
                is_block(self.context.block_state, blocks.as_deref(), state)
            }
            Condition::ThisEntity => self.context.this_entity,
            Condition::OnFire => self.context.on_fire,
            Condition::OpenWater => self.context.open_water,
            Condition::InBiome(biomes) => {
                let here = self.context.biome;
                here.is_some_and(|here| biomes.iter().any(|one| one == here))
            }
            Condition::Wool(color) => self.context.wool == Some(color.as_str()),
            Condition::Chicken(look) => self.context.chicken == Some(look.as_str()),
            Condition::Baby => self.context.baby,
            Condition::CubeSize(least, most) => {
                let size = self.context.size;
                size.is_some_and(|size| (*least..=*most).contains(&size))
            }
            Condition::BySkeleton => self.context.by_skeleton,
            Condition::KilledByPlayer => self.context.killed_by_player,
            Condition::Never => false,
            Condition::ByFireball => self.context.by_fireball,
            Condition::EnchantedChance(enchantment, none, [base, more]) => {
                let level = self.context.tool.map_or(0, |t| t.level(enchantment));
                let chance = match level {
                    ..1 => *none,
                    _ => base + more * (level - 1) as f32,
                };
                self.random.next_float() < chance
            }
            Condition::AttackerEnchanted(names) => {
                // A projectile holds nothing (`EntityEquipmentPredicate`).
                let tool = self
                    .context
                    .tool
                    .filter(|_| !self.context.through_projectile);
                tool.is_some_and(|tool| names.iter().any(|name| tool.level(name) > 0))
            }
            Condition::LocationCheck {
                above,
                blocks,
                state,
            } => {
                let at = if *above {
                    self.context.above
                } else {
                    self.context.below
                };
                is_block(at, blocks.as_deref(), state)
            }
            Condition::Inverted(term) => !self.test(term),
            Condition::AllOf(terms) => terms.iter().all(|term| self.test(term)),
            Condition::AnyOf(terms) => terms.iter().any(|term| self.test(term)),
        }
    }

    /// Vanilla's `ItemStack.getCount` gives 0 for a negative count, hence the `max` calls.
    fn apply(&mut self, functions: &[Function], count: &mut i32) {
        for function in functions {
            if !self.passes(function.condition.as_ref()) {
                continue;
            }
            let current = (*count).max(0);
            match &function.action {
                Action::SetCount { count: value, add } => {
                    let base = if *add { current } else { 0 };
                    *count = base.wrapping_add(self.int(value));
                }
                // `IntLimit`.
                Action::LimitCount { min, max } => {
                    let min = min.as_ref().map(|min| self.int(min));
                    let max = max.as_ref().map(|max| self.int(max));
                    *count = match (min, max) {
                        (Some(min), Some(max)) => current.clamp(min, max.max(min)),
                        (Some(min), None) => current.max(min),
                        (None, Some(max)) => current.min(max),
                        (None, None) => current,
                    };
                }
                Action::Looting {
                    enchantment,
                    min,
                    max,
                } => {
                    let level = self.context.tool.map_or(0, |tool| tool.level(enchantment));
                    if level > 0 {
                        // `Mth.nextFloat`.
                        let drawn = if min >= max {
                            *min
                        } else {
                            self.random.next_float() * (max - min) + min
                        };
                        let more = (level as f32 * drawn + 0.5).floor() as i32;
                        *count = count.saturating_add(more);
                    }
                }
                // The stack is what it smelts into at once, for the functions which follow.
                Action::Smelt => self.item = smelted(self.item),
                Action::ExplosionDecay => {
                    if let Some(radius) = self.context.explosion_radius {
                        let probability = 1.0 / radius;
                        let kept = (0..current)
                            .filter(|_| self.random.next_float() <= probability)
                            .count();
                        *count = kept as i32;
                    }
                }
                Action::ApplyBonus {
                    enchantment,
                    formula,
                } => {
                    if let Some(tool) = self.context.tool {
                        *count = self.bonus(*formula, current, tool.level(enchantment));
                    }
                }
                Action::Sequence(functions) => self.apply(functions, count),
                Action::Copy(copied) => self.copied |= copied,
                Action::SetPotion(potion) => self.potion = Some(potion),
                // An emptied stack cannot be damaged: nothing is drawn.
                &Action::SetDamage { min, max, add } if current > 0 => self.wear(min, max, add),
                Action::SetDamage { .. } => {}
                Action::SetTrim(material, pattern) => {
                    self.trim = Some((material.clone(), pattern.clone()));
                }
                Action::SetAmplifier(amplifier) => {
                    self.amplifier = Some(self.int(amplifier).clamp(0, 4));
                }
                Action::SetEnchantments(all) if current > 0 => {
                    // A book becomes an enchanted one.
                    self.enchanted_book |= self.item == Item::BOOK;
                    for (name, level) in all {
                        let level = self.int(level).clamp(0, 255);
                        self.enchantments.retain(|one| one.0 != *name);
                        if level > 0 {
                            self.enchantments.push((name, level));
                        }
                    }
                }
                Action::SetEnchantments(_) => {}
                Action::Explore(chart) => {
                    self.chart = (!self.context.unfound_map).then_some(*chart);
                }
                Action::Charted if self.chart.is_none() => *count = 0,
                Action::Charted => {}
                // An emptied stack is none of its item: nothing fits it.
                Action::EnchantRandomly {
                    options,
                    compatible,
                    priced,
                } => {
                    let book = self.item == Item::BOOK;
                    let fitting: Vec<&Enchantable> = options
                        .iter()
                        .filter(|option| book || !compatible || option.facts.supports(self.item))
                        .collect();
                    if current == 0 || fitting.is_empty() {
                        continue;
                    }
                    let index = self.random.next_int_bounded(fitting.len() as i32);
                    let chosen = fitting[index as usize];
                    let level = fill::int_between(self.random, 1, chosen.facts.max_level);
                    self.enchantments = vec![(chosen.name, level)];
                    if *priced && self.trade {
                        let drawn = self.random.next_int_bounded(5 + level * 10);
                        self.surcharge = 2 + drawn + 3 * level;
                    }
                    // A book becomes a new stack of one.
                    if book {
                        self.enchanted_book = true;
                        *count = 1;
                    }
                }
                Action::EnchantWithLevels {
                    levels,
                    options,
                    priced,
                } => {
                    // Drawn even for an emptied stack.
                    let cost = self.int(levels);
                    let Some(value) = self.item.defaults().enchantability else {
                        continue;
                    };
                    if current == 0 {
                        continue;
                    }
                    let drawn = enchantment::select(self.random, self.item, value, cost, options);
                    self.enchantments = drawn.iter().map(|one| (one.0.name, one.1)).collect();
                    if *priced && cost > 0 {
                        self.surcharge = cost;
                    }
                    // Even with nothing drawn.
                    if self.item == Item::BOOK {
                        self.enchanted_book = true;
                        *count = 1;
                    }
                }
                Action::StewEffect(effects) => {
                    let stew = self.item == Item::SUSPICIOUS_STEW;
                    if current == 0 || !stew || effects.is_empty() {
                        continue;
                    }
                    let index = self.random.next_int_bounded(effects.len() as i32);
                    let (effect, duration) = &effects[index as usize];
                    let mut duration = self.int(duration);
                    if !effect.data().instantaneous {
                        duration = duration.wrapping_mul(20);
                    }
                    self.stew = Some((*effect, duration));
                }
            }
        }
    }

    /// `set_damage`, on what can be damaged: the durability left is a part of the whole,
    /// drawn between `min` and `max`, added to what is left already if `add`.
    fn wear(&mut self, min: f32, max: f32, add: bool) {
        let whole = f32::from(self.item.defaults().max_damage);
        if whole <= 0.0 {
            return;
        }
        let before = match add {
            true => 1.0 - self.damage as f32 / whole,
            false => 0.0,
        };
        // `Mth.nextFloat`.
        let drawn = match min >= max {
            true => min,
            false => self.random.next_float() * (max - min) + min,
        };
        let worn = 1.0 - (drawn + before).clamp(0.0, 1.0);
        self.damage = (worn * whole).floor() as i32;
    }

    /// `ApplyBonusCount.Formula.calculateNewCount`.
    fn bonus(&mut self, formula: Formula, count: i32, level: i32) -> i32 {
        match formula {
            Formula::Ore if level > 0 => {
                let bonus = (self.random.next_int_bounded(level.saturating_add(2)) - 1).max(0);
                count.wrapping_mul(bonus + 1)
            }
            Formula::Ore => count,
            // Drawn even without the enchantment.
            Formula::Uniform { multiplier } => {
                let bound = multiplier.wrapping_mul(level).wrapping_add(1);
                // An overflowing bound makes vanilla throw.
                if bound <= 0 {
                    return count;
                }
                count.wrapping_add(self.random.next_int_bounded(bound))
            }
            Formula::Binomial { extra, probability } => (0..level.wrapping_add(extra))
                .fold(count, |count, _| {
                    count.wrapping_add(i32::from(self.random.next_float() < probability))
                }),
        }
    }
}

impl ItemPredicate {
    /// `ItemPredicate.test` with `EnchantmentPredicate.containedIn`.
    fn matches(&self, tool: &Tool) -> bool {
        self.items.as_ref().is_none_or(|i| i.contains(&tool.item))
            // A component predicate needs the component, which the empty stack does not have.
            && self.enchantments.as_ref().is_none_or(|all| {
                tool.item != Item::AIR
                    && all.iter().all(|(names, levels)| match names {
                        Some(names) => names.iter().any(|name| {
                            let level = tool.level(name);
                            level != 0 && levels.contains(level)
                        }),
                        None if levels.is_any() => !tool.enchantments.is_empty(),
                        None => tool.enchantments.iter().any(|e| levels.contains(e.1)),
                    })
            })
    }
}

fn is_block(
    actual: Option<BlockState>,
    blocks: Option<&[Block]>,
    state: &[(String, String)],
) -> bool {
    actual.is_some_and(|actual| {
        blocks.is_none_or(|b| b.contains(&actual.block()))
            && state.iter().all(|(name, value)| has(actual, name, value))
    })
}

/// `StatePropertiesPredicate` with an exact value: an integer property is compared as a number.
fn has(state: BlockState, name: &str, value: &str) -> bool {
    state.properties().any(|(key, actual)| {
        key == name
            && (actual == value
                || matches!((actual.parse::<i32>(), value.parse::<i32>()), (Ok(a), Ok(b)) if a == b))
    })
}
