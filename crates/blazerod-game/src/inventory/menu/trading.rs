//! The window of a villager (`MerchantMenu`, `MerchantContainer`, `MerchantResultSlot`): two
//! slots for the price, the result, the storage and the hotbar. The result is what the trade
//! which the price pays for sells.

use super::crafting::{GRIDS, TRADE};
use super::stonecutter::Bench;
use super::{Inventory, MENU_SLOTS, Slot, Stack};
use crate::loot::{Cost, Offer};

/// Its slots: the two of the price, the result, then the storage and the hotbar.
pub(super) const RESULT: usize = 2;
pub(super) const STORAGE: usize = 3;
pub(super) const HOTBAR: usize = 30;
pub(super) const SLOTS: usize = 39;
const _: () = assert!(SLOTS < MENU_SLOTS);

/// What the menu remembers beside its slots. It is lost with the window.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Trading {
    pub(crate) offers: Vec<Offer>,
    /// The trade picked in the list: none for the first, as vanilla.
    hint: usize,
    /// The trade which the price pays for.
    active: Option<usize>,
    /// The trades made since the last [`Inventory::take_traded`].
    made: Vec<usize>,
    /// Whether the last look at the price found a result, since the last
    /// [`Inventory::take_offer_shown`].
    shown: Option<bool>,
}

impl Trading {
    pub(crate) fn new(offers: Vec<Offer>) -> Self {
        Self {
            offers,
            ..Self::default()
        }
    }

    /// `getRecipeFor`: the one picked alone, else the first which the two stacks pay.
    fn paid(&self, first: Option<&Stack>, second: Option<&Stack>) -> Option<usize> {
        let pays = |&place: &usize| self.offers[place].paid_by(first, second);
        if self.hint > 0 && self.hint < self.offers.len() {
            return Some(self.hint).filter(pays);
        }
        (0..self.offers.len()).find(pays)
    }
}

/// The slot of [`Inventory::slots`] shown by menu slot `menu`.
pub(super) fn index(menu: usize) -> Option<usize> {
    match menu {
        0..RESULT => Some(GRIDS[TRADE].cells.start + menu),
        RESULT => Some(GRIDS[TRADE].result),
        STORAGE..HOTBAR => Some(menu - STORAGE + 9),
        HOTBAR..SLOTS => Some(menu - HOTBAR),
        _ => None,
    }
}

impl Inventory {
    pub(super) fn trades(&self) -> bool {
        self.bench == Some(Bench::Trading)
    }

    fn price(&self, place: usize) -> Option<&Stack> {
        match &self.slots[GRIDS[TRADE].cells.start + place] {
            Slot::Stack(stack) => Some(stack),
            _ => None,
        }
    }

    /// `updateSellItem`: the price is taken in either order.
    pub(super) fn refresh_trade(&mut self) {
        let [first, second] = match self.price(0) {
            Some(first) => [Some(first), self.price(1)],
            None => [self.price(1), None],
        };
        let trading = &self.trading;
        let in_stock = |place: &usize| !trading.offers[*place].out_of_stock();
        let active = first.and_then(|_| {
            let found = trading.paid(first, second).filter(in_stock);
            found.or_else(|| trading.paid(second, first).filter(in_stock))
        });
        let mut result = active.map(|place| trading.offers[place].sell.clone());
        // With no price there is nothing to speak of.
        let shown = first.map(|_| active.is_some());
        self.trading.active = active;
        self.trading.shown = shown;
        if let Some(result) = &mut result
            && result.kind.max > 1
        {
            self.adopt(result);
        }
        self.set(GRIDS[TRADE].result, result);
    }

    /// `MerchantResultSlot.onTake`: the price is paid and the trade used once more.
    pub(super) fn trade(&mut self) {
        if let Some(place) = self.trading.active {
            let offer = &self.trading.offers[place];
            let (first, second) = (self.price(0), self.price(1));
            let order = if offer.paid_by(first, second) {
                Some([0, 1])
            } else {
                offer.paid_by(second, first).then_some([1, 0])
            };
            if let Some([paying, beside]) = order {
                let cost = offer.cost();
                let more = offer.buy_b.as_ref().map(|cost| cost.count);
                let cells = GRIDS[TRADE].cells.start;
                self.add_count(cells + paying, -cost);
                if let Some(more) = more {
                    self.add_count(cells + beside, -more);
                }
                self.trading.offers[place].uses += 1;
                self.trading.made.push(place);
            }
        }
        self.refresh_trade();
    }

    /// The villager offers something else now (`updateSellItem` after `updateTrades`).
    pub(crate) fn offers_changed(&mut self, offers: Vec<Offer>) {
        self.trading.offers = offers;
        self.refresh_trade();
        // The trade which made it so has silenced the villager.
        self.trading.shown = None;
    }

    /// The trades made since the last call, by their place in the list.
    pub(crate) fn take_traded(&mut self) -> Vec<usize> {
        std::mem::take(&mut self.trading.made)
    }

    /// Whether the price was looked at since the last call, and then whether there is a result.
    pub(crate) fn take_offer_shown(&mut self) -> Option<bool> {
        self.trading.shown.take()
    }

    /// Whether something is paid into the window.
    fn paying(&self) -> bool {
        self.price(0).is_some() || self.price(1).is_some()
    }

    /// `handleSelectTrade`: the trade `picked` is the one looked for, and its price is brought
    /// from the storage (`tryMoveItems`).
    pub(crate) fn select_trade(&mut self, picked: i32) {
        if !self.trades() {
            return;
        }
        self.trading.hint = usize::try_from(picked).unwrap_or(0);
        self.transaction(|inventory| {
            inventory.refresh_trade();
            let picked = usize::try_from(picked).ok();
            let offer = picked.and_then(|place| inventory.trading.offers.get(place));
            if let Some(offer) = offer {
                let costs = [Some(offer.buy.clone()), offer.buy_b.clone()];
                inventory.bring_price(costs);
            }
            true
        });
    }

    /// The price of the window goes back to the storage, then `costs` come from it. Nothing
    /// comes if something cannot go back.
    fn bring_price(&mut self, costs: [Option<Cost>; 2]) {
        let cells = GRIDS[TRADE].cells.start;
        for place in 0..2 {
            let Some(mut stack) = self.price(place).cloned() else {
                continue;
            };
            let count = stack.count;
            self.move_to(&mut stack, STORAGE..SLOTS, true);
            if stack.count == count {
                return;
            }
            self.set(cells + place, (stack.count > 0).then_some(stack));
        }
        if self.paying() {
            return;
        }
        for (place, cost) in costs.into_iter().enumerate() {
            if let Some(cost) = cost {
                self.fill_price(cells + place, &cost);
            }
        }
        self.refresh_trade();
    }

    /// `moveFromInventoryToPaymentSlot`: stacks which the price takes, alike, until full.
    fn fill_price(&mut self, into: usize, cost: &Cost) {
        for menu in STORAGE..SLOTS {
            let Some(from) = index(menu) else {
                continue;
            };
            let Some(there) = self.movable(from).filter(|there| cost.takes(there)) else {
                continue;
            };
            let there = there.clone();
            let held = match &self.slots[into] {
                Slot::Stack(held) if held.kind == there.kind => held.count,
                Slot::Empty => 0,
                _ => continue,
            };
            let moved = (there.kind.max - held).min(there.count);
            self.add_count(from, -moved);
            self.set(into, Some(there.with_count(held + moved)));
            if held + moved >= there.kind.max {
                break;
            }
        }
    }
}
