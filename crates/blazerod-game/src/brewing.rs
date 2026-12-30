//! What a brewing stand does in a tick (`BrewingStandBlockEntity`), over its five slots and its
//! counters.

use blazerod_data::{
    Item, Potion,
    recipes::{self, BrewingRecipe, crafting_remainder},
};
use blazerod_nbt::{Compound, JavaString, Tag};

use crate::{
    inventory::{Slot, Stack},
    player::{codec_int, identifier, number},
};

pub const BOTTLES: usize = 3;
pub const INGREDIENT: usize = 3;
pub const FUEL: usize = 4;
pub const SLOTS: usize = 5;

/// The ticks of a brew at speed 1 (`BREWING_TIME_SECONDS`).
const BREW_TICKS: f32 = 400.0;

/// The potion which `potion_contents` names, if the stack sets one.
fn potion_of(stack: &Stack) -> Option<Potion> {
    let contents = stack.patch("potion_contents")??;
    let name = match contents {
        Tag::Compound(contents) => contents.get("potion")?,
        // A potion alone.
        name => name,
    };
    Potion::from_name(identifier(name)?.as_str())
}

/// The recipe of the bottle in `bottle` with `reagent`.
#[must_use]
pub fn recipe(bottle: &Slot, reagent: Item) -> Option<&'static BrewingRecipe> {
    let Slot::Stack(stack) = bottle else {
        return None;
    };
    recipes::brewing(stack.kind.item, potion_of(stack)?, reagent)
}

/// What a recipe gives: one bottle, with the potion and nothing else of what went in.
fn brewed(recipe: &BrewingRecipe) -> Stack {
    let mut contents = Compound::new();
    contents.insert("potion", Tag::String(recipe.result.name().into()));
    let mut components = Compound::new();
    components.insert("minecraft:potion_contents", Tag::Compound(contents));
    let mut raw = Compound::new();
    raw.insert("id", Tag::String(JavaString::from(recipe.output.name())));
    raw.insert("components", Tag::Compound(components));
    Stack::new(recipe.output, 1, raw)
}

/// Whether the stack has the `brewing_fuel` component, whatever it says: what the fuel slot
/// takes.
#[must_use]
pub fn is_fuel(stack: &Stack) -> bool {
    match stack.patch("brewing_fuel") {
        None => stack.kind.item.defaults().brewing_fuel.is_some(),
        Some(set) => set.is_some(),
    }
}

/// The brews and the speed which `stack` gives as a fuel (`brewing_fuel`). `None`: it is not one.
#[must_use]
pub fn fuel(stack: &Stack) -> Option<(i32, f32)> {
    match stack.patch("brewing_fuel") {
        None => {
            let (uses, speed) = stack.kind.item.defaults().brewing_fuel?;
            Some((recipes::brew_uses(uses)?, recipes::brew_speed(speed)?))
        }
        // Set by the stack: a value, or the name of a provider.
        Some(set) => {
            let Some(Tag::Compound(set)) = set else {
                return None;
            };
            let (uses, speed) = (set.get("uses")?, set.get("speed_multiplier")?);
            let uses = match identifier(uses) {
                Some(name) => recipes::brew_uses(name.as_str()),
                None => codec_int(uses),
            };
            let speed = match identifier(speed) {
                Some(name) => recipes::brew_speed(name.as_str()),
                None => number(speed).map(|speed| speed as f32),
            };
            Some((uses?, speed?))
        }
    }
}

/// The counters of a brewing stand, and what it remembers while it is loaded.
#[derive(Debug, Clone, Default)]
pub struct Brewing {
    pub brew_time: i32,
    pub total_brew_time: i32,
    pub fuel: i32,
    pub total_fuel: i32,
    pub speed_multiplier: f32,
    /// What the brew under way began with: another one stops it.
    ingredient: Option<Item>,
    /// The bottles the block last showed. `None` until the first tick.
    bottles: Option<[bool; BOTTLES]>,
    /// The last tick did nothing, and so would the next ones until a slot changes.
    asleep: bool,
}

/// What a tick did besides counting.
#[derive(Debug, Default)]
pub struct Ticked {
    /// The chunk is to be written again: more than counting was done.
    pub changed: bool,
    /// The `has_bottle_*` which the block is to show.
    pub bottles: Option<[bool; BOTTLES]>,
    /// A brew ended.
    pub brewed: bool,
    /// What is left of a fuel or an ingredient and has no slot to go to.
    pub dropped: Vec<Stack>,
}

impl Ticked {
    /// Whether there is nothing to do with it.
    #[must_use]
    pub fn is_quiet(&self) -> bool {
        !self.changed && self.bottles.is_none() && !self.brewed && self.dropped.is_empty()
    }
}

/// Takes one of what is in `slot`: what it leaves takes its place, or is dropped.
fn take_one(slot: &mut Slot, dropped: &mut Vec<Stack>) {
    let Slot::Stack(stack) = slot else {
        return;
    };
    let remainder = crafting_remainder(stack.kind.item).map(|item| Stack::plain(item, 1));
    if stack.count > 1 {
        stack.count -= 1;
        dropped.extend(remainder);
    } else {
        *slot = remainder.map_or(Slot::Empty, Slot::Stack);
    }
}

fn item_of(slot: &Slot) -> Option<Item> {
    match slot {
        Slot::Stack(stack) => Some(stack.kind.item),
        _ => None,
    }
}

impl Brewing {
    /// A new block entity: every counter at zero, the speed at one.
    #[must_use]
    pub fn new() -> Self {
        Self {
            speed_multiplier: 1.0,
            ..Self::default()
        }
    }

    /// The counters of the entry of a stand which holds `slots` (`loadAdditional`).
    #[must_use]
    pub fn read(entity: &Compound, slots: &[Slot]) -> Self {
        let int = |key, default| {
            let value = entity.get(key).and_then(number);
            value.map_or(default, |value| value as i32)
        };
        let speed = entity.get("speed_multiplier").and_then(number);
        let brew_time = int("BrewTime", 0);
        let ingredient = slots.get(INGREDIENT).and_then(item_of);
        Self {
            brew_time,
            total_brew_time: int("total_brew_time", BREW_TICKS as i32),
            fuel: int("Fuel", 0),
            total_fuel: int("total_fuel", 20),
            speed_multiplier: speed.map_or(1.0, |speed| speed as f32),
            ingredient: ingredient.filter(|_| brew_time > 0),
            bottles: None,
            asleep: false,
        }
    }

    /// Puts the counters in the entry (`saveAdditional`).
    pub fn write(&self, entity: &mut Compound) {
        for (key, value) in [
            ("BrewTime", self.brew_time),
            ("total_brew_time", self.total_brew_time),
            ("Fuel", self.fuel),
            ("total_fuel", self.total_fuel),
        ] {
            entity.insert(key, Tag::Int(value));
        }
        entity.insert("speed_multiplier", Tag::Float(self.speed_multiplier));
    }

    /// Something else than a tick touched the slots.
    pub fn wake(&mut self) {
        self.asleep = false;
    }

    #[must_use]
    pub fn asleep(&self) -> bool {
        self.asleep
    }

    /// `serverTick`.
    pub fn tick(&mut self, slots: &mut [Slot; SLOTS]) -> Ticked {
        let mut ticked = Ticked::default();
        if self.fuel <= 0
            && let Slot::Stack(stack) = &slots[FUEL]
            && let Some((uses, speed)) = fuel(stack)
        {
            (self.fuel, self.total_fuel, self.speed_multiplier) = (uses, uses, speed);
            take_one(&mut slots[FUEL], &mut ticked.dropped);
            ticked.changed = true;
        }
        let reagent = item_of(&slots[INGREDIENT]).filter(|&item| recipes::is_brewing_reagent(item));
        let brewable = reagent.filter(|&reagent| {
            let bottles = slots[..BOTTLES].iter();
            bottles
                .into_iter()
                .any(|bottle| recipe(bottle, reagent).is_some())
        });
        if self.brew_time > 0 {
            self.brew_time -= 1;
            match brewable {
                Some(reagent) if self.brew_time == 0 => {
                    for bottle in &mut slots[..BOTTLES] {
                        if let Some(recipe) = recipe(bottle, reagent) {
                            *bottle = Slot::Stack(brewed(recipe));
                        }
                    }
                    take_one(&mut slots[INGREDIENT], &mut ticked.dropped);
                    ticked.brewed = true;
                }
                Some(reagent) if Some(reagent) == self.ingredient => {}
                _ => self.brew_time = 0,
            }
            // A fuel taken during the brew is to be saved too.
            ticked.changed |= self.brew_time == 0;
        } else if let Some(reagent) = brewable
            && self.fuel > 0
        {
            let speed = if self.speed_multiplier > 0.0 {
                self.speed_multiplier
            } else {
                1.0
            };
            self.fuel -= 1;
            self.brew_time = (BREW_TICKS / speed).ceil() as i32;
            self.total_brew_time = self.brew_time;
            self.ingredient = Some(reagent);
            ticked.changed = true;
        }
        let bottles = std::array::from_fn(|i| matches!(slots[i], Slot::Stack(_)));
        if self.bottles.replace(bottles) != Some(bottles) {
            ticked.bottles = Some(bottles);
        }
        self.asleep = ticked.is_quiet() && self.brew_time <= 0;
        ticked
    }
}

#[cfg(test)]
mod tests;
