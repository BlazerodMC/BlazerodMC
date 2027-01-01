//! What a player carries, shown to others: on spawn, the occupied slots
//! (`ServerEntity.sendPairingData`); at the end of a tick, those that changed
//! (`LivingEntity.detectEquipmentUpdates`). And to the player, the slots the server moved or the
//! client may have corrupted (`AbstractContainerMenu.broadcastChanges` and `sendAllDataToRemote`):
//! the open menu keeps what the client has in each slot (`RemoteSlot`), and a slot alone is sent
//! when it differs.

use std::sync::Arc;

use blazerod_data::DataComponentType;
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::clientbound::{ContainerSetSlot, EntityEvent, SetCursorItem};
use blazerod_protocol::play::entity::{EntityValue, EquipmentSlot, SetEquipment};
use blazerod_protocol::play::item::{HashedStack, ItemStack};
use blazerod_protocol::{Encode, Error, VarInt};

use super::lodestone;
use super::{Out, Playing, encoded};
use crate::entity_data::HEALTH;
use crate::inventory::{Inventory, MAX_CONTENT, OFFHAND, Slot, Stack, fit, set_content, wire};

/// `EntityEvent`: the two hands swap their content.
const SWAP_HANDS: i8 = 55;
/// The `InventoryMenu` slots of the hotbar and off hand.
const MENU_HOTBAR: usize = 36;
const MENU_OFFHAND: usize = 45;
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
    /// A compass which follows a lodestone lies in the inventory: worked out when the inventory
    /// is read and when it changes, so that the others are never looked through.
    compass: bool,
    menu: Box<Menu>,
}

/// What the client has of the open menu, and what is to be sent of it.
#[derive(Debug)]
struct Menu {
    /// Each slot of the open menu, then the cursor. Empty: the menu was never sent.
    remote: Vec<Remote>,
    /// The same for the inventory's menu, and its `stateId`, while another window is open.
    inventory: (Vec<Remote>, i32),
    /// The hands are to be compared with [`Self::remote`].
    pending: bool,
    /// Every slot is to be compared.
    changed: bool,
    /// The whole content is to be resent.
    stale: bool,
    /// The content and the cursor as sent, kept after the first resend.
    content: Option<Content>,
    /// One bit per menu slot the client was last sent without its components.
    stripped: u64,
    wait: usize,
    /// `stateId` of the open menu, each having its own.
    state_id: i32,
    /// `containerId` of the open window, 0 for the inventory.
    container: i32,
}

/// `RemoteSlot`: what the client has in one slot.
#[derive(Debug, Clone)]
enum Remote {
    Sent(ItemStack),
    /// What the client said it has, by a click.
    Claimed(HashedStack),
    Unknown,
}

impl Remote {
    /// Whether the client has `current`. A claim with components is not believed: we do not
    /// compute their hashes, so the slot is sent.
    fn matches(&mut self, current: &ItemStack) -> bool {
        let same = match self {
            Self::Sent(sent) => return sent == current,
            Self::Claimed(None) => *current == ItemStack::EMPTY,
            Self::Claimed(Some(claim)) => {
                current.item == claim.item
                    && current.count == claim.count.0
                    && current.added.is_empty()
                    && claim.added.0.is_empty()
                    && current.removed.len() == claim.removed.0.len()
                    && current.removed.iter().all(|c| claim.removed.0.contains(c))
            }
            Self::Unknown => false,
        };
        if same {
            *self = Self::Sent(current.clone());
        }
        same
    }
}

/// The `container_set_content` of a menu, and each of its slots as it is, which the client is
/// taken to have: a component which does not fit in a frame is not sent again for that.
type Content = ((Vec<ItemStack>, ItemStack, u64), Vec<ItemStack>);

/// What the client has after `slots` were sent.
fn all_sent(slots: &[ItemStack]) -> Vec<Remote> {
    slots.iter().cloned().map(Remote::Sent).collect()
}

/// The `InventoryMenu` slot of the `Inventory` slot `slot`.
fn menu_slot(slot: usize) -> Option<usize> {
    match slot {
        OFFHAND => Some(MENU_OFFHAND),
        0..9 => Some(MENU_HOTBAR + slot),
        9..36 => Some(slot),
        // The armor, head first in the menu and last in the inventory.
        36..40 => Some(44 - slot),
        _ => None,
    }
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
        let remote = all_sent(&inventory.shown());
        let mut equipment = Self {
            shown: Box::new(std::array::from_fn(|_| others[OFF].clone())),
            hands,
            others,
            source,
            touched: false,
            shown_slot: selected,
            changed: false,
            equipped: None,
            compass: lodestone::bound(inventory),
            menu: Box::new(Menu {
                remote,
                inventory: (Vec::new(), 1),
                pending: false,
                changed: false,
                stale: false,
                content: None,
                stripped: 0,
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

    /// Whether a compass which follows a lodestone is carried.
    pub(super) fn follows_a_lodestone(&self) -> bool {
        self.compass
    }

    /// The inventory may have changed: [`Self::update`] will reread it, at most once per tick,
    /// and what differs from what the client has is sent (`broadcastChanges`).
    pub(super) fn touch(&mut self) {
        self.touched = true;
        self.menu.content = None;
        self.menu.changed = true;
    }

    /// What [`Self::touch`] was waiting for: only the changed slots are re-encoded.
    pub(super) fn update(&mut self, inventory: &Inventory) {
        if !std::mem::take(&mut self.touched) {
            return;
        }
        self.compass = lodestone::bound(inventory);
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
    }

    /// The client wrote slot `slot` of its inventory: the others see it, and it is not sent
    /// back (`setRemoteSlot`).
    pub(super) fn creative_set(&mut self, slot: usize, now: &Slot) {
        self.touch();
        self.predicted(slot, now);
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
        self.touch();
        self.menu.pending = true;
    }

    /// The client may have corrupted the slot `slot` of [`Self::hands`]: they receive it again.
    pub(super) fn resend(&mut self, slot: usize) {
        self.doubt(source_slot(slot));
        self.menu.pending = true;
    }

    /// Where the open menu shows the `Inventory` slot `slot`.
    fn remote_index(&self, slot: usize) -> Option<usize> {
        if self.menu.container == 0 {
            return menu_slot(slot);
        }
        // A window ends with the storage, the hotbar and, here, the cursor.
        let storage = self.menu.remote.len().checked_sub(37)?;
        match slot {
            9..36 => Some(storage + slot - 9),
            0..9 => Some(storage + 27 + slot),
            _ => None,
        }
    }

    /// The client may hold something else in the `Inventory` slot `slot`.
    fn doubt(&mut self, slot: usize) {
        if let Some(index) = self.remote_index(slot)
            && let Some(remote) = self.menu.remote.get_mut(index)
        {
            *remote = Remote::Unknown;
        }
    }

    /// The client used what it holds, and may have changed the `Inventory` slot `hand` of it.
    pub(super) fn used(&mut self, hand: usize) {
        self.doubt(hand);
        self.touch();
    }

    /// Another window is open, or the inventory's again, 0.
    pub(super) fn show_window(&mut self, container: i32) {
        let menu = &mut self.menu;
        // `transferState`: what was sent of the storage through a window is what the inventory's
        // menu has.
        if menu.container != 0
            && let Some(storage) = menu.remote.len().checked_sub(37)
            && let Some(known) = menu.inventory.0.get_mut(9..45)
        {
            known.clone_from_slice(&menu.remote[storage..storage + 36]);
        }
        if menu.container == 0 && container != 0 {
            menu.inventory = (std::mem::take(&mut menu.remote), menu.state_id);
        }
        menu.container = container;
        if container == 0 {
            (menu.remote, menu.state_id) = std::mem::take(&mut menu.inventory);
            self.touch();
        } else {
            menu.remote = Vec::new();
            menu.state_id = 0;
            self.refresh();
            self.touch();
        }
    }

    /// The client has predicted what is now in `Inventory` slot `slot`: nothing to resend.
    pub(super) fn predicted(&mut self, slot: usize, now: &Slot) {
        if let Some(index) = self.remote_index(slot)
            && let Some(remote) = self.menu.remote.get_mut(index)
        {
            *remote = Remote::Sent(wire(now));
        }
    }

    /// The `stateId` which a click on the open menu must carry to be believed.
    pub(super) fn state_id(&self) -> i32 {
        self.menu.state_id
    }

    /// What the client says it has after a click: the slots it changed, then its cursor. Every
    /// slot is then compared (`setRemoteSlotUnsafe`, `broadcastChanges`).
    pub(super) fn claimed(&mut self, slots: Vec<(i16, HashedStack)>, carried: HashedStack) {
        if let Some((cursor, menu)) = self.menu.remote.split_last_mut() {
            for (slot, claim) in slots {
                let slot = usize::try_from(slot).ok();
                if let Some(remote) = slot.and_then(|slot| menu.get_mut(slot)) {
                    *remote = Remote::Claimed(claim);
                }
            }
            *cursor = Remote::Claimed(carried);
        }
        self.touch();
    }

    /// The server changed `Inventory` slot `slot`: it is sent at once.
    pub(super) fn send_changed(&mut self, slot: usize, now: &Slot, out: &mut Vec<Out>) {
        self.touch();
        // Another window is open: its slots are numbered otherwise.
        if self.menu.container != 0 {
            return;
        }
        let menu = menu_slot(slot).unwrap_or(slot) as i16;
        let state_id = self.menu.next_state();
        if let Ok(packet) = set_slot(0, state_id, menu, &wire(now)) {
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
        } else if std::mem::take(&mut self.menu.changed) {
            self.send_differences(inventory, out)
        } else if std::mem::take(&mut self.menu.pending) {
            // The slot numbers of `send_slots` are those of the inventory.
            match self.menu.container {
                0 => self.send_slots(out),
                _ => self.send_differences(inventory, out),
            }
        } else {
            return;
        };
        self.menu.wait = sent / RESYNC_PACE;
    }

    /// `container_set_content`, cursor included: it also covers the pending slots. Returns the
    /// bytes sent.
    fn send_content(&mut self, inventory: impl FnOnce() -> Inventory, out: &mut Vec<Out>) -> usize {
        let content = self.menu.content.take().or_else(|| {
            let inventory = inventory();
            Some((inventory.fitted_menu().ok()?, inventory.shown()))
        });
        let Some(content) = content else {
            return 0;
        };
        let state_id = self.menu.next_state();
        let ((stacks, carried, stripped), slots) = content.clone();
        let packet = set_content(self.menu.container, state_id, stacks, carried);
        self.menu.remote = all_sent(&slots);
        self.menu.content = Some(content);
        let Ok(packet) = packet else {
            return 0;
        };
        self.menu.pending = false;
        self.menu.changed = false;
        self.menu.stripped = stripped;
        push(out, packet)
    }

    /// `broadcastChanges`: each slot which the client has otherwise, and the cursor.
    fn send_differences(
        &mut self,
        inventory: impl FnOnce() -> Inventory,
        out: &mut Vec<Out>,
    ) -> usize {
        let inventory = inventory();
        let slots = inventory.shown();
        if self.menu.remote.len() != slots.len() {
            return self.send_content(|| inventory, out);
        }
        self.menu.pending = false;
        let cursor = slots.len() - 1;
        let mut sent = 0;
        for (index, current) in slots.iter().enumerate() {
            if self.menu.remote[index].matches(current) {
                continue;
            }
            if sent >= RESYNC_PACE {
                self.menu.changed = true;
                break;
            }
            self.menu.remote[index] = Remote::Sent(current.clone());
            let packet = if index < cursor {
                let state_id = self.menu.next_state();
                set_slot(self.menu.container, state_id, index as i16, current)
            } else {
                encoded(&Clientbound::SetCursorItem(SetCursorItem {
                    item: current.clone(),
                }))
            };
            if let Ok(packet) = packet {
                sent += push(out, packet);
            }
        }
        sent
    }

    fn send_slots(&mut self, out: &mut Vec<Out>) -> usize {
        let mut sent = 0;
        for (index, stack) in self.hands.iter().enumerate() {
            let slot = if index == OFF {
                MENU_OFFHAND
            } else {
                MENU_HOTBAR + index
            };
            let remote = self.menu.remote.get_mut(slot);
            if remote.is_some_and(|remote| remote.matches(stack)) {
                continue;
            }
            if sent >= RESYNC_PACE {
                self.menu.pending = true;
                break;
            }
            if let Some(remote) = self.menu.remote.get_mut(slot) {
                *remote = Remote::Sent(ItemStack::clone(stack));
            }
            let state_id = self.menu.next_state();
            if let Ok(packet) = set_slot(0, state_id, slot as i16, stack) {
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

/// A slot of the menu `container`, without the components that would overflow a frame.
fn set_slot(container: i32, state_id: i32, slot: i16, stack: &ItemStack) -> Result<Out, Error> {
    let mut item = [stack.clone()];
    fit(&mut item, MAX_CONTENT)?;
    let [item] = item;
    encoded(&Clientbound::ContainerSetSlot(ContainerSetSlot {
        container_id: VarInt(container),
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
