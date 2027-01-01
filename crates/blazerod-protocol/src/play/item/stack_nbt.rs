//! The components of a stack as a file has them (`DataComponentPatch.CODEC`), and the stacks
//! that components hold (`ItemStackTemplate.MAP_CODEC`, `ItemContainerContents.Slot.CODEC`).
//!
//! As in [`super::value`], reading follows the partial results of DataFixerUpper: what cannot
//! be read is dropped on its own.

use std::borrow::Cow;

use blazerod_data::{BlockEntityType, DataComponentType, Item, synced};
use blazerod_nbt::{Compound, JavaString, Tag};

use super::schema::CONTAINER_SLOTS;
use super::value::elements;
use super::{
    COMPONENT_NBT_QUOTA, Component, Filterable, ItemStack, MAX_GENERATION, MAX_LORE, MAX_NESTING,
    MAX_PAGES, MAX_WRITTEN_PAGES, Owner, PAGE_LENGTH, Profile, TITLE_LENGTH, Value, WrittenBook,
};
use crate::profile::{GameProfile, Properties, Property};
use crate::{Encode, Identifier, List, VarInt};
use crate::{MAX_STRING_LENGTH, McString, Uuid};

impl Component {
    /// The component `kind` as written in a file, with the bounds of its codec
    /// (`DataComponents`). `None` if vanilla drops it or if it cannot be written to the network.
    #[must_use]
    pub fn from_nbt(kind: DataComponentType, tag: &Tag) -> Option<Self> {
        read_component(kind, tag, 0)
    }

    /// The NBT vanilla would write, `None` if it refuses to write it.
    #[must_use]
    pub fn to_nbt(&self) -> Option<Tag> {
        let number = |value: i32, min: i32, max: i32| {
            (min..=max).contains(&value).then_some(Tag::Int(value))
        };
        Some(match self {
            Self::CustomData(bytes) => match blazerod_nbt::read_network(bytes, u64::MAX) {
                Ok((Some(tag @ Tag::Compound(_)), _)) => tag,
                _ => return None,
            },
            Self::CustomName(bytes) | Self::ItemName(bytes) => read_tag(bytes)?,
            Self::WritableBook(pages) => {
                let pages = pages
                    .iter()
                    .map(|page| filtered(page, |one| Some(string(one))));
                book([("pages", Tag::List(pages.collect::<Option<_>>()?))])
            }
            Self::WrittenBook(written) => {
                let title = filtered(&written.title, |one| Some(string(one)))?;
                let pages = written.pages.iter();
                let pages = pages.map(|page| filtered(page, |one| read_tag(one)));
                let mut data = Compound::new();
                data.insert("title", title);
                data.insert("author", string(&written.author));
                if written.generation != 0 {
                    (0..=MAX_GENERATION)
                        .contains(&written.generation)
                        .then_some(())?;
                    data.insert("generation", Tag::Int(written.generation));
                }
                if !written.pages.is_empty() {
                    data.insert("pages", Tag::List(pages.collect::<Option<_>>()?));
                }
                if written.resolved {
                    data.insert("resolved", Tag::Byte(1));
                }
                Tag::Compound(data)
            }
            Self::Profile(profile) => write_profile(profile),
            Self::Lore(lines) => {
                let lines = lines.iter().map(|line| read_tag(line));
                Tag::List(lines.collect::<Option<_>>()?)
            }
            Self::MaxStackSize(value) => number(value.0, 1, 99)?,
            Self::MaxDamage(value) => number(value.0, 1, i32::MAX)?,
            Self::Damage(value) | Self::RepairCost(value) => number(value.0, 0, i32::MAX)?,
            Self::Unbreakable => Tag::Compound(Compound::new()),
            Self::ItemModel(model) => text(model.as_str()),
            Self::EnchantmentGlintOverride(glint) => Tag::Byte((*glint).into()),
            Self::Enchantments(levels) | Self::StoredEnchantments(levels) => {
                let mut map = Compound::new();
                for &(id, level) in &levels.0 {
                    let names = synced::ENCHANTMENT.registry.entries;
                    let name = usize::try_from(id.0).ok().and_then(|id| names.get(id))?;
                    map.insert(*name, number(level.0, 1, 255)?);
                }
                Tag::Compound(map)
            }
            // Transient: no file has it.
            Self::MapPostProcessing(_) => return None,
            Self::BlockEntityData(kind, bytes) => {
                let kind = u16::try_from(kind.0)
                    .ok()
                    .and_then(BlockEntityType::from_id)?;
                match blazerod_nbt::read_network(bytes, u64::MAX) {
                    Ok((Some(Tag::Compound(mut tag)), _)) => {
                        tag.insert("id", text(kind.name()));
                        Tag::Compound(tag)
                    }
                    _ => return None,
                }
            }
            Self::Data(kind, value) => value.to_nbt(*kind)?,
        })
    }
}

impl ItemStack {
    /// Adds the components of the `components` entry of a file, in the order of their ids:
    /// equality of two stacks does not depend on that of the file.
    pub fn read_components(&mut self, components: &Compound) {
        self.read_components_at(components, 0);
    }

    /// Inside `depth` stacks.
    fn read_components_at(&mut self, components: &Compound, depth: u8) {
        for (key, value) in components.iter() {
            let key = key.to_string_lossy();
            let (name, removed) = match key.strip_prefix('!') {
                Some(name) => (name, true),
                None => (&*key, false),
            };
            let Some(kind) = persistent(name) else {
                continue;
            };
            if !removed {
                self.added.extend(read_component(kind, value, depth));
            } else if matches!(value, Tag::Compound(_)) {
                self.removed.push(kind);
            }
        }
        self.added.sort_by_key(|component| component.kind().id());
        self.removed.sort_by_key(|kind| kind.id());
    }

    /// The `components` entry of a file, `None` if vanilla refuses to write one of them.
    #[must_use]
    pub fn write_components(&self) -> Option<Compound> {
        let mut components = Compound::new();
        for component in &self.added {
            // Transient: no file has it (`DataComponentPatch.CODEC` leaves it out).
            if matches!(component, Component::MapPostProcessing(_)) {
                continue;
            }
            components.insert(component.kind().name(), component.to_nbt()?);
        }
        for kind in &self.removed {
            persistent(kind.name())?;
            let name = format!("!{}", kind.name());
            components.insert(name.as_str(), Tag::Compound(Compound::new()));
        }
        Some(components)
    }
}

/// The type of a persistent component (`DataComponentPatch.PatchKey`).
fn persistent(name: &str) -> Option<DataComponentType> {
    let id = Identifier::parse(name).ok()?;
    DataComponentType::from_name(id.as_str()).filter(|&kind| {
        // Transient components, without a disk codec.
        ![
            DataComponentType::CREATIVE_SLOT_LOCK,
            DataComponentType::ADDITIONAL_TRADE_COST,
            DataComponentType::MAP_POST_PROCESSING,
        ]
        .contains(&kind)
    })
}

/// The component, if it can be written to a client: the encoder itself is asked, once. What
/// holds stacks is made of components each asked here, so nothing is encoded twice.
fn read_component(kind: DataComponentType, value: &Tag, depth: u8) -> Option<Component> {
    let component = read_value(kind, value, depth)?;
    let holder = matches!(
        kind,
        DataComponentType::CONTAINER
            | DataComponentType::BUNDLE_CONTENTS
            | DataComponentType::CHARGED_PROJECTILES
    );
    if !holder {
        component.encode(&mut Vec::new()).ok()?;
    }
    Some(component)
}

fn read_value(kind: DataComponentType, value: &Tag, depth: u8) -> Option<Component> {
    let int = |min, max| {
        let value = value.as_int()?;
        (min..=max).contains(&value).then_some(VarInt(value))
    };
    Some(match kind {
        DataComponentType::MAX_STACK_SIZE => Component::MaxStackSize(int(1, 99)?),
        DataComponentType::MAX_DAMAGE => Component::MaxDamage(int(1, i32::MAX)?),
        DataComponentType::DAMAGE => Component::Damage(int(0, i32::MAX)?),
        DataComponentType::REPAIR_COST => Component::RepairCost(int(0, i32::MAX)?),
        DataComponentType::UNBREAKABLE => {
            matches!(value, Tag::Compound(_)).then_some(Component::Unbreakable)?
        }
        DataComponentType::ENCHANTMENT_GLINT_OVERRIDE => {
            Component::EnchantmentGlintOverride(value.as_double()? != 0.0)
        }
        DataComponentType::ITEM_MODEL => {
            let model = Identifier::from_nbt(value)?;
            // Beyond that, the identifier cannot be written.
            (model.as_str().len() <= 32767).then_some(Component::ItemModel(model))?
        }
        DataComponentType::ENCHANTMENTS => Component::Enchantments(enchantments(value)?),
        DataComponentType::STORED_ENCHANTMENTS => {
            Component::StoredEnchantments(enchantments(value)?)
        }
        DataComponentType::CUSTOM_DATA => Component::CustomData(custom_data(value)?),
        DataComponentType::CUSTOM_NAME => Component::CustomName(text_nbt(value)?),
        DataComponentType::ITEM_NAME => Component::ItemName(text_nbt(value)?),
        DataComponentType::WRITABLE_BOOK_CONTENT => {
            let Tag::Compound(data) = value else {
                return None;
            };
            let pages = match data.get("pages") {
                Some(pages) => elements(pages)?
                    .map(|page| read_filtered(&page, |one| short(one, PAGE_LENGTH)))
                    .collect::<Option<Vec<_>>>()?,
                None => Vec::new(),
            };
            (pages.len() <= MAX_PAGES).then_some(Component::WritableBook(pages))?
        }
        DataComponentType::WRITTEN_BOOK_CONTENT => {
            let Tag::Compound(data) = value else {
                return None;
            };
            let title = read_filtered(data.get("title")?, |one| short(one, TITLE_LENGTH))?;
            let author = short(data.get("author")?, MAX_STRING_LENGTH)?;
            let generation = match data.get("generation") {
                Some(generation) => generation.as_int()?,
                None => 0,
            };
            if !(0..=MAX_GENERATION).contains(&generation) {
                return None;
            }
            let pages = match data.get("pages") {
                Some(pages) => elements(pages)?
                    .map(|page| read_filtered(&page, text_nbt))
                    .collect::<Option<Vec<_>>>()?,
                None => Vec::new(),
            };
            if pages.len() > MAX_WRITTEN_PAGES {
                return None;
            }
            Component::WrittenBook(Box::new(WrittenBook {
                title,
                author,
                generation,
                pages,
                resolved: data.get("resolved").and_then(Tag::as_int).unwrap_or(0) != 0,
            }))
        }
        DataComponentType::PROFILE => Component::Profile(Box::new(read_profile(value)?)),
        DataComponentType::LORE => {
            let lines = elements(value)?;
            let lines = lines.map(|line| text_nbt(&line));
            let lines: Vec<Vec<u8>> = lines.collect::<Option<_>>()?;
            (lines.len() <= MAX_LORE).then_some(Component::Lore(lines))?
        }
        DataComponentType::BLOCK_ENTITY_DATA => block_entity_data(value)?,
        _ => Component::Data(kind, Value::read_nbt(kind, value, depth)?),
    })
}

/// `ItemEnchantments.CODEC`: as in vanilla, a bad entry is discarded on its own.
fn enchantments(value: &Tag) -> Option<List<(VarInt, VarInt)>> {
    let Tag::Compound(levels) = value else {
        return None;
    };
    let entry = |(key, level): (&JavaString, &Tag)| {
        let name = Identifier::parse(&key.to_string_lossy()).ok()?;
        let id = synced::ENCHANTMENT.registry.id(name.as_str())?;
        let level = level.as_int().filter(|level| (1..=255).contains(level))?;
        Some((VarInt(id.into()), VarInt(level)))
    };
    Some(List(levels.iter().filter_map(entry).collect()))
}

/// The compound in network NBT. The SNBT form, which a hand-written file may carry, is not read.
/// Beyond the quota, the client would disconnect while reading it.
/// `StringUtil.isValidPlayerName`: at most 16 visible characters of ASCII.
fn player_name(value: &Tag) -> Option<String> {
    let name = short(value, 16)?;
    name.bytes().all(|b| (33..127).contains(&b)).then_some(name)
}

/// `UUIDUtil.CODEC`: four integers.
fn uuid(value: &Tag) -> Option<Uuid> {
    let words: Vec<i32> = elements(value)?
        .map(|word| word.as_int())
        .collect::<Option<_>>()?;
    let [a, b, c, d] = words[..] else {
        return None;
    };
    let word = |word: i32| u128::from(word.cast_unsigned());
    Some(Uuid(
        word(a) << 96 | word(b) << 64 | word(c) << 32 | word(d),
    ))
}

/// `ExtraCodecs.PROPERTY_MAP`: a list of properties, or their values by name.
fn properties(value: &Tag) -> Option<Properties<'static>> {
    let mut found = Vec::new();
    let mut add = |name: String, value: String, signature: Option<String>| {
        found.push(Property {
            name: McString(name.into()),
            value: McString(value.into()),
            signature: signature.map(|one| McString(one.into())),
        });
    };
    if let Tag::Compound(named) = value {
        for (name, values) in named.iter() {
            for one in elements(values)? {
                // A name which is too long is refused by [`read_component`], not here: vanilla
                // reads it, and cannot write it either.
                let name = name.to_string_lossy().to_owned();
                add(name, short(&one, 32767)?, None);
            }
        }
    } else {
        for one in elements(value)? {
            let Tag::Compound(data) = &*one else {
                return None;
            };
            let signature = match data.get("signature") {
                Some(signature) => Some(short(signature, 1024)?),
                None => None,
            };
            let name = short(data.get("name")?, 64)?;
            add(name, short(data.get("value")?, 32767)?, signature);
        }
    }
    (found.len() <= 16).then_some(Properties(found))
}

/// `ResolvableProfile.CODEC`: a name alone, or a record.
fn read_profile(value: &Tag) -> Option<Profile> {
    let bare = |owner| Profile {
        owner,
        texture: None,
        cape: None,
        elytra: None,
        slim: None,
    };
    let Tag::Compound(data) = value else {
        return Some(bare(Owner::Part {
            name: Some(player_name(value)?),
            id: None,
            properties: Properties::default(),
        }));
    };
    let optional = |key: &str| data.get(key);
    let name = match optional("name") {
        Some(name) => Some(player_name(name)?),
        None => None,
    };
    let id = match optional("id") {
        Some(id) => Some(uuid(id)?),
        None => None,
    };
    let properties = match optional("properties") {
        Some(listed) => properties(listed)?,
        None => Properties::default(),
    };
    let texture = |key: &str| match optional(key) {
        Some(texture) => Identifier::from_nbt(texture).map(Some),
        None => Some(None),
    };
    let slim = match optional("model") {
        Some(model) => Some(match short(model, 16)?.as_str() {
            "slim" => true,
            "wide" => false,
            _ => return None,
        }),
        None => None,
    };
    let owner = match (id, &name) {
        (Some(id), Some(name)) => Owner::Whole(GameProfile {
            id,
            name: McString(name.clone().into()),
            properties,
        }),
        _ => Owner::Part {
            name,
            id,
            properties,
        },
    };
    Some(Profile {
        owner,
        texture: texture("texture")?,
        cape: texture("cape")?,
        elytra: texture("elytra")?,
        slim,
    })
}

fn write_profile(profile: &Profile) -> Tag {
    let mut data = Compound::new();
    let (name, id, properties) = match &profile.owner {
        Owner::Whole(whole) => (Some(&*whole.name.0), Some(whole.id), &whole.properties),
        Owner::Part {
            name,
            id,
            properties,
        } => (name.as_deref(), *id, properties),
    };
    if let Some(name) = name {
        data.insert("name", string(name));
    }
    if let Some(Uuid(id)) = id {
        let word = |at: u32| ((id >> at) as u32).cast_signed();
        data.insert(
            "id",
            Tag::IntArray(vec![word(96), word(64), word(32), word(0)]),
        );
    }
    if !properties.0.is_empty() {
        let one = |property: &Property| {
            let mut entry = Compound::new();
            entry.insert("name", string(&property.name.0));
            entry.insert("value", string(&property.value.0));
            if let Some(signature) = &property.signature {
                entry.insert("signature", string(&signature.0));
            }
            Tag::Compound(entry)
        };
        data.insert(
            "properties",
            Tag::List(properties.0.iter().map(one).collect()),
        );
    }
    for (key, texture) in [
        ("texture", &profile.texture),
        ("cape", &profile.cape),
        ("elytra", &profile.elytra),
    ] {
        if let Some(texture) = texture {
            data.insert(key, string(texture.as_str()));
        }
    }
    if let Some(slim) = profile.slim {
        data.insert("model", string(if slim { "slim" } else { "wide" }));
    }
    Tag::Compound(data)
}

/// `Filterable.codec`: the record of `raw` and `filtered`, or the value alone.
fn read_filtered<T>(value: &Tag, one: impl Fn(&Tag) -> Option<T>) -> Option<Filterable<T>> {
    if let Tag::Compound(data) = value
        && let Some(raw) = data.get("raw")
    {
        let filtered = match data.get("filtered") {
            Some(filtered) => Some(one(filtered)?),
            None => None,
        };
        return Some(Filterable {
            raw: one(raw)?,
            filtered,
        });
    }
    Some(Filterable {
        raw: one(value)?,
        filtered: None,
    })
}

/// A string of at most `max` UTF-16 units.
fn short(value: &Tag, max: usize) -> Option<String> {
    let Tag::String(value) = value else {
        return None;
    };
    let value = value.to_string_lossy();
    (value.encode_utf16().count() <= max).then_some(value.to_owned())
}

fn string(value: &str) -> Tag {
    Tag::String(value.into())
}

/// A filterable value as vanilla writes it: always the record.
fn filtered<T>(value: &Filterable<T>, one: impl Fn(&T) -> Option<Tag>) -> Option<Tag> {
    let mut data = Compound::new();
    data.insert("raw", one(&value.raw)?);
    if let Some(filtered) = &value.filtered {
        data.insert("filtered", one(filtered)?);
    }
    Some(Tag::Compound(data))
}

fn book<const N: usize>(fields: [(&str, Tag); N]) -> Tag {
    let mut data = Compound::new();
    for (name, value) in fields {
        data.insert(name, value);
    }
    Tag::Compound(data)
}

fn read_tag(bytes: &[u8]) -> Option<Tag> {
    blazerod_nbt::read_network(bytes, u64::MAX).ok()?.0
}

/// A text component as a file holds one, a string, a record or a list, in network NBT. Whether
/// it says something which can be shown is for whoever knows text components.
fn text_nbt(value: &Tag) -> Option<Vec<u8>> {
    if !matches!(value, Tag::String(_) | Tag::Compound(_) | Tag::List(_)) {
        return None;
    }
    let mut bytes = Vec::new();
    blazerod_nbt::write_network(Some(value), &mut bytes).ok()?;
    blazerod_nbt::read_network(&bytes, COMPONENT_NBT_QUOTA).ok()?;
    Some(bytes)
}

fn custom_data(value: &Tag) -> Option<Vec<u8>> {
    if !matches!(value, Tag::Compound(_)) {
        return None;
    }
    let mut nbt = Vec::new();
    blazerod_nbt::write_network(Some(value), &mut nbt).ok()?;
    blazerod_nbt::read_network(&nbt, COMPONENT_NBT_QUOTA).ok()?;
    Some(nbt)
}

/// `TypedEntityData.codec`: the `id` names the type, the rest is the data.
fn block_entity_data(value: &Tag) -> Option<Component> {
    let Tag::Compound(found) = value else {
        return None;
    };
    let id = Identifier::from_nbt(found.get("id")?)?;
    let kind = BlockEntityType::from_name(id.as_str())?;
    let mut data = Compound::new();
    for (key, value) in found.iter() {
        if key.as_bytes() != b"id" {
            data.insert(key.clone(), value.clone());
        }
    }
    let data = custom_data(&Tag::Compound(data))?;
    Some(Component::BlockEntityData(VarInt(kind.id().into()), data))
}

fn text(value: &str) -> Tag {
    Tag::String(JavaString::from_units(value.encode_utf16()))
}

/// A stack held by a component inside `depth` stacks: an item alone, or a compound.
fn read_template(tag: &Tag, depth: u8) -> Option<ItemStack> {
    if depth >= MAX_NESTING {
        return None;
    }
    let item = |tag: &Tag| {
        let id = Identifier::from_nbt(tag)?;
        Item::from_name(id.as_str()).filter(|&item| item != Item::AIR)
    };
    let Tag::Compound(data) = tag else {
        return Some(ItemStack::new(item(tag)?, 1));
    };
    let count = data.get("count").and_then(Tag::as_int);
    let count = count.filter(|count| (1..=99).contains(count)).unwrap_or(1);
    let mut stack = ItemStack::new(item(data.get("id")?)?, count);
    if let Some(Tag::Compound(components)) = data.get("components") {
        stack.read_components_at(components, depth + 1);
    }
    Some(stack)
}

fn write_template(stack: &ItemStack) -> Option<Tag> {
    let mut data = Compound::new();
    data.insert("id", text(stack.item.name()));
    match stack.count {
        1 => {}
        2..=99 => {
            data.insert("count", Tag::Int(stack.count));
        }
        _ => return None,
    }
    let components = stack.write_components()?;
    if !components.is_empty() {
        data.insert("components", Tag::Compound(components));
    }
    Some(Tag::Compound(data))
}

/// `ItemContainerContents.fromSlots`: up to the last slot named, the last entry of a slot
/// winning.
pub(super) fn read_slots(tag: &Tag, depth: u8) -> Option<Value> {
    // A number array is a list, of entries that are all unreadable.
    let list = elements(tag)?;
    let entry = |entry: Cow<'_, Tag>| {
        let Tag::Compound(data) = entry.as_ref() else {
            return None;
        };
        let slot = usize::try_from(data.get("slot")?.as_int()?).ok()?;
        let slot = Some(slot).filter(|&slot| slot < CONTAINER_SLOTS)?;
        Some((slot, read_template(data.get("item")?, depth)?))
    };
    let mut slots = Vec::new();
    // `sizeLimitedListOf`: the entries beyond the bound are left out, the unreadable ones
    // not counted.
    for (slot, stack) in list.filter_map(entry).take(CONTAINER_SLOTS) {
        if slot >= slots.len() {
            slots.resize(slot + 1, Value::Stack(None));
        }
        slots[slot] = Value::Stack(Some(Box::new(stack)));
    }
    Some(Value::List(slots))
}

pub(super) fn write_slots(slots: &[Value]) -> Option<Tag> {
    let mut list = Vec::new();
    for (slot, value) in slots.iter().enumerate() {
        let Value::Stack(stack) = value else {
            return None;
        };
        if let Some(stack) = stack {
            let mut data = Compound::new();
            data.insert("slot", Tag::Int(i32::try_from(slot).ok()?));
            data.insert("item", write_template(stack)?);
            list.push(Tag::Compound(data));
        }
    }
    Some(Tag::List(list))
}

/// One stack of a component.
pub(super) fn read_one(tag: &Tag, depth: u8) -> Option<Value> {
    let stack = read_template(tag, depth)?;
    Some(Value::Stack(Some(Box::new(stack))))
}

pub(super) fn write_one(stack: &ItemStack) -> Option<Tag> {
    write_template(stack)
}

pub(super) fn read_stacks(tag: &Tag, max: usize, depth: u8) -> Option<Value> {
    let stack = |tag: Cow<'_, Tag>| {
        let stack = read_template(&tag, depth)?;
        Some(Value::Stack(Some(Box::new(stack))))
    };
    Some(Value::List(
        elements(tag)?.filter_map(stack).take(max).collect(),
    ))
}

pub(super) fn write_stacks(stacks: &[Value]) -> Option<Tag> {
    let stack = |value: &Value| match value {
        Value::Stack(Some(stack)) => write_template(stack),
        _ => None,
    };
    Some(Tag::List(stacks.iter().map(stack).collect::<Option<_>>()?))
}
