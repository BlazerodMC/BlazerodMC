//! A click on a recipe of the book, which fills the grid (`ServerPlaceRecipe`,
//! `AbstractCraftingMenu.handlePlacement`, `AbstractFurnaceMenu.handlePlacement`).
//!
//! What lies in the grid goes back to the storage, then each cell of the recipe is filled from the
//! storage: one set, one more than what the grid already makes, or as many as can be. Stacks only
//! move: nothing is made, and what finds no room is thrown.

use blazerod_data::Item;
use blazerod_data::recipes::{BookRecipe, Station};

use super::super::ALL;
use super::crafting::{GRIDS, OWN, TABLE};
use super::{Bench, Clicker, Inventory, MAIN_SLOTS, OFFHAND, Slot, Stack};
use crate::furnace::{INPUT, RESULT, SLOTS as FURNACE_SLOTS};

/// What became of a click on a recipe.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Placed {
    Nothing,
    /// Slots changed.
    Filled,
    /// Items are missing: the grid was emptied, and the client is to show the recipe.
    Missing,
}

/// The grid of the open window, and the slots emptied before filling it.
struct Target {
    inputs: Vec<usize>,
    emptied: Vec<usize>,
    width: usize,
    cooking: bool,
}

impl Inventory {
    /// `handlePlacement` of the open window, with `recipe` of the book. What is thrown is left in
    /// `thrown`.
    pub(crate) fn place_recipe(&mut self, recipe: &BookRecipe, most: bool, who: Clicker) -> Placed {
        let Some(target) = self.target() else {
            return Placed::Nothing;
        };
        if !target.takes(recipe) {
            return Placed::Nothing;
        }
        // In survival nothing may drop: the click does nothing when the grid has no way back.
        if !who.creative && !self.clears(&target.inputs, who.selected) {
            return Placed::Nothing;
        }
        let mut placed = Placed::Nothing;
        self.transaction(|inventory| {
            placed = inventory.lay(&target, recipe, most, who.selected);
            true
        });
        placed
    }

    fn target(&self) -> Option<Target> {
        let grid = |index: usize, width| {
            let inputs: Vec<usize> = GRIDS[index].cells.clone().collect();
            Some(Target {
                emptied: inputs.clone(),
                inputs,
                width,
                cooking: false,
            })
        };
        if self.furnace.is_some() && self.slots.len() >= ALL + FURNACE_SLOTS {
            return Some(Target {
                inputs: vec![ALL + INPUT],
                emptied: vec![ALL + INPUT, ALL + RESULT],
                width: 1,
                cooking: true,
            });
        }
        match self.bench {
            Some(Bench::Table) => grid(TABLE, 3),
            None if !self.window_open() => grid(OWN, 2),
            _ => None,
        }
    }

    /// Whether every stack of the grid finds its way back to the storage (`testClearGrid`).
    fn clears(&self, inputs: &[usize], selected: usize) -> bool {
        let free = (0..MAIN_SLOTS)
            .filter(|&slot| self.slots[slot] == Slot::Empty)
            .count();
        // The stacks which will take a free slot, with what is added to them.
        let mut new: Vec<(Item, i32, i32)> = Vec::new();
        for &slot in inputs {
            let Slot::Stack(stack) = &self.slots[slot] else {
                continue;
            };
            let room = [selected, OFFHAND]
                .into_iter()
                .chain(0..MAIN_SLOTS)
                .filter_map(|slot| self.movable(slot))
                .any(|there| {
                    there.kind.stackable && there.count < there.kind.max && there.kind == stack.kind
                });
            if room {
                continue;
            }
            let item = stack.kind.item;
            let merged = new.iter().position(|&(other, count, max)| {
                other == item && count != max && count + stack.count <= max
            });
            match merged {
                Some(at) => new[at].1 += stack.count,
                None if new.len() < free => new.push((item, stack.count, stack.kind.max)),
                None => return false,
            }
        }
        true
    }

    fn lay(&mut self, target: &Target, recipe: &BookRecipe, most: bool, selected: usize) -> Placed {
        let stock = self.stock(target);
        let ingredients = recipe.ingredients;
        if pick(&stock, ingredients, 1).is_none() {
            self.empty_grid(target, selected);
            return Placed::Missing;
        }
        let biggest = biggest(&stock, ingredients);
        let there = self.makes(target, recipe);
        let lying = || {
            target
                .inputs
                .iter()
                .filter_map(|&slot| match &self.slots[slot] {
                    Slot::Stack(stack) => Some((stack.count, stack.kind.max)),
                    _ => None,
                })
        };
        // What lies there already is as much as can be made: it is left as it is.
        if there && lying().any(|(count, max)| biggest.min(max) < count + 1) {
            return Placed::Nothing;
        }
        let mut amount = if most {
            biggest
        } else if there {
            lying()
                .map(|(count, _)| count)
                .min()
                .map_or(1, |least| least + 1)
        } else {
            1
        };
        let Some(mut used) = pick(&stock, ingredients, amount) else {
            return Placed::Nothing;
        };
        let smallest = used
            .iter()
            .filter_map(|&item| Item::from_id(item))
            .map(|item| i32::from(item.defaults().max_stack_size))
            .min();
        if let Some(max) = smallest.filter(|&max| max < amount) {
            amount = max;
            let Some(again) = pick(&stock, ingredients, amount) else {
                return Placed::Nothing;
            };
            used = again;
        }
        self.empty_grid(target, selected);
        for (ingredient, &item) in used.iter().enumerate() {
            if let Some(cell) = target.cell(recipe, ingredient) {
                self.bring(cell, item, amount);
            }
        }
        Placed::Filled
    }

    /// How many of each item the storage and the grid hold, in the order first met
    /// (`fillStackedContents`): a grid and the storage only count what is fit for crafting, a
    /// furnace everything it holds.
    fn stock(&self, target: &Target) -> Vec<(u16, i32)> {
        let furnace = target.cooking.then_some(ALL..ALL + FURNACE_SLOTS);
        let grid = (!target.cooking).then(|| target.inputs.iter().copied());
        let inside = furnace.into_iter().flatten();
        let slots = (0..MAIN_SLOTS)
            .map(|slot| (slot, true))
            .chain(grid.into_iter().flatten().map(|slot| (slot, true)))
            .chain(inside.map(|slot| (slot, false)));
        let mut stock: Vec<(u16, i32)> = Vec::new();
        for (slot, only_plain) in slots {
            let Slot::Stack(stack) = &self.slots[slot] else {
                continue;
            };
            if only_plain && !stack.kind.plain {
                continue;
            }
            let (item, count) = (stack.kind.item.id(), stack.count.min(stack.kind.max));
            match stock.iter_mut().find(|entry| entry.0 == item) {
                Some(entry) => entry.1 = entry.1.saturating_add(count),
                None => stock.push((item, count)),
            }
        }
        stock
    }

    /// `recipeMatches`: whether what lies in the grid already makes this recipe.
    fn makes(&self, target: &Target, recipe: &BookRecipe) -> bool {
        if target.cooking {
            let taken = recipe.ingredients.first().copied().unwrap_or_default();
            return match &self.slots[ALL + INPUT] {
                Slot::Stack(stack) => taken.binary_search(&stack.kind.item.id()).is_ok(),
                _ => false,
            };
        }
        let (Some(&first), Some(&last)) = (target.inputs.first(), target.inputs.last()) else {
            return false;
        };
        crate::crafting::makes(recipe.name, target.width, &self.slots[first..=last])
    }

    /// `clearGrid`: what lies there goes back into the storage, or is thrown.
    fn empty_grid(&mut self, target: &Target, selected: usize) {
        for &slot in &target.emptied {
            let Some(mut stack) = self.movable(slot).cloned() else {
                continue;
            };
            self.slots[slot] = Slot::Empty;
            self.add(&mut stack, selected, false);
            if stack.count > 0 {
                self.thrown.push(stack);
            }
        }
    }

    /// `moveItemToGrid`: `amount` of `item` from the storage into `cell`, as far as there is.
    fn bring(&mut self, cell: usize, item: u16, mut amount: i32) {
        while amount > 0 {
            let lying = match &self.slots[cell] {
                Slot::Stack(stack) => Some((stack.kind.clone(), stack.count)),
                Slot::Empty => None,
                Slot::Unreadable(_) => return,
            };
            let fits = |stack: &&Stack| {
                stack.kind.plain
                    && stack.kind.item.id() == item
                    && lying.as_ref().is_none_or(|(kind, _)| *kind == stack.kind)
            };
            let found = (0..MAIN_SLOTS).find(|&slot| self.movable(slot).filter(fits).is_some());
            let Some(found) = found else {
                return;
            };
            let Some(from) = self.movable(found).cloned() else {
                return;
            };
            // A stack with a `max_stack_size` of its own takes no more than that: vanilla
            // goes by the item's, and then cannot read what it has written.
            let room = from.kind.max - lying.as_ref().map_or(0, |&(_, count)| count);
            let moved = from.count.min(amount).min(room);
            if moved <= 0 {
                return;
            }
            self.add_count(found, -moved);
            if lying.is_some() {
                self.add_count(cell, moved);
            } else {
                self.set(cell, Some(from.with_count(moved)));
            }
            amount -= moved;
        }
    }
}

impl Target {
    fn takes(&self, recipe: &BookRecipe) -> bool {
        let station = if self.cooking {
            Station::Cooking
        } else {
            Station::Crafting
        };
        let height = self.inputs.len() / self.width;
        let fits = match recipe.pattern {
            Some((width, tall, _)) => {
                usize::from(width) <= self.width && usize::from(tall) <= height
            }
            None => recipe.ingredients.len() <= self.inputs.len(),
        };
        recipe.station == station && fits
    }

    /// The slot which the ingredient of this place goes into (`PlaceRecipeHelper`): a pattern
    /// less than half as wide or as high as the grid is put in its middle.
    fn cell(&self, recipe: &BookRecipe, ingredient: usize) -> Option<usize> {
        let at = match recipe.pattern {
            None => ingredient,
            Some((width, tall, filled)) => {
                let (width, tall) = (usize::from(width), usize::from(tall));
                let bit = (0..width * tall)
                    .filter(|&bit| filled >> bit & 1 != 0)
                    .nth(ingredient)?;
                let height = self.inputs.len() / self.width;
                let margin = |size: usize, room: usize| {
                    if size * 2 < room {
                        (room - size) / 2
                    } else {
                        0
                    }
                };
                let x = margin(width, self.width) + bit % width;
                let y = margin(tall, height) + bit / width;
                y * self.width + x
            }
        };
        self.inputs.get(at).copied()
    }
}

/// `StackedContents.tryPick`: an item for each ingredient, such that each item picked has
/// `amount` for every ingredient it is picked for. `None` if there is no such choice.
fn pick(stock: &[(u16, i32)], ingredients: &[&[u16]], amount: i32) -> Option<Vec<u16>> {
    // How many ingredients each item of the stock can serve.
    let serves: Vec<usize> = stock
        .iter()
        .map(|&(_, count)| usize::try_from(count / amount.max(1)).unwrap_or(0))
        .collect();
    let mut chosen: Vec<Option<usize>> = vec![None; ingredients.len()];
    for ingredient in 0..ingredients.len() {
        let mut seen = vec![false; stock.len()];
        if !assign(
            stock,
            ingredients,
            &serves,
            &mut chosen,
            &mut seen,
            ingredient,
        ) {
            return None;
        }
    }
    chosen.into_iter().map(|at| Some(stock[at?].0)).collect()
}

/// An augmenting path from `ingredient`: it takes an item with some left, or one whose holder
/// can take another.
fn assign(
    stock: &[(u16, i32)],
    ingredients: &[&[u16]],
    serves: &[usize],
    chosen: &mut [Option<usize>],
    seen: &mut [bool],
    ingredient: usize,
) -> bool {
    for (at, &(item, _)) in stock.iter().enumerate() {
        if seen[at] || ingredients[ingredient].binary_search(&item).is_err() {
            continue;
        }
        seen[at] = true;
        let holders: Vec<usize> = (0..chosen.len())
            .filter(|&other| chosen[other] == Some(at))
            .collect();
        let free = holders.len() < serves[at];
        let moved = !free
            && holders
                .into_iter()
                .any(|other| assign(stock, ingredients, serves, chosen, seen, other));
        if free || moved {
            chosen[ingredient] = Some(at);
            return true;
        }
    }
    false
}

/// `tryPickAll`: the most of the recipe which the stock makes.
fn biggest(stock: &[(u16, i32)], ingredients: &[&[u16]]) -> i32 {
    let (mut least, mut most) = (0, stock.iter().map(|entry| entry.1).max().unwrap_or(0));
    while least < most {
        // Halves upwards, as `least` is known to be possible.
        let middle = least + (most - least + 1) / 2;
        if pick(stock, ingredients, middle).is_some() {
            least = middle;
        } else {
            most = middle - 1;
        }
    }
    least
}

#[cfg(test)]
mod tests;
