//! What a furnace, a blast furnace or a smoker does in a tick (`AbstractFurnaceBlockEntity`), over
//! its three slots and its counters.

use std::collections::BTreeMap;

use blazerod_data::{
    Block, Item,
    recipes::{self, CookingRecipe, crafting_remainder},
};
use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::Identifier;

use crate::{
    inventory::{Slot, Stack},
    player::{codec_int, identifier, number},
};

pub const INPUT: usize = 0;
pub const FUEL: usize = 1;
pub const RESULT: usize = 2;
pub const SLOTS: usize = 3;

/// `getMaxStackSize` of a container.
const CONTAINER_MAX: i32 = 99;
/// `BURN_COOL_SPEED`.
const COOL: i32 = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FurnaceKind {
    Furnace,
    BlastFurnace,
    Smoker,
}

impl FurnaceKind {
    #[must_use]
    pub fn of(block: Block) -> Option<Self> {
        match block {
            Block::FURNACE => Some(Self::Furnace),
            Block::BLAST_FURNACE => Some(Self::BlastFurnace),
            Block::SMOKER => Some(Self::Smoker),
            _ => None,
        }
    }

    /// The recipe which takes what `input` holds.
    #[must_use]
    pub fn recipe(self, input: &Slot) -> Option<&'static CookingRecipe> {
        let Slot::Stack(stack) = input else {
            return None;
        };
        let recipes = match self {
            Self::Furnace => recipes::SMELTING,
            Self::BlastFurnace => recipes::BLASTING,
            Self::Smoker => recipes::SMOKING,
        };
        let item = stack.kind.item;
        recipes
            .iter()
            .find(|recipe| recipe.ingredient.binary_search(&item).is_ok())
    }

    /// Whether the stack has the `cooking_fuel` component, whatever it says (`isFuel`).
    #[must_use]
    pub fn is_fuel(stack: &Stack) -> bool {
        match stack.patch("cooking_fuel") {
            None => stack.kind.item.defaults().cooking_fuel.is_some(),
            Some(set) => set.is_some(),
        }
    }

    /// The ticks `fuel` burns for and the speed at which it cooks (`getBurnDuration`,
    /// `getSpeedMultiplier`): 0 and 1 for what is not a fuel.
    #[must_use]
    pub fn fuel(self, fuel: &Slot) -> (i32, f32) {
        let Slot::Stack(stack) = fuel else {
            return (0, 1.0);
        };
        // `fast_cooking`.
        let fast = self != Self::Furnace;
        match stack.patch("cooking_fuel") {
            None => {
                let providers = stack.kind.item.defaults().cooking_fuel;
                providers.map_or((0, 1.0), |(burn, speed)| {
                    (
                        recipes::burn_time(burn, fast).unwrap_or(0),
                        recipes::speed_multiplier(speed, fast).unwrap_or(1.0),
                    )
                })
            }
            // Set by the stack: a value, or the name of a provider.
            Some(set) => {
                let Some(Tag::Compound(set)) = set else {
                    return (0, 1.0);
                };
                // The codec requires both fields.
                let (Some(burn), Some(speed)) = (set.get("burn_time"), set.get("speed_multiplier"))
                else {
                    return (0, 1.0);
                };
                let burn = match identifier(burn) {
                    Some(name) => recipes::burn_time(name.as_str(), fast),
                    None => codec_int(burn),
                };
                let speed = match identifier(speed) {
                    Some(name) => recipes::speed_multiplier(name.as_str(), fast),
                    None => number(speed).map(|speed| speed as f32),
                };
                (burn.unwrap_or(0), speed.unwrap_or(1.0))
            }
        }
    }
}

/// The counters of a furnace, as `saveAdditional` writes them.
#[derive(Debug, Clone, PartialEq)]
pub struct Furnace {
    pub lit_time_remaining: i32,
    pub lit_total_time: i32,
    pub cooking_time_spent: i32,
    pub cooking_total_time: i32,
    pub speed_multiplier: f32,
    /// How many times each recipe was used since the experience was last given.
    pub recipes_used: BTreeMap<String, i32>,
}

impl Default for Furnace {
    fn default() -> Self {
        Self {
            lit_time_remaining: 0,
            lit_total_time: 0,
            cooking_time_spent: 0,
            cooking_total_time: 0,
            speed_multiplier: 1.0,
            recipes_used: BTreeMap::new(),
        }
    }
}

impl Furnace {
    /// The counters of the entry of a furnace (`loadAdditional`): the default for what it lacks.
    #[must_use]
    pub fn read(entity: &Compound) -> Self {
        let int = |key| number_or(entity.get(key), 0);
        let speed = entity.get("speed_multiplier").and_then(number);
        let mut recipes_used = BTreeMap::new();
        if let Some(Tag::Compound(used)) = entity.get("RecipesUsed") {
            for (name, count) in used.iter() {
                let name = Identifier::parse(&name.to_string_lossy()).ok();
                if let (Some(name), Some(count)) = (name, number(count)) {
                    recipes_used.insert(name.as_str().to_owned(), count as i32);
                }
            }
        }
        Self {
            lit_time_remaining: int("lit_time_remaining"),
            lit_total_time: int("lit_total_time"),
            cooking_time_spent: int("cooking_time_spent"),
            cooking_total_time: int("cooking_total_time"),
            speed_multiplier: speed.map_or(1.0, |speed| speed as f32),
            recipes_used,
        }
    }

    /// Puts the counters in the entry (`saveAdditional`).
    pub fn write(&self, entity: &mut Compound) {
        for (key, value) in [
            ("cooking_time_spent", self.cooking_time_spent),
            ("cooking_total_time", self.cooking_total_time),
            ("lit_time_remaining", self.lit_time_remaining),
            ("lit_total_time", self.lit_total_time),
        ] {
            entity.insert(key, Tag::Int(value));
        }
        entity.insert("speed_multiplier", Tag::Float(self.speed_multiplier));
        let mut used = Compound::new();
        for (name, &count) in &self.recipes_used {
            used.insert(name.as_str(), Tag::Int(count));
        }
        entity.insert("RecipesUsed", Tag::Compound(used));
    }
}

fn number_or(tag: Option<&Tag>, default: i32) -> i32 {
    tag.and_then(number).map_or(default, |value| value as i32)
}

/// What a tick did besides moving the counters.
#[derive(Debug, Default)]
pub struct Ticked {
    /// The block entity is to be saved.
    pub changed: bool,
    /// The new `lit` state of the block.
    pub lit: Option<bool>,
    /// What is left of a fuel and has no slot to go to: dropped at the block.
    pub dropped: Option<Stack>,
}

/// `ItemStack.shrink(1)`.
fn take_one(slot: &mut Slot) {
    match slot {
        Slot::Stack(stack) if stack.count > 1 => stack.count -= 1,
        _ => *slot = Slot::Empty,
    }
}

/// `getTotalCookTime`.
fn total_time(recipe: &CookingRecipe, speed: f32) -> i32 {
    if speed > 0.0 {
        f64::from(recipe.time as f32 / speed).ceil() as i32
    } else {
        recipe.time
    }
}

/// `canBurn`: whether one more result of `recipe` fits.
fn fits(slot: &Slot, result: Item) -> bool {
    match slot {
        Slot::Empty => true,
        // The same item with the same components, those of the item: the result is not built
        // to be compared.
        Slot::Stack(there) => {
            let max = i32::from(result.defaults().max_stack_size);
            there.kind.item == result && !there.has_patch() && there.count < CONTAINER_MAX.min(max)
        }
        Slot::Unreadable(_) => false,
    }
}

impl Furnace {
    /// `setItem` of the input slot, which held `was`: another item starts the cooking again.
    pub fn input_set(&mut self, kind: FurnaceKind, was: &Slot, input: &Slot) {
        if matches!((was, input), (Slot::Stack(was), Slot::Stack(now)) if was.kind == now.kind) {
            return;
        }
        let recipe = kind.recipe(input);
        self.cooking_total_time = recipe.map_or(200, |r| total_time(r, self.speed_multiplier));
        self.cooking_time_spent = 0;
    }

    /// The experience of what was cooked since it was last given, which is forgotten
    /// (`getRecipesToAwardAndPopExperience`): a fraction of a point is a chance of one more.
    pub fn take_experience(&mut self, mut next_float: impl FnMut() -> f32) -> i32 {
        let mut points = 0_i32;
        for (name, count) in std::mem::take(&mut self.recipes_used) {
            let mut known = [recipes::SMELTING, recipes::BLASTING, recipes::SMOKING]
                .into_iter()
                .flatten();
            let Some(recipe) = known.find(|recipe| recipe.name == name) else {
                continue;
            };
            let value = count as f32 * recipe.experience;
            let fraction = value - value.floor();
            let extra = i32::from(fraction != 0.0 && next_float() < fraction);
            let reward = (value.floor() as i32).saturating_add(extra);
            points = points.saturating_add(reward.max(0));
        }
        points
    }

    /// `serverTick`.
    pub fn tick(&mut self, kind: FurnaceKind, slots: &mut [Slot; SLOTS]) -> Ticked {
        let mut ticked = Ticked::default();
        let was_lit = self.lit_time_remaining > 0;
        if was_lit {
            self.lit_time_remaining -= 1;
        }
        let mut lit = self.lit_time_remaining > 0;
        let has_input = slots[INPUT] != Slot::Empty;
        if lit || has_input && slots[FUEL] != Slot::Empty {
            if !has_input {
                self.cooking_time_spent = 0;
            } else if let Some(recipe) = kind.recipe(&slots[INPUT]) {
                if !fits(&slots[RESULT], recipe.result) {
                    self.cooking_time_spent = 0;
                } else {
                    if !lit {
                        lit = self.light(kind, recipe, slots, &mut ticked);
                    }
                    if !lit {
                        self.cooking_time_spent = 0;
                    } else {
                        // `++` wraps: only counters from a file can get there.
                        self.cooking_time_spent = self.cooking_time_spent.wrapping_add(1);
                        if self.cooking_time_spent >= self.cooking_total_time {
                            self.cooking_time_spent = 0;
                            self.cooking_total_time = total_time(recipe, self.speed_multiplier);
                            self.burn(recipe, slots);
                            ticked.changed = true;
                        }
                    }
                }
            }
        } else if self.cooking_time_spent > 0 {
            let total = self.cooking_total_time.max(0);
            self.cooking_time_spent = (self.cooking_time_spent - COOL).clamp(0, total);
        }
        if was_lit != lit {
            ticked.changed = true;
            ticked.lit = Some(lit);
        }
        ticked
    }

    /// Takes a new fuel: true if it burns.
    fn light(
        &mut self,
        kind: FurnaceKind,
        recipe: &CookingRecipe,
        slots: &mut [Slot; SLOTS],
        ticked: &mut Ticked,
    ) -> bool {
        let (burn, speed) = kind.fuel(&slots[FUEL]);
        self.lit_time_remaining = burn;
        self.lit_total_time = burn;
        self.speed_multiplier = speed;
        // What was half cooked stays half cooked at the new speed.
        let (spent, total) = (self.cooking_time_spent, self.cooking_total_time);
        if total > 0 && spent < total {
            self.cooking_total_time = total_time(recipe, speed);
            let ratio = spent as f32 / total as f32;
            let spent = ratio * self.cooking_total_time as f32;
            self.cooking_time_spent = f64::from(spent).ceil() as i32;
        }
        if burn <= 0 {
            return false;
        }
        if let Slot::Stack(fuel) = &slots[FUEL] {
            let remainder = crafting_remainder(fuel.kind.item).map(|item| Stack::plain(item, 1));
            take_one(&mut slots[FUEL]);
            match remainder {
                Some(remainder) if slots[FUEL] == Slot::Empty => {
                    slots[FUEL] = Slot::Stack(remainder);
                }
                remainder => ticked.dropped = remainder,
            }
        }
        ticked.changed = true;
        true
    }

    /// `burn` and `setRecipeUsed`.
    fn burn(&mut self, recipe: &CookingRecipe, slots: &mut [Slot; SLOTS]) {
        match &mut slots[RESULT] {
            Slot::Stack(there) => there.count += 1,
            slot => *slot = Slot::Stack(Stack::plain(recipe.result, 1)),
        }
        let is = |slot: &Slot, item| matches!(slot, Slot::Stack(stack) if stack.kind.item == item);
        if is(&slots[INPUT], Item::WET_SPONGE) && is(&slots[FUEL], Item::BUCKET) {
            slots[FUEL] = Slot::Stack(Stack::plain(Item::WATER_BUCKET, 1));
        }
        take_one(&mut slots[INPUT]);
        let used = self.recipes_used.entry(recipe.name.to_owned()).or_insert(0);
        *used = used.wrapping_add(1);
    }
}

#[cfg(test)]
mod tests;
