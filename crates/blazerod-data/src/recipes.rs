//! The crafting table recipes of the vanilla datapack (`crafting_shaped`, `crafting_shapeless`,
//! `crafting_transmute`, `crafting_imbue` and the special ones), tags resolved, in the order
//! vanilla tries them. Also the four kinds of
//! cooking recipes, where no item is the ingredient of two, and the values of the fuels.

use crate::{Item, Potion};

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
    /// A `source` with a `material` on each of the eight cells around it: the potion of the
    /// source passes to the result.
    Imbue {
        source: Ingredient,
        material: Ingredient,
    },
    /// An `input` stack, which passes its components to the result, and `min` to `max` times
    /// `material`.
    Transmute {
        input: Ingredient,
        material: Ingredient,
        min: u8,
        max: u8,
        add_material_count: bool,
    },
    /// Two worn items of one kind become one (`RepairItemRecipe`).
    Repair,
    /// A `target` takes the colour of the `dye`s beside it.
    Dye {
        target: Ingredient,
        dye: Ingredient,
    },
    /// A written `source` is copied on each `material`, and stays.
    CloneBook {
        source: Ingredient,
        material: Ingredient,
    },
    /// A patterned `banner` is copied on a blank one, and stays.
    CopyBanner {
        banner: Ingredient,
    },
    /// The patterns of a `banner` move to a blank `target`, the shield.
    DecorateShield {
        banner: Ingredient,
        target: Ingredient,
    },
    /// The back, left, right and front of a pot, as a diamond.
    Pot([Ingredient; 4]),
    /// A `map` in a ring of `material` is drawn at a wider scale.
    ExtendMap {
        map: Ingredient,
        material: Ingredient,
    },
    /// A `shell`, one to three `fuel` for the flight, and `star`s for the blasts.
    Rocket {
        shell: Ingredient,
        fuel: Ingredient,
        star: Ingredient,
    },
    /// One `fuel` and `dye`s, with at most a trail, a twinkle and a shape: the large ball, the
    /// star, the creeper and the burst, in this order.
    Star {
        dye: Ingredient,
        fuel: Ingredient,
        trail: Ingredient,
        twinkle: Ingredient,
        shapes: [Ingredient; 4],
    },
    /// A star, the `target`, takes the `dye`s as the colours it fades to.
    StarFade {
        dye: Ingredient,
        target: Ingredient,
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

/// Where a recipe of the book can be placed (`handlePlacement`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Station {
    /// A crafting grid.
    Crafting,
    /// A furnace of any kind.
    Cooking,
    /// The stonecutter and the smithing table have no book.
    Other,
}

/// A recipe which the recipe book can hold: every one which is not special
/// (`Recipe.isSpecial`). [`BOOK`] is sorted by name.
#[derive(Debug)]
pub struct BookRecipe {
    pub name: &'static str,
    /// `showNotification`: a toast when it is unlocked.
    pub notification: bool,
    /// The ID (`RecipeDisplayId`) of the first of [`Self::displays`].
    pub first_display: u16,
    /// What the client is told of each way the book shows it: a `RecipeDisplayEntry` without
    /// its ID.
    pub displays: &'static [&'static [u8]],
    /// The length of each display alone at the start of its bytes: what a ghost recipe shows.
    pub shown: &'static [u16],
    pub station: Station,
    /// The width, the height and the filled cells (a bit each, row by row) of a shaped recipe,
    /// whose ingredients take these cells in order. Without, they take the grid's cells in order.
    pub pattern: Option<(u8, u8, u16)>,
    /// `PlacementInfo.ingredients`: the items which each takes, sorted.
    pub ingredients: &'static [&'static [u16]],
}

/// The advancement which rewards `recipe`, if one does ([`ADVANCEMENTS`]).
#[must_use]
pub fn advancement(recipe: u16) -> Option<&'static str> {
    let found = ADVANCEMENTS.binary_search_by_key(&recipe, |row| row.0);
    found.ok().map(|at| ADVANCEMENTS[at].1)
}

/// The index in [`BOOK`] of the recipe of this name.
#[must_use]
pub fn book_index(name: &str) -> Option<u16> {
    let found = BOOK.binary_search_by_key(&name, |recipe| recipe.name);
    found.ok().and_then(|index| u16::try_from(index).ok())
}

/// The index in [`BOOK`] of the recipe which the display `id` shows.
#[must_use]
pub fn displayed(id: i32) -> Option<u16> {
    let after = BOOK.partition_point(|recipe| i32::from(recipe.first_display) <= id);
    let index = after.checked_sub(1)?;
    let recipe = &BOOK[index];
    let past = id - i32::from(recipe.first_display);
    let known = usize::try_from(past).is_ok_and(|past| past < recipe.displays.len());
    known.then(|| u16::try_from(index).ok()).flatten()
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

/// A recipe of the brewing stand (`BrewingRecipe`): `reagent` turns an `input` which holds
/// `potion` into an `output` which holds `result`. [`BREWING`] is sorted by what matches.
#[derive(Debug)]
pub struct BrewingRecipe {
    pub reagent: Item,
    pub input: Item,
    pub potion: Potion,
    pub output: Item,
    pub result: Potion,
}

/// The recipe of these three things.
#[must_use]
pub fn brewing(input: Item, potion: Potion, reagent: Item) -> Option<&'static BrewingRecipe> {
    let wanted = (reagent, input, potion);
    let found = BREWING.binary_search_by_key(&wanted, |r| (r.reagent, r.input, r.potion));
    found.ok().map(|index| &BREWING[index])
}

/// Whether `item` is the reagent of a recipe (the property set `brewing_reagents`).
#[must_use]
pub fn is_brewing_reagent(item: Item) -> bool {
    BREWING.binary_search_by_key(&item, |r| r.reagent).is_ok()
}

/// Whether `item` goes where the bottles are (`PotionIngredient.isPotionInput`): the input of a
/// recipe, or in the tag `brewing_potion_inputs`.
#[must_use]
pub fn is_brewing_input(item: Item) -> bool {
    BREWING_INPUTS.binary_search(&item).is_ok()
}

/// The brews that the `uses` provider `name` gives. `None`: not one of the fuel providers.
#[must_use]
pub fn brew_uses(name: &str) -> Option<i32> {
    BREWING_USES
        .iter()
        .find(|(known, _)| *known == name)
        .map(|&(_, uses)| uses)
}

/// The same for a `speed_multiplier` provider.
#[must_use]
pub fn brew_speed(name: &str) -> Option<f32> {
    BREWING_SPEEDS
        .iter()
        .find(|(known, _)| *known == name)
        .map(|&(_, speed)| speed)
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
