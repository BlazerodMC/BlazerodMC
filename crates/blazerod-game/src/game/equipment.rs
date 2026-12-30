//! What a player carries, shown to others: on spawn, the occupied slots
//! (`ServerEntity.sendPairingData`); at the end of a tick, those that changed
//! (`LivingEntity.detectEquipmentUpdates`). And to the player, the slots the server moved or the
//! client may have corrupted (`AbstractContainerMenu.broadcastChanges` and `sendAllDataToRemote`).

use std::sync::Arc;

use blazerod_data::DataComponentType;
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::clientbound::{ContainerSetSlot, EntityEvent};
use blazerod_protocol::play::entity::{EntityValue, EquipmentSlot, SetEquipment};
use blazerod_protocol::play::item::ItemStack;
use blazerod_protocol::{Encode, Error, VarInt};

use super::{Out, Playing, encoded};
use crate::entity_data::HEALTH;
use crate::inventory::{Inventory, MAX_CONTENT, OFFHAND, Slot, Stack, fit, set_content, wire};

/// `EntityEvent`: the two hands swap their content.
const SWAP_HANDS: i8 = 55;
/// The `InventoryMenu` slots of the hotbar and off hand.
const MENU_HOTBAR: i16 = 36;
const MENU_OFFHAND: i16 = 45;
/// Bytes sent back to self per tick. Beyond that, the remaining slots wait, all the longer as the
/// send was large. Vanilla does not wait; 2 MB stacks would fill the output queue.
const RESYNC_PACE: usize = 256 * 1024;
/// Bytes of components that one stack keeps when shown to others. Vanilla sends them all: a few
/// loaded neighbours then overflow the queue of who sees them.
const SHOWN_LIMIT: usize = 8 * 1024;

type Shown = Arc<ItemStack>;

/// The stacks to send, ready since login.
///
/// The stacks are kept outside `Playing`, which tracking goes through on every move: storing them
/// there slowed down walking for 500 grouped players.
#[derive(Debug)]
pub(super) struct Equipment {
    /// The hotbar (the main hand is its held slot, `PlayerEquipment`), then the off hand.
    hands: Box<[Shown; 10]>,
    /// The same stacks then the armor, from feet to head, as others are shown them.
    others: Box<[Shown; 14]>,
    /// The inventory slots that `others` come from.
    source: Box<[Slot; 14]>,
    /// The inventory may have changed since [`Self::update`].
    touched: bool,
    /// What those who see the player know: the held slot, both hands and the armor.
    shown_slot: u8,
    shown: Box<[Shown; 6]>,
    /// What is worn or held may have changed since the last announcement.
    changed: bool,
    /// The held slot whose modifiers apply, `None` if what is worn or held may have changed since.
    equipped: Option<u8>,
    menu: Box<Menu>,
}

/// What the client has in the hotbar and the off hand.
#[derive(Debug)]
struct Menu {
    /// `None`: to be resent no matter what.
    known: [Option<Shown>; 10],
    pending: bool,
    /// The whole content is to be resent.
    stale: bool,
    /// The content and the cursor as sent, kept after the first resend.
    content: Option<(Vec<ItemStack>, ItemStack, u64)>,
    /// One bit per menu slot the client was last sent without its components.
    stripped: u64,
    /// One bit per inventory slot the client wrote itself: what it holds there needs no sending.
    written: u64,
    wait: usize,
    /// `stateId` of the menu, 1 after `container_set_content`.
    state_id: i32,
    /// `containerId` of the open window, 0 for the inventory.
    container: i32,
}

/// The off hand in [`Equipment::hands`] and [`Equipment::others`].
const OFF: usize = 9;

/// `stack` with the components that fit in [`SHOWN_LIMIT`]: the smallest first, and `custom_data`,
/// which others do not see, after all the others. Its own stack is shared when nothing has to go.
pub(super) fn for_others(stack: &Shown) -> Shown {
    if stack.added.is_empty() {
        return stack.clone();
    }
    let mut bytes = Vec::new();
    let mut sizes: Vec<(bool, usize, usize)> = stack
        .added
        .iter()
        .enumerate()
        .map(|(index, component)| {
            bytes.clear();
            // One that cannot be written does not fit either.
            let size = component
                .encode(&mut bytes)
                .map_or(usize::MAX, |()| bytes.len());
            let unseen = component.kind() == DataComponentType::CUSTOM_DATA;
            (unseen, size, index)
        })
        .collect();
    sizes.sort_unstable();
    let mut left = SHOWN_LIMIT;
    let fitting = sizes.iter().filter(|(_, size, _)| {
        let fits = *size <= left;
        left -= if fits { *size } else { 0 };
        fits
    });
    let mut kept: Vec<usize> = fitting.map(|&(_, _, index)| index).collect();
    if kept.len() == sizes.len() {
        return stack.clone();
    }
    kept.sort_unstable();
    Arc::new(ItemStack {
        count: stack.count,
        item: stack.item,
        added: kept
            .iter()
            .map(|&index| stack.added[index].clone())
            .collect(),
        removed: stack.removed.clone(),
    })
}

/// The `Inventory` slot of source `index`: hotbar, off hand, armor.
fn source_slot(index: usize) -> usize {
    match index {
        OFF => OFFHAND,
        10.. => index - 10 + 36,
        _ => index,
    }
}

/// The index in [`Equipment::hands`] of `Inventory` slot `slot`, out of range for the others.
pub(super) fn hand(slot: usize) -> usize {
    match slot {
        OFFHAND => OFF,
        0..9 => slot,
        _ => usize::MAX,
    }
}

impl Equipment {
    pub(super) fn new(inventory: &Inventory, selected: u8) -> Self {
        let source: Box<[Slot; 14]> = Box::new(std::array::from_fn(|index| {
            inventory.slots[source_slot(index)].clone()
        }));
        let stacks: [Shown; 14] = std::array::from_fn(|index| Arc::new(wire(&source[index])));
        let hands: Box<[Shown; 10]> = Box::new(std::array::from_fn(|index| stacks[index].clone()));
        let others = Box::new(stacks.map(|stack| for_others(&stack)));
        let known = std::array::from_fn(|index| Some(hands[index].clone()));
        let mut equipment = Self {
            shown: Box::new(std::array::from_fn(|_| others[OFF].clone())),
            hands,
            others,
            source,
            touched: false,
            shown_slot: selected,
            changed: false,
            equipped: None,
            menu: Box::new(Menu {
                known,
                pending: false,
                stale: false,
                content: None,
                stripped: 0,
                written: 0,
                wait: 0,
                state_id: 1,
                container: 0,
            }),
        };
        *equipment.shown = equipment.worn(selected);
        equipment
    }

    /// Both hands then the armor, in `EquipmentSlot` order.
    fn worn(&self, selected: u8) -> [Shown; 6] {
        let stack = |index: usize| self.others[index].clone();
        let [feet, legs, chest, head] = std::array::from_fn(|index| stack(10 + index));
        [
            stack(usize::from(selected)),
            stack(OFF),
            feet,
            legs,
            chest,
            head,
        ]
    }

    /// The inventory may have changed: [`Self::update`] will reread it, at most once per tick.
    pub(super) fn touch(&mut self) {
        self.touched = true;
        self.menu.content = None;
    }

    /// What [`Self::touch`] was waiting for: only the changed slots are re-encoded.
    pub(super) fn update(&mut self, inventory: &Inventory) {
        if !std::mem::take(&mut self.touched) {
            return;
        }
        let written = std::mem::take(&mut self.menu.written);
        for (index, source) in self.source.iter_mut().enumerate() {
            let slot = &inventory.slots[source_slot(index)];
            if slot == source {
                continue;
            }
            *source = slot.clone();
            let stack = Arc::new(wire(slot));
            self.others[index] = for_others(&stack);
            if let Some(hand) = self.hands.get_mut(index) {
                *hand = stack;
            }
            self.changed = true;
            self.equipped = None;
        }
        for (index, hand) in self.hands.iter().enumerate() {
            if written & (1 << source_slot(index)) != 0 {
                self.menu.known[index] = Some(hand.clone());
            }
        }
    }

    /// The client wrote slot `slot` of its inventory: the others see it, and it is not sent
    /// back (`setRemoteSlot`).
    pub(super) fn creative_set(&mut self, slot: usize) {
        self.touch();
        self.menu.written |= 1 << slot;
    }

    /// One bit per menu slot the client has without its components.
    pub(super) fn stripped(&self) -> u64 {
        self.menu.stripped
    }

    /// What the client was sent on entry, or since it wrote `slot`.
    pub(super) fn sent(&mut self, stripped: u64) {
        self.menu.stripped = stripped;
    }

    /// The two hands swapped their stacks: the player receives both slots.
    fn swapped(&mut self) {
        // The server moved them: what the client wrote no longer says what it has.
        self.menu.written = 0;
        self.touch();
        self.menu.pending = true;
    }

    /// The client may have corrupted the slot `slot` of [`Self::hands`]: they receive it again.
    pub(super) fn resend(&mut self, slot: usize) {
        self.menu.written &= !(1 << source_slot(slot));
        self.menu.known[slot] = None;
        self.menu.pending = true;
    }

    /// Another window is open: it is sent whole, and for a table as long as it stays open.
    pub(super) fn show_window(&mut self, container: i32) {
        self.menu.container = container;
        self.touch();
        self.menu.stale = true;
    }

    /// The client has predicted what is now in `Inventory` slot `slot`: nothing to resend.
    pub(super) fn predicted(&mut self, slot: usize, now: &Slot) {
        if let Some(known) = self.menu.known.get_mut(hand(slot)) {
            *known = Some(Arc::new(wire(now)));
        }
    }

    /// The server changed `Inventory` slot `slot`: it is sent at once.
    pub(super) fn send_changed(&mut self, slot: usize, now: &Slot, out: &mut Vec<Out>) {
        self.touch();
        // Another window is open: its slots are numbered otherwise, it is sent whole.
        if self.menu.container != 0 {
            self.menu.stale = true;
            return;
        }
        let menu = match slot {
            OFFHAND => MENU_OFFHAND,
            0..9 => MENU_HOTBAR + slot as i16,
            // The armor, head first in the menu and last in the inventory.
            36..40 => 44 - slot as i16,
            _ => slot as i16,
        };
        let state_id = self.menu.next_state();
        if let Ok(packet) = set_slot(state_id, menu, &wire(now)) {
            self.predicted(slot, now);
            out.push(packet);
        }
    }

    /// The client may have corrupted their whole inventory and cursor.
    pub(super) fn refresh(&mut self) {
        self.menu.stale = true;
    }

    /// Once per tick: what the client does not have as is, that is, either the whole content or the
    /// changed slots, in menu order.
    pub(super) fn sync_menu(&mut self, inventory: impl FnOnce() -> Inventory, out: &mut Vec<Out>) {
        // The wait elapses even with nothing to send: it does not delay a much later swap.
        let waiting = self.menu.wait > 0;
        self.menu.wait = self.menu.wait.saturating_sub(1);
        if waiting {
            return;
        }
        let sent = if std::mem::take(&mut self.menu.stale) {
            self.send_content(inventory, out)
        } else if std::mem::take(&mut self.menu.pending) {
            // The slot numbers of `send_slots` are those of the inventory.
            match self.menu.container {
                0 => self.send_slots(out),
                _ => self.send_content(inventory, out),
            }
        } else {
            return;
        };
        self.menu.wait = sent / RESYNC_PACE;
    }

    /// `container_set_content`, cursor included: it also covers the pending slots. Returns the
    /// bytes sent.
    fn send_content(&mut self, inventory: impl FnOnce() -> Inventory, out: &mut Vec<Out>) -> usize {
        let items = match self.menu.content.take() {
            Some(items) => items,
            None => match inventory().fitted_menu() {
                Ok(content) => content,
                Err(_) => return 0,
            },
        };
        let state_id = self.menu.next_state();
        let (stacks, carried, stripped) = items.clone();
        let packet = set_content(self.menu.container, state_id, stacks, carried);
        self.menu.content = Some(items);
        let Ok(packet) = packet else {
            return 0;
        };
        self.menu.known = std::array::from_fn(|index| Some(self.hands[index].clone()));
        self.menu.pending = false;
        self.menu.stripped = stripped;
        push(out, packet)
    }

    fn send_slots(&mut self, out: &mut Vec<Out>) -> usize {
        let mut sent = 0;
        for (index, stack) in self.hands.iter().enumerate() {
            if self.menu.known[index].as_ref() == Some(stack) {
                continue;
            }
            if sent >= RESYNC_PACE {
                self.menu.pending = true;
                break;
            }
            self.menu.known[index] = Some(stack.clone());
            let state_id = self.menu.next_state();
            let slot = match index {
                OFF => MENU_OFFHAND,
                _ => MENU_HOTBAR + index as i16,
            };
            if let Ok(packet) = set_slot(state_id, slot, stack) {
                sent += push(out, packet);
            }
        }
        sent
    }

    /// For a newcomer: nothing if the player carries nothing. The stacks are those the others know,
    /// not the latest ones: [`Self::change`] catches them up at the end of the tick, and a revert
    /// before that leaves nobody with a wrong stack.
    pub(super) fn appearance(&self, id: i32) -> Option<Clientbound<'static>> {
        let worn = EquipmentSlot::ALL.into_iter().zip(self.shown.iter());
        let worn = worn.filter(|(_, stack)| ***stack != ItemStack::EMPTY);
        let worn = worn.map(|(slot, stack)| (slot, ItemStack::clone(stack)));
        packet(id, worn.unzip())
    }

    /// Whether the attributes are to be taken again from what is held in slot `selected` and worn.
    pub(super) fn take_equipped(&mut self, selected: u8) -> bool {
        self.equipped.replace(selected) != Some(selected)
    }

    /// Once per tick: what changed. A pure hand swap is told by an event (`handleHandSwap`), the
    /// rest by `set_equipment`.
    pub(super) fn change(&mut self, id: i32, selected: u8) -> [Option<Clientbound<'static>>; 2] {
        if selected == self.shown_slot && !self.changed {
            return [None, None];
        }
        self.shown_slot = selected;
        self.changed = false;
        let now = self.worn(selected);
        let was = std::mem::replace(&mut *self.shown, now);
        let mut changed: [bool; 6] = std::array::from_fn(|index| self.shown[index] != was[index]);
        let mut event = None;
        if changed[0] && changed[1] && self.shown[0] == was[1] && self.shown[1] == was[0] {
            (changed[0], changed[1]) = (false, false);
            event = Some(Clientbound::EntityEvent(EntityEvent {
                entity_id: id,
                event: SWAP_HANDS,
            }));
        }
        let slots = EquipmentSlot::ALL.into_iter().zip(self.shown.iter());
        let slots = slots.zip(changed).filter(|(_, changed)| *changed);
        let slots = slots.map(|((slot, stack), _)| (slot, ItemStack::clone(stack)));
        [event, packet(id, slots.unzip())]
    }
}

impl Menu {
    /// `incrementStateId`.
    fn next_state(&mut self) -> i32 {
        self.state_id = (self.state_id + 1) & 32767;
        self.state_id
    }
}

/// Appends `packet` to `out` and returns its size.
fn push(out: &mut Vec<Out>, packet: Out) -> usize {
    let size = match &packet {
        Out::Packet(body) | Out::Signed(body, _) => body.len(),
        Out::Chunk(_) => 0,
    };
    out.push(packet);
    size
}

impl Playing {
    /// The attributes which the equipment gives, and what follows from them.
    pub(super) fn refresh_equipment(&mut self) {
        let health = self.player.health;
        if self.player.refresh_equipment() {
            self.show_attributes(health);
        }
    }

    /// The equipped stack of the `Inventory` slot `slot` broke: what it gave goes.
    pub(super) fn lose_modifiers(&mut self, slot: usize, broken: &Stack) {
        let health = self.player.health;
        if self.player.lose_modifiers(slot, broken) {
            self.show_attributes(health);
        }
    }

    /// The attributes changed, and maybe the health which was `health`.
    pub(super) fn show_attributes(&mut self, health: f32) {
        self.body.attributes.refresh(&self.player);
        if self.player.health != health {
            let health = EntityValue::Float(self.player.health);
            self.body.data.set(HEALTH, health);
        }
    }

    /// `SWAP_ITEM_WITH_OFFHAND`.
    pub(super) fn swap_hands(&mut self) {
        let selected = self.player.selected_slot;
        if self.player.inventory_mut().swap_hands(selected.into()) {
            self.body.equipment.swapped();
        } else {
            self.body.equipment.resend(selected.into());
            self.body.equipment.resend(OFF);
        }
    }
}

/// A slot of the player inventory (window 0), without the components that would overflow a frame.
fn set_slot(state_id: i32, slot: i16, stack: &ItemStack) -> Result<Out, Error> {
    let mut item = [stack.clone()];
    fit(&mut item, MAX_CONTENT)?;
    let [item] = item;
    encoded(&Clientbound::ContainerSetSlot(ContainerSetSlot {
        container_id: VarInt(0),
        state_id: VarInt(state_id),
        slot,
        item,
    }))
}

/// The packet; none without a slot.
fn packet(
    id: i32,
    (slots, stacks): (Vec<EquipmentSlot>, Vec<ItemStack>),
) -> Option<Clientbound<'static>> {
    (!slots.is_empty()).then(|| {
        Clientbound::SetEquipment(SetEquipment {
            entity_id: VarInt(id),
            slots: slots.into_iter().zip(stacks).collect(),
        })
    })
}

#[cfg(test)]
mod tests;
