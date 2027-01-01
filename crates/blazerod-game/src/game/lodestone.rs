//! The compass of a lodestone: used on one it points there (`CompassItem`), and it forgets the
//! place once the lodestone is gone.

use blazerod_data::{Block, Item, SoundEvent};
use blazerod_nbt::{Compound, JavaString, Tag};

use super::eating::PLAYERS_SOURCE;
use super::place::Click;
use super::{Game, LEVELS};
use crate::collision::BlockView;
use crate::inventory::{Inventory, Slot, Stack};

const TRACKER: &str = "lodestone_tracker";
/// `Inventory.getContainerSize`.
const SLOTS: usize = 41;

fn text(value: &str) -> Tag {
    Tag::String(JavaString::from_units(value.encode_utf16()))
}

/// `LodestoneTracker` which follows `target`, if any.
fn tracker(target: Option<(&str, [i32; 3])>) -> Tag {
    let mut tracker = Compound::new();
    if let Some((dimension, at)) = target {
        let mut there = Compound::new();
        there.insert("dimension", text(dimension));
        there.insert("pos", Tag::IntArray(at.to_vec()));
        tracker.insert("target", Tag::Compound(there));
    }
    // `tracked` is true unless said otherwise, and then left out.
    Tag::Compound(tracker)
}

/// Whether a compass which follows a place lies in one of the slots which are ticked.
pub(super) fn bound(inventory: &Inventory) -> bool {
    inventory.slots.iter().take(SLOTS).any(|slot| {
        matches!(slot, Slot::Stack(stack) if stack.kind.item == Item::COMPASS
            && matches!(stack.component(TRACKER), Some(Tag::Compound(tracker))
                if tracker.get("target").is_some()))
    })
}

#[cfg(test)]
thread_local! {
    /// The inventories looked through for a lodestone gone.
    static LOOKS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Where `stack` follows a lodestone of `dimension` to, unless it does not mind what is there.
fn followed(stack: &Stack, dimension: &str) -> Option<[i32; 3]> {
    let Some(Tag::Compound(tracker)) = stack.component(TRACKER) else {
        return None;
    };
    let tracked = tracker.get("tracked").and_then(Tag::as_int);
    let Some(Tag::Compound(target)) = tracker.get("target") else {
        return None;
    };
    let there = match target.get("dimension") {
        Some(Tag::String(there)) => there.to_string_lossy(),
        _ => return None,
    };
    let Some(Tag::IntArray(at)) = target.get("pos") else {
        return None;
    };
    (tracked != Some(0) && there == dimension)
        .then(|| <[i32; 3]>::try_from(at.as_slice()).ok())
        .flatten()
}

impl Game {
    /// `CompassItem.useOn` of the compass in `slot` on a lodestone.
    pub(super) fn magnetize(&mut self, id: i32, click: Click, slot: usize) -> bool {
        let at = [click.pos.x, click.pos.y, click.pos.z];
        let dimension = LEVELS[self.dimension];
        let Some(playing) = self.players.get_mut(&id) else {
            return false;
        };
        let creative = playing.player.abilities.instabuild;
        let inventory = playing.player.inventory_mut();
        let Some(Slot::Stack(held)) = inventory.slots.get(slot).cloned() else {
            return false;
        };
        let bound = held.with_component(TRACKER, Some(tracker(Some((dimension, at)))));
        let mut spare = None;
        if !creative && held.count == 1 {
            inventory.slots[slot] = Slot::Stack(bound);
        } else {
            // One of the pile is bound; in creative, the pile is left as it is.
            let mut one = bound;
            one.count = 1;
            if !creative {
                inventory.take_one(slot);
            }
            spare = Some(one);
        }
        // The client is told, and who carries a bound compass is worked out again.
        playing.body.equipment.touch();
        if let Some(one) = spare {
            self.give_or_drop(id, one);
        }
        let middle = at.map(|c| f64::from(c) + 0.5);
        let sound = i32::from(SoundEvent::ITEM_LODESTONE_COMPASS_LOCK.id());
        self.play_sound(None, middle, sound, PLAYERS_SOURCE, 1.0, 1.0);
        true
    }

    /// `CompassItem.inventoryTick`: what follows a lodestone which is no more follows nothing.
    /// Where no chunk is, nothing is known, and nothing forgotten.
    pub(super) fn tick_compasses(&mut self) {
        let dimension = LEVELS[self.dimension];
        let chunks = &self.chunks;
        let gone = |stack: &Stack| {
            let followed = (stack.kind.item == Item::COMPASS).then(|| followed(stack, dimension));
            followed.flatten().is_some_and(|[x, y, z]| {
                let there = chunks.block_state(x, y, z);
                there.is_some_and(|state| state.block() != Block::LODESTONE)
            })
        };
        for playing in self.players.values_mut() {
            if !playing.body.equipment.follows_a_lodestone() {
                continue;
            }
            #[cfg(test)]
            LOOKS.with(|looks| looks.set(looks.get() + 1));
            // Looked at first: only what is to be changed is taken for writing.
            let inventory = playing.player.look_at_inventory();
            let lost: Vec<usize> = inventory
                .slots
                .iter()
                .take(SLOTS)
                .enumerate()
                .filter(|(_, slot)| matches!(slot, Slot::Stack(stack) if gone(stack)))
                .map(|(at, _)| at)
                .collect();
            drop(inventory);
            // The client is told, and the flag worked out again.
            if !lost.is_empty() {
                playing.body.equipment.touch();
            }
            for at in lost {
                if let Slot::Stack(stack) = &mut playing.player.inventory_mut().slots[at] {
                    *stack = stack.with_component(TRACKER, Some(tracker(None)));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;
