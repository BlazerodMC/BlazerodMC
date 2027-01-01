//! A player's inventory read from their file (`Player.readAdditionalSaveData`,
//! `EntityEquipment.CODEC`), sending it (`InventoryMenu`), the clicks ([`menu`]) and saving.
//!
//! Each stack keeps the NBT from the file, and only the entries of changed slots are replaced in it
//! ([`Inventory::write`]). What is not understood is not sent. The only stacks accepted from a
//! client are those of creative mode ([`creative`]).

use std::sync::Arc;

use crate::furnace::FurnaceKind;
use blazerod_data::Item;
use blazerod_data::synced::TAGS;
use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::clientbound::ContainerSetContent;
use blazerod_protocol::play::item::{Component, ItemStack};
use blazerod_protocol::{Encode, Error, List, MAX_FRAME_LENGTH, VarInt};

use crate::game::{Out, encoded};
use crate::player::{codec_int, identifier};
pub use creative::{Creative, Refusal, creative_stack};
pub(crate) use creative::{Originals, data_components, data_stack};
pub(crate) use menu::BUILD_BUDGET;
use menu::Drag;
#[cfg(test)]
pub(crate) use menu::NAMES_READ;
pub(crate) use menu::Placed;
pub(crate) use menu::Room;
pub(crate) use menu::index;
pub(crate) use menu::{Bench, Offers, Trading, property_sets, recipes_sent};
pub use menu::{Clicker, MENU_SLOTS};
pub use stack::{Kind, Stack};

/// Slots of an `Inventory`: the hotbar (0 to 8), the main storage, then feet (36), legs, chest,
/// head and off hand (40).
pub const SLOTS: usize = 41;
/// `Inventory.items`: the slots that the `Inventory` list of the file fills.
const MAIN_SLOTS: usize = 36;
/// The slots held by `equipment`, starting from `MAIN_SLOTS`. The main hand is the selected hotbar
/// slot (`PlayerEquipment`): a `mainhand` key has no effect.
const EQUIPMENT: [&str; 5] = ["feet", "legs", "chest", "head", "offhand"];
/// The slots held here: those of the `Inventory`, then the crafting result and its 2 × 2 grid
/// (`InventoryMenu.resultSlots` and `craftSlots`), then those of the crafting table that is open,
/// with its 3 × 3 grid, then the results and inputs of the stonecutter, of the smithing table, of
/// the loom and of the grindstone. No file holds them.
const ALL: usize = SLOTS + 40;
/// The off hand's `Inventory` slot.
pub const OFFHAND: usize = 40;
/// Size of the packet body beyond which components are removed from what is sent. Below the limit
/// of a frame even without compression, with room to cover what zlib adds.
pub(crate) const MAX_CONTENT: usize = MAX_FRAME_LENGTH - 1024;

#[derive(Debug, Clone, Default, PartialEq)]
pub enum Slot {
    #[default]
    Empty,
    Stack(Stack),
    /// An entry whose item is not known: the slot is not free.
    Unreadable(Arc<Tag>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Inventory {
    /// The `Inventory` slots, the crafting result (41) and grid (42 to 45), then those of the
    /// table (46, and 47 to 55), of the stonecutter (56 and 57) and of the smithing table (58,
    /// and 59 to 61) of the loom (62, and 63 to 65) and of the grindstone (66, and
    /// 67 and 68), of the anvil (69, and 70 and 71), of the enchanting table (73 and 74) and
    /// of the cartography table (75, and 76 and 77) and of a villager (78, and 79 and 80). While a chest or a barrel is open, its slots follow
    /// ([`Self::show_container`]).
    pub slots: Vec<Slot>,
    /// What the player keeps in ender chests (`EnderItems`), [`crate::container::SLOTS`] of them.
    pub(crate) ender: Vec<Slot>,
    /// The stack held by the mouse. It is not a field of the file: before writing, it is put away
    /// ([`Inventory::put_back`]).
    pub cursor: Option<Stack>,
    /// One bit per slot that the file does not allow to be moved: its field has an unexpected type.
    locked: u64,
    drag: Drag,
    /// What a click or a closing let go of other than by the player's hand: a crafted stack or a
    /// remainder with no room, to be dropped.
    pub(crate) thrown: Vec<Stack>,
    /// The items which results taken from a window have made, for the statistics.
    pub(crate) crafted: Vec<(Item, i32)>,
    /// A crafting table, a stonecutter, a smithing table, a loom or a grindstone is open: menu slots and clicks are those of its menu.
    pub(crate) bench: Option<Bench>,
    /// The open container is a furnace: its three slots have their own rules.
    pub(crate) furnace: Option<FurnaceKind>,
    /// The name last typed at the open anvil.
    typed_name: Option<Arc<str>>,
    /// What the inputs of the open anvil give, whatever the name.
    kept: Option<menu::Kept>,
    /// The open container is a brewing stand: its five slots have their own rules.
    pub(crate) brewing: bool,
    /// The open container is a shulker box.
    pub(crate) boxed: bool,
    /// The open window is a beacon's: its one slot takes a single payment.
    pub(crate) beacon: bool,
    /// The open container is a crafter: its slots turned off, one bit each.
    pub(crate) crafter: Option<u16>,
    /// The results of transmutations already built.
    made: menu::Transmuted,
    /// The last result of the smithing table.
    smithed: menu::Smithed,
    /// The weight of the results built since the last tick ([`menu::BUILD_BUDGET`]).
    pub(crate) built: usize,
    /// What the open cartography table knows of the maps, and has given out.
    pub(crate) charts: menu::Charts,
    /// The trades of the open merchant window.
    pub(crate) trading: menu::Trading,
}

impl Inventory {
    /// The inventory of a player file. An entry outside the slots is ignored.
    #[must_use]
    pub fn read(file: &Compound) -> Self {
        let mut slots = vec![Slot::Empty; ALL];
        let mut locked = 0u64;
        match file.get("Inventory") {
            Some(Tag::List(list)) => {
                for entry in list {
                    let Tag::Compound(data) = entry else {
                        continue;
                    };
                    let index = slot_of(data);
                    let Some(target) = slots[..MAIN_SLOTS].get_mut(index) else {
                        continue;
                    };
                    // The last readable stack of a slot wins.
                    match read_slot(entry) {
                        Slot::Unreadable(_) if *target != Slot::Empty => {}
                        read => *target = read,
                    }
                }
            }
            Some(_) => locked |= (1 << MAIN_SLOTS) - 1,
            None => {}
        }
        match file.get("equipment") {
            Some(Tag::Compound(equipment)) => {
                for (target, key) in slots[MAIN_SLOTS..].iter_mut().zip(EQUIPMENT) {
                    if let Some(entry) = equipment.get(key) {
                        *target = read_slot(entry);
                    }
                }
            }
            Some(_) => locked |= ((1 << EQUIPMENT.len()) - 1) << MAIN_SLOTS,
            None => {}
        }
        share(&mut slots);
        Self {
            slots,
            ender: read_ender(file),
            cursor: None,
            locked,
            drag: Drag::default(),
            thrown: Vec::new(),
            crafted: Vec::new(),
            bench: None,
            furnace: None,
            typed_name: None,
            kept: None,
            brewing: false,
            boxed: false,
            beacon: false,
            crafter: None,
            made: menu::Transmuted::default(),
            smithed: menu::Smithed::default(),
            built: 0,
            trading: menu::Trading::default(),
            charts: menu::Charts::default(),
        }
    }

    /// Gives a new stack the [`Kind`] of an equal stack from the inventory or the cursor: clicks
    /// only combine stacks that share it.
    pub fn adopt(&self, stack: &mut Stack) {
        let held = self.slots.iter().filter_map(|slot| match slot {
            Slot::Stack(held) => Some(held),
            _ => None,
        });
        if let Some(equal) = held
            .chain(&self.cursor)
            .find(|held| held.same(stack) || held.kind == stack.kind)
        {
            stack.kind = equal.kind.clone();
        }
    }

    /// `SWAP_ITEM_WITH_OFFHAND`. False, changing nothing, if one of the two slots cannot move.
    pub fn swap_hands(&mut self, selected: usize) -> bool {
        self.transaction(|inventory| {
            let movable = !inventory.fixed(selected) && !inventory.fixed(OFFHAND);
            if movable {
                inventory.slots.swap(selected, OFFHAND);
            }
            movable
        })
    }

    /// Writes back into `file`, from which it was read, only the slots that no longer say the same
    /// thing. The rest of the file is not touched.
    pub fn write(&self, file: &mut Compound) {
        let before = Self::read(file);
        let slots = self.slots[..SLOTS].iter().zip(&before.slots);
        for (index, (now, was)) in slots.enumerate() {
            let stack = match now {
                Slot::Stack(stack) => Some(stack.entry()),
                // An unreadable slot does not move.
                Slot::Unreadable(_) => continue,
                Slot::Empty => None,
            };
            if now == was {
                continue;
            }
            match index.checked_sub(MAIN_SLOTS) {
                None => write_entry(file, index, stack),
                Some(worn) => write_equipment(file, EQUIPMENT[worn], stack),
            }
        }
        write_ender(file, &self.ender, &before.ender);
    }

    /// The slots of the open window, as the client receives them.
    #[must_use]
    pub fn menu(&self) -> Vec<ItemStack> {
        let shown = (0..self.menu_len()).filter_map(|menu| self.slot_at(menu));
        let mut shown: Vec<_> = shown.map(|slot| wire(&self.slots[slot])).collect();
        // After the others, what the grid of a crafter would make, which nobody can take.
        if self.crafter.is_some() {
            let grid = self.container_slots();
            let made = crate::crafting::craft_with(3, grid, &self.charts.maps);
            let made = made.map(|made| wire_stack(&made.result()));
            shown.push(made.unwrap_or(ItemStack::EMPTY));
        }
        shown
    }

    /// `container_set_content` on login (`initInventoryMenu`), state 1.
    pub(crate) fn content(&self) -> Result<(Out, u64), Error> {
        let (items, carried, stripped) = self.fitted_menu()?;
        Ok((set_content(0, 1, items, carried)?, stripped))
    }

    /// Each slot of the open menu as it is, then what the cursor holds.
    pub(crate) fn shown(&self) -> Vec<ItemStack> {
        let mut items = self.menu();
        items.push(self.cursor.as_ref().map_or(ItemStack::EMPTY, wire_stack));
        items
    }

    /// [`Self::menu`] and the cursor within the limits of a frame.
    /// The last value has one bit per `InventoryMenu` slot whose components were left out.
    pub(crate) fn fitted_menu(&self) -> Result<(Vec<ItemStack>, ItemStack, u64), Error> {
        let mut items = self.shown();
        let mut stripped = fit(&mut items, MAX_CONTENT)?;
        // Where the storage and the hotbar start, after what the window adds.
        let storage = match (self.bench, self.container_len()) {
            (Some(Bench::Table), _) => Some(10),
            (Some(Bench::Stonecutter(_) | Bench::Enchanting(_)), _) => Some(2),
            (Some(Bench::Smithing { .. } | Bench::Loom(_)), _) => Some(4),
            (Some(Bench::Grindstone { .. } | Bench::Anvil(_) | Bench::Cartography), _) => Some(3),
            (Some(Bench::Trading), _) => Some(3),
            (None, 0) => None,
            (None, slots) => Some(slots),
        };
        if let Some(storage) = storage {
            // In the inventory's window, they start at 9.
            stripped = (stripped >> storage & ((1 << 36) - 1)) << 9;
        }
        let carried = items.pop().unwrap_or(ItemStack::EMPTY);
        Ok((items, carried, stripped as u64))
    }
}

/// `container_set_content` of the window `container`.
pub(crate) fn set_content(
    container: i32,
    state_id: i32,
    items: Vec<ItemStack>,
    carried: ItemStack,
) -> Result<Out, Error> {
    encoded(&Clientbound::ContainerSetContent(ContainerSetContent {
        container_id: VarInt(container),
        state_id: VarInt(state_id),
        items: List(items),
        carried,
    }))
}

/// The slots of `EnderItems`; the last entry of a slot wins. All are unreadable, so that
/// nothing takes their place, if it is not a list.
fn read_ender(file: &Compound) -> Vec<Slot> {
    let mut slots = vec![Slot::Empty; crate::container::SLOTS];
    match file.get("EnderItems") {
        Some(Tag::List(list)) => {
            for entry in list {
                let Tag::Compound(data) = entry else {
                    continue;
                };
                let Some(target) = slots.get_mut(slot_of(data)) else {
                    continue;
                };
                match read_slot(entry) {
                    Slot::Unreadable(_) if *target != Slot::Empty => {}
                    read => *target = read,
                }
            }
        }
        Some(other) => slots.fill(Slot::Unreadable(Arc::new(other.clone()))),
        None => {}
    }
    slots
}

/// Rewrites the entries of the slots of `EnderItems` which no longer say what `was` read.
fn write_ender(file: &mut Compound, now: &[Slot], was: &[Slot]) {
    let changed = |slot: usize| {
        let pair = now.get(slot).zip(was.get(slot));
        pair.is_some_and(|(now, was)| now != was && !matches!(now, Slot::Unreadable(_)))
    };
    if !(0..now.len()).any(changed) {
        return;
    }
    let mut list = match file.get("EnderItems") {
        Some(Tag::List(list)) => list.clone(),
        _ => Vec::new(),
    };
    list.retain(|entry| !matches!(entry, Tag::Compound(data) if changed(slot_of(data))));
    for (slot, stack) in now.iter().enumerate() {
        if let Slot::Stack(stack) = stack
            && changed(slot)
        {
            let mut entry = stack.entry();
            entry.insert("Slot", Tag::Byte(slot as i8));
            list.push(Tag::Compound(entry));
        }
    }
    file.insert("EnderItems", Tag::List(list));
}

/// `ExtraCodecs.UNSIGNED_BYTE`, 0 when missing or not a number.
fn slot_of(entry: &Compound) -> usize {
    usize::from(entry.get("Slot").and_then(codec_int).unwrap_or(0) as u8)
}

/// The items [`Inventory::read`] would put in the hotbar slot `selected` and in the off hand.
pub(crate) fn hands(file: &Compound, selected: usize) -> [Item; 2] {
    let item = |entry: &Tag| match read_item(entry) {
        Some(item) if item != Item::AIR => Some(item),
        _ => None,
    };
    let list = match file.get("Inventory") {
        Some(Tag::List(list)) => list.as_slice(),
        _ => &[],
    };
    // The last readable stack of a slot wins.
    let main = entries(file, selected)
        .filter_map(|at| item(list.get(at)?))
        .last();
    let other = match file.get("equipment") {
        Some(Tag::Compound(equipment)) => equipment.get("offhand").and_then(item),
        _ => None,
    };
    [main, other].map(|hand| hand.unwrap_or(Item::AIR))
}

/// The positions, in the `Inventory` list, of the entries of slot `slot`.
fn entries(file: &Compound, slot: usize) -> impl Iterator<Item = usize> {
    let list = match file.get("Inventory") {
        Some(Tag::List(list)) => list.as_slice(),
        _ => &[],
    };
    let of_slot = move |entry: &Tag| matches!(entry, Tag::Compound(data) if slot_of(data) == slot);
    (0..list.len()).filter(move |&place| of_slot(&list[place]))
}

/// Replaces, adds or removes the entry that makes up slot `slot`: the last readable one. The other
/// readable ones go, as vanilla keeps only the last (`Inventory.load`): none may reappear.
fn write_entry(file: &mut Compound, slot: usize, stack: Option<Compound>) {
    let mut list = match file.get("Inventory") {
        Some(Tag::List(list)) => list.clone(),
        _ => Vec::new(),
    };
    let readable = |&place: &usize| matches!(read_slot(&list[place]), Slot::Stack(_));
    let mut hidden: Vec<_> = entries(file, slot).filter(readable).collect();
    let place = hidden.pop();
    let entry = stack.map(|mut stack| {
        // The slot is below 36: it fits in a byte.
        stack.insert("Slot", Tag::Byte(slot as i8));
        Tag::Compound(stack)
    });
    match (place, entry) {
        (Some(place), Some(entry)) => list[place] = entry,
        (Some(place), None) => {
            list.remove(place);
        }
        (None, Some(entry)) => list.push(entry),
        (None, None) => return,
    }
    // All of them before `place`, from the end.
    for place in hidden.into_iter().rev() {
        list.remove(place);
    }
    file.insert("Inventory", Tag::List(list));
}

/// As in vanilla, `equipment` disappears when it no longer holds anything.
fn write_equipment(file: &mut Compound, key: &str, stack: Option<Compound>) {
    let mut equipment = Compound::new();
    if let Some(Tag::Compound(saved)) = file.get("equipment") {
        for (other, value) in saved
            .iter()
            .filter(|(other, _)| other.as_bytes() != key.as_bytes())
        {
            equipment.insert(other.clone(), value.clone());
        }
    }
    if let Some(stack) = stack {
        equipment.insert(key, Tag::Compound(stack));
    }
    if equipment.is_empty() {
        let mut kept = Compound::new();
        for (other, value) in file
            .iter()
            .filter(|(other, _)| other.as_bytes() != b"equipment")
        {
            kept.insert(other.clone(), value.clone());
        }
        *file = kept;
    } else {
        file.insert("equipment", Tag::Compound(equipment));
    }
}

/// The item an entry names.
fn read_item(entry: &Tag) -> Option<Item> {
    let Tag::Compound(data) = entry else {
        return None;
    };
    Item::from_name(data.get("id").and_then(identifier)?.as_str())
}

/// An item entry: known `id`, otherwise unreadable.
pub(crate) fn read_slot(entry: &Tag) -> Slot {
    match (entry, read_item(entry)) {
        (Tag::Compound(data), Some(item)) if item != Item::AIR => {
            Slot::Stack(Stack::read(item, data))
        }
        _ => Slot::Unreadable(Arc::new(entry.clone())),
    }
}

/// Gives equal stacks the same [`Kind`]: clicks then compare them without reading them.
fn share(slots: &mut [Slot]) {
    for index in 1..SLOTS {
        let (before, rest) = slots.split_at_mut(index);
        let Slot::Stack(stack) = &mut rest[0] else {
            continue;
        };
        let equal = before.iter().find_map(|slot| match slot {
            Slot::Stack(other) if other.kind == stack.kind => Some(&other.kind),
            _ => None,
        });
        if let Some(kind) = equal {
            stack.kind = kind.clone();
        }
    }
}

/// The stack to send. A component that is not understood, or that vanilla would reject, is not in
/// it: the client then keeps the item's one.
pub(crate) fn wire(slot: &Slot) -> ItemStack {
    match slot {
        Slot::Stack(stack) => wire_stack(stack),
        _ => ItemStack::EMPTY,
    }
}

pub(crate) fn wire_stack(stack: &Stack) -> ItemStack {
    let mut wire = stack.kind.sent.get_or_init(|| read_stack(stack)).clone();
    wire.count = stack.count;
    wire
}

/// What [`wire_stack`] keeps of a kind: the same whatever the count.
fn read_stack(stack: &Stack) -> ItemStack {
    let mut wire = ItemStack::new(stack.kind.item, stack.count);
    let Some(components) = stack.kind.components() else {
        return wire;
    };
    wire.read_components(components);
    texts::settle(&mut wire);
    // Every item has an empty lore of its own: a patch which says the same is none.
    wire.added
        .retain(|component| !matches!(component, Component::Lore(lines) if lines.is_empty()));
    // Transient, so not read as the others: the client draws the preview of a cartography table
    // from it.
    if let Some(Tag::Int(post)) = stack.component(menu::PENDING) {
        wire.added.push(Component::MapPostProcessing(VarInt(*post)));
        wire.added.sort_by_key(|component| component.kind().id());
    }
    wire
}
/// Removes the components of the largest stacks as long as their total exceeds `limit` bytes.
/// Vanilla sends anyway and the connection drops: the player could no longer join.
/// Returns one bit per stack it cut down.
pub(crate) fn fit(items: &mut [ItemStack], limit: usize) -> Result<u128, Error> {
    let size = |item: &ItemStack| {
        let mut bytes = Vec::new();
        item.encode(&mut bytes).map(|()| bytes.len())
    };
    let mut sizes = items.iter().map(size).collect::<Result<Vec<_>, _>>()?;
    let mut total: usize = sizes.iter().sum();
    let mut stripped = 0u128;
    while total > limit {
        let Some(largest) = (0..items.len())
            .filter(|&i| !items[i].added.is_empty() || !items[i].removed.is_empty())
            .max_by_key(|&i| sizes[i])
        else {
            break;
        };
        items[largest] = ItemStack::new(items[largest].item, items[largest].count);
        total -= sizes[largest];
        sizes[largest] = size(&items[largest])?;
        total += sizes[largest];
        stripped |= 1 << largest;
    }
    if stripped != 0 {
        let count = stripped.count_ones();
        log::warn!("Inventory too large to send: components of {count} item stacks left out");
    }
    Ok(stripped)
}

mod bounds;
mod clear;
mod creative;
mod menu;
pub(crate) use menu::{MapFacts, PENDING, Post, curse, hover_name, levels};
mod stack;
pub(crate) mod texts;
/// Whether `item` is in the item tag `tag`.
pub(crate) fn item_tagged(item: Item, tag: &str) -> bool {
    let items = TAGS.iter().find(|t| t.registry == "minecraft:item");
    let ids = items.and_then(|t| t.tags.iter().find(|t| t.0 == tag));
    ids.is_some_and(|t| t.1.contains(&item.id()))
}

#[cfg(test)]
mod tests;
