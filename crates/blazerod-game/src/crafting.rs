//! The recipe a crafting grid makes, its result and what it leaves behind (`CraftingInput`,
//! `RecipeMap.getRecipesFor`, `CraftingRecipe.getRemainingItems`).
//!
//! The first matching recipe wins. The three recipes of fireworks never match. Nothing is consumed
//! here.

use blazerod_data::Item;
use blazerod_data::recipes::{
    CRAFTING, CraftingRecipe, Ingredient, Output, Pattern, crafting_remainder,
};
use blazerod_nbt::{Compound, Tag};

use crate::inventory::{MapFacts, Slot, Stack};

mod special;

use special::Change;
pub(crate) use special::dye_of;

/// The component which an imbued item takes from its source.
const POTION: &str = "potion_contents";
/// Side length and number of slots of the largest grid.
const SIDE: usize = 3;
const CELLS: usize = SIDE * SIDE;

/// A recognized recipe. Looking it up copies no NBT: stacks are only built by [`Craft::result`] and
/// [`Craft::remainders`], on display or when taken. Copying a heavy input costs milliseconds: do
/// not redo it for an unchanged grid.
#[derive(Debug)]
pub struct Craft<'a> {
    pub recipe: &'static str,
    made: Made<'a>,
    cells: [Option<&'a Stack>; CELLS],
}

/// What a recipe gives, without building it yet.
#[derive(Debug)]
struct Made<'a> {
    item: Item,
    count: i32,
    /// The input of a transmutation, whose components pass to the result.
    source: Option<&'a Stack>,
    /// Only the potion of `source` passes (`ImbueRecipe.assemble`), not all its components.
    potion_only: bool,
    /// What a special recipe changes in what it copies.
    change: Change<'a>,
    /// The input which stays in the grid: the book or the banner which was copied.
    keeps: Option<&'a Stack>,
}

impl Craft<'_> {
    /// The input whose components [`Self::result`] copies onto another item, and that item: the
    /// one result which is costly to build.
    pub(crate) fn transmuted(&self) -> Option<(&Stack, Item, i32)> {
        let source = self.made.source?;
        let copied = matches!(self.made.change, Change::None);
        (copied && source.kind.item != self.made.item).then_some((
            source,
            self.made.item,
            self.made.count,
        ))
    }

    /// What [`Self::result`] copies to change it, in [`Kind::weight`]: a special recipe builds
    /// its result each time.
    ///
    /// [`Kind::weight`]: crate::inventory::Kind
    pub(crate) fn weight(&self) -> usize {
        self.made.weight()
    }

    /// A new stack, like the remainders: [`Inventory::adopt`] before putting it away.
    ///
    /// [`Inventory::adopt`]: crate::inventory::Inventory::adopt
    #[must_use]
    pub fn result(&self) -> Stack {
        let Made {
            item,
            count,
            source,
            potion_only,
            ..
        } = self.made;
        if !matches!(self.made.change, Change::None) {
            return self.made.changed();
        }
        match source {
            // The same item: the input's stack, with a count, without copying anything.
            Some(source) if source.kind.item == item => Stack {
                count,
                kind: source.kind.clone(),
            },
            _ => {
                let components = source.and_then(|source| source.kind.raw.get("components"));
                let potion = source.filter(|_| potion_only).map(|source| {
                    let mut kept = Compound::new();
                    if let Some(Some(contents)) = source.patch(POTION) {
                        let key = format!("minecraft:{POTION}");
                        kept.insert(key.as_str(), contents.clone());
                    }
                    Tag::Compound(kept)
                });
                let components = potion.as_ref().or(components);
                let made = stack(item, count, components);
                if let Some(source) = source {
                    made.kind.charge_as(&source.kind);
                }
                made
            }
        }
    }

    /// What each grid slot leaves behind when the result is taken, in place of the consumed item.
    /// Equal remainders share their [`Stack::kind`].
    #[must_use]
    pub fn remainders(&self) -> [Option<Stack>; CELLS] {
        let mut left: [Option<Stack>; CELLS] = Default::default();
        for (place, cell) in self.cells.iter().enumerate() {
            if let (Some(cell), Some(kept)) = (cell, self.made.keeps)
                && std::ptr::eq(*cell, kept)
            {
                left[place] = Some(kept.with_count(1));
            }
            let Some(item) = cell.and_then(|stack| crafting_remainder(stack.kind.item)) else {
                continue;
            };
            let same = left.iter().flatten().find(|made| made.kind.item == item);
            left[place] = Some(same.cloned().unwrap_or_else(|| stack(item, 1, None)));
        }
        left
    }
}

/// The occupied slots, and the rectangle that contains them.
struct Grid<'a> {
    cells: [Option<&'a Stack>; CELLS],
    width: usize,
    left: usize,
    top: usize,
    /// Dimensions of the rectangle.
    size: (usize, usize),
    count: usize,
    /// The scales of the maps which are known.
    maps: &'a [MapFacts],
}

impl<'a> Grid<'a> {
    /// `None` if the grid is empty, has an unreadable slot or is not from 1 × 1 to 3 × 3.
    fn new(width: usize, slots: &'a [Slot], maps: &'a [MapFacts]) -> Option<Self> {
        if !(1..=SIDE).contains(&width)
            || slots.len() > width * SIDE
            || !slots.len().is_multiple_of(width)
        {
            return None;
        }
        let mut cells = [None; CELLS];
        let (mut left, mut right, mut top, mut bottom, mut count) = (width, 0, CELLS, 0, 0);
        for (index, slot) in slots.iter().enumerate() {
            match slot {
                Slot::Empty => {}
                Slot::Unreadable(_) => return None,
                Slot::Stack(stack) => {
                    cells[index] = Some(stack);
                    let (x, y) = (index % width, index / width);
                    (left, right) = (left.min(x), right.max(x));
                    (top, bottom) = (top.min(y), bottom.max(y));
                    count += 1;
                }
            }
        }
        (count > 0).then(|| Self {
            cells,
            width,
            left,
            top,
            size: (right - left + 1, bottom - top + 1),
            count,
            maps,
        })
    }

    fn stacks(&self) -> impl Iterator<Item = &'a Stack> {
        self.cells.into_iter().flatten()
    }

    /// The pattern placed on the rectangle, as is or mirrored from left to right.
    fn shaped(&self, cells: &[Option<Ingredient>], mirrored: bool) -> bool {
        let (width, height) = self.size;
        (0..height).all(|y| {
            (0..width).all(|x| {
                let column = if mirrored { width - 1 - x } else { x };
                let stack = self.cells[(self.top + y) * self.width + self.left + x];
                match (cells[y * width + column], stack) {
                    (Some(wanted), Some(stack)) => accepts(wanted, stack.kind.item),
                    (wanted, stack) => wanted.is_none() && stack.is_none(),
                }
            })
        })
    }

    /// A different stack for each ingredient, by augmenting paths: at most 9 × 9 × 9 tries,
    /// whatever the overlaps.
    fn shapeless(&self, ingredients: &[Ingredient]) -> bool {
        let mut fits = [0_u16; CELLS];
        for (mask, ingredient) in fits.iter_mut().zip(ingredients) {
            for (place, stack) in self.stacks().enumerate() {
                *mask |= u16::from(accepts(ingredient, stack.kind.item)) << place;
            }
            if *mask == 0 {
                return false;
            }
        }
        let mut owner = [None; CELLS];
        (0..ingredients.len()).all(|ingredient| assign(ingredient, &fits, &mut owner, &mut 0))
    }
}

fn accepts(ingredient: Ingredient, item: Item) -> bool {
    ingredient.binary_search(&item).is_ok()
}

/// Gives a stack to `ingredient`, moving those that already have one if needed.
fn assign(
    ingredient: usize,
    fits: &[u16; CELLS],
    owner: &mut [Option<usize>; CELLS],
    seen: &mut u16,
) -> bool {
    for place in 0..CELLS {
        let bit = 1 << place;
        if fits[ingredient] & bit == 0 || *seen & bit != 0 {
            continue;
        }
        *seen |= bit;
        if owner[place].is_none_or(|other| assign(other, fits, owner, seen)) {
            owner[place] = Some(ingredient);
            return true;
        }
    }
    false
}

/// What a matching recipe gives: a result, or nothing.
type Outcome<'a> = Option<Made<'a>>;

/// `None` if the recipe does not match.
fn matches<'a>(recipe: &CraftingRecipe, grid: &Grid<'a>) -> Option<Outcome<'a>> {
    let plain = |output: Option<Output>| {
        let output = output?;
        Some(Made {
            item: output.item?,
            count: i32::from(output.count),
            source: None,
            potion_only: false,
            change: Change::None,
            keeps: None,
        })
    };
    match recipe.pattern {
        Pattern::Shaped {
            width,
            height,
            cells,
        } => (grid.size == (width.into(), height.into())
            && (grid.shaped(cells, false) || grid.shaped(cells, true)))
        .then(|| plain(recipe.output)),
        Pattern::Shapeless(ingredients) => (grid.count == ingredients.len()
            && grid.shapeless(ingredients))
        .then(|| plain(recipe.output)),
        Pattern::Imbue { source, material } => {
            // The nine cells are full, so the grid is three wide and its middle is the fifth.
            let surrounded = || {
                let cells = grid.cells.iter().enumerate();
                cells
                    .filter_map(|(at, stack)| Some((at, (*stack)?)))
                    .all(|(at, stack)| {
                        let wanted = if at == CELLS / 2 { source } else { material };
                        accepts(wanted, stack.kind.item)
                    })
            };
            if grid.size != (SIDE, SIDE) || grid.count != CELLS || !surrounded() {
                return None;
            }
            let Some(output) = recipe.output else {
                return Some(None);
            };
            Some(output.item.map(|item| Made {
                item,
                count: i32::from(output.count),
                source: grid.cells[CELLS / 2],
                potion_only: true,
                change: Change::None,
                keeps: None,
            }))
        }
        Pattern::Transmute {
            input,
            material,
            min,
            max,
            add_material_count,
        } => {
            let mut source = None;
            let mut materials = 0;
            for stack in grid.stacks() {
                if accepts(input, stack.kind.item) {
                    if source.replace(stack).is_some() {
                        return None;
                    }
                } else if accepts(material, stack.kind.item) {
                    materials += 1;
                } else {
                    return None;
                }
            }
            let source = source?;
            if !(min..=max).contains(&materials) {
                return None;
            }
            let Some(output) = recipe.output else {
                return Some(None);
            };
            transmute(source, output, add_material_count.then_some(materials))
        }
        _ => special::matches(recipe, grid).map(Some),
    }
}

/// `TransmuteRecipe.assemble`: the input's components on the result item. A transmutation that
/// would give back the input unchanged does not match.
fn transmute(source: &Stack, output: Output, materials: Option<u8>) -> Option<Outcome<'_>> {
    let item = output.item.unwrap_or(source.kind.item);
    let count = i32::from(output.count) + i32::from(materials.unwrap_or(0));
    if count == 1 && item == source.kind.item {
        return None;
    }
    // Beyond the stack size, vanilla creates nothing. World generation guarantees that with more
    // than one copy the item is that of the input.
    Some((count == 1 || count <= source.kind.max).then_some(Made {
        item,
        count,
        source: Some(source),
        potion_only: false,
        change: Change::None,
        keeps: None,
    }))
}

/// A new stack, as read from a player file.
pub(crate) fn stack(item: Item, count: i32, components: Option<&Tag>) -> Stack {
    let mut raw = Compound::new();
    raw.insert("id", Tag::String(item.name().into()));
    // Empty, it would make the stack different from one that has none.
    if let Some(Tag::Compound(patch)) = components
        && !patch.is_empty()
    {
        raw.insert("components", Tag::Compound(patch.clone()));
    }
    Stack::new(item, count, raw)
}

/// Whether the grid makes the recipe `name`, whatever an earlier one would.
#[must_use]
pub(crate) fn makes(name: &str, width: usize, slots: &[Slot]) -> bool {
    let Some(grid) = Grid::new(width, slots, &[]) else {
        return false;
    };
    let recipe = CRAFTING.iter().find(|recipe| recipe.name == name);
    recipe.is_some_and(|recipe| matches(recipe, &grid).is_some())
}

/// The recipe of the `slots` grid, laid out row by row over `width` columns. `None` if nothing
/// matches or if the matching recipe gives nothing.
#[must_use]
pub fn craft(width: usize, slots: &[Slot]) -> Option<Craft<'_>> {
    craft_with(width, slots, &[])
}

/// [`craft`] where the `maps` are known: only a known map is extended.
pub(crate) fn craft_with<'a>(
    width: usize,
    slots: &'a [Slot],
    maps: &'a [MapFacts],
) -> Option<Craft<'a>> {
    let grid = Grid::new(width, slots, maps)?;
    let (recipe, outcome) = CRAFTING
        .iter()
        .find_map(|recipe| Some((recipe.name, matches(recipe, &grid)?)))?;
    Some(Craft {
        recipe,
        made: outcome?,
        cells: grid.cells,
    })
}

#[cfg(test)]
mod tests;
