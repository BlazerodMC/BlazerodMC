//! The window of a stonecutter (`StonecutterMenu`): the input, the result, the storage and the
//! hotbar. A button chooses one of the recipes of the input, and the result follows.

use blazerod_data::Item;
use blazerod_data::recipes::{STONECUTTING, StonecuttingRecipe};
use blazerod_protocol::List;
use blazerod_protocol::play::clientbound::StonecutterRecipe;
use blazerod_protocol::play::item::ItemStack;

use super::anvil::Anvil;
use super::crafting::{CUTTER, GRIDS};
use super::enchanting::Offers;
use super::loom::Loom;
use super::{Inventory, MENU_SLOTS, Slot};
use crate::crafting::stack;

/// Its slots: the input, the result, then the storage and the hotbar.
pub(super) const INPUT: usize = 0;
pub(super) const RESULT: usize = 1;
pub(super) const STORAGE: usize = 2;
pub(super) const HOTBAR: usize = 29;
pub(super) const SLOTS: usize = 38;
const _: () = assert!(SLOTS < MENU_SLOTS);

/// What the menu remembers beside its slots. It is lost with the window.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(crate) struct Cutter {
    /// The item of the input: only another item loses the choice.
    input: Option<Item>,
    /// The button pressed, a place among the recipes of the input.
    selected: Option<usize>,
    /// A result has been taken since the last [`Inventory::take_cut`].
    taken: bool,
}

/// A window of a block which works on stacks and keeps none of them once closed.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Bench {
    Table,
    Stonecutter(Cutter),
    /// The results taken since the last [`Inventory::take_smithed`].
    Smithing {
        taken: u8,
    },
    Loom(Loom),
    /// What the enchantments of the result taken since the last [`Inventory::take_ground`]
    /// were worth.
    Grindstone {
        taken: Option<i32>,
    },
    Anvil(Anvil),
    Enchanting(Offers),
    /// What it knows is in [`Inventory::charts`].
    Cartography,
    /// What it knows is in [`Inventory::trading`].
    Trading,
}

impl Bench {
    pub(crate) fn stonecutter() -> Self {
        Self::Stonecutter(Cutter::default())
    }

    pub(crate) fn loom() -> Self {
        Self::Loom(Loom::default())
    }

    /// Its place in [`GRIDS`].
    pub(super) fn grid(self) -> usize {
        match self {
            Self::Table => super::crafting::TABLE,
            Self::Stonecutter(_) => CUTTER,
            Self::Smithing { .. } => super::crafting::SMITHY,
            Self::Loom(_) => super::crafting::LOOM,
            Self::Grindstone { .. } => super::crafting::GRIND,
            Self::Anvil(_) => super::crafting::ANVIL,
            Self::Enchanting(_) => super::crafting::ENCHANT,
            Self::Cartography => super::crafting::CARTOGRAPHY,
            Self::Trading => super::crafting::TRADE,
        }
    }
}

/// The slot of [`Inventory::slots`] shown by menu slot `menu`.
pub(super) fn index(menu: usize) -> Option<usize> {
    match menu {
        INPUT => Some(GRIDS[CUTTER].cells.start),
        RESULT => Some(GRIDS[CUTTER].result),
        STORAGE..HOTBAR => Some(menu - STORAGE + 9),
        HOTBAR..SLOTS => Some(menu - HOTBAR),
        _ => None,
    }
}

/// The recipes of `item`, in the order of the buttons.
fn recipes(item: Item) -> impl Iterator<Item = &'static StonecuttingRecipe> {
    let takes = move |recipe: &&StonecuttingRecipe| recipe.ingredient.binary_search(&item).is_ok();
    STONECUTTING.iter().filter(takes)
}

pub(super) fn accepts(item: Item) -> bool {
    recipes(item).next().is_some()
}

/// Every recipe, as the client gets them on entry.
pub(crate) fn recipes_sent() -> List<StonecutterRecipe> {
    let sent = STONECUTTING.iter().map(|recipe| StonecutterRecipe {
        ingredient: recipe.ingredient.to_vec(),
        result: ItemStack::new(recipe.result, recipe.count.into()),
    });
    List(sent.collect())
}

impl Inventory {
    fn cutter(&mut self) -> Option<&mut Cutter> {
        match &mut self.bench {
            Some(Bench::Stonecutter(cutter)) => Some(cutter),
            _ => None,
        }
    }

    fn input_item(&self) -> Option<Item> {
        match &self.slots[GRIDS[CUTTER].cells.start] {
            Slot::Stack(stack) => Some(stack.kind.item),
            _ => None,
        }
    }

    /// `slotsChanged`, `setupRecipeList` and `setupResultSlot`.
    pub(super) fn refresh_cut(&mut self) {
        let input = self.input_item();
        let recipe = self.cutter().and_then(|cutter| {
            if cutter.input != input {
                cutter.input = input;
                cutter.selected = None;
            }
            recipes(cutter.input?).nth(cutter.selected?)
        });
        let mut result = recipe.map(|recipe| stack(recipe.result, recipe.count.into(), None));
        if let Some(result) = &mut result
            && result.kind.max > 1
        {
            self.adopt(result);
        }
        self.set(GRIDS[CUTTER].result, result);
    }

    /// `onTake` of the result: one item of the input is used up.
    pub(super) fn cut(&mut self) {
        self.add_count(GRIDS[CUTTER].cells.start, -1);
        if let Some(cutter) = self.cutter() {
            cutter.taken = true;
        }
        self.refresh_cut();
    }

    /// `clickMenuButton`: the button names a recipe of the input. True if the choice changed; any
    /// other number changes nothing.
    pub(crate) fn press_button(&mut self, button: i32) -> bool {
        if let Some(Bench::Loom(_)) = self.bench {
            return self.press_pattern(button);
        }
        if let Some(Bench::Enchanting(_)) = self.bench {
            return self.press_offer(button);
        }
        let Some(cutter) = self.cutter() else {
            return false;
        };
        let chosen = usize::try_from(button).ok().filter(|&place| {
            cutter
                .input
                .is_some_and(|item| recipes(item).nth(place).is_some())
        });
        if chosen.is_none() || chosen == cutter.selected {
            return false;
        }
        cutter.selected = chosen;
        self.refresh_cut();
        true
    }

    /// The data slot of the open menu: the button pressed, -1 for none, or whether the smithing
    /// table has no recipe for its inputs; the price of an anvil.
    /// `None` without such a window.
    pub(crate) fn data_slot(&self) -> Option<i16> {
        match self.bench? {
            Bench::Stonecutter(cutter) => Some(cutter.selected.map_or(-1, |place| place as i16)),
            Bench::Smithing { .. } => Some(self.smithing_error().into()),
            Bench::Loom(loom) => Some(Self::chosen_pattern(loom)),
            Bench::Anvil(anvil) => Some(Self::forging_cost(anvil)),
            Bench::Table
            | Bench::Grindstone { .. }
            | Bench::Enchanting(_)
            | Bench::Cartography
            | Bench::Trading => None,
        }
    }

    /// Whether a result was taken since the last call.
    pub(crate) fn take_cut(&mut self) -> bool {
        self.cutter()
            .is_some_and(|cutter| std::mem::take(&mut cutter.taken))
    }
}
