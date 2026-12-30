//! The window of a cartography table (`CartographyTableMenu`): a map, what is done to it, the
//! result, the storage and the hotbar. With paper the map covers twice as much on each side,
//! with an empty map it is copied, with a glass pane it is locked.
//!
//! The result is shown with the id of the map it comes from and what is to be done; the new map
//! gets its id when it is taken. The game tells the inventory, before each click, what is known
//! of the maps, and makes afterwards those which were taken ([`Inventory::take_charted`]).

use blazerod_data::Item;
use blazerod_nbt::Tag;

use super::crafting::{CARTOGRAPHY, GRIDS};
use super::{Bench, Inventory, MENU_SLOTS, Slot, Stack};
use crate::game::is_map;
use crate::inventory::item_tagged;
use crate::map::MAX_SCALE;

/// Its slots: the map, what is added to it, the result, then the storage and the hotbar.
pub(super) const MAP: usize = 0;
pub(super) const ADDITION: usize = 1;
pub(super) const RESULT: usize = 2;
pub(super) const STORAGE: usize = 3;
pub(super) const HOTBAR: usize = 30;
pub(super) const SLOTS: usize = 39;
const _: () = assert!(SLOTS < MENU_SLOTS);

/// The component of a result which is still to be drawn up (`MapPostProcessing`).
pub(crate) const PENDING: &str = "map_post_processing";

/// What is done to the map of a result when it is taken, by the number of `MapPostProcessing`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Post {
    Lock = 0,
    Scale = 1,
}

/// What the preview depends on, of one map.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct MapFacts {
    pub id: i32,
    pub scale: u8,
    pub locked: bool,
}

/// What the open table knows and has done.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Charts {
    /// The maps the player has on them, as far as they are known.
    pub maps: Vec<MapFacts>,
    /// The id of the next new map.
    pub free: i32,
    /// The maps given out since the last [`Inventory::take_charted`]: the one each comes from and
    /// what was done to it, in the order of the ids from `free`.
    made: Vec<(i32, Post)>,
    /// A result has been taken since then.
    taken: bool,
    /// This click drew up a result which found no room: it stays where it is, drawn.
    pub(super) left: bool,
}

/// The slot of [`Inventory::slots`] shown by menu slot `menu`.
pub(super) fn index(menu: usize) -> Option<usize> {
    match menu {
        MAP | ADDITION => Some(GRIDS[CARTOGRAPHY].cells.start + menu),
        RESULT => Some(GRIDS[CARTOGRAPHY].result),
        STORAGE..HOTBAR => Some(menu - STORAGE + 9),
        HOTBAR..SLOTS => Some(menu - HOTBAR),
        _ => None,
    }
}

/// What the second input takes.
pub(super) fn is_addition(item: Item) -> bool {
    [Item::PAPER, Item::MAP, Item::GLASS_PANE].contains(&item)
}

impl Inventory {
    /// `slotsChanged` and `setupResultSlot`.
    pub(super) fn refresh_cartography(&mut self) {
        let open = self.bench == Some(Bench::Cartography);
        let [map, addition] = [MAP, ADDITION].map(|place| {
            match &self.slots[GRIDS[CARTOGRAPHY].cells.start + place] {
                Slot::Stack(stack) => Some(stack.clone()),
                _ => None,
            }
        });
        let result = match (map, addition) {
            (Some(map), Some(addition)) if open => {
                let facts = self.charts.maps.iter();
                let facts = map
                    .kind
                    .map
                    .and_then(|id| facts.copied().find(|facts| facts.id == id));
                // As vanilla: beside a map which is not known, what was shown before stays.
                let Some(facts) = facts else {
                    return;
                };
                self.charted(&map, facts, addition.kind.item)
            }
            _ => None,
        };
        self.set(GRIDS[CARTOGRAPHY].result, result);
    }

    fn charted(&mut self, map: &Stack, facts: MapFacts, addition: Item) -> Option<Stack> {
        let post = match addition {
            Item::PAPER
                if item_tagged(map.kind.item, "minecraft:extendable_maps")
                    && !facts.locked
                    && facts.scale < MAX_SCALE =>
            {
                Post::Scale
            }
            Item::GLASS_PANE if !facts.locked => Post::Lock,
            Item::MAP => {
                let mut copies = map.with_count(2);
                self.built += map.kind.weight;
                self.adopt(&mut copies);
                return Some(copies);
            }
            _ => return None,
        };
        self.built += map.kind.weight;
        let number = Some(Tag::Int(post as i32));
        let mut pending = map.with_count(1).with_component(PENDING, number);
        self.adopt(&mut pending);
        Some(pending)
    }

    /// `MapItem.onCraftedPostProcess`: the stack of a result which is being taken gets the id of
    /// its new map.
    pub(super) fn draw_up(&mut self, stack: Stack) -> Stack {
        // Only a filled map does this: another item with a `map_id` is taken as it is shown.
        if !is_map(stack.kind.item) {
            return stack;
        }
        let post = match stack.component(PENDING) {
            Some(Tag::Int(0)) => Post::Lock,
            Some(Tag::Int(1)) => Post::Scale,
            _ => return stack,
        };
        let Some(source) = stack.kind.map else {
            return stack;
        };
        let taken = i32::try_from(self.charts.made.len()).unwrap_or(i32::MAX);
        let id = self.charts.free.saturating_add(taken);
        self.charts.made.push((source, post));
        self.built += stack.kind.weight;
        let stack = stack.with_component(PENDING, None);
        let mut stack = stack.with_component("map_id", Some(Tag::Int(id)));
        self.adopt(&mut stack);
        stack
    }

    /// Before the result of the open table is taken out of `slot`: its map is drawn up, where
    /// it lies.
    pub(super) fn draw_up_result(&mut self, slot: usize) {
        if slot != GRIDS[CARTOGRAPHY].result || self.bench != Some(Bench::Cartography) {
            return;
        }
        if let Slot::Stack(stack) = &self.slots[slot] {
            let drawn = self.draw_up(stack.clone());
            self.slots[slot] = Slot::Stack(drawn);
        }
    }

    /// `onTake` of the result: one of each input is used up.
    pub(super) fn chart(&mut self) {
        for slot in GRIDS[CARTOGRAPHY].cells.clone() {
            self.add_count(slot, -1);
        }
        self.charts.taken = true;
        self.refresh_cartography();
    }

    /// The maps given out since the last call, and whether a result was taken.
    pub(crate) fn take_charted(&mut self) -> (Vec<(i32, Post)>, bool) {
        let taken = std::mem::take(&mut self.charts.taken);
        (std::mem::take(&mut self.charts.made), taken)
    }
}
