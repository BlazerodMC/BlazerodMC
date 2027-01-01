//! The entities of a dimension that are not players, of all kinds: one list in ID order, with one
//! index of sections, column of chunk by column. A kind is its behaviour: its tick, what players
//! are told of it and its entry in the entity files.

use census::Census;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::marker::PhantomData;

use blazerod_data::{EntityType, Item};
use blazerod_nbt::{Compound, Tag};
use blazerod_worldgen::random::LegacyRandom;

use crate::armor_stand::ArmorStand;
use crate::arrow::Arrow;
use crate::boat::Boat;
use crate::bobber::Bobber;
use crate::body::{Body, cell};
use crate::bolt::Bolt;
use crate::cloud::Cloud;
use crate::collision::{BlockView, Collider};
use crate::end_crystal::EndCrystal;
use crate::experience_orb::{ExperienceOrb, GROUPS, Surroundings};
use crate::falling::FallingBlock;
use crate::fireball::Fireball;
use crate::game::Tracked;
use crate::hanging::Frame;
use crate::item_entity::ItemEntity;
use crate::minecart::Minecart;
use crate::mob::Mob;
use crate::ominous_item::OminousItem;
use crate::rocket::Rocket;
use crate::thrown::Thrown;
use crate::tnt::Tnt;
use crate::wind_charge::WindCharge;

/// Does `$what` with the entity, of whichever kind: for what all of them say the same way.
macro_rules! each {
    ($entity:expr, $one:ident => $what:expr) => {
        match $entity {
            Entity::Item($one) => $what,
            Entity::Orb($one) => $what,
            Entity::Mob($one) => $what,
            Entity::Arrow($one) => $what,
            Entity::Thrown($one) => $what,
            Entity::Cloud($one) => $what,
            Entity::Falling($one) => $what,
            Entity::Tnt($one) => $what,
            Entity::Boat($one) => $what,
            Entity::Minecart($one) => $what,
            Entity::Bolt($one) => $what,
            Entity::Rocket($one) => $what,
            Entity::Bobber($one) => $what,
            Entity::OminousItem($one) => $what,
            Entity::Frame($one) => $what,
            Entity::WindCharge($one) => $what,
            Entity::Fireball($one) => $what,
            Entity::EndCrystal($one) => $what,
            Entity::ArmorStand($one) => $what,
        }
    };
}

mod by_block;
pub(crate) mod census;
pub(crate) mod described;
pub(crate) mod flying;
use by_block::{ByBlock, Place};
use flying::{Flying, by_flight};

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
    Minecart(Box<Minecart>),
    Bolt(Box<Bolt>),
    Rocket(Box<Rocket>),
    Bobber(Box<Bobber>),
    OminousItem(Box<OminousItem>),
    Frame(Box<Frame>),
    WindCharge(Box<WindCharge>),
    Fireball(Box<Fireball>),
    EndCrystal(Box<EndCrystal>),
    ArmorStand(Box<ArmorStand>),
}

/// What a piston does to an entity in the way of what it moves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PistonReaction {
    Push,
    /// It is left where it is, its velocity too.
    Ignore,
}

/// The number of variants of [`Entity`].
pub(crate) const KINDS: usize = 19;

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
    Boat(EntityType),
    Bobber,
    OminousItem,
    Frame,
    WindCharge,
    Fireball,
    EndCrystal,
    ArmorStand,
    Minecart,
}

/// A variant of [`Entity`], to ask the list for those of one kind.
pub trait Kind: Into<Entity> {
    const INDEX: usize;
    fn of(entity: &Entity) -> Option<&Self>;
    fn of_mut(entity: &mut Entity) -> Option<&mut Self>;
    /// [`Self::INDEX`], of a value.
    fn index(&self) -> usize {
        Self::INDEX
    }
}

macro_rules! kind {
    ($type:ty, $variant:ident, $index:expr) => {
        impl From<$type> for Entity {
            fn from(entity: $type) -> Self {
                // Boxed where the variant is.
                Self::$variant(entity.into())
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
kind!(Mob, Mob, 2);
kind!(Arrow, Arrow, 3);
kind!(Thrown, Thrown, 4);
kind!(Cloud, Cloud, 5);
kind!(FallingBlock, Falling, 6);
kind!(Tnt, Tnt, 7);
kind!(Bolt, Bolt, 8);
kind!(Bobber, Bobber, 9);
kind!(Rocket, Rocket, 10);
kind!(Boat, Boat, 11);
kind!(Minecart, Minecart, 16);
kind!(OminousItem, OminousItem, 12);
kind!(Frame, Frame, 13);
kind!(WindCharge, WindCharge, 14);
kind!(ArmorStand, ArmorStand, 15);
kind!(Fireball, Fireball, 17);
kind!(EndCrystal, EndCrystal, 18);

impl Entity {
    /// None for what is not of a kind we can hold: the caller keeps it as it is.
    pub(crate) fn load(id: i32, data: &Compound, new_uuid: u128) -> Option<Self> {
        let item = ItemEntity::load(id, data, new_uuid).map(Self::Item);
        let loaded = item
            .or_else(|| ExperienceOrb::load(id, data, new_uuid).map(Self::Orb))
            .or_else(|| Mob::load(id, data, new_uuid).map(Self::from))
            .or_else(|| Arrow::load(id, data, new_uuid).map(Self::from))
            .or_else(|| Thrown::load(id, data, new_uuid).map(Self::from))
            .or_else(|| Cloud::load(id, data, new_uuid).map(Self::from))
            .or_else(|| FallingBlock::load(id, data, new_uuid).map(Self::from))
            .or_else(|| Tnt::load(id, data, new_uuid).map(Self::from))
            .or_else(|| Bolt::load(id, data, new_uuid).map(Self::from))
            .or_else(|| Rocket::load(id, data, new_uuid).map(Self::from))
            .or_else(|| Boat::load(id, data, new_uuid).map(Self::from))
            .or_else(|| Minecart::load(id, data, new_uuid).map(Self::from))
            .or_else(|| OminousItem::load(id, data, new_uuid).map(Self::from))
            .or_else(|| Frame::load(id, data, new_uuid).map(Self::from))
            .or_else(|| WindCharge::load(id, data, new_uuid).map(Self::from))
            .or_else(|| Fireball::load(id, data, new_uuid).map(Self::from))
            .or_else(|| EndCrystal::load(id, data, new_uuid).map(Self::from))
            .or_else(|| ArmorStand::load(id, data, new_uuid).map(Self::from));
        let mut loaded = loaded?;
        let cooldown = data.get("PortalCooldown").and_then(Tag::as_int);
        loaded.body_mut().portal_cooldown = cooldown.unwrap_or(0).max(0);
        Some(loaded)
    }

    /// The entry of the entity list of its chunk.
    pub(crate) fn save(&self) -> Compound {
        let mut data: Compound = each!(self, one => one.save());
        let cooldown = self.body().portal_cooldown;
        if cooldown > 0 || data.get("PortalCooldown").is_some() {
            data.insert("PortalCooldown", Tag::Int(cooldown));
        }
        data
    }

    pub(crate) fn id(&self) -> i32 {
        each!(self, one => one.id)
    }

    pub(crate) fn uuid(&self) -> u128 {
        each!(self, one => one.uuid)
    }

    pub(crate) fn body(&self) -> &Body {
        each!(self, one => one)
    }

    pub(crate) fn body_mut(&mut self) -> &mut Body {
        each!(self, one => one)
    }

    pub(crate) fn removed(&self) -> bool {
        each!(self, one => one.removed)
    }

    /// `getPistonPushReaction`. Of the kinds which are to come, vanilla ignores markers,
    /// displays, interactions and armor stands which are markers.
    pub(crate) fn piston_reaction(&self) -> PistonReaction {
        match self {
            Self::Cloud(_) | Self::Bolt(_) | Self::OminousItem(_) => PistonReaction::Ignore,
            Self::Item(_)
            | Self::Orb(_)
            | Self::Mob(_)
            | Self::Arrow(_)
            | Self::Thrown(_)
            | Self::Falling(_)
            | Self::Tnt(_)
            | Self::Rocket(_)
            | Self::Bobber(_)
            | Self::WindCharge(_)
            | Self::Fireball(_)
            | Self::EndCrystal(_)
            | Self::Boat(_)
            | Self::Minecart(_)
            // Which does not move: a piston takes it down.
            | Self::Frame(_) => PistonReaction::Push,
            Self::ArmorStand(stand) if stand.marker => PistonReaction::Ignore,
            Self::ArmorStand(_) => PistonReaction::Push,
        }
    }

    pub(crate) fn remove(&mut self) {
        each!(self, one => one.removed = true);
    }

    pub(crate) fn key(&self) -> Key {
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
            Self::Minecart(_) => Key::Minecart,
            Self::Bolt(_) => Key::Bolt,
            Self::Rocket(_) => Key::Rocket,
            Self::Bobber(_) => Key::Bobber,
            Self::OminousItem(_) => Key::OminousItem,
            Self::Frame(_) => Key::Frame,
            Self::WindCharge(_) => Key::WindCharge,
            Self::Fireball(_) => Key::Fireball,
            Self::EndCrystal(_) => Key::EndCrystal,
            Self::ArmorStand(_) => Key::ArmorStand,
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
            | Self::Boat(_)
            | Self::Fireball(_)
            | Self::EndCrystal(_)
            | Self::Minecart(_)
            | Self::WindCharge(_)
            | Self::OminousItem(_)
            | Self::Frame(_)
            | Self::ArmorStand(_) => 1,
        }
    }

    pub(crate) fn kind(&self) -> usize {
        each!(self, one => one.index())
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
    /// What flew into something: itself, whose it is, and what it met.
    pub(crate) met: Vec<(i32, Option<u128>, i32)>,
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
    /// The ticks of the overworld clock, for the creatures which live by the hour.
    pub(crate) day_time: i64,
    /// The rank in `LEVELS` of the dimension these are in.
    pub(crate) dimension: usize,
    /// Each villager somebody is trading with, and who.
    pub(crate) customers: Vec<(i32, i32)>,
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

    /// `Entity.load` of data a command wrote: `entity` in the place of the one of its id, whose
    /// UUID it has. `gone` is told what players knew of that one.
    pub(crate) fn replace(
        &mut self,
        entity: Entity,
        ticking: &impl Fn([i32; 2]) -> bool,
        gone: impl FnOnce(&mut Tracked),
    ) {
        let Some(at) = self.index(entity.id()) else {
            return;
        };
        let Entry {
            section: from,
            key,
            arrival,
            ..
        } = self.entries[at];
        Self::leave(&mut self.columns, from, key, |other| other != at);
        self.remove_block(at);
        let entry = &mut self.entries[at];
        gone(&mut entry.tracked);
        entry.tracked = Tracked::of(&entity);
        entry.key = entity.key();
        entry.section = section(entity.body().position);
        entry.entity = entity;
        let stays = entry.section == from;
        self.census.follow(entry);
        self.enter(at, ticking);
        // Where it stood, it keeps its turn among those of its section.
        if stays {
            self.entries[at].arrival = arrival;
        }
        self.add_block(at);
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
            met: Vec::new(),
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
            let (gone, met) = (&mut pass.gone, &mut pass.met);
            let entity = &self.entries[at].entity;
            if entity.removed() {
                continue;
            }
            if entity.body().held.is_some() {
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
                    let (day_time, dimension) = (self.day_time, self.dimension);
                    let id = self.at_mut::<Mob>(at).map(|mob| mob.id);
                    let customer = self.customers.iter().find(|one| Some(one.0) == id);
                    let customer = customer.map(|one| one.1);
                    if let Some(mob) = self.at_mut::<Mob>(at) {
                        mob.darken = around.darken;
                        mob.sea_level = around.sea_level;
                        mob.peaceful = around.peaceful;
                        mob.difficulty = around.difficulty;
                        mob.griefs = around.griefing;
                        mob.day_time = day_time;
                        mob.dimension = dimension;
                        mob.customer = customer;
                        if mob.villager() {
                            mob.fade_gossip(around.game_time);
                        }
                        mob.tick(world, collider, around.followers, around.min_y);
                    }
                }
                Entity::Arrow(_)
                | Entity::Thrown(_)
                | Entity::Rocket(_)
                | Entity::Bobber(_)
                | Entity::WindCharge(_)
                | Entity::Fireball(_) => {
                    let entity = &mut self.entries[at].entity;
                    let targets = around.targets.of(entity.id());
                    let min_y = around.min_y;
                    let stops = by_flight!(
                        entity,
                        one => {
                            let stops = one.fly(world, collider, random, min_y, targets);
                            let (owner, whom) = one.met(stops);
                            let id = one.id();
                            met.extend(whom.into_iter().map(|whom| (id, owner, whom)));
                            stops
                        },
                        { _ => false, }
                    );
                    if stops {
                        return Some(at);
                    }
                }
                // It stays where it is, and the game lights its fire.
                Entity::EndCrystal(_) => {}
                Entity::Bolt(_) => {
                    if let Some(bolt) = self.at_mut::<Bolt>(at) {
                        bolt.tick(random);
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
                Entity::ArmorStand(_) => {
                    if let Some(stand) = self.at_mut::<ArmorStand>(at) {
                        stand.tick(world, collider, around.min_y);
                        if stand.burned {
                            return Some(at);
                        }
                    }
                }
                Entity::Frame(_) => {
                    if self.at_mut::<Frame>(at).is_some_and(Frame::tick) {
                        return Some(at);
                    }
                }
                Entity::Minecart(_) => {
                    if let Some(cart) = self.at_mut::<Minecart>(at) {
                        cart.tick(world, collider, around.min_y);
                    }
                }
                Entity::Boat(_) => {
                    if let Some(boat) = self.at_mut::<Boat>(at) {
                        boat.tick();
                        boat.float(world, collider, around.min_y);
                    }
                }
                Entity::OminousItem(_) => {
                    if let Some(spawner) = self.at_mut::<OminousItem>(at)
                        && spawner.tick()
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

    /// Those marked as removed which are still listed.
    pub(crate) fn marked(&self) -> Vec<i32> {
        let removed = self.live().filter(|e| e.entity.removed());
        removed.map(|e| e.entity.id()).collect()
    }

    /// [`Store::remove`] of those marked as removed.
    #[cfg(test)]
    pub(crate) fn sweep(&mut self, gone: impl FnMut(&mut Tracked)) {
        let ids = self.marked();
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
