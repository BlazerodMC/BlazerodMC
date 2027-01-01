//! A stack: its count and what makes it equal to another, shared between equal stacks.
//!
//! Equality is stricter than vanilla's (`ItemStack.isSameItemSameComponents`): the file NBT must be
//! the same down to the type, without interpreting anything. Two stacks that differ only in how the
//! same component is written do not merge.

use std::hash::{BuildHasher, DefaultHasher, Hash, Hasher, RandomState};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, LazyLock, OnceLock};

use blazerod_data::{DataComponentType, Item};
use blazerod_nbt::{Compound, JavaString, Tag};
use blazerod_protocol::Identifier;
use blazerod_protocol::play::item::Component;

use crate::player::{codec_int, identifier, number};

/// The only vanilla enchantment with the `prevent_armor_change` effect (`Enchantments.bootstrap`).
const BINDING: &str = "minecraft:binding_curse";
/// The only vanilla enchantment with the `prevent_equipment_drop` effect.
const VANISHING: &str = "minecraft:vanishing_curse";

#[derive(Debug)]
pub struct Kind {
    pub item: Item,
    /// The file entry, without `Slot` or a valid count.
    pub raw: Compound,
    /// The components which are read, if not all those of `raw` are: see [`super::bounds`].
    read: Option<Compound>,
    /// `max_stack_size`, from the stack, otherwise from the item.
    pub max: i32,
    /// `isStackable`: stackable, and not damaged.
    pub stackable: bool,
    /// `Inventory.isUsableForCrafting`: a recipe of the book takes it. Neither damaged,
    /// enchanted nor renamed.
    pub(crate) plain: bool,
    /// The `slot` of `equippable`, if a player can wear it.
    pub equips: Option<String>,
    /// Carries the curse of binding.
    pub bound: bool,
    /// Carries the curse of vanishing.
    pub vanishes: bool,
    /// Carries `bundle_contents`, whose actions are not handled.
    pub bundle: bool,
    /// The `map_id` the stack shows.
    pub(crate) map: Option<i32>,
    /// Of `raw`, whatever its order: two kinds are compared in full only if it is the same.
    hash: u64,
    /// About the number of tags and bytes of `raw`: what handling the stack costs.
    pub weight: usize,
    /// About the memory `raw` takes, decoded.
    bytes: usize,
    /// What it counts for in the budget of the player it is held for.
    charge: OnceLock<Charge>,
    /// What the client is sent of `raw`, worked out once.
    pub(super) form: OnceLock<super::creative::Form>,
    /// The components as a client is sent them, read once: the texts of a book cost more to
    /// read than a menu may at each of its sends.
    pub(super) sent: OnceLock<blazerod_protocol::play::item::ItemStack>,
}

#[derive(Debug, Clone)]
pub struct Stack {
    pub count: i32,
    pub kind: Arc<Kind>,
}

impl PartialEq for Kind {
    fn eq(&self, other: &Self) -> bool {
        self.hash == other.hash && self.item == other.item && same_compound(&self.raw, &other.raw)
    }
}

impl PartialEq for Stack {
    fn eq(&self, other: &Self) -> bool {
        self.count == other.count
            && (Arc::ptr_eq(&self.kind, &other.kind) || self.kind == other.kind)
    }
}

impl Stack {
    /// Whether the stack itself sets the component `name` of the `minecraft` namespace.
    pub(crate) fn has_component(&self, name: &str) -> bool {
        let Some(components) = self.kind.components() else {
            return false;
        };
        components.iter().any(|(key, _)| {
            let key = key.to_string_lossy();
            key.strip_prefix("minecraft:").unwrap_or(&key) == name
        })
    }

    /// What the stack itself sets for the component `name` of the `minecraft` namespace.
    pub(crate) fn component(&self, name: &str) -> Option<&Tag> {
        let components = self.kind.components()?;
        let found = components.iter().find(|(key, _)| {
            let key = key.to_string_lossy();
            key.strip_prefix("minecraft:").unwrap_or(&key) == name
        });
        found.map(|(_, value)| value)
    }

    /// The component `name` as the stack patches it: `Some(None)` if removed.
    pub(crate) fn patch(&self, name: &str) -> Option<Option<&Tag>> {
        let components = self.kind.components()?;
        components.iter().find_map(|(key, value)| {
            let key = key.to_string_lossy();
            let (key, removed) = match key.strip_prefix('!') {
                Some(key) => (key, true),
                None => (&*key, false),
            };
            let found = key.strip_prefix("minecraft:").unwrap_or(key) == name;
            found.then(|| (!removed).then_some(value))
        })
    }

    /// `getDamageValue` and `getMaxDamage`; `None` if the stack does not wear out
    /// (`isDamageableItem`).
    pub(crate) fn durability(&self) -> Option<(i32, i32)> {
        let unbreakable = self.patch("unbreakable").flatten().is_some();
        self.wear().filter(|_| !unbreakable)
    }

    /// [`Self::durability`], of a stack which never wears too: what `repair_item` reads.
    pub(crate) fn wear(&self) -> Option<(i32, i32)> {
        let mut max = i32::from(self.kind.item.defaults().max_damage);
        let mut damage = (max > 0).then_some(0);
        if let Some(components) = self.kind.components() {
            for (key, value) in components.iter() {
                let key = key.to_string_lossy();
                let (name, removed) = match key.strip_prefix('!') {
                    Some(name) => (name, true),
                    None => (&*key, false),
                };
                let value = (!removed).then_some(value);
                match name.strip_prefix("minecraft:").unwrap_or(name) {
                    "max_damage" => max = value.and_then(codec_int).map_or(0, |v| v.max(0)),
                    "damage" => damage = value.and_then(codec_int),
                    _ => {}
                }
            }
        }
        let damage = damage.filter(|_| max > 0)?;
        Some((damage.clamp(0, max), max))
    }

    /// The same stack with this `damage` component.
    pub(crate) fn damaged(&self, damage: i32) -> Self {
        self.with_component("damage", Some(Tag::Int(damage)))
    }

    /// The same stack with this value for the component `name`, or without a patch of it.
    pub(crate) fn with_component(&self, name: &str, value: Option<Tag>) -> Self {
        let mut components = Compound::new();
        if let Some(Tag::Compound(old)) = self.kind.raw.get("components") {
            for (key, old) in old.iter() {
                let found = key.to_string_lossy();
                let found = found.strip_prefix('!').unwrap_or(&found);
                if found.strip_prefix("minecraft:").unwrap_or(found) != name {
                    components.insert(key.clone(), old.clone());
                }
            }
        }
        if let Some(value) = value {
            components.insert(format!("minecraft:{name}").as_str(), value);
        }
        let mut raw = Compound::new();
        for (key, value) in self.kind.raw.iter() {
            if key.as_bytes() != b"components" {
                raw.insert(key.clone(), value.clone());
            }
        }
        if !components.is_empty() {
            raw.insert("components", Tag::Compound(components));
        }
        Self::new(self.kind.item, self.count, raw)
    }

    /// Whether the stack sets or removes any component of its item. A field of an unexpected type
    /// counts as one.
    pub(crate) fn has_patch(&self) -> bool {
        match self.kind.raw.get("components") {
            Some(Tag::Compound(components)) => !components.is_empty(),
            other => other.is_some(),
        }
    }

    /// The stack of the `data` entry of a file (`ItemStack.MAP_CODEC`): the count is 1 if it is
    /// missing or outside 1 to 99. A count ignored this way stays in the NBT.
    pub(super) fn read(item: Item, data: &Compound) -> Self {
        let count = data.get("count").and_then(codec_int);
        let count = count.filter(|count| (1..=99).contains(count));
        let mut raw = Compound::new();
        for (key, value) in data.iter() {
            let key_bytes = key.as_bytes();
            if key_bytes != b"Slot" && !(key_bytes == b"count" && count.is_some()) {
                raw.insert(key.clone(), value.clone());
            }
        }
        Self {
            count: count.unwrap_or(1),
            kind: Arc::new(Kind::new(item, raw)),
        }
    }

    /// A new stack, `raw` being its entry without a count.
    pub(crate) fn new(item: Item, count: i32, raw: Compound) -> Self {
        Self {
            count,
            kind: Arc::new(Kind::new(item, raw)),
        }
    }

    /// A stack of `item` with its default components.
    pub(crate) fn plain(item: Item, count: i32) -> Self {
        let mut raw = Compound::new();
        raw.insert("id", Tag::String(item.name().into()));
        Self::new(item, count, raw)
    }

    /// The entry to write, without `Slot`.
    pub(crate) fn entry(&self) -> Compound {
        let mut data = self.kind.raw.clone();
        if self.count != 1 || data.get("count").is_none() {
            data.insert("count", Tag::Int(self.count));
        }
        data
    }

    /// Same item and same components: the two stacks are one after reading.
    pub(super) fn same(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.kind, &other.kind)
    }

    pub(crate) fn with_count(&self, count: i32) -> Self {
        Self {
            count,
            kind: self.kind.clone(),
        }
    }
}

impl Kind {
    pub(super) fn new(item: Item, mut raw: Compound) -> Self {
        whole_profile(&mut raw);
        share_components(&mut raw);
        let defaults = item.defaults();
        let mut max = i32::from(defaults.max_stack_size);
        let mut max_damage = i32::from(defaults.max_damage);
        // An item that wears out carries `damage`, at 0.
        let mut damage = (max_damage > 0).then_some(0);
        let mut unbreakable = false;
        let mut equips = defaults.equippable.map(str::to_owned);
        let mut bound = false;
        let mut vanishes = false;
        let mut bundle = defaults.bundle;
        let mut map = None;
        let (mut enchanted, mut named) = (false, false);
        let read = super::bounds::cut(&raw);
        if let Some(components) = read.as_ref().or_else(|| components_of(&raw)) {
            for (key, value) in components.iter() {
                let key = key.to_string_lossy();
                let (name, removed) = match key.strip_prefix('!') {
                    Some(name) => (name, true),
                    None => (&*key, false),
                };
                let Ok(name) = Identifier::parse(name) else {
                    continue;
                };
                let value = (!removed).then_some(value);
                let int = |min| value.and_then(codec_int).filter(|&v| v >= min);
                match name.as_str() {
                    // Removed, or with a value vanilla rejects: the stack does not stack.
                    "minecraft:max_stack_size" => {
                        max = int(1).filter(|&max| max <= 99).unwrap_or(1);
                    }
                    "minecraft:max_damage" => max_damage = int(1).unwrap_or(0),
                    "minecraft:damage" => damage = value.and_then(number).map(|v| v as i32),
                    "minecraft:unbreakable" => unbreakable = !removed,
                    "minecraft:equippable" => equips = value.and_then(player_slot),
                    "minecraft:enchantments" => {
                        bound = value.is_some_and(|v| has_enchantment(v, BINDING));
                        vanishes = value.is_some_and(|v| has_enchantment(v, VANISHING));
                        enchanted = value.is_some_and(
                            |v| matches!(v, Tag::Compound(levels) if !levels.is_empty()),
                        );
                    }
                    "minecraft:bundle_contents" => bundle = !removed,
                    "minecraft:custom_name" => named = !removed,
                    "minecraft:map_id" => map = value.and_then(codec_int),
                    _ => {}
                }
            }
        }
        let damaged = max_damage > 0 && !unbreakable && damage.is_some_and(|d| d > 0);
        let mut size = Size::default();
        let mut hash = HASHER.build_hasher();
        hash_entry(&raw, &mut hash, &mut size);
        let hash = hash.finish();
        Self {
            item,
            raw,
            read,
            max,
            stackable: max > 1 && !damaged,
            plain: !damaged && !enchanted && !named,
            equips,
            bound,
            vanishes,
            bundle,
            map,
            hash,
            weight: size.weight,
            bytes: size.bytes,
            charge: OnceLock::new(),
            form: OnceLock::new(),
            sent: OnceLock::new(),
        }
    }

    /// The components which are read and sent: those of the entry, without the lists too long
    /// to be, in whose place the item's own apply. The file is written from `raw`.
    pub(crate) fn components(&self) -> Option<&Compound> {
        self.read.as_ref().or_else(|| components_of(&self.raw))
    }

    /// Counts this kind wherever `source` is counted, whatever its size: what crafting makes of
    /// it takes its place.
    pub(crate) fn charge_as(&self, source: &Kind) {
        if let Some(charge) = source.charge.get() {
            self.charge(&charge.tally, usize::MAX);
        }
    }

    /// Counts this kind in `tally` until it is dropped, wherever it goes meanwhile. False,
    /// counting nothing, if that would pass `budget`.
    pub(super) fn charge(&self, tally: &Arc<AtomicUsize>, budget: usize) -> bool {
        if self.charge.get().is_some() {
            return true;
        }
        // What is sent of it is kept beside it when it differs.
        let bytes = self.bytes * if self.form().is_full() { 1 } else { 2 };
        if tally.load(Ordering::Relaxed).saturating_add(bytes) > budget {
            return false;
        }
        tally.fetch_add(bytes, Ordering::Relaxed);
        let tally = tally.clone();
        // Only the game thread charges: the cell is still empty.
        let _ = self.charge.set(Charge { tally, bytes });
        true
    }
}

/// A head is written in several ways (a name alone, properties by name): it is kept as vanilla
/// writes it, so that the stacks of one head are one.
fn whole_profile(raw: &mut Compound) {
    let Some(Tag::Compound(components)) = raw.get_mut("components") else {
        return;
    };
    for name in ["minecraft:profile", "profile"] {
        let read = components.get(name);
        let written =
            read.and_then(|tag| Component::from_nbt(DataComponentType::PROFILE, tag)?.to_nbt());
        if let Some(written) = written {
            components.insert(name, written);
        }
    }
}

/// From about this many tags and bytes, a component is held in common rather than copied:
/// above what items have in play.
const SHARED_FROM: usize = 256;

/// A wear, or any other change of one component, makes a new stack with all the others: the
/// heavy compounds among them are held in common by the two, not copied.
fn share_components(raw: &mut Compound) {
    if let Some(Tag::Compound(components)) = raw.get_mut("components") {
        for value in components.values_mut() {
            if let Tag::Compound(data) = value
                && heavy(data)
            {
                data.share();
            }
        }
    }
}

/// Whether `data` is one of the components to hold in common, by its value alone.
fn heavy(data: &Compound) -> bool {
    heavier(data, &mut { SHARED_FROM })
}

/// Whether `data` holds more than `left` tags and bytes: it is not walked further than that.
fn heavier(data: &Compound, left: &mut usize) -> bool {
    fn over(tag: &Tag, left: &mut usize) -> bool {
        let held = match tag {
            Tag::String(v) => v.as_bytes().len(),
            Tag::ByteArray(v) => v.len(),
            Tag::IntArray(v) => v.len(),
            Tag::LongArray(v) => v.len(),
            _ => 0,
        };
        let Some(rest) = left.checked_sub(1 + held) else {
            return true;
        };
        *left = rest;
        match tag {
            Tag::List(all) => all.iter().any(|tag| over(tag, left)),
            Tag::Compound(data) => heavier(data, left),
            _ => false,
        }
    }
    data.iter().any(|(_, tag)| over(tag, left))
}

fn components_of(raw: &Compound) -> Option<&Compound> {
    match raw.get("components") {
        Some(Tag::Compound(components)) => Some(components),
        _ => None,
    }
}

/// The `slot` of an `equippable` written in a stack. An entity restriction in which the player is
/// not named (tags included) excludes them: stricter than vanilla.
fn player_slot(equippable: &Tag) -> Option<String> {
    let Tag::Compound(data) = equippable else {
        return None;
    };
    let player = |tag: &Tag| identifier(tag).is_some_and(|id| id.as_str() == "minecraft:player");
    let allowed = match data.get("allowed_entities") {
        None => true,
        Some(Tag::List(list)) => list.iter().any(player),
        Some(one) => player(one),
    };
    match data.get("slot") {
        Some(Tag::String(slot)) if allowed => Some(slot.to_string_lossy().to_string()),
        _ => None,
    }
}

/// `EnchantmentHelper.has(..., PREVENT_ARMOR_CHANGE)`.
fn has_enchantment(enchantments: &Tag, name: &str) -> bool {
    let Tag::Compound(levels) = enchantments else {
        return false;
    };
    levels.iter().any(|(key, level)| {
        Identifier::parse(&key.to_string_lossy()).is_ok_and(|id| id.as_str() == name)
            && codec_int(level).is_some_and(|level| level >= 1)
    })
}

#[derive(Debug)]
struct Charge {
    tally: Arc<AtomicUsize>,
    bytes: usize,
}

impl Drop for Charge {
    fn drop(&mut self) {
        self.tally.fetch_sub(self.bytes, Ordering::Relaxed);
    }
}

/// What reading a compound costs: tags and bytes read, and the memory they take.
#[derive(Default)]
struct Size {
    weight: usize,
    bytes: usize,
}

impl Size {
    /// `count` elements of `each` bytes held by the tag being read.
    fn holds(&mut self, count: usize, each: usize) {
        self.weight += count;
        self.bytes += count * each;
    }
}

static HASHER: LazyLock<RandomState> = LazyLock::new(RandomState::new);

/// Feeds `tag` to `hash` as [`same_tag`] compares it, adding to `size` what was read. One
/// hasher all the way down: NBT is 512 deep at most, and the frames stay small.
fn hash_tag(tag: &Tag, hash: &mut DefaultHasher, size: &mut Size) {
    size.weight += 1;
    size.bytes += size_of::<Tag>();
    tag.id().hash(hash);
    match tag {
        Tag::Byte(v) => v.hash(hash),
        Tag::Short(v) => v.hash(hash),
        Tag::Int(v) => v.hash(hash),
        Tag::Long(v) => v.hash(hash),
        Tag::Float(v) => v.to_bits().hash(hash),
        Tag::Double(v) => v.to_bits().hash(hash),
        Tag::String(v) => {
            size.holds(v.as_bytes().len(), 1);
            v.as_bytes().hash(hash);
        }
        Tag::ByteArray(v) => {
            size.holds(v.len(), 1);
            v.hash(hash);
        }
        Tag::IntArray(v) => {
            size.holds(v.len(), size_of::<i32>());
            v.hash(hash);
        }
        Tag::LongArray(v) => {
            size.holds(v.len(), size_of::<i64>());
            v.hash(hash);
        }
        Tag::List(list) => {
            list.len().hash(hash);
            for tag in list {
                hash_tag(tag, hash, size);
            }
        }
        Tag::Compound(data) => hash_compound(data, hash, size),
    }
}

/// [`hash_compound`] of an entry, each heavy component being hashed apart: what is hashed once
/// is then known for all the stacks which hold it. Which are heavy depends on their value and
/// not on how they are held, so equal entries are hashed alike.
fn hash_entry(raw: &Compound, hash: &mut DefaultHasher, size: &mut Size) {
    raw.len().hash(hash);
    for (key, value) in sorted(raw) {
        count_key(key, size);
        key.as_bytes().hash(hash);
        match value {
            Tag::Compound(components) if key.as_bytes() == b"components" => {
                size.weight += 1;
                size.bytes += size_of::<Tag>();
                value.id().hash(hash);
                components.len().hash(hash);
                for (key, value) in sorted(components) {
                    count_key(key, size);
                    key.as_bytes().hash(hash);
                    hash_component(value, hash, size);
                }
            }
            value => hash_tag(value, hash, size),
        }
    }
}

fn hash_component(value: &Tag, hash: &mut DefaultHasher, size: &mut Size) {
    match value {
        Tag::Compound(data) if heavy(data) => {
            let [of_value, weight, bytes] = data.memo(hash_apart);
            value.id().hash(hash);
            of_value.hash(hash);
            // The tag itself, then what it holds.
            size.weight += 1 + weight as usize;
            size.bytes += size_of::<Tag>() + bytes as usize;
        }
        value => hash_tag(value, hash, size),
    }
}

/// The hash, weight and bytes of what a heavy component holds.
fn hash_apart(data: &Compound) -> [u64; 3] {
    #[cfg(test)]
    tests::HASHED_APART.with(|times| times.set(times.get() + 1));
    let (mut own, mut size) = (HASHER.build_hasher(), Size::default());
    hash_compound(data, &mut own, &mut size);
    [own.finish(), size.weight as u64, size.bytes as u64]
}

fn sorted(data: &Compound) -> Vec<(&JavaString, &Tag)> {
    let mut entries: Vec<_> = data.iter().collect();
    entries.sort_unstable_by_key(|(key, _)| key.as_bytes());
    entries
}

fn count_key(key: &JavaString, size: &mut Size) {
    size.holds(key.as_bytes().len(), 1);
    size.bytes += size_of::<JavaString>();
}

/// In the order of the keys: that of the compound does not count.
fn hash_compound(data: &Compound, hash: &mut DefaultHasher, size: &mut Size) {
    data.len().hash(hash);
    for (key, value) in sorted(data) {
        count_key(key, size);
        key.as_bytes().hash(hash);
        hash_tag(value, hash, size);
    }
}

/// The equality of Java NBT records: `-0.0` is not equal to `0.0`.
fn same_tag(a: &Tag, b: &Tag) -> bool {
    match (a, b) {
        (Tag::Float(a), Tag::Float(b)) => a.to_bits() == b.to_bits(),
        (Tag::Double(a), Tag::Double(b)) => a.to_bits() == b.to_bits(),
        (Tag::List(a), Tag::List(b)) => {
            a.len() == b.len() && a.iter().zip(b).all(|(a, b)| same_tag(a, b))
        }
        (Tag::Compound(a), Tag::Compound(b)) => same_compound(a, b),
        _ => a == b,
    }
}

fn same_compound(a: &Compound, b: &Compound) -> bool {
    a.shares_with(b)
        || a.len() == b.len()
            && a.iter()
                .all(|(key, value)| b.get_java(key).is_some_and(|other| same_tag(value, other)))
}

#[cfg(test)]
mod tests;
