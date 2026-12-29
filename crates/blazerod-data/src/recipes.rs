//! The crafting table recipes of the vanilla datapack (`crafting_shaped`, `crafting_shapeless` and
//! `crafting_transmute`), tags resolved, in the order vanilla tries them. Also the four kinds of
//! cooking recipes, where no item is the ingredient of two, and the values of the fuels.

use crate::Item;

/// The accepted items, sorted by ID.
pub type Ingredient = &'static [Item];

#[derive(Debug)]
pub enum Pattern {
    /// The slots row by row, with no empty row or column at the edge.
    Shaped {
        width: u8,
        height: u8,
        cells: &'static [Option<Ingredient>],
    },
    Shapeless(&'static [Ingredient]),
    /// An `input` stack, which passes its components to the result, and `min` to `max` times
    /// `material`.
    Transmute {
        input: Ingredient,
        material: Ingredient,
        min: u8,
        max: u8,
        add_material_count: bool,
    },
}

#[derive(Clone, Copy, Debug)]
pub struct Output {
    /// `None`: the item of a transmutation's input.
    pub item: Option<Item>,
    pub count: u8,
}

#[derive(Debug)]
pub struct CraftingRecipe {
    pub name: &'static str,
    pub pattern: Pattern,
    /// `None`: the result has components that we cannot write. The recipe still matches, without
    /// giving anything.
    pub output: Option<Output>,
}

/// A recipe of `AbstractCookingRecipe`: one item of `ingredient` gives one `result`.
#[derive(Debug)]
pub struct CookingRecipe {
    pub name: &'static str,
    pub ingredient: Ingredient,
    pub result: Item,
    pub experience: f32,
    /// `cookingtime`, in ticks.
    pub time: i32,
}

/// A recipe of the stonecutter (`StonecutterRecipe`): one item of `ingredient` gives `count` times
/// `result`. [`STONECUTTING`] is in the order of the buttons.
#[derive(Debug)]
pub struct StonecuttingRecipe {
    pub name: &'static str,
    pub ingredient: Ingredient,
    pub result: Item,
    pub count: u8,
}

/// A recipe of the smithing table (`SmithingRecipe`), in [`SMITHING`] in vanilla's order.
#[derive(Debug)]
pub struct SmithingRecipe {
    pub name: &'static str,
    pub template: Ingredient,
    pub base: Ingredient,
    pub addition: Ingredient,
    pub output: SmithingOutput,
}

#[derive(Debug, Clone, Copy)]
pub enum SmithingOutput {
    /// `SmithingTransformRecipe`: `count` of `item`, with the components of the base.
    Transform { item: Item, count: u8 },
    /// `SmithingTrimRecipe`: the base trimmed with this entry of the `trim_pattern` registry and
    /// the material of the addition.
    Trim { pattern: &'static str },
}

/// The ticks of the `burn_time` provider `name` in a furnace, or with `fast_cooking` in a blast
/// furnace or a smoker. `None`: not one of the fuel providers.
#[must_use]
pub fn burn_time(name: &str, fast_cooking: bool) -> Option<i32> {
    let (_, values) = BURN_TIMES.iter().find(|(known, _)| *known == name)?;
    Some(values[usize::from(fast_cooking)])
}

/// The same for a `speed_multiplier` provider.
#[must_use]
pub fn speed_multiplier(name: &str, fast_cooking: bool) -> Option<f32> {
    let (_, values) = SPEED_MULTIPLIERS.iter().find(|(known, _)| *known == name)?;
    Some(values[usize::from(fast_cooking)])
}

/// The item that `item` leaves in its slot after a craft (`Item.getCraftingRemainder`).
#[must_use]
pub fn crafting_remainder(item: Item) -> Option<Item> {
    let found = REMAINDERS.binary_search_by_key(&item, |&(from, _)| from);
    found.ok().map(|index| REMAINDERS[index].1)
}

include!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../data/generated/run cargo xtask vanilla/recipes.rs"
));
