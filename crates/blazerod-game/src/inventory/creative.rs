//! The stack a creative client puts in its inventory (`set_creative_mode_slot`): read in full
//! from its bytes, then written as the NBT of a player file, which is what the inventory keeps.

use super::texts::Verdict;
use std::sync::atomic::AtomicUsize;
use std::sync::{Arc, LazyLock};

use blazerod_data::{DataComponentType, Item};
use blazerod_nbt::{Compound, JavaString, MAX_DEPTH, Tag};
use blazerod_protocol::play::item::{ItemStack, UntrustedStack};
use blazerod_protocol::{Encode, Error};

use super::menu::{GRIDS, MENU_SLOTS, index};
use super::stack::Kind;
use super::{Inventory, MAX_CONTENT, Slot, Stack, wire_stack};
use crate::MAX_KEPT_DEPTH;
use crate::player::{codec_int, identifier};

/// What a creative client asks a slot to hold.
#[derive(Debug, Clone, PartialEq)]
pub enum Creative {
    /// Nothing, or a stack.
    Set(Option<Stack>),
    /// A count above the stack size: vanilla does nothing.
    Ignored,
    /// A stack that vanilla takes and this server cannot keep as it is: the client is sent its
    /// inventory again.
    Refused(Refusal),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// A component whose value is not read yet, or could not be kept.
    Component(DataComponentType),
    /// Larger than what can be sent back.
    TooLarge,
    /// Its NBT could not be read back from the player file.
    Unsavable,
}

/// `ItemStack.validatedStreamCodec`. To be called off the game thread.
///
/// # Errors
///
/// What vanilla disconnects for: a value that cannot be decoded, or that the file format
/// refuses. Also a stack over the value budget, which vanilla takes.
pub fn creative_stack(stack: &UntrustedStack) -> Result<Creative, Error> {
    let read = match stack.values()? {
        // A text which vanilla cannot read: it disconnects for one.
        Ok(read) if super::texts::settle(&mut read.clone()) == Verdict::NoText => {
            return Err(Error::MissingNbt);
        }
        Ok(read) => read,
        Err(kind) => return Ok(Creative::Refused(Refusal::Component(kind))),
    };
    if read.count <= 0 || read.item == Item::AIR {
        return Ok(Creative::Set(None));
    }
    let components = components_nbt(&read)?;
    let mut raw = Compound::new();
    raw.insert("id", text(read.item.name()));
    if !components.is_empty() {
        raw.insert("components", Tag::Compound(components));
    }
    let kept = Stack::new(read.item, read.count, raw);
    if kept.count > kept.kind.max {
        return Ok(Creative::Ignored);
    }
    kept.kind.form();
    Ok(match refusal(&read, &kept) {
        Some(refusal) => Creative::Refused(refusal),
        None => Creative::Set(Some(kept)),
    })
}

/// The components written in the data of a command, `None` if one of them is not read.
pub(crate) fn data_components(found: &Compound) -> Option<ItemStack> {
    // Any item: a component reads the same on all of them.
    let mut read = ItemStack::new(Item::STONE, 1);
    read.read_components(found);
    (read.added.len() + read.removed.len() == found.len()).then_some(read)
}

/// The stack of an item written in the data of a command (`ItemStack.CODEC`), kept as that of
/// a creative client is. `None` for one which vanilla cannot read, which it leaves out.
///
/// # Errors
///
/// A component which cannot be read, saved and sent back.
pub(crate) fn data_stack(entry: &Compound) -> Result<Option<Stack>, ()> {
    let name = entry.get("id").and_then(identifier);
    let item = name.and_then(|name| Item::from_name(name.as_str()));
    let count = entry.get("count").map_or(Some(1), codec_int);
    let count = count.filter(|count| (1..=99).contains(count));
    let (Some(item), Some(count)) = (item.filter(|&item| item != Item::AIR), count) else {
        return Ok(None);
    };
    let mut read = match entry.get("components") {
        None => ItemStack::new(item, count),
        Some(Tag::Compound(found)) => data_components(found).ok_or(())?,
        Some(_) => return Ok(None),
    };
    (read.item, read.count) = (item, count);
    let mut raw = Compound::new();
    raw.insert("id", text(item.name()));
    let components = read.write_components().ok_or(())?;
    if !components.is_empty() {
        raw.insert("components", Tag::Compound(components));
    }
    let kept = Stack::new(item, count, raw);
    match refusal(&read, &kept) {
        Some(_) => Err(()),
        None => Ok(Some(kept)),
    }
}

/// The `components` entry of a file (`DataComponentPatch.CODEC`).
fn components_nbt(stack: &ItemStack) -> Result<Compound, Error> {
    // `ItemStack.CODEC` refuses to write what is out of the bounds of the file.
    stack
        .write_components()
        .ok_or(Error::UnknownVariant(stack.item.id().into()))
}

/// What the client is sent of a stack, as the file would write it: what it sends back when it
/// moves that stack.
#[derive(Debug)]
pub(super) struct Form {
    /// The components sent, if they are not those of the stack: nothing is missing otherwise.
    other: Option<Compound>,
}

impl Form {
    pub(super) fn is_full(&self) -> bool {
        self.other.is_none()
    }
}

impl Kind {
    pub(super) fn form(&self) -> &Form {
        self.form.get_or_init(|| {
            let held = match self.raw.get("components") {
                None => Some(&*EMPTY),
                Some(Tag::Compound(held)) => Some(held),
                Some(_) => None,
            };
            let sent = wire_stack(&Stack {
                count: 1,
                kind: Arc::new(Kind::new(self.item, self.raw.clone())),
            });
            let components = components_nbt(&sent);
            let full = components.is_ok() && components.as_ref().ok() == held;
            Form {
                other: (!full).then(|| components.unwrap_or_default()),
            }
        })
    }

    /// The components the client is sent.
    fn sent(&self) -> &Compound {
        let other = self.form().other.as_ref();
        other.unwrap_or_else(|| components_in(&self.raw))
    }
}

static EMPTY: LazyLock<Compound> = LazyLock::new(Compound::new);

fn components_in(raw: &Compound) -> &Compound {
    match raw.get("components") {
        Some(Tag::Compound(components)) => components,
        _ => &EMPTY,
    }
}

impl Stack {
    /// Whether the client may hold less than this stack: `stripped` if its components were left
    /// out of what was sent, to fit in a frame.
    fn partial(&self, stripped: bool) -> bool {
        !self.kind.form().is_full()
            || stripped && !components_in(&self.kind.raw).is_empty()
            // A new copy of it is refused: the server's own is what moves.
            || too_deep(self)
    }

    /// Whether `asked` is the copy a client has of this stack, the count aside.
    fn seen_as(&self, asked: &Stack, stripped: bool) -> bool {
        let asked_for = components_in(&asked.kind.raw);
        self.kind.item == asked.kind.item
            && (self.kind.sent() == asked_for || stripped && asked_for.is_empty())
    }
}

fn too_deep(stack: &Stack) -> bool {
    stack.kind.raw.nests_more_than(MAX_KEPT_DEPTH)
}

/// The stacks a creative client has taken from their slot while it only had a partial copy of
/// them: when it puts such a copy somewhere, the whole stack is put there. Without this, moving
/// a stack in creative would cut it down to what the client was sent.
#[derive(Debug, Default)]
pub(crate) struct Originals {
    /// The stack and whether it was sent without its components, the latest last.
    kept: Vec<(Stack, bool)>,
    /// One bit per inventory slot where the client put its own copy since its last tick.
    placed: u64,
    /// The bytes of the stacks held for this player: inventory, cursor and these originals.
    held: Arc<AtomicUsize>,
    /// Whether the stacks the player already had are in `held`.
    counted: bool,
}

/// The bytes a client may make the server hold. A stack of the creative menu takes 2 KB at
/// most: see `docs/ARCHITECTURE.md`.
const HELD_BUDGET: usize = 32 << 20;

/// One per slot of the menu.
const ORIGINALS: usize = MENU_SLOTS;

impl Originals {
    /// Counts, once, what the player already holds, whatever its size.
    fn count(&mut self, inventory: &Inventory) {
        if std::mem::replace(&mut self.counted, true) {
            return;
        }
        let slots = inventory.slots.iter().filter_map(|slot| match slot {
            Slot::Stack(stack) => Some(stack),
            _ => None,
        });
        for stack in slots.chain(&inventory.cursor) {
            stack.kind.charge(&self.held, usize::MAX);
        }
    }

    /// The client's tick is over: the two packets of a swap are in the same one.
    pub(crate) fn end_tick(&mut self) {
        self.placed = 0;
    }

    fn take(&mut self, asked: &Stack) -> Option<Stack> {
        let found = self
            .kept
            .iter()
            .rposition(|(held, stripped)| held.seen_as(asked, *stripped))?;
        Some(self.kept.remove(found).0.with_count(asked.count))
    }

    fn keep(&mut self, stack: Stack, stripped: bool) {
        self.kept
            .retain(|(held, _)| !Arc::ptr_eq(&held.kind, &stack.kind));
        if self.kept.len() == ORIGINALS {
            self.kept.remove(0);
        }
        self.kept.push((stack, stripped));
    }
}

/// Why `kept` would not be what the client asked for.
fn refusal(read: &ItemStack, kept: &Stack) -> Option<Refusal> {
    // What the server would send back, and later show to others, must hold every component.
    let wire = wire_stack(kept);
    let lost = read
        .added
        .iter()
        .find(|c| !wire.added.iter().any(|w| w.kind() == c.kind()));
    if let Some(lost) = lost {
        return Some(Refusal::Component(lost.kind()));
    }
    let mut bytes = Vec::new();
    if wire.encode(&mut bytes).is_err() || bytes.len() > MAX_CONTENT {
        return Some(Refusal::TooLarge);
    }
    // At the depth it has in the player file: a string too long or a value too deep would
    // lose the whole file.
    let mut file = Compound::new();
    file.insert("Inventory", Tag::List(vec![Tag::Compound(kept.entry())]));
    bytes.clear();
    let readable = blazerod_nbt::write_network(Some(&Tag::Compound(file)), &mut bytes).is_ok()
        && blazerod_nbt::read_network_limited(&bytes, u64::MAX, MAX_DEPTH).is_ok();
    (!readable).then_some(Refusal::Unsavable)
}

fn text(value: &str) -> Tag {
    Tag::String(JavaString::from_units(value.encode_utf16()))
}

impl Inventory {
    /// Puts what the creative client asks in menu slot `menu` (`Slot.setByPlayer`), `stripped`
    /// having one bit per menu slot sent without its components. False, changing nothing, for a
    /// slot this server does not keep (crafting) or cannot write, or a new stack over the
    /// bytes a player may hold.
    pub(crate) fn creative_set(
        &mut self,
        menu: usize,
        asked: Option<Stack>,
        stripped: u64,
        originals: &mut Originals,
    ) -> bool {
        let grid = self.slots[GRIDS[0].cells.clone()].to_vec();
        let set = self.set_from_client(menu, asked, stripped, originals);
        // A grid slot, or a whole stack put back in one.
        if self.slots[GRIDS[0].cells.clone()] != grid[..] {
            self.refresh_result(&GRIDS[0]);
        }
        set
    }

    fn set_from_client(
        &mut self,
        menu: usize,
        asked: Option<Stack>,
        stripped: u64,
        originals: &mut Originals,
    ) -> bool {
        let Some(slot) = index(menu) else {
            return false;
        };
        if self.fixed(slot) {
            return false;
        }
        let stripped = stripped & (1 << menu) != 0;
        let held = match &self.slots[slot] {
            Slot::Stack(held) => Some(held.clone()),
            _ => None,
        };
        if let (Some(held), Some(asked)) = (&held, &asked)
            && held.seen_as(asked, stripped)
        {
            // As far as the client can tell, the same stack: only the count changes.
            self.slots[slot] = Slot::Stack(held.with_count(asked.count));
            return true;
        }
        originals.count(self);
        let mut copy = false;
        let stack = match asked {
            None => None,
            Some(asked) => Some(match originals.take(&asked) {
                Some(original) => original,
                None => {
                    let mut new = asked;
                    self.adopt(&mut new);
                    if too_deep(&new) && !self.shares(&new) {
                        return false;
                    }
                    if !new.kind.charge(&originals.held, HELD_BUDGET) {
                        return false;
                    }
                    copy = true;
                    new
                }
            }),
        };
        originals.placed &= !(1 << slot);
        if let Some(held) = held.filter(|held| held.partial(stripped)) {
            self.restore(held, stripped, originals);
        }
        self.slots[slot] = match stack {
            Some(stack) => {
                originals.placed |= u64::from(copy) << slot;
                Slot::Stack(stack)
            }
            None => Slot::Empty,
        };
        true
    }

    /// What to throw when the creative client drops its stack `asked`, counted as what it puts
    /// in a slot is. If `asked` is its copy of a stack it only has a part of, the whole stack is
    /// thrown, and stays remembered: it may be dropped one by one. None over the budget.
    pub(crate) fn creative_drop(
        &mut self,
        asked: Stack,
        originals: &mut Originals,
    ) -> Option<Stack> {
        originals.count(self);
        let kept = originals.kept.iter().rev();
        let kept = kept
            .filter(|(held, stripped)| held.seen_as(&asked, *stripped))
            .map(|(held, _)| held);
        let slots = self.slots.iter().filter_map(|slot| match slot {
            Slot::Stack(held) if held.partial(false) && held.seen_as(&asked, false) => Some(held),
            _ => None,
        });
        if let Some(whole) = kept.chain(slots).next() {
            return Some(whole.with_count(asked.count));
        }
        let mut new = asked;
        self.adopt(&mut new);
        if too_deep(&new) && !self.shares(&new) {
            return None;
        }
        new.kind.charge(&originals.held, HELD_BUDGET).then_some(new)
    }

    /// Whether `stack` is a copy of one which the player has in a slot or on the cursor.
    fn shares(&self, stack: &Stack) -> bool {
        let slots = self.slots.iter().filter_map(|slot| match slot {
            Slot::Stack(held) => Some(held),
            _ => None,
        });
        slots
            .chain(&self.cursor)
            .any(|held| Arc::ptr_eq(&held.kind, &stack.kind))
    }

    /// `held` leaves its slot. If the client already put its copy elsewhere, in the same tick
    /// (a swap, whose other packet came first), the copy becomes the whole stack.
    fn restore(&mut self, held: Stack, stripped: bool, originals: &mut Originals) {
        // A creative placement is among the slots of `Inventory`, never in an open container.
        let bits = u64::BITS as usize;
        for (slot, there) in self.slots.iter_mut().enumerate().take(bits) {
            if originals.placed & (1 << slot) == 0 {
                continue;
            }
            if let Slot::Stack(copy) = there
                && held.seen_as(copy, stripped)
            {
                *there = Slot::Stack(held.with_count(copy.count));
                originals.placed &= !(1 << slot);
                return;
            }
        }
        originals.keep(held, stripped);
    }
}

#[cfg(test)]
mod tests {
    use blazerod_protocol::play::item::Component;
    use blazerod_protocol::play::serverbound::ContainerInput;
    use blazerod_protocol::{Encode, VarInt};

    use super::*;
    use crate::inventory::{Clicker, SLOTS};

    fn item(name: &str) -> Item {
        Item::from_name(name).unwrap()
    }

    /// A stack as a client writes it: each value behind its length.
    fn ask(
        name: &str,
        count: i32,
        added: &[(DataComponentType, &[u8])],
    ) -> Result<Creative, Error> {
        let mut bytes = Vec::new();
        for (kind, value) in added {
            VarInt(kind.id().into()).encode(&mut bytes).unwrap();
            VarInt(value.len() as i32).encode(&mut bytes).unwrap();
            bytes.extend_from_slice(value);
        }
        creative_stack(&UntrustedStack {
            count,
            item: item(name),
            added: added.len() as i32,
            removed: 0,
            components: &bytes,
        })
    }

    fn kept(name: &str, count: i32, added: &[(DataComponentType, &[u8])]) -> Stack {
        match ask(name, count, added) {
            Ok(Creative::Set(Some(stack))) => stack,
            other => panic!("{other:?}"),
        }
    }

    use DataComponentType as Kind;

    #[test]
    fn a_stack_is_kept_as_the_nbt_of_a_file() {
        // Trailing bytes of a value are ignored, as vanilla does.
        let stack = kept("minecraft:diamond_sword", 1, &[(Kind::DAMAGE, &[5, 9])]);
        let mut components = Compound::new();
        components.insert("minecraft:damage", Tag::Int(5));
        let mut raw = Compound::new();
        raw.insert("id", text("minecraft:diamond_sword"));
        raw.insert("components", Tag::Compound(components));
        assert_eq!(stack.entry().get("components"), raw.get("components"));
        assert_eq!(stack.count, 1);
        // Sent back as asked.
        let wire = wire_stack(&stack);
        assert_eq!(wire.added, [Component::Damage(VarInt(5))]);
    }

    #[test]
    fn empty_and_oversized_counts() {
        assert_eq!(ask("minecraft:air", 1, &[]), Ok(Creative::Set(None)));
        assert_eq!(ask("minecraft:stone", 0, &[]), Ok(Creative::Set(None)));
        assert_eq!(kept("minecraft:stone", 64, &[]).count, 64);
        assert_eq!(ask("minecraft:stone", 65, &[]), Ok(Creative::Ignored));
        let one: &[(DataComponentType, &[u8])] = &[(Kind::MAX_STACK_SIZE, &[1])];
        assert_eq!(ask("minecraft:stone", 2, one), Ok(Creative::Ignored));
    }

    #[test]
    fn what_vanilla_cannot_read_or_save_is_an_error() {
        for (kind, value) in [
            // Cut short.
            (Kind::DAMAGE, &[][..]),
            // Out of the bounds of the file format.
            (Kind::MAX_STACK_SIZE, &[100]),
            (Kind::DAMAGE, &[0xff, 0xff, 0xff, 0xff, 0x0f]),
            // Not an enchantment, and a level of 0.
            (Kind::ENCHANTMENTS, &[1, 99, 1]),
            (Kind::ENCHANTMENTS, &[1, 0, 0]),
            // Not a compound.
            (Kind::CUSTOM_DATA, &[1, 0]),
        ] {
            let asked = ask("minecraft:stone", 1, &[(kind, value)]);
            assert!(asked.is_err(), "{} {asked:?}", kind.name());
        }
    }

    #[test]
    fn a_removal_is_kept_unless_the_component_is_transient() {
        let removed = |kind: DataComponentType| {
            let bytes = [kind.id() as u8];
            creative_stack(&UntrustedStack {
                count: 1,
                item: item("minecraft:stone"),
                added: 0,
                removed: 1,
                components: &bytes,
            })
        };
        let Ok(Creative::Set(Some(stack))) = removed(Kind::LORE) else {
            panic!("not kept");
        };
        assert_eq!(wire_stack(&stack).removed, [Kind::LORE]);
        assert!(removed(Kind::CREATIVE_SLOT_LOCK).is_err());
    }

    /// An inventory whose first hotbar slots hold stones, each with one component.
    fn holding(held: &[(&str, Tag)]) -> Inventory {
        let mut inventory = Inventory::read(&Compound::new());
        for (slot, (name, value)) in held.iter().enumerate() {
            let mut components = Compound::new();
            components.insert(*name, value.clone());
            let mut raw = Compound::new();
            raw.insert("id", text("minecraft:stone"));
            raw.insert("components", Tag::Compound(components));
            inventory.slots[slot] = Slot::Stack(Stack::new(item("minecraft:stone"), 1, raw));
        }
        inventory
    }

    /// The components of the stack in inventory slot `slot`, and its count.
    fn at(inventory: &Inventory, slot: usize) -> Option<(Compound, i32)> {
        match &inventory.slots[slot] {
            Slot::Stack(stack) => Some((components_in(&stack.kind.raw).clone(), stack.count)),
            _ => None,
        }
    }

    /// Menu slot 36 is inventory slot 0.
    fn set(
        inventory: &mut Inventory,
        originals: &mut Originals,
        slot: usize,
        asked: Option<&Stack>,
    ) {
        assert!(inventory.creative_set(36 + slot, asked.cloned(), 0, originals));
    }

    const MIB: usize = 1 << 20;

    /// A stack of a little over 1 MiB, different for each `id`. With `unread`, it also has a
    /// component the client is not sent.
    fn heavy(id: i8, unread: bool) -> Stack {
        let mut data = Compound::new();
        data.insert("bytes", Tag::ByteArray(vec![id; MIB]));
        let mut components = Compound::new();
        components.insert("minecraft:custom_data", Tag::Compound(data));
        if unread {
            components.insert("minecraft:lodestone_tracker", text("x"));
        }
        let mut raw = Compound::new();
        raw.insert("id", text("minecraft:stone"));
        raw.insert("components", Tag::Compound(components));
        Stack::new(item("minecraft:stone"), 1, raw)
    }

    fn held_bytes(originals: &Originals) -> usize {
        originals.held.load(std::sync::atomic::Ordering::Relaxed)
    }

    /// Puts `asked` in menu slot `menu`.
    fn give(
        inventory: &mut Inventory,
        originals: &mut Originals,
        menu: usize,
        asked: Stack,
    ) -> bool {
        inventory.creative_set(menu, Some(asked), 0, originals)
    }

    #[test]
    fn a_player_holds_a_bounded_number_of_bytes() {
        let (mut inventory, mut originals) = (holding(&[]), Originals::default());
        let kept: Vec<bool> = (9..45)
            .map(|menu| {
                give(
                    &mut inventory,
                    &mut originals,
                    menu,
                    heavy(menu as i8, false),
                )
            })
            .collect();
        // 31 stacks of a little over 1 MiB fit in 32 MiB.
        assert_eq!(kept.iter().filter(|&&kept| kept).count(), 31);
        assert!(kept[..31].iter().all(|&kept| kept));
        assert!(held_bytes(&originals) <= HELD_BUDGET);
        // A refused stack changes nothing.
        assert!(at(&inventory, 8).is_none());
        // Emptying a slot frees what it held.
        assert!(inventory.creative_set(9, None, 0, &mut originals));
        assert!(held_bytes(&originals) <= HELD_BUDGET - MIB);
        assert!(give(&mut inventory, &mut originals, 44, heavy(100, false)));
    }

    /// What a special recipe builds from a held stack is held too, whichever input it is.
    #[test]
    fn a_pot_or_a_rocket_made_of_held_stacks_counts_as_held() {
        let marked = |name: &str, components: Compound| {
            let mut raw = Compound::new();
            raw.insert("id", text(name));
            raw.insert("components", Tag::Compound(components));
            Slot::Stack(Stack::new(item(name), 1, raw))
        };
        let plain = |name: &str| Slot::Stack(Stack::plain(item(name), 1));
        let mut named = Compound::new();
        named.insert("minecraft:lodestone_tracker", text("x"));
        let mut pot = vec![Slot::Empty; 9];
        for at in [1, 3, 5] {
            pot[at] = plain("minecraft:brick");
        }
        pot[7] = marked("minecraft:brick", named);
        let mut explosion = Compound::new();
        explosion.insert("shape", text("star"));
        let mut blast = Compound::new();
        blast.insert("minecraft:firework_explosion", Tag::Compound(explosion));
        let rocket = vec![
            plain("minecraft:paper"),
            plain("minecraft:gunpowder"),
            marked("minecraft:firework_star", blast),
            Slot::Empty,
        ];
        for (width, slots, held) in [(3, pot, 7), (2, rocket, 2)] {
            let originals = Originals::default();
            let Slot::Stack(input) = &slots[held] else {
                unreachable!();
            };
            assert!(input.kind.charge(&originals.held, usize::MAX));
            let before = held_bytes(&originals);
            let made = crate::crafting::craft(width, &slots).unwrap().result();
            assert!(held_bytes(&originals) > before);
            drop(made);
            assert_eq!(held_bytes(&originals), before);
        }
    }

    #[test]
    fn originals_count_and_are_never_dropped_for_the_budget() {
        let (mut inventory, mut originals) = (holding(&[]), Originals::default());
        // What the server had is counted whatever it weighs.
        for (slot, held) in inventory.slots.iter_mut().enumerate().take(36) {
            *held = Slot::Stack(heavy(slot as i8, true));
        }
        let whole = components_in(&heavy(0, true).kind.raw).clone();
        assert!(!give(&mut inventory, &mut originals, 45, heavy(100, false)));
        let full = held_bytes(&originals);
        assert!(full > HELD_BUDGET);
        // Destroyed, the first one is remembered: the client had it only in part.
        set(&mut inventory, &mut originals, 0, None);
        originals.end_tick();
        assert_eq!(held_bytes(&originals), full);
        // Nothing new is taken, and what was remembered still comes back whole.
        assert!(!give(&mut inventory, &mut originals, 45, heavy(100, false)));
        set(&mut inventory, &mut originals, 3, Some(&heavy(0, false)));
        assert_eq!(at(&inventory, 3), Some((whole, 1)));
    }

    #[test]
    fn the_stacks_of_a_player_file_are_counted() {
        let (mut inventory, mut originals) = (holding(&[]), Originals::default());
        for (slot, held) in inventory.slots.iter_mut().enumerate().take(33) {
            *held = Slot::Stack(heavy(slot as i8, false));
        }
        // A small stack of the creative menu is refused too, until there is room again.
        let stone = kept("minecraft:stone", 1, &[]);
        assert!(!give(&mut inventory, &mut originals, 45, stone.clone()));
        set(&mut inventory, &mut originals, 0, None);
        set(&mut inventory, &mut originals, 1, None);
        assert!(give(&mut inventory, &mut originals, 45, stone));
    }

    /// A creative client which throws its partial copy of a stack throws the whole stack, whether
    /// the stack is still in a slot or has left it.
    #[test]
    fn a_thrown_copy_is_the_whole_stack() {
        let (mut inventory, mut originals) = (holding(&[]), Originals::default());
        inventory.slots[0] = Slot::Stack(heavy(1, true));
        let whole = components_in(&heavy(1, true).kind.raw).clone();
        let throw = |inventory: &mut Inventory, originals: &mut Originals| {
            let copy = heavy(1, false).with_count(5);
            let thrown = inventory.creative_drop(copy, originals).unwrap();
            (components_in(&thrown.kind.raw).clone(), thrown.count)
        };
        // Still in its slot.
        assert_eq!(throw(&mut inventory, &mut originals), (whole.clone(), 5));
        // Destroyed: the client had it only in part, so it is remembered.
        set(&mut inventory, &mut originals, 0, None);
        originals.end_tick();
        assert_eq!(throw(&mut inventory, &mut originals), (whole, 5));
    }

    #[test]
    fn a_throw_counts_what_the_player_already_holds() {
        let (mut inventory, mut originals) = (holding(&[]), Originals::default());
        for (slot, held) in inventory.slots.iter_mut().enumerate().take(33) {
            *held = Slot::Stack(heavy(slot as i8, false));
        }
        // The first thing this client does is to throw: there is no room for it.
        let stone = kept("minecraft:stone", 1, &[]);
        assert!(inventory.creative_drop(stone, &mut originals).is_none());
    }

    #[test]
    fn the_stacks_held_by_a_stack_are_counted() {
        let (mut inventory, mut originals) = (holding(&[]), Originals::default());
        let mut held = Compound::new();
        held.insert("slot", Tag::Int(0));
        held.insert("item", Tag::Compound(heavy(1, false).kind.raw.clone()));
        let mut components = Compound::new();
        components.insert("minecraft:container", Tag::List(vec![Tag::Compound(held)]));
        let mut raw = Compound::new();
        raw.insert("id", text("minecraft:shulker_box"));
        raw.insert("components", Tag::Compound(components));
        let shulker = Stack::new(item("minecraft:shulker_box"), 1, raw);
        assert!(give(&mut inventory, &mut originals, 36, shulker));
        assert!(held_bytes(&originals) > MIB);
    }

    #[test]
    fn a_partial_copy_moved_by_the_client_brings_the_whole_stack() {
        let renamed = || ("minecraft:lodestone_tracker", text("x"));
        let whole = at(&holding(&[renamed()]), 0).unwrap().0;
        // What the client has of it: a stone, and `count` of them.
        let copy = kept("minecraft:stone", 1, &[]);
        let three = kept("minecraft:stone", 3, &[]);
        let (mut inventory, mut originals) = (holding(&[renamed()]), Originals::default());
        // Picked up, then put down elsewhere, then copied.
        set(&mut inventory, &mut originals, 0, None);
        assert_eq!(at(&inventory, 0), None);
        originals.end_tick();
        set(&mut inventory, &mut originals, 4, Some(&three));
        assert_eq!(at(&inventory, 4), Some((whole.clone(), 3)));
        set(&mut inventory, &mut originals, 4, Some(&copy));
        assert_eq!(at(&inventory, 4), Some((whole.clone(), 1)));
        // Once found it is no longer remembered: the next copy is a plain stone.
        set(&mut inventory, &mut originals, 5, Some(&copy));
        assert_eq!(at(&inventory, 5), Some((Compound::new(), 1)));
    }

    #[test]
    fn a_swap_keeps_both_stacks_in_either_order() {
        let held = [
            ("minecraft:lodestone_tracker", text("x")),
            ("minecraft:repair_cost", Tag::Int(2)),
        ];
        let before = holding(&held);
        // The client has a plain stone, and the second stack in full.
        let copies = [
            kept("minecraft:stone", 1, &[]),
            kept("minecraft:stone", 1, &[(Kind::REPAIR_COST, &[2])]),
        ];
        for order in [[0, 1], [1, 0]] {
            let (mut inventory, mut originals) = (before.clone(), Originals::default());
            for slot in order {
                set(
                    &mut inventory,
                    &mut originals,
                    slot,
                    Some(&copies[1 - slot]),
                );
            }
            assert_eq!(at(&inventory, 0), at(&before, 1), "{order:?}");
            assert_eq!(at(&inventory, 1), at(&before, 0), "{order:?}");
        }
    }

    /// A container holding a stone with one component.
    fn shulker(held: &str, value: Tag) -> Tag {
        let mut components = Compound::new();
        components.insert(held, value);
        let mut inner = Compound::new();
        inner.insert("id", text("minecraft:stone"));
        inner.insert("components", Tag::Compound(components));
        let mut slot = Compound::new();
        slot.insert("slot", Tag::Int(0));
        slot.insert("item", Tag::Compound(inner));
        Tag::List(vec![Tag::Compound(slot)])
    }

    #[test]
    fn a_held_stack_sent_in_part_makes_its_holder_partial() {
        let renamed = shulker("minecraft:lodestone_tracker", text("x"));
        let worn = shulker("minecraft:damage", Tag::Int(1));
        for (held, partial) in [(renamed, true), (worn, false)] {
            let inventory = holding(&[("minecraft:container", held)]);
            let Slot::Stack(stack) = &inventory.slots[0] else {
                panic!("no stack");
            };
            assert_eq!(stack.partial(false), partial);
        }
    }

    #[test]
    fn a_stripped_stack_is_found_again_from_its_bare_copy() {
        let mut inventory = holding(&[("minecraft:repair_cost", Tag::Int(2))]);
        let (before, mut originals) = (inventory.clone(), Originals::default());
        // Sent without its components: the client moves a bare stone.
        let bare = Some(kept("minecraft:stone", 1, &[]));
        assert!(inventory.creative_set(36, None, 1 << 36, &mut originals));
        assert!(inventory.creative_set(37, bare, 0, &mut originals));
        assert_eq!(at(&inventory, 1), at(&before, 0));
    }

    /// The grid is filled like any slot, and what is crafted there stays counted.
    #[test]
    fn a_grid_filled_by_the_client_shows_a_result_that_stays_counted() {
        let (mut inventory, mut originals) = (holding(&[]), Originals::default());
        let mut bundle = heavy(1, false);
        let mut raw = bundle.kind.raw.clone();
        raw.insert("id", text("minecraft:bundle"));
        bundle = Stack::new(item("minecraft:bundle"), 1, raw);
        let dye = kept("minecraft:white_dye", 1, &[]);
        assert!(give(&mut inventory, &mut originals, 1, bundle));
        assert!(give(&mut inventory, &mut originals, 2, dye));
        let Some(Slot::Stack(result)) = inventory.slots.get(SLOTS) else {
            panic!("no result");
        };
        assert_eq!(result.kind.item, item("minecraft:white_bundle"));
        // The result has its own copy of the components, taken or not.
        assert!(held_bytes(&originals) > 2 * MIB);
        let who = Clicker {
            selected: 0,
            creative: true,
            infinite: true,
        };
        inventory.click(0, 0, ContainerInput::Pickup, who);
        assert!(inventory.cursor.is_some());
        assert!((MIB..2 * MIB).contains(&held_bytes(&originals)));
        // Emptying the grid takes the result away.
        assert!(give(&mut inventory, &mut originals, 1, heavy(2, false)));
        assert!(inventory.creative_set(1, None, 0, &mut originals));
        assert_eq!(inventory.slots[SLOTS], Slot::Empty);
    }

    #[test]
    fn a_slot_that_cannot_be_written_is_left_alone() {
        let mut file = Compound::new();
        let mut entry = Compound::new();
        entry.insert("Slot", Tag::Byte(0));
        entry.insert("id", text("mod:thing"));
        file.insert("Inventory", Tag::List(vec![Tag::Compound(entry)]));
        let mut inventory = Inventory::read(&file);
        let before = inventory.clone();
        for asked in [None, Some(kept("minecraft:stone", 1, &[]))] {
            assert!(!inventory.creative_set(36, asked, 0, &mut Originals::default()));
            assert_eq!(inventory, before);
        }
    }

    #[test]
    fn a_stack_that_would_not_be_sent_back_whole_is_refused() {
        // A component read from the client and missing from what would be sent.
        let mut read = ItemStack::new(item("minecraft:stone"), 1);
        read.added.push(Component::RepairCost(VarInt(2)));
        let plain = kept("minecraft:stone", 1, &[]);
        assert_eq!(
            refusal(&read, &plain),
            Some(Refusal::Component(Kind::REPAIR_COST))
        );
        // Two values of 1.2 MB: each within its quota, together over a frame.
        let mut data = vec![10, 7, 0, 1, b'a'];
        data.extend(1_200_000u32.to_be_bytes());
        data.resize(data.len() + 1_200_000 + 1, 0);
        let mut model = vec![0, 0];
        VarInt(40).encode(&mut model).unwrap();
        for _ in 0..40 {
            VarInt(30_000).encode(&mut model).unwrap();
            model.extend([b'a'; 30_000]);
        }
        model.push(0);
        let both: &[(DataComponentType, &[u8])] = &[
            (Kind::CUSTOM_DATA, &data),
            (Kind::CUSTOM_MODEL_DATA, &model),
        ];
        assert_eq!(
            ask("minecraft:stone", 1, both),
            Ok(Creative::Refused(Refusal::TooLarge))
        );
    }

    #[test]
    fn equal_stacks_have_one_kind_whatever_the_order_of_their_keys() {
        let stack = |keys: [&str; 2]| {
            let mut components = Compound::new();
            for key in keys {
                components.insert(key, Tag::Int(1));
            }
            let mut raw = Compound::new();
            raw.insert("components", Tag::Compound(components));
            Stack::new(item("minecraft:stone"), 1, raw)
        };
        let first = stack(["a", "b"]);
        assert_eq!(first, stack(["b", "a"]));
        assert_ne!(first, stack(["a", "c"]));
        assert!(first.kind.weight > 4);
    }

    #[test]
    fn the_stacks_of_a_container_are_kept_or_the_whole_stack_is_refused() {
        // One filled slot: stone, `count` of them, with one component.
        let held = |count: u8, kind: DataComponentType, value: &[u8]| {
            let mut bytes = vec![1, 1, item("minecraft:stone").id() as u8, count, 1, 0];
            bytes.push(kind.id() as u8);
            bytes.extend_from_slice(value);
            ask("minecraft:shulker_box", 1, &[(Kind::CONTAINER, &bytes)])
        };
        let Ok(Creative::Set(Some(stack))) = held(2, Kind::DAMAGE, &[3]) else {
            panic!("not kept");
        };
        assert_eq!(wire_stack(&stack).added[0].kind(), Kind::CONTAINER);
        // No length prefix here: what follows an unread value cannot be skipped.
        assert_eq!(
            held(1, Kind::LODESTONE_TRACKER, &[8, 0, 1, b'a']),
            Ok(Creative::Refused(Refusal::Component(
                Kind::LODESTONE_TRACKER
            )))
        );
        // A count that the file format refuses.
        assert!(held(100, Kind::DAMAGE, &[3]).is_err());
    }

    /// A name is taken as vanilla takes it, and one which is no text ends the connection.
    #[test]
    fn a_named_stack_of_the_creative_menu() {
        let name = |nbt: &[u8]| ask("minecraft:stone", 1, &[(Kind::CUSTOM_NAME, nbt)]);
        let Ok(Creative::Set(Some(stack))) = name(&[8, 0, 1, b'a']) else {
            panic!("not kept");
        };
        assert_eq!(wire_stack(&stack).added[0].kind(), Kind::CUSTOM_NAME);
        // A record with nothing of a text in it: `{"foo": 1b}`.
        assert!(name(&[10, 1, 0, 3, b'f', b'o', b'o', 1, 0]).is_err());
    }

    #[test]
    fn what_cannot_be_kept_is_refused() {
        let name: &[(DataComponentType, &[u8])] = &[(Kind::LODESTONE_TRACKER, &[8, 0, 1, b'a'])];
        assert_eq!(
            ask("minecraft:stone", 1, name),
            Ok(Creative::Refused(Refusal::Component(
                Kind::LODESTONE_TRACKER
            )))
        );
        // A compound nested to the depth a packet allows, too deep once in a player file.
        let mut deep = vec![10];
        for _ in 0..MAX_DEPTH - 1 {
            deep.extend([10, 0, 0]);
        }
        deep.resize(deep.len() + MAX_DEPTH, 0);
        let deep: &[(DataComponentType, &[u8])] = &[(Kind::CUSTOM_DATA, &deep)];
        assert_eq!(
            ask("minecraft:stone", 1, deep),
            Ok(Creative::Refused(Refusal::Unsavable))
        );
    }

    #[test]
    fn a_dropped_stack_is_counted_and_bounded() {
        let (mut inventory, mut originals) = (holding(&[]), Originals::default());
        // As in `a_player_holds_a_bounded_number_of_bytes`: what is thrown stays counted.
        let thrown: Vec<Stack> = (0..40)
            .map_while(|id| inventory.creative_drop(heavy(id, false), &mut originals))
            .collect();
        assert_eq!(thrown.len(), 31);
        assert!(held_bytes(&originals) > 31 << 20);
        drop(thrown);
        assert_eq!(held_bytes(&originals), 0);
    }

    /// A stick whose entry nests `levels` compounds: it, its components, then `custom_data`.
    fn nested(levels: usize) -> Stack {
        let below = levels - 3;
        let mut data = vec![10];
        for _ in 0..below {
            data.extend([10, 0, 0]);
        }
        data.resize(data.len() + below + 1, 0);
        kept("minecraft:stick", 1, &[(Kind::CUSTOM_DATA, &data)])
    }

    #[test]
    fn a_client_brings_no_stack_deeper_than_a_box_can_hold() {
        assert!(!too_deep(&nested(MAX_KEPT_DEPTH)));
        assert!(too_deep(&nested(MAX_KEPT_DEPTH + 1)));
        for (levels, taken) in [(MAX_KEPT_DEPTH, true), (MAX_KEPT_DEPTH + 1, false)] {
            let (mut inventory, mut originals) = (holding(&[]), Originals::default());
            let stack = Some(nested(levels));
            assert_eq!(inventory.creative_set(36, stack, 0, &mut originals), taken);
            assert_eq!(inventory.slots[0] != Slot::Empty, taken);
            let thrown = inventory.creative_drop(nested(levels + 1), &mut originals);
            assert_eq!(thrown.is_some(), levels < MAX_KEPT_DEPTH);
        }
    }

    /// One from an older file: the client moves it, throws it or copies it, it stays.
    #[test]
    fn a_deep_stack_already_held_does_not_vanish() {
        let deep = nested(MAX_KEPT_DEPTH + 1);
        let held = |inventory: &Inventory, slot: usize| match &inventory.slots[slot] {
            Slot::Stack(stack) => stack.kind == deep.kind,
            _ => false,
        };
        let holding = || {
            let (mut inventory, originals) = (holding(&[]), Originals::default());
            inventory.slots[0] = Slot::Stack(deep.clone());
            (inventory, originals)
        };
        let copy = || Some(nested(MAX_KEPT_DEPTH + 1));
        // Picked up, then put down.
        let (mut inventory, mut originals) = holding();
        assert!(inventory.creative_set(36, None, 0, &mut originals));
        originals.end_tick();
        assert!(inventory.creative_set(37, copy(), 0, &mut originals));
        assert!(held(&inventory, 1));
        // A swap whose other packet comes first.
        let (mut inventory, mut originals) = holding();
        assert!(inventory.creative_set(37, copy(), 0, &mut originals));
        assert!(inventory.creative_set(36, None, 0, &mut originals));
        assert!(held(&inventory, 1));
        // Thrown from the cursor.
        let (mut inventory, mut originals) = holding();
        assert!(inventory.creative_set(36, None, 0, &mut originals));
        let thrown = inventory.creative_drop(copy().unwrap(), &mut originals);
        assert!(thrown.is_some_and(|thrown| thrown.kind == deep.kind));
    }
}
