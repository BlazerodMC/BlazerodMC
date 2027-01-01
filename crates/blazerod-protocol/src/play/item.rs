//! Item stack (`ItemStack.OPTIONAL_STREAM_CODEC`, `DataComponentPatch.STREAM_CODEC`), with only the
//! components whose value the server knows how to write.

mod schema;
mod stack_nbt;
mod strict;
mod value;

use blazerod_data::{BlockEntityType, DataComponentType, Item};

use std::borrow::Cow;
use std::sync::{Mutex, PoisonError};

use crate::Uuid;
use crate::nbt::RawNbt;
use crate::profile::{GameProfile, PlayerName, Properties, Property};
use crate::{
    ByteArray, Decode, Encode, Error, Identifier, List, MAX_STRING_LENGTH, McString, Reader, VarInt,
};
pub use strict::{MAX_VALUE_DEPTH, Refusal};
pub use value::Value;

/// `WritableBookContent.MAX_PAGES` and `PAGE_EDIT_LENGTH`, `WrittenBookContent.TITLE_MAX_LENGTH`
/// and `MAX_GENERATION`.
pub const MAX_PAGES: usize = 100;
/// The most pages of a written book. Vanilla sets no bound; the client writes 100 at most.
pub const MAX_WRITTEN_PAGES: usize = 256;
pub const PAGE_LENGTH: usize = 1024;
pub const TITLE_LENGTH: usize = 32;
pub const MAX_GENERATION: i32 = 3;

/// `ResolvableProfile`: a whole profile, or what is known of one.
#[derive(Debug, Clone, PartialEq)]
pub enum Owner {
    Whole(GameProfile<'static>),
    /// A client asks for the rest by the name or the id.
    Part {
        name: Option<String>,
        id: Option<Uuid>,
        properties: Properties<'static>,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Profile {
    pub owner: Owner,
    /// `PlayerSkin.Patch`: textures of a resource pack, and whether the arms are slim.
    pub texture: Option<Identifier>,
    pub cape: Option<Identifier>,
    pub elytra: Option<Identifier>,
    pub slim: Option<bool>,
}

fn owned(properties: Properties<'_>) -> Properties<'static> {
    let text = |text: Cow<'_, str>| Cow::Owned(text.into_owned());
    let own = |property: Property<'_>| Property {
        name: McString(text(property.name.0)),
        value: McString(text(property.value.0)),
        signature: property.signature.map(|one| McString(text(one.0))),
    };
    Properties(properties.0.into_iter().map(own).collect())
}

impl Encode for Profile {
    fn encode(&self, out: &mut Vec<u8>) -> Result<(), Error> {
        match &self.owner {
            Owner::Whole(profile) => {
                true.encode(out)?;
                profile.encode(out)?;
            }
            Owner::Part {
                name,
                id,
                properties,
            } => {
                false.encode(out)?;
                name.is_some().encode(out)?;
                if let Some(name) = name {
                    PlayerName::encode(&McString(name.as_str().into()), out)?;
                }
                id.encode(out)?;
                properties.encode(out)?;
            }
        }
        self.texture.encode(out)?;
        self.cape.encode(out)?;
        self.elytra.encode(out)?;
        self.slim.encode(out)
    }
}

impl<'a> Decode<'a> for Profile {
    fn decode(reader: &mut Reader<'a>) -> Result<Self, Error> {
        let owner = if bool::decode(reader)? {
            let profile = GameProfile::decode(reader)?;
            Owner::Whole(GameProfile {
                id: profile.id,
                name: McString(Cow::Owned(profile.name.0.into_owned())),
                properties: owned(profile.properties),
            })
        } else {
            let name = Option::<PlayerName>::decode(reader)?;
            Owner::Part {
                name: name.map(|name| name.0.into_owned()),
                id: Decode::decode(reader)?,
                properties: owned(Properties::decode(reader)?),
            }
        };
        Ok(Self {
            owner,
            texture: Decode::decode(reader)?,
            cape: Decode::decode(reader)?,
            elytra: Decode::decode(reader)?,
            slim: Decode::decode(reader)?,
        })
    }
}

/// `Filterable`: a text, and what stands for it to who has chat filtering.
#[derive(Debug, Clone, PartialEq)]
pub struct Filterable<T> {
    pub raw: T,
    pub filtered: Option<T>,
}

/// `WrittenBookContent`; the pages are text components in network NBT.
#[derive(Debug, Clone, PartialEq)]
pub struct WrittenBook {
    pub title: Filterable<String>,
    pub author: String,
    pub generation: i32,
    pub pages: Vec<Filterable<Vec<u8>>>,
    pub resolved: bool,
}

fn count(len: usize, max: usize) -> Result<VarInt, Error> {
    if len > max {
        return Err(Error::TooLong { len, max });
    }
    Ok(VarInt(len as i32))
}

fn encode_filtered<T>(
    value: &Filterable<T>,
    out: &mut Vec<u8>,
    one: impl Fn(&T, &mut Vec<u8>) -> Result<(), Error>,
) -> Result<(), Error> {
    one(&value.raw, out)?;
    value.filtered.is_some().encode(out)?;
    match &value.filtered {
        Some(filtered) => one(filtered, out),
        None => Ok(()),
    }
}

fn decode_filtered<'a, T>(
    reader: &mut Reader<'a>,
    one: impl Fn(&mut Reader<'a>) -> Result<T, Error>,
) -> Result<Filterable<T>, Error> {
    let raw = one(reader)?;
    let filtered = bool::decode(reader)?.then(|| one(reader)).transpose()?;
    Ok(Filterable { raw, filtered })
}

/// `ItemLore.MAX_LINES`.
pub const MAX_LORE: usize = 256;

/// `NbtAccounter.DEFAULT_NBT_QUOTA`: what the client accepts to read of an NBT value.
pub const COMPONENT_NBT_QUOTA: u64 = 2 * 1024 * 1024;

/// What the decoded values of one stack may hold: list entries and record fields. Vanilla has
/// no such bound, but its entries take a few bytes where a [`Value`] takes 32. At this figure
/// the values take what the largest packet does (8 MiB). See `docs/ARCHITECTURE.md`.
pub const MAX_STACK_VALUES: usize = 1 << 18;

/// What a repeated component takes of [`MAX_STACK_VALUES`]: reading it costs time though it
/// keeps nothing. Vanilla writes each type once, so no client of it repeats one.
const REPEAT_VALUES: usize = 64;

/// What a stack held by a component takes of [`MAX_STACK_VALUES`].
const HELD_STACK_VALUES: usize = 8;

/// The most stacks one inside the other. Vanilla has no bound on the network; gameplay reaches
/// 16 with bundles (`BundleContents.BUNDLE_IN_BUNDLE_WEIGHT`).
pub const MAX_NESTING: u8 = 32;

/// What the decoding of one stack may still take, the stacks it holds included.
struct Budget {
    values: usize,
    /// How many stacks hold the one being read.
    depth: u8,
}

impl Budget {
    const fn new() -> Self {
        Self {
            values: MAX_STACK_VALUES,
            depth: 0,
        }
    }
}

/// A component added by a stack to those of its item.
#[derive(Debug, Clone, PartialEq)]
pub enum Component {
    /// A network NBT compound.
    CustomData(Vec<u8>),
    /// `custom_name` and `item_name`: a text component each, in network NBT.
    CustomName(Vec<u8>),
    ItemName(Vec<u8>),
    /// The lines under the name, each a text component in network NBT.
    Lore(Vec<Vec<u8>>),
    /// The pages of a book and quill.
    WritableBook(Vec<Filterable<String>>),
    WrittenBook(Box<WrittenBook>),
    /// Whose head it is, and the textures which it wears instead.
    Profile(Box<Profile>),
    MaxStackSize(VarInt),
    MaxDamage(VarInt),
    Damage(VarInt),
    Unbreakable,
    ItemModel(Identifier),
    /// (identifier in the synced registry, level).
    Enchantments(List<(VarInt, VarInt)>),
    RepairCost(VarInt),
    EnchantmentGlintOverride(bool),
    StoredEnchantments(List<(VarInt, VarInt)>),
    /// What is to be done to the map of a cartography table's result (`MapPostProcessing`):
    /// transient, so no file has it.
    MapPostProcessing(VarInt),
    /// `TypedEntityData`: the type of a block entity, and its data without the `id`.
    BlockEntityData(VarInt, Vec<u8>),
    /// The components described field by field.
    Data(DataComponentType, Value),
}

impl Component {
    #[must_use]
    pub fn kind(&self) -> DataComponentType {
        match self {
            Self::CustomData(_) => DataComponentType::CUSTOM_DATA,
            Self::CustomName(_) => DataComponentType::CUSTOM_NAME,
            Self::ItemName(_) => DataComponentType::ITEM_NAME,
            Self::Lore(_) => DataComponentType::LORE,
            Self::WritableBook(_) => DataComponentType::WRITABLE_BOOK_CONTENT,
            Self::WrittenBook(_) => DataComponentType::WRITTEN_BOOK_CONTENT,
            Self::Profile(_) => DataComponentType::PROFILE,
            Self::MaxStackSize(_) => DataComponentType::MAX_STACK_SIZE,
            Self::MaxDamage(_) => DataComponentType::MAX_DAMAGE,
            Self::Damage(_) => DataComponentType::DAMAGE,
            Self::Unbreakable => DataComponentType::UNBREAKABLE,
            Self::ItemModel(_) => DataComponentType::ITEM_MODEL,
            Self::Enchantments(_) => DataComponentType::ENCHANTMENTS,
            Self::RepairCost(_) => DataComponentType::REPAIR_COST,
            Self::EnchantmentGlintOverride(_) => DataComponentType::ENCHANTMENT_GLINT_OVERRIDE,
            Self::StoredEnchantments(_) => DataComponentType::STORED_ENCHANTMENTS,
            Self::MapPostProcessing(_) => DataComponentType::MAP_POST_PROCESSING,
            Self::BlockEntityData(..) => DataComponentType::BLOCK_ENTITY_DATA,
            Self::Data(kind, _) => *kind,
        }
    }
}

impl Encode for Component {
    fn encode(&self, out: &mut Vec<u8>) -> Result<(), Error> {
        encode_kind(self.kind(), out)?;
        match self {
            Self::CustomData(nbt) | Self::CustomName(nbt) | Self::ItemName(nbt) => {
                RawNbt::<COMPONENT_NBT_QUOTA>(nbt).encode(out)
            }
            Self::WritableBook(pages) => {
                count(pages.len(), MAX_PAGES)?.encode(out)?;
                pages.iter().try_for_each(|page| {
                    encode_filtered(page, out, |text, out| {
                        McString::<PAGE_LENGTH>(text.as_str().into()).encode(out)
                    })
                })
            }
            Self::WrittenBook(book) => {
                encode_filtered(&book.title, out, |title, out| {
                    McString::<TITLE_LENGTH>(title.as_str().into()).encode(out)
                })?;
                McString::<MAX_STRING_LENGTH>(book.author.as_str().into()).encode(out)?;
                VarInt(book.generation).encode(out)?;
                count(book.pages.len(), MAX_WRITTEN_PAGES)?.encode(out)?;
                for page in &book.pages {
                    encode_filtered(page, out, |text, out| {
                        RawNbt::<COMPONENT_NBT_QUOTA>(text).encode(out)
                    })?;
                }
                book.resolved.encode(out)
            }
            Self::Profile(profile) => profile.encode(out),
            Self::Lore(lines) => {
                if lines.len() > MAX_LORE {
                    return Err(Error::TooLong {
                        len: lines.len(),
                        max: MAX_LORE,
                    });
                }
                VarInt(lines.len() as i32).encode(out)?;
                let mut lines = lines.iter();
                lines.try_for_each(|line| RawNbt::<COMPONENT_NBT_QUOTA>(line).encode(out))
            }
            Self::MaxStackSize(value)
            | Self::MaxDamage(value)
            | Self::Damage(value)
            | Self::RepairCost(value)
            | Self::MapPostProcessing(value) => value.encode(out),
            Self::Unbreakable => Ok(()),
            Self::ItemModel(model) => model.encode(out),
            Self::Enchantments(levels) | Self::StoredEnchantments(levels) => levels.encode(out),
            Self::EnchantmentGlintOverride(glint) => glint.encode(out),
            Self::BlockEntityData(kind, nbt) => {
                kind.encode(out)?;
                RawNbt::<COMPONENT_NBT_QUOTA>(nbt).encode(out)
            }
            Self::Data(kind, value) => value.encode(*kind, out),
        }
    }
}

impl<'a> Decode<'a> for Component {
    fn decode(reader: &mut Reader<'a>) -> Result<Self, Error> {
        Self::decode_within(reader, &mut Budget::new())
    }
}

impl Component {
    /// Decodes one component of a stack; `budget` is what is left to the stack of
    /// [`MAX_STACK_VALUES`].
    fn decode_within(reader: &mut Reader, budget: &mut Budget) -> Result<Self, Error> {
        let kind = decode_kind(reader)?;
        Self::decode_value(kind, reader, budget)
    }

    /// Whether the value of this type can be read, and so sent.
    pub fn readable(kind: DataComponentType) -> bool {
        use DataComponentType as Kind;
        matches!(
            kind,
            Kind::CUSTOM_DATA
                | Kind::CUSTOM_NAME
                | Kind::ITEM_NAME
                | Kind::LORE
                | Kind::PROFILE
                | Kind::WRITABLE_BOOK_CONTENT
                | Kind::WRITTEN_BOOK_CONTENT
                | Kind::MAX_STACK_SIZE
                | Kind::MAX_DAMAGE
                | Kind::DAMAGE
                | Kind::UNBREAKABLE
                | Kind::ITEM_MODEL
                | Kind::ENCHANTMENTS
                | Kind::REPAIR_COST
                | Kind::ENCHANTMENT_GLINT_OVERRIDE
                | Kind::STORED_ENCHANTMENTS
                | Kind::MAP_POST_PROCESSING
                | Kind::BLOCK_ENTITY_DATA
        ) || schema::schema(kind).is_some()
    }

    fn decode_value(
        kind: DataComponentType,
        reader: &mut Reader,
        budget: &mut Budget,
    ) -> Result<Self, Error> {
        if !Self::readable(kind) {
            return Err(Error::UnreadableComponent(kind.id().into()));
        }
        Ok(match kind {
            DataComponentType::CUSTOM_DATA => {
                let nbt = RawNbt::<COMPONENT_NBT_QUOTA>::decode(reader)?;
                Self::CustomData(nbt.0.to_vec())
            }
            DataComponentType::CUSTOM_NAME => {
                let nbt = RawNbt::<COMPONENT_NBT_QUOTA>::decode(reader)?;
                Self::CustomName(nbt.0.to_vec())
            }
            DataComponentType::WRITABLE_BOOK_CONTENT => {
                let length = reader.length(MAX_PAGES)?;
                let mut pages = Vec::new();
                for _ in 0..length {
                    pages.push(decode_filtered(reader, |reader| {
                        Ok(McString::<PAGE_LENGTH>::decode(reader)?.0.into_owned())
                    })?);
                }
                Self::WritableBook(pages)
            }
            DataComponentType::WRITTEN_BOOK_CONTENT => {
                let title = decode_filtered(reader, |reader| {
                    Ok(McString::<TITLE_LENGTH>::decode(reader)?.0.into_owned())
                })?;
                let author = McString::<MAX_STRING_LENGTH>::decode(reader)?
                    .0
                    .into_owned();
                let generation = reader.var_int()?;
                let length = reader.length(MAX_WRITTEN_PAGES)?;
                let mut pages = Vec::new();
                for _ in 0..length {
                    pages.push(decode_filtered(reader, |reader| {
                        Ok(RawNbt::<COMPONENT_NBT_QUOTA>::decode(reader)?.0.to_vec())
                    })?);
                }
                Self::WrittenBook(Box::new(WrittenBook {
                    title,
                    author,
                    generation,
                    pages,
                    resolved: bool::decode(reader)?,
                }))
            }
            DataComponentType::PROFILE => Self::Profile(Box::new(Profile::decode(reader)?)),
            DataComponentType::LORE => {
                let count = reader.length(MAX_LORE)?;
                let mut lines = Vec::new();
                for _ in 0..count {
                    let nbt = RawNbt::<COMPONENT_NBT_QUOTA>::decode(reader)?;
                    lines.push(nbt.0.to_vec());
                }
                Self::Lore(lines)
            }
            DataComponentType::ITEM_NAME => {
                let nbt = RawNbt::<COMPONENT_NBT_QUOTA>::decode(reader)?;
                Self::ItemName(nbt.0.to_vec())
            }
            DataComponentType::MAX_STACK_SIZE => Self::MaxStackSize(Decode::decode(reader)?),
            DataComponentType::MAX_DAMAGE => Self::MaxDamage(Decode::decode(reader)?),
            DataComponentType::DAMAGE => Self::Damage(Decode::decode(reader)?),
            DataComponentType::UNBREAKABLE => Self::Unbreakable,
            DataComponentType::ITEM_MODEL => Self::ItemModel(Decode::decode(reader)?),
            DataComponentType::ENCHANTMENTS => Self::Enchantments(levels(reader, budget)?),
            DataComponentType::REPAIR_COST => Self::RepairCost(Decode::decode(reader)?),
            DataComponentType::ENCHANTMENT_GLINT_OVERRIDE => {
                Self::EnchantmentGlintOverride(Decode::decode(reader)?)
            }
            DataComponentType::STORED_ENCHANTMENTS => {
                Self::StoredEnchantments(levels(reader, budget)?)
            }
            DataComponentType::MAP_POST_PROCESSING => {
                Self::MapPostProcessing(Decode::decode(reader)?)
            }
            DataComponentType::BLOCK_ENTITY_DATA => {
                let id = reader.var_int()?;
                let known = u16::try_from(id).ok().and_then(BlockEntityType::from_id);
                known.ok_or(Error::UnknownVariant(id))?;
                let nbt = RawNbt::<COMPONENT_NBT_QUOTA>::decode(reader)?;
                Self::BlockEntityData(VarInt(id), nbt.0.to_vec())
            }
            other => Self::Data(other, Value::decode(other, reader, budget)?),
        })
    }
}

/// The entries of an enchantment component, taken from the budget before they are read.
fn levels(reader: &mut Reader, budget: &mut Budget) -> Result<List<(VarInt, VarInt)>, Error> {
    let count = reader.length(reader.remaining())?;
    let mut entries = Vec::with_capacity(value::entry_count(count, reader, budget)?);
    for _ in 0..count {
        entries.push(Decode::decode(reader)?);
    }
    Ok(List(entries))
}

fn encode_kind(kind: DataComponentType, out: &mut Vec<u8>) -> Result<(), Error> {
    VarInt(kind.id().into()).encode(out)
}

fn decode_kind(reader: &mut Reader) -> Result<DataComponentType, Error> {
    let id = reader.var_int()?;
    u16::try_from(id)
        .ok()
        .and_then(DataComponentType::from_id)
        .ok_or(Error::UnknownVariant(id))
}

/// A stack. Empty if its count is zero or negative: only that 0 is then written.
#[derive(Debug, Clone, PartialEq)]
pub struct ItemStack {
    pub count: i32,
    pub item: Item,
    pub added: Vec<Component>,
    /// The item components that the stack removes.
    pub removed: Vec<DataComponentType>,
}

impl ItemStack {
    pub const EMPTY: Self = Self::new(Item::AIR, 0);

    /// A stack without its own components.
    #[must_use]
    pub const fn new(item: Item, count: i32) -> Self {
        Self {
            count,
            item,
            added: Vec::new(),
            removed: Vec::new(),
        }
    }
}

impl Encode for ItemStack {
    fn encode(&self, out: &mut Vec<u8>) -> Result<(), Error> {
        VarInt(self.count.max(0)).encode(out)?;
        if self.count <= 0 {
            return Ok(());
        }
        VarInt(self.item.id().into()).encode(out)?;
        self.encode_patch(out)
    }
}

impl<'a> Decode<'a> for ItemStack {
    fn decode(reader: &mut Reader<'a>) -> Result<Self, Error> {
        let count = reader.var_int()?;
        if count <= 0 {
            return Ok(Self::EMPTY);
        }
        let id = reader.var_int()?;
        let item = u16::try_from(id)
            .ok()
            .and_then(Item::from_id)
            .ok_or(Error::UnknownVariant(id))?;
        // Each entry takes at least one byte: the counts are bounded by what remains.
        let added = reader.length(reader.remaining())?;
        let removed = reader.length(reader.remaining())?;
        let mut budget = Budget::new();
        Self::read_patch(item, count, added, removed, reader, &mut budget)
    }
}

impl ItemStack {
    fn read_patch(
        item: Item,
        count: i32,
        added: usize,
        removed: usize,
        reader: &mut Reader,
        budget: &mut Budget,
    ) -> Result<Self, Error> {
        let mut patch = Patch::new(item, count);
        for _ in 0..added {
            let component = Component::decode_within(reader, budget)?;
            patch.add(component, budget)?;
        }
        for _ in 0..removed {
            patch.remove(decode_kind(reader)?);
        }
        Ok(patch.finish())
    }

    /// `ItemStackTemplate.STREAM_CODEC`: the item before the count, and never empty.
    fn decode_template(reader: &mut Reader, budget: &mut Budget) -> Result<Self, Error> {
        if budget.depth >= MAX_NESTING {
            return Err(Error::TooLong {
                len: usize::from(budget.depth) + 1,
                max: MAX_NESTING.into(),
            });
        }
        value::charge(budget, HELD_STACK_VALUES)?;
        let item = decode_item(reader)?;
        let count = reader.var_int()?;
        if item == Item::AIR || count == 0 {
            return Err(Error::UnknownVariant(count));
        }
        let added = reader.length(reader.remaining())?;
        let removed = reader.length(reader.remaining())?;
        budget.depth += 1;
        let stack = Self::read_patch(item, count, added, removed, reader, budget);
        budget.depth -= 1;
        stack
    }

    /// A template on its own, outside a component.
    pub(crate) fn read_template(reader: &mut Reader) -> Result<Self, Error> {
        Self::decode_template(reader, &mut Budget::new())
    }

    pub(crate) fn encode_template(&self, out: &mut Vec<u8>) -> Result<(), Error> {
        VarInt(self.item.id().into()).encode(out)?;
        VarInt(self.count).encode(out)?;
        self.encode_patch(out)
    }

    /// A component which cannot be written is left out of this stack: it never costs the
    /// packet, and the other stacks in it. [`Component::from_nbt`] reads none such.
    fn encode_patch(&self, out: &mut Vec<u8>) -> Result<(), Error> {
        let start = out.len();
        let mut left_out = Vec::new();
        loop {
            out.truncate(start);
            VarInt((self.added.len() - left_out.len()) as i32).encode(out)?;
            VarInt(self.removed.len() as i32).encode(out)?;
            let kept = self.added.iter().enumerate();
            let mut kept = kept.filter(|(at, _)| !left_out.contains(at));
            let failed = kept.find_map(|(at, one)| one.encode(out).err().map(|error| (at, error)));
            let Some((at, error)) = failed else {
                break;
            };
            report(self.added[at].kind(), &error);
            left_out.push(at);
        }
        for &kind in &self.removed {
            encode_kind(kind, out)?;
        }
        Ok(())
    }
}

/// One line for each type of component: a stack is sent over and over.
fn report(kind: DataComponentType, error: &Error) {
    static SAID: Mutex<Vec<DataComponentType>> = Mutex::new(Vec::new());
    let mut said = SAID.lock().unwrap_or_else(PoisonError::into_inner);
    if !said.contains(&kind) {
        said.push(kind);
        let name = kind.name();
        log::warn!("{name} cannot be written to a client ({error}): left out of its stack");
    }
}

/// The entries of one stack as they are read. As in vanilla, whose patch is a map by type:
/// the last value of a type wins, and a removal wins over a value. A repeated value therefore
/// takes no memory. Each type has its place in a table, so that the time of an entry does not
/// depend on the others.
struct Patch {
    stack: ItemStack,
    position: Vec<Option<usize>>,
    gone: Vec<bool>,
}

impl Patch {
    fn new(item: Item, count: i32) -> Self {
        let types = DataComponentType::REGISTRY.entries.len();
        Self {
            stack: ItemStack::new(item, count),
            position: vec![None; types],
            gone: vec![false; types],
        }
    }

    fn add(&mut self, component: Component, budget: &mut Budget) -> Result<(), Error> {
        match &mut self.position[usize::from(component.kind().id())] {
            Some(at) => {
                value::charge(budget, REPEAT_VALUES)?;
                self.stack.added[*at] = component;
            }
            empty => {
                *empty = Some(self.stack.added.len());
                self.stack.added.push(component);
            }
        }
        Ok(())
    }

    fn remove(&mut self, kind: DataComponentType) {
        if !std::mem::replace(&mut self.gone[usize::from(kind.id())], true) {
            self.stack.removed.push(kind);
        }
    }

    fn finish(mut self) -> ItemStack {
        let gone = &self.gone;
        let added = &mut self.stack.added;
        added.retain(|c| !gone[usize::from(c.kind().id())]);
        self.stack
    }
}

impl Encode for DataComponentType {
    fn encode(&self, out: &mut Vec<u8>) -> Result<(), Error> {
        encode_kind(*self, out)
    }
}

impl<'a> Decode<'a> for DataComponentType {
    fn decode(reader: &mut Reader<'a>) -> Result<Self, Error> {
        decode_kind(reader)
    }
}

pub(crate) fn decode_item(reader: &mut Reader) -> Result<Item, Error> {
    let id = reader.var_int()?;
    u16::try_from(id)
        .ok()
        .and_then(Item::from_id)
        .ok_or(Error::UnknownVariant(id))
}

/// `ItemStackTemplate`: a stack which is always there, its item written before its count.
#[derive(Debug, Clone, PartialEq)]
pub struct ItemTemplate(pub ItemStack);

impl Encode for ItemTemplate {
    fn encode(&self, out: &mut Vec<u8>) -> Result<(), Error> {
        VarInt(self.0.item.id().into()).encode(out)?;
        VarInt(self.0.count).encode(out)?;
        self.0.encode_patch(out)
    }
}

impl<'a> Decode<'a> for ItemTemplate {
    fn decode(reader: &mut Reader<'a>) -> Result<Self, Error> {
        let item = decode_item(reader)?;
        let count = reader.var_int()?;
        let added = reader.length(reader.remaining())?;
        let removed = reader.length(reader.remaining())?;
        let mut budget = Budget::new();
        ItemStack::read_patch(item, count, added, removed, reader, &mut budget).map(Self)
    }
}

/// `HashedStack.ActualItem`: what a click says about a stack, with the components reduced to
/// hashes. Read for its shape; nothing of it is applied.
#[derive(Debug, Clone, PartialEq)]
pub struct HashedItem {
    pub item: Item,
    pub count: VarInt,
    /// (type, hash).
    pub added: List<(DataComponentType, i32), 256>,
    pub removed: List<DataComponentType, 256>,
}

/// `HashedStack`: empty or not.
pub type HashedStack = Option<HashedItem>;

impl Encode for HashedItem {
    fn encode(&self, out: &mut Vec<u8>) -> Result<(), Error> {
        VarInt(self.item.id().into()).encode(out)?;
        self.count.encode(out)?;
        self.added.encode(out)?;
        self.removed.encode(out)
    }
}

impl<'a> Decode<'a> for HashedItem {
    fn decode(reader: &mut Reader<'a>) -> Result<Self, Error> {
        Ok(Self {
            item: decode_item(reader)?,
            count: Decode::decode(reader)?,
            added: Decode::decode(reader)?,
            removed: Decode::decode(reader)?,
        })
    }
}

/// A stack written by a client (`ItemStack.OPTIONAL_UNTRUSTED_STREAM_CODEC`): each value is
/// preceded by its length. Decoding it only reads that shape and allocates nothing: the number
/// of entries is bounded by the packet size alone. [`Self::values`] reads the values.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct UntrustedStack<'a> {
    pub count: i32,
    pub item: Item,
    /// The announced counts of added and removed components.
    pub added: i32,
    pub removed: i32,
    /// Their bytes, with their shape checked.
    pub components: &'a [u8],
}

impl UntrustedStack<'_> {
    /// The stack with its values, within one budget. As in vanilla, a value is read from the
    /// bytes its length announces, and what it leaves of them is ignored.
    /// `Ok(Err)` names a component whose value cannot be read here.
    ///
    /// # Errors
    ///
    /// A value that cannot be decoded, or a stack over [`MAX_STACK_VALUES`].
    pub fn values(&self) -> Result<Result<ItemStack, DataComponentType>, Error> {
        match self.read_values() {
            Ok(stack) => Ok(Ok(stack)),
            Err(Error::UnreadableComponent(id)) => u16::try_from(id)
                .ok()
                .and_then(DataComponentType::from_id)
                .map(Err)
                .ok_or(Error::UnknownVariant(id)),
            Err(error) => Err(error),
        }
    }

    fn read_values(&self) -> Result<ItemStack, Error> {
        let mut reader = Reader::new(self.components);
        let mut patch = Patch::new(self.item, self.count);
        let mut budget = Budget::new();
        for _ in 0..self.added {
            let kind = decode_kind(&mut reader)?;
            let value = ByteArray::<{ i32::MAX as usize }>::decode(&mut reader)?;
            let mut value = Reader::new(value.0);
            let component = Component::decode_value(kind, &mut value, &mut budget)?;
            patch.add(component, &mut budget)?;
        }
        for _ in 0..self.removed {
            patch.remove(decode_kind(&mut reader)?);
        }
        Ok(patch.finish())
    }
}

impl Encode for UntrustedStack<'_> {
    fn encode(&self, out: &mut Vec<u8>) -> Result<(), Error> {
        VarInt(self.count.max(0)).encode(out)?;
        if self.count <= 0 {
            return Ok(());
        }
        VarInt(self.item.id().into()).encode(out)?;
        VarInt(self.added).encode(out)?;
        VarInt(self.removed).encode(out)?;
        out.extend_from_slice(self.components);
        Ok(())
    }
}

impl<'a> Decode<'a> for UntrustedStack<'a> {
    fn decode(reader: &mut Reader<'a>) -> Result<Self, Error> {
        let mut stack = Self {
            count: reader.var_int()?.max(0),
            item: Item::AIR,
            added: 0,
            removed: 0,
            components: &[],
        };
        if stack.count == 0 {
            return Ok(stack);
        }
        stack.item = decode_item(reader)?;
        (stack.added, stack.removed) = (reader.var_int()?, reader.var_int()?);
        let (added, removed) = (stack.added, stack.removed);
        // As in vanilla, a negative number reads nothing, but their sum must be positive.
        if added.wrapping_add(removed) < 0 {
            return Err(Error::NegativeLength(added.wrapping_add(removed)));
        }
        let entries = reader.peek();
        for _ in 0..added {
            decode_kind(reader)?;
            ByteArray::<{ i32::MAX as usize }>::decode(reader)?;
        }
        for _ in 0..removed {
            decode_kind(reader)?;
        }
        stack.components = &entries[..entries.len() - reader.remaining()];
        // `ItemStack.CODEC`, which vanilla applies to the received stack (`validatedStreamCodec`).
        if stack.item != Item::AIR && stack.count > 99 {
            return Err(Error::TooLong {
                len: stack.count as usize,
                max: 99,
            });
        }
        Ok(stack)
    }
}

#[cfg(test)]
mod tests {
    use blazerod_nbt::{Compound, Tag};

    use super::*;

    /// The values of a chest item holding 27 full shulker boxes of enchanted, named items.
    /// `container` is not decoded yet: each of its slots is charged here as one list entry and
    /// a record of up to seven fields. A name is NBT, bounded in bytes and not counted.
    #[test]
    fn a_chest_of_full_shulker_boxes_of_enchanted_items_fits_the_budget() {
        let item = |name: &str| Item::from_name(name).unwrap();
        let container = |held: ItemStack| {
            let slot = Value::Stack(Some(Box::new(held)));
            Component::Data(DataComponentType::CONTAINER, Value::List(vec![slot; 27]))
        };
        let levels: Vec<_> = (0..10).map(|id| (VarInt(id), VarInt(5))).collect();
        let mut sword = ItemStack::new(item("minecraft:diamond_sword"), 1);
        sword.added = vec![
            Component::Enchantments(List(levels.clone())),
            Component::StoredEnchantments(List(levels)),
        ];
        let mut shulker = ItemStack::new(item("minecraft:shulker_box"), 1);
        shulker.added.push(container(sword));
        let chest = container(shulker);
        let mut bytes = Vec::new();
        chest.encode(&mut bytes).unwrap();
        let mut budget = Budget::new();
        let read = Component::decode_within(&mut Reader::new(&bytes), &mut budget).unwrap();
        assert_eq!(read, chest);
        // 27 boxes, 729 swords and 14,580 enchantments: a fifth of the budget.
        let spent = MAX_STACK_VALUES - budget.values;
        assert_eq!(spent, 756 * (1 + HELD_STACK_VALUES) + 729 * 20);
    }

    fn compound<const N: usize>(entries: [(&str, Tag); N]) -> Tag {
        let mut compound = Compound::new();
        for (key, value) in entries {
            compound.insert(key, value);
        }
        Tag::Compound(compound)
    }

    /// A string of an NBT file, too long for the network, costs only its component: in a
    /// stack held by each kind of holder, and by holders inside each other.
    #[test]
    fn a_component_that_cannot_be_sent_is_dropped_alone_wherever_it_is_held() {
        use DataComponentType as Kind;
        let text = |value: &str| Tag::String(value.into());
        let strings = Tag::List(vec![text(&"a".repeat(40_000))]);
        let faulty = compound([("strings", strings)]);
        assert!(Component::from_nbt(Kind::CUSTOM_MODEL_DATA, &faulty).is_none());
        let stone = |faulty: Option<&Tag>| {
            let mut components = Compound::new();
            components.insert("minecraft:damage", Tag::Int(3));
            if let Some(faulty) = faulty {
                components.insert("minecraft:custom_model_data", faulty.clone());
            }
            compound([
                ("id", text("minecraft:stone")),
                ("components", Tag::Compound(components)),
            ])
        };
        let stacks = |held: Tag| Tag::List(vec![held]);
        let slots = |held: Tag| Tag::List(vec![compound([("slot", Tag::Int(0)), ("item", held)])]);
        // A shulker box holding a bundle holding the stone.
        let boxed = |held: Tag| {
            let holding = |id: &str, name: &str, value: Tag| {
                compound([("id", text(id)), ("components", compound([(name, value)]))])
            };
            let bundle = "minecraft:bundle_contents";
            let bundled = holding("minecraft:bundle", bundle, stacks(held));
            stacks(holding(
                "minecraft:shulker_box",
                "minecraft:container",
                slots(bundled),
            ))
        };
        let holders: [(Kind, &dyn Fn(Tag) -> Tag); 4] = [
            (Kind::CONTAINER, &slots),
            (Kind::BUNDLE_CONTENTS, &stacks),
            (Kind::CHARGED_PROJECTILES, &stacks),
            (Kind::CHARGED_PROJECTILES, &boxed),
        ];
        for (kind, holding) in holders {
            let read = Component::from_nbt(kind, &holding(stone(Some(&faulty)))).expect("kept");
            read.encode(&mut Vec::new()).expect("sent");
            assert_eq!(read.to_nbt(), Some(holding(stone(None))), "{}", kind.name());
        }
    }

    /// `ListCodec` takes a number array for a list: none of its entries is a stack.
    #[test]
    fn a_number_array_is_a_holder_of_nothing() {
        for kind in [
            DataComponentType::CONTAINER,
            DataComponentType::BUNDLE_CONTENTS,
            DataComponentType::CHARGED_PROJECTILES,
        ] {
            for tag in [
                Tag::ByteArray(vec![1]),
                Tag::IntArray(vec![1]),
                Tag::LongArray(vec![1]),
            ] {
                let empty = Component::Data(kind, Value::List(Vec::new()));
                assert_eq!(
                    Component::from_nbt(kind, &tag),
                    Some(empty),
                    "{}",
                    kind.name()
                );
            }
        }
    }

    /// A bundle holding a bundle, and so on, `depth` stacks under the component.
    #[test]
    fn stacks_are_held_up_to_a_depth() {
        let bundle = Item::from_name("minecraft:bundle").unwrap();
        let contents = |held: ItemStack| {
            let held = Value::Stack(Some(Box::new(held)));
            Component::Data(DataComponentType::BUNDLE_CONTENTS, Value::List(vec![held]))
        };
        let nested = |depth: u8| {
            let mut component = contents(ItemStack::new(bundle, 1));
            for _ in 1..depth {
                let mut held = ItemStack::new(bundle, 1);
                held.added.push(component);
                component = contents(held);
            }
            component
        };
        let decode = |component: &Component| {
            let mut bytes = Vec::new();
            component.encode(&mut bytes).unwrap();
            Component::decode(&mut Reader::new(&bytes))
        };
        let deepest = nested(MAX_NESTING);
        assert_eq!(decode(&deepest), Ok(deepest.clone()));
        assert!(matches!(
            decode(&nested(MAX_NESTING + 1)),
            Err(Error::TooLong { .. })
        ));
        // The same bound from a file.
        for (depth, fits) in [(MAX_NESTING, true), (MAX_NESTING + 1, false)] {
            let tag = nested(depth).to_nbt().unwrap();
            let read = Component::from_nbt(DataComponentType::BUNDLE_CONTENTS, &tag).unwrap();
            assert_eq!(read == nested(depth), fits, "{depth}");
        }
    }

    /// What a cartography table has still to do to a map is in no file.
    #[test]
    fn the_step_of_a_map_being_made_is_not_written() {
        let mut map = ItemStack::new(Item::from_name("minecraft:filled_map").unwrap(), 1);
        map.added = vec![Component::MapPostProcessing(VarInt(1))];
        assert_eq!(map.write_components(), Some(Compound::new()));
    }

    /// A rocket and its star, as a file holds them and as they are sent.
    #[test]
    fn the_fireworks_are_sent_with_the_flight_as_an_unsigned_byte() {
        use DataComponentType as Kind;
        let mut explosion = Compound::new();
        explosion.insert("shape", Tag::String("star".into()));
        explosion.insert("colors", Tag::List(vec![Tag::Int(1), Tag::Int(2)]));
        explosion.insert("has_twinkle", Tag::Byte(1));
        let fireworks = |flight: i8| {
            compound([
                ("flight_duration", Tag::Byte(flight)),
                (
                    "explosions",
                    Tag::List(vec![Tag::Compound(explosion.clone())]),
                ),
            ])
        };
        let read = Component::from_nbt(Kind::FIREWORKS, &fireworks(-56)).unwrap();
        let mut bytes = Vec::new();
        read.encode(&mut bytes).unwrap();
        // The type, 200 ticks of flight, one blast: a star, two colours, none to fade to, no
        // trail, a twinkle.
        let kind = u8::try_from(Kind::FIREWORKS.id()).unwrap();
        let blast = [1, 2, 2, 0, 0, 0, 1, 0, 0, 0, 2, 0, 0, 1];
        let expected: Vec<u8> = [kind, 0xc8, 0x01].into_iter().chain(blast).collect();
        assert_eq!(bytes, expected);
        assert_eq!(read.to_nbt(), Some(fireworks(-56)));
        let back = Component::decode_within(&mut Reader::new(&bytes), &mut Budget::new());
        assert_eq!(back.unwrap(), read);

        // 257 blasts: the file keeps 256, and a client may not send them.
        let many = Tag::List(vec![Tag::Compound(explosion.clone()); 257]);
        let read = Component::from_nbt(Kind::FIREWORKS, &compound([("explosions", many)]));
        let Some(Tag::Compound(kept)) = read.unwrap().to_nbt() else {
            panic!("a compound");
        };
        assert!(matches!(kept.get("explosions"), Some(Tag::List(list)) if list.len() == 256));
        let mut bytes = vec![kind, 0, 0x81, 0x02];
        bytes.extend(blast[1..].iter().cycle().take(13 * 257));
        assert!(Component::decode_within(&mut Reader::new(&bytes), &mut Budget::new()).is_err());
    }

    #[test]
    fn a_lodestone_tracker_goes_as_vanilla_writes_it() {
        use DataComponentType as Kind;
        let text = |value: &str| Tag::String(value.into());
        let there = compound([
            ("dimension", text("minecraft:the_nether")),
            ("pos", Tag::IntArray(vec![1, -2, 3])),
        ]);
        for (tag, written) in [
            (
                compound([("target", there.clone()), ("tracked", Tag::Byte(0))]),
                compound([("target", there.clone()), ("tracked", Tag::Byte(0))]),
            ),
            // Tracked unless said otherwise, and then not written.
            (
                compound([("target", there.clone())]),
                compound([("target", there)]),
            ),
            (compound([("tracked", Tag::Byte(1))]), compound([])),
        ] {
            let value = Value::from_nbt(Kind::LODESTONE_TRACKER, &tag).unwrap();
            assert_eq!(value.to_nbt(Kind::LODESTONE_TRACKER), Some(written));
            let component = Component::Data(Kind::LODESTONE_TRACKER, value);
            let mut bytes = Vec::new();
            component.encode(&mut bytes).unwrap();
            let read = Component::decode_within(&mut Reader::new(&bytes), &mut Budget::new());
            assert_eq!(read.unwrap(), component);
        }
        let value = Value::from_nbt(
            Kind::LODESTONE_TRACKER,
            &compound([("tracked", Tag::Byte(1))]),
        );
        let mut bytes = Vec::new();
        Component::Data(Kind::LODESTONE_TRACKER, value.unwrap())
            .encode(&mut bytes)
            .unwrap();
        // The type, no target, tracked.
        assert_eq!(bytes[bytes.len() - 2..], [0, 1]);
        // Three numbers, no fewer, no more.
        for pos in [vec![1, 2], vec![1, 2, 3, 4]] {
            let there = compound([
                ("dimension", text("minecraft:overworld")),
                ("pos", Tag::IntArray(pos)),
            ]);
            let read = Value::from_nbt(Kind::LODESTONE_TRACKER, &compound([("target", there)]));
            assert_eq!(
                read,
                Some(Value::Record(vec![None, Some(Value::Bool(true))]))
            );
        }
    }
}
