//! The entities of a dimension that are not players, of all kinds: one list in ID order, with one
//! index of sections, column of chunk by column. A kind is its behaviour: its tick, what players
//! are told of it and its entry in the entity files.

use census::Census;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::marker::PhantomData;

use blazerod_data::{EntityType, Item};
use blazerod_nbt::Compound;
use blazerod_worldgen::random::LegacyRandom;

use crate::arrow::Arrow;
use crate::boat::Boat;
use crate::bobber::Bobber;
use crate::body::{Body, cell};
use crate::bolt::Bolt;
use crate::cloud::Cloud;
use crate::collision::{BlockView, Collider};
use crate::experience_orb::{ExperienceOrb, GROUPS, Surroundings};
use crate::falling::FallingBlock;
use crate::game::Tracked;
use crate::item_entity::ItemEntity;
use crate::mob::Mob;
use crate::rocket::Rocket;
use crate::thrown::Thrown;
use crate::tnt::Tnt;

mod by_block;
pub(crate) mod census;
pub(crate) mod described;
use by_block::{ByBlock, Place};

/// One entity of any kind. An enum rather than a trait object: the kinds are known when
/// compiling, those as small as these lie in the list itself, and each `match` makes a new kind
/// give its behaviour. A kind much larger is to be boxed, so as not to widen the others.
#[derive(Debug, Clone)]
pub enum Entity {
    Item(ItemEntity),
    Orb(ExperienceOrb),
    /// Boxed: far larger than the others, which it would widen.
    Mob(Box<Mob>),
    Arrow(Box<Arrow>),
    Thrown(Box<Thrown>),
    Cloud(Box<Cloud>),
    Falling(Box<FallingBlock>),
    Tnt(Box<Tnt>),
    Boat(Box<Boat>),
    Bolt(Box<Bolt>),
    Rocket(Box<Rocket>),
    Bobber(Box<Bobber>),
}

/// What a piston does to an entity in the way of what it moves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PistonReaction {
    Push,
    /// It is left where it is, its velocity too.
    Ignore,
}

/// The number of variants of [`Entity`].
const KINDS: usize = 12;

/// What shares a part of a section, for those that look for their likes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Key {
    Item(Item),
    /// The group of identities and the value.
    Orb(i32, i32),
    Mob(EntityType),
    Arrow(EntityType),
    Thrown(EntityType),
    Cloud,
    Falling,
    Tnt,
    Bolt,
    Rocket,
    Bobber,
    Boat(EntityType),
}

/// A variant of [`Entity`], to ask the list for those of one kind.
pub trait Kind: Into<Entity> {
    const INDEX: usize;
    fn of(entity: &Entity) -> Option<&Self>;
    fn of_mut(entity: &mut Entity) -> Option<&mut Self>;
}

macro_rules! kind {
    ($type:ty, $variant:ident, $index:expr) => {
        impl From<$type> for Entity {
            fn from(entity: $type) -> Self {
                Self::$variant(entity)
            }
        }

        impl Kind for $type {
            const INDEX: usize = $index;

            fn of(entity: &Entity) -> Option<&Self> {
                match entity {
                    Entity::$variant(entity) => Some(entity),
                    _ => None,
                }
            }

            fn of_mut(entity: &mut Entity) -> Option<&mut Self> {
                match entity {
                    Entity::$variant(entity) => Some(entity),
                    _ => None,
                }
            }
        }
    };
}

kind!(ItemEntity, Item, 0);
kind!(ExperienceOrb, Orb, 1);

impl From<Mob> for Entity {
    fn from(mob: Mob) -> Self {
        Self::Mob(Box::new(mob))
    }
}

impl Kind for Mob {
    const INDEX: usize = 2;

    fn of(entity: &Entity) -> Option<&Self> {
        match entity {
            Entity::Mob(mob) => Some(mob),
            _ => None,
        }
    }

    fn of_mut(entity: &mut Entity) -> Option<&mut Self> {
        match entity {
            Entity::Mob(mob) => Some(mob),
            _ => None,
        }
    }
}

impl From<Arrow> for Entity {
    fn from(arrow: Arrow) -> Self {
        Self::Arrow(Box::new(arrow))
    }
}

impl Kind for Arrow {
    const INDEX: usize = 3;

    fn of(entity: &Entity) -> Option<&Self> {
        match entity {
            Entity::Arrow(arrow) => Some(arrow),
            _ => None,
        }
    }

    fn of_mut(entity: &mut Entity) -> Option<&mut Self> {
        match entity {
            Entity::Arrow(arrow) => Some(arrow),
            _ => None,
        }
    }
}

impl From<Thrown> for Entity {
    fn from(thrown: Thrown) -> Self {
        Self::Thrown(Box::new(thrown))
    }
}

impl Kind for Thrown {
    const INDEX: usize = 4;

    fn of(entity: &Entity) -> Option<&Self> {
        match entity {
            Entity::Thrown(thrown) => Some(thrown),
            _ => None,
        }
    }

    fn of_mut(entity: &mut Entity) -> Option<&mut Self> {
        match entity {
            Entity::Thrown(thrown) => Some(thrown),
            _ => None,
        }
    }
}

impl From<Cloud> for Entity {
    fn from(cloud: Cloud) -> Self {
        Self::Cloud(Box::new(cloud))
    }
}

impl Kind for Cloud {
    const INDEX: usize = 5;

    fn of(entity: &Entity) -> Option<&Self> {
        match entity {
            Entity::Cloud(cloud) => Some(cloud),
            _ => None,
        }
    }

    fn of_mut(entity: &mut Entity) -> Option<&mut Self> {
        match entity {
            Entity::Cloud(cloud) => Some(cloud),
            _ => None,
        }
    }
}

impl From<FallingBlock> for Entity {
    fn from(block: FallingBlock) -> Self {
        Self::Falling(Box::new(block))
    }
}

impl Kind for FallingBlock {
    const INDEX: usize = 6;

    fn of(entity: &Entity) -> Option<&Self> {
        match entity {
            Entity::Falling(block) => Some(block),
            _ => None,
        }
    }

    fn of_mut(entity: &mut Entity) -> Option<&mut Self> {
        match entity {
            Entity::Falling(block) => Some(block),
            _ => None,
        }
    }
}

impl From<Tnt> for Entity {
    fn from(tnt: Tnt) -> Self {
        Self::Tnt(Box::new(tnt))
    }
}

impl Kind for Tnt {
    const INDEX: usize = 7;

    fn of(entity: &Entity) -> Option<&Self> {
        match entity {
            Entity::Tnt(tnt) => Some(tnt),
            _ => None,
        }
    }

    fn of_mut(entity: &mut Entity) -> Option<&mut Self> {
        match entity {
            Entity::Tnt(tnt) => Some(tnt),
            _ => None,
        }
    }
}

impl From<Boat> for Entity {
    fn from(boat: Boat) -> Self {
        Self::Boat(Box::new(boat))
    }
}

impl Kind for Boat {
    const INDEX: usize = 11;

    fn of(entity: &Entity) -> Option<&Self> {
        match entity {
            Entity::Boat(boat) => Some(boat),
            _ => None,
        }
    }

    fn of_mut(entity: &mut Entity) -> Option<&mut Self> {
        match entity {
            Entity::Boat(boat) => Some(boat),
            _ => None,
        }
    }
}

impl From<Bolt> for Entity {
    fn from(bolt: Bolt) -> Self {
        Self::Bolt(Box::new(bolt))
    }
}

impl Kind for Bolt {
    const INDEX: usize = 8;

    fn of(entity: &Entity) -> Option<&Self> {
        match entity {
            Entity::Bolt(bolt) => Some(bolt),
            _ => None,
        }
    }

    fn of_mut(entity: &mut Entity) -> Option<&mut Self> {
        match entity {
            Entity::Bolt(bolt) => Some(bolt),
            _ => None,
        }
    }
}

impl From<Bobber> for Entity {
    fn from(bobber: Bobber) -> Self {
        Self::Bobber(Box::new(bobber))
    }
}

impl Kind for Bobber {
    const INDEX: usize = 9;

    fn of(entity: &Entity) -> Option<&Self> {
        match entity {
            Entity::Bobber(bobber) => Some(bobber),
            _ => None,
        }
    }

    fn of_mut(entity: &mut Entity) -> Option<&mut Self> {
        match entity {
            Entity::Bobber(bobber) => Some(bobber),
            _ => None,
        }
    }
}

impl From<Rocket> for Entity {
    fn from(rocket: Rocket) -> Self {
        Self::Rocket(Box::new(rocket))
    }
}

impl Kind for Rocket {
    const INDEX: usize = 10;

    fn of(entity: &Entity) -> Option<&Self> {
        match entity {
            Entity::Rocket(rocket) => Some(rocket),
            _ => None,
        }
    }

    fn of_mut(entity: &mut Entity) -> Option<&mut Self> {
        match entity {
            Entity::Rocket(rocket) => Some(rocket),
            _ => None,
        }
    }
}

impl Entity {
    /// None for what is not of a kind we can hold: the caller keeps it as it is.
    pub(crate) fn load(id: i32, data: &Compound, new_uuid: u128) -> Option<Self> {
        let item = ItemEntity::load(id, data, new_uuid).map(Self::Item);
        item.or_else(|| ExperienceOrb::load(id, data, new_uuid).map(Self::Orb))
            .or_else(|| Mob::load(id, data, new_uuid).map(Self::from))
            .or_else(|| Arrow::load(id, data, new_uuid).map(Self::from))
            .or_else(|| Thrown::load(id, data, new_uuid).map(Self::from))
            .or_else(|| Cloud::load(id, data, new_uuid).map(Self::from))
            .or_else(|| FallingBlock::load(id, data, new_uuid).map(Self::from))
            .or_else(|| Tnt::load(id, data, new_uuid).map(Self::from))
            .or_else(|| Bolt::load(id, data, new_uuid).map(Self::from))
            .or_else(|| Rocket::load(id, data, new_uuid).map(Self::from))
            .or_else(|| Boat::load(id, data, new_uuid).map(Self::from))
    }

    /// The entry of the entity list of its chunk.
    pub(crate) fn save(&self) -> Compound {
        match self {
            Self::Item(item) => item.save(),
            Self::Orb(orb) => orb.save(),
            Self::Mob(mob) => mob.save(),
            Self::Arrow(arrow) => arrow.save(),
            Self::Thrown(thrown) => thrown.save(),
            Self::Cloud(cloud) => cloud.save(),
            Self::Falling(block) => block.save(),
            Self::Tnt(tnt) => tnt.save(),
            Self::Boat(boat) => boat.save(),
            Self::Bolt(bolt) => bolt.save(),
            Self::Rocket(rocket) => rocket.save(),
            // `noSave`.
            Self::Bobber(_) => Compound::new(),
        }
    }

    pub(crate) fn id(&self) -> i32 {
        match self {
            Self::Item(item) => item.id,
            Self::Orb(orb) => orb.id,
            Self::Mob(mob) => mob.id,
            Self::Arrow(arrow) => arrow.id,
            Self::Thrown(thrown) => thrown.id,
            Self::Cloud(cloud) => cloud.id,
            Self::Falling(block) => block.id,
            Self::Tnt(tnt) => tnt.id,
            Self::Boat(boat) => boat.id,
            Self::Bolt(bolt) => bolt.id,
            Self::Rocket(rocket) => rocket.id,
            Self::Bobber(bobber) => bobber.id,
        }
    }

    pub(crate) fn uuid(&self) -> u128 {
        match self {
            Self::Item(item) => item.uuid,
            Self::Orb(orb) => orb.uuid,
            Self::Mob(mob) => mob.uuid,
            Self::Arrow(arrow) => arrow.uuid,
            Self::Thrown(thrown) => thrown.uuid,
            Self::Cloud(cloud) => cloud.uuid,
            Self::Falling(block) => block.uuid,
            Self::Tnt(tnt) => tnt.uuid,
            Self::Boat(boat) => boat.uuid,
            Self::Bolt(bolt) => bolt.uuid,
            Self::Rocket(rocket) => rocket.uuid,
            Self::Bobber(bobber) => bobber.uuid,
        }
    }

    pub(crate) fn body(&self) -> &Body {
        match self {
            Self::Item(item) => item,
            Self::Orb(orb) => orb,
            Self::Mob(mob) => mob,
            Self::Arrow(arrow) => arrow,
            Self::Thrown(thrown) => thrown,
            Self::Cloud(cloud) => cloud,
            Self::Falling(block) => block,
            Self::Tnt(tnt) => tnt,
            Self::Boat(boat) => boat,
            Self::Bolt(bolt) => &bolt.body,
            Self::Rocket(rocket) => rocket,
            Self::Bobber(bobber) => bobber,
        }
    }

    pub(crate) fn body_mut(&mut self) -> &mut Body {
        match self {
            Self::Item(item) => item,
            Self::Orb(orb) => orb,
            Self::Mob(mob) => mob,
            Self::Arrow(arrow) => arrow,
            Self::Thrown(thrown) => thrown,
            Self::Cloud(cloud) => cloud,
            Self::Falling(block) => block,
            Self::Tnt(tnt) => tnt,
            Self::Boat(boat) => boat,
            Self::Bolt(bolt) => &mut bolt.body,
            Self::Rocket(rocket) => rocket,
            Self::Bobber(bobber) => bobber,
        }
    }

    pub(crate) fn removed(&self) -> bool {
        match self {
            Self::Item(item) => item.removed,
            Self::Orb(orb) => orb.removed,
            Self::Mob(mob) => mob.removed,
            Self::Arrow(arrow) => arrow.removed,
            Self::Thrown(thrown) => thrown.removed,
            Self::Cloud(cloud) => cloud.removed,
            Self::Falling(block) => block.removed,
            Self::Tnt(tnt) => tnt.removed,
            Self::Boat(boat) => boat.removed,
            Self::Bolt(bolt) => bolt.removed,
            Self::Rocket(rocket) => rocket.removed,
            Self::Bobber(bobber) => bobber.removed,
        }
    }

    /// `getPistonPushReaction`. Of the kinds which are to come, vanilla ignores markers,
    /// displays, interactions, ominous item spawners and armor stands which are markers.
    pub(crate) fn piston_reaction(&self) -> PistonReaction {
        match self {
            Self::Cloud(_) | Self::Bolt(_) => PistonReaction::Ignore,
            Self::Item(_)
            | Self::Orb(_)
            | Self::Mob(_)
            | Self::Arrow(_)
            | Self::Thrown(_)
            | Self::Falling(_)
            | Self::Tnt(_)
            | Self::Rocket(_)
            | Self::Bobber(_)
            | Self::Boat(_) => PistonReaction::Push,
        }
    }

    pub(crate) fn remove(&mut self) {
        match self {
            Self::Item(item) => item.removed = true,
            Self::Orb(orb) => orb.removed = true,
            Self::Mob(mob) => mob.removed = true,
            Self::Arrow(arrow) => arrow.removed = true,
            Self::Thrown(thrown) => thrown.removed = true,
            Self::Cloud(cloud) => cloud.removed = true,
            Self::Falling(block) => block.removed = true,
            Self::Tnt(tnt) => tnt.removed = true,
            Self::Boat(boat) => boat.removed = true,
            Self::Bolt(bolt) => bolt.removed = true,
            Self::Rocket(rocket) => rocket.removed = true,
            Self::Bobber(bobber) => bobber.removed = true,
        }
    }

    fn key(&self) -> Key {
        match self {
            Self::Item(item) => Key::Item(item.stack.kind.item),
            Self::Orb(orb) => Key::Orb(orb.id.rem_euclid(GROUPS), orb.value),
            Self::Mob(mob) => Key::Mob(mob.species.kind),
            Self::Arrow(arrow) => Key::Arrow(arrow.kind),
            Self::Thrown(thrown) => Key::Thrown(thrown.kind),
            Self::Cloud(_) => Key::Cloud,
            Self::Falling(_) => Key::Falling,
            Self::Tnt(_) => Key::Tnt,
            Self::Boat(boat) => Key::Boat(boat.kind),
            Self::Bolt(_) => Key::Bolt,
            Self::Rocket(_) => Key::Rocket,
            Self::Bobber(_) => Key::Bobber,
        }
    }

    /// How many it stands for, of which [`Group::smallest`] keeps the least.
    fn count(&self) -> i32 {
        match self {
            Self::Item(item) => item.stack.count,
            Self::Orb(orb) => orb.count,
            Self::Mob(_) => 1,
            Self::Arrow(_)
            | Self::Thrown(_)
            | Self::Cloud(_)
            | Self::Falling(_)
            | Self::Tnt(_)
            | Self::Bolt(_)
            | Self::Rocket(_)
            | Self::Bobber(_)
            | Self::Boat(_) => 1,
        }
    }

    fn kind(&self) -> usize {
        match self {
            Self::Item(_) => ItemEntity::INDEX,
            Self::Orb(_) => ExperienceOrb::INDEX,
            Self::Mob(_) => Mob::INDEX,
            Self::Arrow(_) => Arrow::INDEX,
            Self::Thrown(_) => Thrown::INDEX,
            Self::Cloud(_) => Cloud::INDEX,
            Self::Falling(_) => FallingBlock::INDEX,
            Self::Tnt(_) => Tnt::INDEX,
            Self::Boat(_) => Boat::INDEX,
            Self::Bolt(_) => Bolt::INDEX,
            Self::Rocket(_) => Rocket::INDEX,
            Self::Bobber(_) => Bobber::INDEX,
        }
    }
}

pub(crate) fn section(position: [f64; 3]) -> [i32; 3] {
    cell(position).map(|c| c >> 4)
}

/// Where the tick of the entities has got to, and those gone during it, in the order they went.
#[derive(Debug)]
pub(crate) struct Pass {
    order: Vec<usize>,
    next: usize,
    pub(crate) gone: Vec<i32>,
}

#[derive(Debug)]
pub(crate) struct Entry {
    pub(crate) entity: Entity,
    /// What players know of it.
    pub(crate) tracked: Tracked,
    /// Where the index has it.
    section: [i32; 3],
    /// Where [`ByBlock`] has it, if an item.
    place: Place,
    key: Key,
    /// When it entered its section.
    arrival: u64,
    /// When it entered the ticking list; none while it is not in it.
    since: Option<u64>,
    /// Out of the index: only its place in the list is left, until [`Store::compact`].
    gone: bool,
    /// Where the census counts it.
    counted: census::Counted,
}

/// Those of one [`Key`] in a section.
#[derive(Debug)]
pub(crate) struct Group {
    /// Indices in the list, in the order they entered the section.
    pub(crate) members: Vec<usize>,
    /// At most the smallest [`Entity::count`] here, since [`Store::refresh_smallest`].
    pub(crate) smallest: i32,
}

type Section = HashMap<Key, Group>;

/// One chunk's part of the index.
#[derive(Debug)]
struct Column {
    /// Whether its entities tick, as of the last [`Store::follow`].
    ticking: bool,
    /// By `y` as section keys sort it: the negative ones last.
    sections: BTreeMap<u32, Section>,
}

/// The coordinates from `low` to `high` as section keys sort them: the negative ones last.
fn unsigned(low: i32, high: i32) -> impl Iterator<Item = i32> {
    (low.max(0)..=high).chain(low..=high.min(-1))
}

#[derive(Debug, Default)]
pub(crate) struct Store {
    /// Sorted by ID. Those gone keep their places until they are half of the list, so that
    /// taking some out does not walk all.
    entries: Vec<Entry>,
    /// How many places are of entities gone.
    gone: usize,
    /// A pass of the tick holds places of the entries, so that none may move.
    ticking: bool,
    /// Those of the entities present, each with the ID.
    uuids: HashMap<u128, i32>,
    columns: HashMap<[i32; 2], Column>,
    blocks: ByBlock,
    counts: [usize; KINDS],
    census: Census,
    /// Orders the arrivals in sections and in the ticking list.
    clock: u64,
    /// Indices being worked on, kept to spare the allocation.
    pub(crate) scratch: Vec<usize>,
    /// The list of those around a creature, between two of them.
    pub(crate) kin: Vec<crate::mob::family::Kin>,
    /// How many times the list was walked to close its gaps.
    #[cfg(test)]
    pub(crate) compactions: usize,
}

/// Those of one kind among the entities of a dimension, in ID order.
#[derive(Debug, Clone, Copy)]
pub struct Of<'a, T> {
    store: &'a Store,
    kind: PhantomData<T>,
}

impl<'a, T: Kind + 'a> Of<'a, T> {
    #[must_use]
    pub fn len(&self) -> usize {
        self.store.counts[T::INDEX]
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn iter(&self) -> impl Iterator<Item = &'a T> + use<'a, T> {
        self.store.live().filter_map(|e| T::of(&e.entity))
    }

    #[must_use]
    pub fn get(&self, id: i32) -> Option<&'a T> {
        self.store.get(id)
    }
}

impl Store {
    pub(crate) fn of<T: Kind>(&self) -> Of<'_, T> {
        Of {
            store: self,
            kind: PhantomData,
        }
    }

    /// How many blocks sideways from where it is filed a body may reach: what looks for those
    /// around a place by filing looks that much further. Only a cloud is wide, up to a radius
    /// of 32.
    pub(crate) fn reach(&self) -> i32 {
        match self.counts[Cloud::INDEX] {
            0 => 2,
            _ => 32,
        }
    }

    /// Those present, in ID order.
    pub(crate) fn live(&self) -> impl Iterator<Item = &Entry> {
        self.entries.iter().filter(|e| !e.gone)
    }

    pub(crate) fn live_mut(&mut self) -> impl Iterator<Item = &mut Entry> {
        self.entries.iter_mut().filter(|e| !e.gone)
    }

    /// What a walk over all of them passes over.
    pub(crate) fn places(&self) -> usize {
        self.entries.len()
    }

    pub(crate) fn entry(&self, at: usize) -> &Entry {
        &self.entries[at]
    }

    pub(crate) fn entry_mut(&mut self, at: usize) -> &mut Entry {
        &mut self.entries[at]
    }

    /// The place of the entity `id`.
    pub(crate) fn index(&self, id: i32) -> Option<usize> {
        let entries = &self.entries;
        let at = entries.binary_search_by_key(&id, |e| e.entity.id()).ok()?;
        (!entries[at].gone).then_some(at)
    }

    /// Whether an entity of this UUID is present.
    pub(crate) fn holds(&self, uuid: u128) -> bool {
        self.uuids.contains_key(&uuid)
    }

    /// The entity of this UUID, if present.
    pub(crate) fn by_uuid(&self, uuid: u128) -> Option<&Entity> {
        let at = self.index(*self.uuids.get(&uuid)?)?;
        Some(&self.entries[at].entity)
    }

    /// The places of the entities of the chunk `at`, in the order vanilla stores them: section by
    /// section, those of one by arrival (`storeChunkSections`).
    pub(crate) fn in_chunk(&self, at: [i32; 2]) -> Vec<usize> {
        let Some(column) = self.columns.get(&at) else {
            return Vec::new();
        };
        let mut found: Vec<usize> = Vec::new();
        for groups in column.sections.values() {
            let from = found.len();
            found.extend(groups.values().flat_map(|group| &group.members));
            found[from..].sort_unstable_by_key(|&at| self.entries[at].arrival);
        }
        found
    }

    /// The chunks which hold entities, in no particular order.
    pub(crate) fn chunks(&self) -> impl Iterator<Item = [i32; 2]> {
        self.columns.keys().copied()
    }

    /// Every entity of the world, by id: the order in which they came into it.
    pub(crate) fn entities(&self) -> impl Iterator<Item = &Entity> {
        self.live().map(|entry| &entry.entity)
    }

    pub(crate) fn get<T: Kind>(&self, id: i32) -> Option<&T> {
        T::of(&self.entries[self.index(id)?].entity)
    }

    pub(crate) fn get_mut<T: Kind>(&mut self, id: i32) -> Option<&mut T> {
        let at = self.index(id)?;
        T::of_mut(&mut self.entries[at].entity)
    }

    /// The one at `at` in the list, if of this kind.
    pub(crate) fn at<T: Kind>(&self, at: usize) -> Option<&T> {
        T::of(&self.entries.get(at)?.entity)
    }

    pub(crate) fn at_mut<T: Kind>(&mut self, at: usize) -> Option<&mut T> {
        T::of_mut(&mut self.entries.get_mut(at)?.entity)
    }

    /// Two different ones of this kind, by their places in the list.
    pub(crate) fn two_mut<T: Kind>(&mut self, a: usize, b: usize) -> Option<(&mut T, &mut T)> {
        let [a, b] = self.entries.get_disjoint_mut([a, b]).ok()?;
        Some((T::of_mut(&mut a.entity)?, T::of_mut(&mut b.entity)?))
    }

    /// The ID of `entity` must be larger than all those present. Returns its place. `ticking`
    /// says whether a chunk ticks, asked for one where nothing was yet.
    pub(crate) fn add(
        &mut self,
        entity: impl Into<Entity>,
        ticking: impl Fn([i32; 2]) -> bool,
    ) -> usize {
        let entity = entity.into();
        debug_assert!(
            self.entries
                .last()
                .is_none_or(|last| last.entity.id() < entity.id())
        );
        self.counts[entity.kind()] += 1;
        self.uuids.insert(entity.uuid(), entity.id());
        let at = self.entries.len();
        self.entries.push(Entry {
            tracked: Tracked::of(&entity),
            section: section(entity.body().position),
            place: Place::default(),
            key: entity.key(),
            entity,
            arrival: 0,
            since: None,
            gone: false,
            counted: None,
        });
        self.census.follow(&mut self.entries[at]);
        self.enter(at, &ticking);
        self.add_block(at);
        at
    }

    /// The entity at `at` arrives in the section of its entry. It is then in the ticking list
    /// if the chunk ticks, where it already was if it was (`updateStatus`).
    fn enter(&mut self, at: usize, ticking: &impl Fn([i32; 2]) -> bool) {
        self.clock += 1;
        let entry = &mut self.entries[at];
        entry.arrival = self.clock;
        let [x, y, z] = entry.section;
        let column = self.columns.entry([x, z]).or_insert_with(|| Column {
            ticking: ticking([x, z]),
            sections: BTreeMap::new(),
        });
        entry.since = column.ticking.then(|| entry.since.unwrap_or(self.clock));
        let group = column
            .sections
            .entry(y as u32)
            .or_default()
            .entry(entry.key);
        let group = group.or_insert_with(|| Group {
            members: Vec::new(),
            smallest: i32::MAX,
        });
        group.members.push(at);
        group.smallest = group.smallest.min(entry.entity.count());
    }

    /// Takes out of the part `key` of a section those that `keep` does not accept.
    fn leave(
        columns: &mut HashMap<[i32; 2], Column>,
        [x, y, z]: [i32; 3],
        key: Key,
        keep: impl Fn(usize) -> bool,
    ) {
        let Some(column) = columns.get_mut(&[x, z]) else {
            return;
        };
        let Some(groups) = column.sections.get_mut(&(y as u32)) else {
            return;
        };
        if let Some(group) = groups.get_mut(&key) {
            group.members.retain(|&at| keep(at));
            if group.members.is_empty() {
                groups.remove(&key);
            }
        }
        if groups.is_empty() {
            column.sections.remove(&(y as u32));
        }
        if column.sections.is_empty() {
            columns.remove(&[x, z]);
        }
    }

    /// Moves the entity at `at` to the section it is now in.
    pub(crate) fn reindex(&mut self, at: usize, ticking: &impl Fn([i32; 2]) -> bool) {
        // One which was removed is filed nowhere any more, and stays so.
        if self.entries[at].gone {
            return;
        }
        self.follow_block(at);
        let to = section(self.entries[at].entity.body().position);
        if self.entries[at].section != to {
            let Entry { section, key, .. } = self.entries[at];
            Self::leave(&mut self.columns, section, key, |other| other != at);
            self.entries[at].section = to;
            self.enter(at, ticking);
        }
        self.census.follow(&mut self.entries[at]);
    }

    /// The counts of the creatures against the caps of natural spawning.
    pub(crate) fn census(&self) -> &Census {
        &self.census
    }

    /// Whether the kept counts are those of a count made anew.
    pub(crate) fn census_is_exact(&self) -> bool {
        self.census.same(&Census::anew(self.entries.iter()))
    }

    /// The chunks which now tick put their entities in the ticking list, section by section,
    /// and those which no longer do take theirs out (`updateChunkStatus`).
    pub(crate) fn follow(&mut self, ticking: impl Fn([i32; 2]) -> bool) {
        let columns = self.columns.iter_mut();
        let mut changed: Vec<[i32; 2]> = columns
            .filter_map(|(&at, column)| {
                let now = ticking(at);
                (std::mem::replace(&mut column.ticking, now) != now).then_some(at)
            })
            .collect();
        // Vanilla's order between chunks is that in which they are loaded.
        changed.sort_unstable();
        for at in changed {
            let ticking = self.columns.get(&at).is_some_and(|column| column.ticking);
            for at in self.in_chunk(at) {
                self.clock += 1;
                self.entries[at].since = ticking.then_some(self.clock);
            }
        }
    }

    /// The places of those in the ticking list, in its order (`EntityTickList`).
    pub(crate) fn tick_order(&self) -> Vec<usize> {
        let entries = self.entries.iter().enumerate();
        let mut order: Vec<(u64, usize)> = entries
            .filter_map(|(at, entry)| Some((entry.since?, at)))
            .collect();
        // Almost always sorted already: it is the order of the IDs until one leaves.
        order.sort_unstable();
        order.into_iter().map(|(_, at)| at).collect()
    }

    /// One tick of each entity of the ticking list, as [`Store::follow`] left it, in order: the
    /// tickets and the chunks, from which `ticking` answers, do not change between the two. What
    /// is added during it waits for the next one. Returns the IDs of those gone, in the order they went.
    #[cfg(test)]
    pub(crate) fn tick(
        &mut self,
        world: &impl BlockView,
        collider: &mut Collider,
        random: &mut LegacyRandom,
        around: &Surroundings,
        ticking: impl Fn([i32; 2]) -> bool,
    ) -> Vec<i32> {
        let mut pass = self.begin_tick();
        while let Some(at) = self.resume(&mut pass, world, collider, random, around, &ticking) {
            self.settled(&mut pass, at, &ticking);
        }
        pass.gone
    }

    /// The tick of [`Store::tick`], in steps: [`Store::resume`] stops at each entity which has
    /// to change the world, which nothing can while the tick reads it.
    pub(crate) fn begin_tick(&mut self) -> Pass {
        // Lets the merging of items pass over the sections where nothing has room.
        self.refresh_smallest();
        self.ticking = true;
        Pass {
            order: self.tick_order(),
            next: 0,
            gone: Vec::new(),
        }
    }

    /// The entity at `at`, where [`Store::resume`] stopped, has had its say.
    pub(crate) fn settled(
        &mut self,
        pass: &mut Pass,
        at: usize,
        ticking: impl Fn([i32; 2]) -> bool,
    ) {
        self.reindex(at, &ticking);
        let entity = &self.entries[at].entity;
        if entity.removed() {
            pass.gone.push(entity.id());
        }
    }

    /// Ticks until the end, or until a falling block has come to a rest or is given up, or a TNT
    /// has burnt down: its place, to be handed to [`Store::settled`].
    pub(crate) fn resume(
        &mut self,
        pass: &mut Pass,
        world: &impl BlockView,
        collider: &mut Collider,
        random: &mut LegacyRandom,
        around: &Surroundings,
        ticking: impl Fn([i32; 2]) -> bool,
    ) -> Option<usize> {
        while let Some(&at) = pass.order.get(pass.next) {
            pass.next += 1;
            let gone = &mut pass.gone;
            let entity = &self.entries[at].entity;
            if entity.removed() {
                continue;
            }
            // In the ticking list but too far to tick: `ServerLevel.tick` only asks a creature
            // whether it leaves (`checkDespawn`).
            let [x, _, z] = self.entries[at].section;
            if !(around.simulated)([x, z]) {
                if let Some(mob) = self.at_mut::<Mob>(at) {
                    mob.peaceful = around.peaceful;
                    if mob.check_despawn(around.followers) {
                        gone.push(mob.id);
                    }
                }
                continue;
            }
            match &self.entries[at].entity {
                Entity::Item(_) => {
                    self.tick_item(at, world, collider, random, around.min_y, gone);
                }
                Entity::Orb(_) => self.tick_orb(at, world, collider, random, around, gone),
                Entity::Mob(_) => {
                    self.gather_kin(at);
                    self.gather_others(at);
                    if let Some(mob) = self.at_mut::<Mob>(at) {
                        mob.darken = around.darken;
                        mob.peaceful = around.peaceful;
                        mob.difficulty = around.difficulty;
                        mob.tick(world, collider, around.followers, around.min_y);
                    }
                }
                Entity::Arrow(_) => {
                    if let Some(arrow) = self.at_mut::<Arrow>(at) {
                        let targets = around.targets.of(arrow.id);
                        arrow.tick(world, collider, random, around.min_y, targets);
                    }
                }
                Entity::Thrown(_) => {
                    if let Some(thrown) = self.at_mut::<Thrown>(at) {
                        let targets = around.targets.of(thrown.id);
                        thrown.tick(world, around.min_y, targets);
                    }
                }
                Entity::Rocket(_) => {
                    if let Some(rocket) = self.at_mut::<Rocket>(at) {
                        let targets = around.targets.of(rocket.id);
                        if rocket.tick(world, collider, around.min_y, targets) {
                            return Some(at);
                        }
                    }
                }
                Entity::Bobber(_) => {
                    if let Some(bobber) = self.at_mut::<Bobber>(at) {
                        let targets = around.targets.of(bobber.id);
                        bobber.tick(world, collider, random, around.min_y, targets);
                    }
                }
                Entity::Bolt(_) => {
                    if let Some(bolt) = self.at_mut::<Bolt>(at) {
                        bolt.tick(random);
                    }
                }
                Entity::Boat(_) => {
                    if let Some(boat) = self.at_mut::<Boat>(at) {
                        boat.tick();
                    }
                }
                Entity::Cloud(_) => {
                    if let Some(cloud) = self.at_mut::<Cloud>(at) {
                        cloud.tick();
                    }
                }
                Entity::Falling(_) => {
                    if let Some(block) = self.at_mut::<FallingBlock>(at)
                        && block.tick(world, collider, around.min_y..=around.max_y)
                    {
                        return Some(at);
                    }
                }
                Entity::Tnt(_) => {
                    if let Some(tnt) = self.at_mut::<Tnt>(at) {
                        tnt.tick(world, collider);
                        if tnt.removed {
                            return Some(at);
                        }
                    }
                }
            }
            self.reindex(at, &ticking);
            let entity = &self.entries[at].entity;
            if entity.removed() {
                pass.gone.push(entity.id());
            }
        }
        self.ticking = false;
        None
    }

    /// Takes the entities `ids` out, handing over what players knew of each, in that order.
    pub(crate) fn remove(&mut self, ids: &[i32], mut gone: impl FnMut(&mut Tracked)) {
        let mut left = HashSet::new();
        for &id in ids {
            let Some(at) = self.index(id) else {
                continue;
            };
            let entry = &mut self.entries[at];
            entry.entity.remove();
            (entry.gone, entry.since) = (true, None);
            self.census.follow(entry);
            self.gone += 1;
            self.counts[entry.entity.kind()] -= 1;
            self.uuids.remove(&entry.entity.uuid());
            left.insert((entry.section, entry.key));
            gone(&mut entry.tracked);
            self.remove_block(at);
        }
        // Once for each part, however many go from it.
        let entries = &self.entries;
        for (section, key) in left {
            Self::leave(&mut self.columns, section, key, |at| !entries[at].gone);
        }
        self.drop_blocks_of_few();
        // During a pass what goes keeps its place; the removal which follows it closes the gaps.
        if !self.ticking && self.gone * 2 > self.entries.len() {
            self.compact();
        }
    }

    /// Closes the gaps of those gone.
    fn compact(&mut self) {
        #[cfg(test)]
        {
            self.compactions += 1;
        }
        // Empties the list of those which moved, where the places of those gone may still be.
        self.file_moved();
        // The new place of each.
        let moved = &mut self.scratch;
        moved.clear();
        let mut kept = 0;
        for entry in &self.entries {
            moved.push(kept);
            kept += usize::from(!entry.gone);
        }
        for column in self.columns.values_mut() {
            for groups in column.sections.values_mut() {
                for group in groups.values_mut() {
                    group.members.iter_mut().for_each(|at| *at = moved[*at]);
                }
            }
        }
        self.blocks.renumber(moved);
        self.entries.retain(|e| !e.gone);
        self.gone = 0;
    }

    /// [`Store::remove`] of those marked as removed.
    #[cfg(test)]
    pub(crate) fn sweep(&mut self, gone: impl FnMut(&mut Tracked)) {
        let removed = self.live().filter(|e| e.entity.removed());
        let ids: Vec<i32> = removed.map(|e| e.entity.id()).collect();
        self.remove(&ids, gone);
    }

    /// Makes [`Group::smallest`] exact again: it only goes down as entities arrive.
    pub(crate) fn refresh_smallest(&mut self) {
        let columns = self.columns.values_mut();
        let sections = columns.flat_map(|column| column.sections.values_mut());
        for group in sections.flat_map(HashMap::values_mut) {
            let counts = group
                .members
                .iter()
                .map(|&at| self.entries[at].entity.count());
            group.smallest = counts.min().unwrap_or(i32::MAX);
        }
    }

    /// The parts of the sections from `low` to `high`, in no particular order.
    pub(crate) fn groups(
        &self,
        low: [i32; 3],
        high: [i32; 3],
    ) -> impl Iterator<Item = (&Key, &Group)> {
        let columns = (low[0]..=high[0]).flat_map(move |x| (low[2]..=high[2]).map(move |z| [x, z]));
        columns
            .filter_map(|at| self.columns.get(&at))
            .flat_map(move |column| {
                (low[1]..=high[1]).filter_map(|y| column.sections.get(&(y as u32)))
            })
            .flatten()
    }

    /// Adds to `found` the places of those that `keep` accepts in the sections from `low` to
    /// `high`, in the order of `EntitySectionStorage`: sections by `x`, then `z`, then `y`, the
    /// negative ones of the last two after the others, and in a section by arrival. With `only`,
    /// those of one key, and none where the smallest count is above the one given.
    pub(crate) fn find(
        &self,
        low: [i32; 3],
        high: [i32; 3],
        only: Option<(Key, i32)>,
        keep: impl Fn(usize, &Entity) -> bool,
        found: &mut Vec<usize>,
    ) {
        let kept = |&at: &usize| keep(at, &self.entries[at].entity);
        for x in low[0]..=high[0] {
            for z in unsigned(low[2], high[2]) {
                let Some(column) = self.columns.get(&[x, z]) else {
                    continue;
                };
                for y in unsigned(low[1], high[1]) {
                    let Some(groups) = column.sections.get(&(y as u32)) else {
                        continue;
                    };
                    if let Some((key, at_most)) = only {
                        let group = groups.get(&key).filter(|g| g.smallest <= at_most);
                        let members = group.iter().flat_map(|g| &g.members);
                        found.extend(members.copied().filter(kept));
                    } else {
                        let from = found.len();
                        let members = groups.values().flat_map(|g| &g.members);
                        found.extend(members.copied().filter(kept));
                        found[from..].sort_unstable_by_key(|&at| self.entries[at].arrival);
                    }
                }
            }
        }
    }

    /// [`Store::add`] where every chunk ticks.
    #[cfg(test)]
    pub(crate) fn insert(&mut self, entity: impl Into<Entity>) -> usize {
        self.add(entity, |_| true)
    }

    #[cfg(test)]
    pub(crate) fn all_mut<'a, T: Kind + 'a>(&'a mut self) -> impl Iterator<Item = &'a mut T> {
        self.live_mut().filter_map(|e| T::of_mut(&mut e.entity))
    }

    #[cfg(test)]
    pub(crate) fn teleport(&mut self, id: i32, position: [f64; 3]) {
        if let Some(at) = self.index(id) {
            self.entries[at].entity.body_mut().position = position;
            // A chunk where nothing was yet ticks.
            self.reindex(at, &|_| true);
        }
    }
}

#[cfg(test)]
mod tests;
