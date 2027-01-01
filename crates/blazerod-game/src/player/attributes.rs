//! The attributes of a player, from the file, and the modifiers which effects give them.

use std::collections::HashSet;
use std::hash::Hash;
use std::sync::Arc;

use blazerod_data::{MobEffect, ModifierOperation};
use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::Identifier;

use super::FULLY_FROZEN;
use super::{Player, identifier, number};

#[cfg(test)]
thread_local! {
    /// The entries of attribute lists which were walked.
    pub(crate) static WALKED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Default value and bounds (`Attributes`, with what `Player.createAttributes` changes).
pub(crate) type Range = (f64, f64, f64);
pub(super) const MAX_HEALTH: Range = (20.0, 1.0, 1024.0);
pub(super) const MAX_ABSORPTION: Range = (0.0, 0.0, 2048.0);
pub(super) const SAFE_FALL_DISTANCE: Range = (3.0, -1024.0, 1024.0);
pub(super) const SCALE: Range = (1.0, 0.0625, 16.0);
/// One attribute a player has (`Player.createAttributes`): its default and bounds (`Attributes`),
/// and whether the client is told (`setSyncable`).
#[derive(Debug, Clone, Copy)]
pub(crate) struct Spec {
    pub(crate) name: &'static str,
    pub(crate) range: Range,
    pub(crate) synced: bool,
}

const fn spec(name: &'static str, default: f64, min: f64, max: f64, synced: bool) -> Spec {
    Spec {
        name,
        range: (default, min, max),
        synced,
    }
}

pub(crate) const COUNT: usize = 36;

#[rustfmt::skip]
pub(crate) const ATTRIBUTES: [Spec; COUNT] = [
    spec("minecraft:air_drag_modifier", 1.0, 0.0, 2048.0, true),
    spec("minecraft:armor", 0.0, 0.0, 30.0, true),
    spec("minecraft:armor_toughness", 0.0, 0.0, 20.0, true),
    spec("minecraft:attack_damage", 1.0, 0.0, 2048.0, false),
    spec("minecraft:attack_knockback", 0.0, 0.0, 5.0, false),
    spec("minecraft:attack_speed", 4.0, 0.0, 1024.0, true),
    spec("minecraft:below_name_distance", 10.0, 0.0, 512.0, true),
    spec("minecraft:block_break_speed", 1.0, 0.0, 1024.0, true),
    spec("minecraft:block_interaction_range", 4.5, 0.0, 64.0, true),
    spec("minecraft:bounciness", 0.0, 0.0, 1.0, true),
    spec("minecraft:burning_time", 1.0, 0.0, 1024.0, true),
    spec("minecraft:camera_distance", 4.0, 0.0, 32.0, true),
    spec("minecraft:explosion_knockback_resistance", 0.0, 0.0, 1.0, true),
    spec("minecraft:entity_interaction_range", 3.0, 0.0, 64.0, true),
    spec("minecraft:fall_damage_multiplier", 1.0, 0.0, 100.0, true),
    spec("minecraft:friction_modifier", 1.0, 0.0, 2048.0, true),
    spec("minecraft:gravity", 0.08, -1.0, 1.0, true),
    spec("minecraft:jump_strength", 0.42_f32 as f64, 0.0, 32.0, true),
    spec("minecraft:knockback_resistance", 0.0, -2.0, 1.0, false),
    spec("minecraft:luck", 0.0, -1024.0, 1024.0, true),
    spec("minecraft:max_absorption", 0.0, 0.0, 2048.0, true),
    spec("minecraft:max_health", 20.0, 1.0, 1024.0, true),
    spec("minecraft:mining_efficiency", 0.0, 0.0, 1024.0, true),
    spec("minecraft:movement_efficiency", 0.0, 0.0, 1.0, true),
    spec("minecraft:movement_speed", 0.1_f32 as f64, 0.0, 1024.0, true),
    spec("minecraft:name_tag_distance", 64.0, 0.0, 512.0, true),
    spec("minecraft:oxygen_bonus", 0.0, 0.0, 1024.0, true),
    spec("minecraft:safe_fall_distance", 3.0, -1024.0, 1024.0, true),
    spec("minecraft:scale", 1.0, 0.0625, 16.0, true),
    spec("minecraft:sneaking_speed", 0.3, 0.0, 1.0, true),
    spec("minecraft:step_height", 0.6, 0.0, 10.0, true),
    spec("minecraft:submerged_mining_speed", 0.2, 0.0, 20.0, true),
    spec("minecraft:sweeping_damage_ratio", 0.0, 0.0, 1.0, true),
    spec("minecraft:water_movement_efficiency", 0.0, 0.0, 1.0, true),
    spec("minecraft:waypoint_transmit_range", 6.0e7, 0.0, 6.0e7, false),
    spec("minecraft:waypoint_receive_range", 6.0e7, 0.0, 6.0e7, false),
];

/// The place of `name` in [`ATTRIBUTES`].
pub(crate) const fn index_of(name: &str) -> usize {
    let mut index = 0;
    while index < COUNT {
        let (a, b) = (ATTRIBUTES[index].name.as_bytes(), name.as_bytes());
        let mut at = 0;
        while at < a.len() && at < b.len() && a[at] == b[at] {
            at += 1;
        }
        if at == a.len() && at == b.len() {
            return index;
        }
        index += 1;
    }
    panic!("not an attribute of players");
}
pub(crate) const OPERATIONS: [&str; 3] =
    ["add_value", "add_multiplied_base", "add_multiplied_total"];

/// The base of an attribute and its modifiers: identifier, operation and amount.
pub(crate) type Synced = (f64, Vec<(Identifier, usize, f64)>);

/// The most modifiers of one attribute which a client is told, the last ones: a file can hold far
/// more than the game ever gives. All of them are applied here, and written back.
pub(crate) const MOST_SENT: usize = 1024;

/// The entry of `name` among `attributes`: the base, then the modifiers. A repeat replaces.
pub(crate) fn entry(attributes: Option<&Tag>, name: &str, base: f64) -> Synced {
    let mut read = (base, Vec::new());
    for (id, entry) in entries(attributes) {
        if id.as_str() == name {
            gather(entry, &mut read);
        }
    }
    keep_last(&mut read.1);
    read
}

/// What [`entry`] reads for each of the [`ATTRIBUTES`] which `attributes` names, with its place
/// there, in the order of their first mention. The list is walked once.
pub(crate) fn every_entry(attributes: Option<&Tag>) -> Vec<(usize, Synced)> {
    let mut places = [None; COUNT];
    let mut read: Vec<(usize, Synced)> = Vec::new();
    for (id, entry) in entries(attributes) {
        let name = id.as_str();
        let Some(which) = ATTRIBUTES.iter().position(|a| a.name == name) else {
            continue;
        };
        let place = *places[which].get_or_insert_with(|| {
            read.push((which, (ATTRIBUTES[which].range.0, Vec::new())));
            read.len() - 1
        });
        gather(entry, &mut read[place].1);
    }
    for (_, (_, modifiers)) in &mut read {
        keep_last(modifiers);
    }
    read
}

/// The compounds of the list which name an attribute.
fn entries(attributes: Option<&Tag>) -> impl Iterator<Item = (Identifier, &Compound)> {
    let list = match attributes {
        Some(Tag::List(list)) => list.as_slice(),
        _ => &[],
    };
    list.iter().filter_map(|entry| {
        #[cfg(test)]
        WALKED.with(|walked| walked.set(walked.get() + 1));
        match entry {
            Tag::Compound(entry) => Some((entry.get("id").and_then(identifier)?, entry)),
            _ => None,
        }
    })
}

/// One entry of an attribute: its base replaces the one before, its modifiers are added.
fn gather(entry: &Compound, (base, modifiers): &mut Synced) {
    *base = entry.get("base").and_then(number).unwrap_or(0.0);
    let Some(Tag::List(list)) = entry.get("modifiers") else {
        return;
    };
    for modifier in list {
        let Tag::Compound(modifier) = modifier else {
            continue;
        };
        let operation = match modifier.get("operation") {
            Some(Tag::String(name)) => OPERATIONS
                .iter()
                .position(|op| name.to_string_lossy() == *op),
            _ => None,
        };
        let id = modifier.get("id").and_then(identifier);
        let amount = modifier.get("amount").and_then(number);
        if let (Some(id), Some(operation), Some(amount)) = (id, operation, amount) {
            modifiers.push((id, operation, amount));
        }
    }
}

/// Of the modifiers which share an identifier, only the last stays, where it is. One walk of the
/// list each way, however long it is.
fn keep_last<K: Hash + Eq, A, B>(modifiers: &mut Vec<(K, A, B)>) {
    let mut seen = HashSet::with_capacity(modifiers.len());
    let kept: Vec<bool> = modifiers.iter().rev().map(|m| seen.insert(&m.0)).collect();
    drop(seen);
    let mut kept = kept.into_iter().rev();
    modifiers.retain(|_| kept.next() == Some(true));
}

/// The value of an attribute as `Entity.load` knows it: that of the file's attributes, effects
/// included, without equipment.
pub(crate) fn attribute(attributes: Option<&Tag>, name: &str, range: Range) -> f64 {
    attribute_with(attributes, name, range, None)
}

/// The same with a modifier which the file does not keep.
pub(crate) fn attribute_with(
    attributes: Option<&Tag>,
    name: &str,
    range: Range,
    extra: Option<(Identifier, usize, f64)>,
) -> f64 {
    let mut found = entry(attributes, name, range.0);
    found.1.extend(extra);
    calculate(found, range)
}

/// The value made of a base and the modifiers, held within the bounds. The operations act one
/// after the other, each on what those before it made: an amount added as it is, one in
/// proportion to the value its operation started from, one in proportion to the value as it
/// stands.
fn calculate((base, modifiers): Synced, (_, min, max): Range) -> f64 {
    let mut value = base;
    for stage in 0..OPERATIONS.len() {
        let start = value;
        for &(_, operation, amount) in &modifiers {
            if operation == stage {
                value = match stage {
                    0 => value + amount,
                    1 => value + start * amount,
                    _ => value * (1.0 + amount),
                };
            }
        }
    }
    // Whatever is not above the minimum is the minimum: NaN, and -0.0 where it is 0.0.
    if value > min { value.min(max) } else { min }
}

/// Puts the base of the attribute `name` at `base`, in every entry which names it.
pub(crate) fn set_base(list: &mut Vec<Tag>, name: &str, base: f64) {
    let mut found = false;
    for entry in list.iter_mut() {
        if let Tag::Compound(entry) = entry
            && entry
                .get("id")
                .and_then(identifier)
                .is_some_and(|id| id.as_str() == name)
        {
            entry.insert("base", Tag::Double(base));
            found = true;
        }
    }
    if !found {
        let mut entry = Compound::new();
        entry.insert("id", Tag::String(name.into()));
        entry.insert("base", Tag::Double(base));
        list.push(Tag::Compound(entry));
    }
}

/// Puts the modifier `id` of the attribute `name` at `amount`, or takes it away.
pub(crate) fn set_modifier(
    list: &mut Vec<Tag>,
    name: &str,
    default: f64,
    id: &str,
    wanted: Option<Tag>,
) {
    let named = |tag: &Tag| match tag {
        Tag::Compound(entry) => {
            let id = entry.get("id").and_then(identifier);
            id.is_some_and(|id| id.as_str() == name)
        }
        _ => false,
    };
    let index = list.iter().position(named).unwrap_or_else(|| {
        let mut entry = Compound::new();
        entry.insert("id", Tag::String(name.into()));
        entry.insert("base", Tag::Double(default));
        list.push(Tag::Compound(entry));
        list.len() - 1
    });
    let Tag::Compound(entry) = &mut list[index] else {
        return;
    };
    let other = |tag: &Tag| match tag {
        Tag::Compound(modifier) => {
            let held = modifier.get("id").and_then(identifier);
            held.is_none_or(|held| held.as_str() != id)
        }
        _ => true,
    };
    let mut modifiers: Vec<Tag> = match entry.get("modifiers") {
        Some(Tag::List(held)) => held.iter().filter(|m| other(m)).cloned().collect(),
        _ => Vec::new(),
    };
    modifiers.extend(wanted);
    let mut kept = Compound::new();
    for (key, value) in entry.iter() {
        if key.as_bytes() != b"modifiers" {
            kept.insert(key.clone(), value.clone());
        }
    }
    if !modifiers.is_empty() {
        kept.insert("modifiers", Tag::List(modifiers));
    }
    *entry = kept;
}

/// `addAttributeModifiers` and `removeAttributeModifiers` of `effect` on the list of attributes
/// of a living entity: at `amplifier`, or none. `default` is the base of one which the list has
/// not, `None` for an attribute which the entity does not have: it gets no modifier.
pub(crate) fn effect_modifiers(
    list: &mut Vec<Tag>,
    effect: MobEffect,
    amplifier: Option<u8>,
    default: impl Fn(&str) -> Option<f64>,
) {
    for modifier in effect.data().modifiers {
        let name = modifier.attribute.name();
        let Some(base) = default(name) else {
            continue;
        };
        let added = amplifier.map(|amplifier| {
            let operation = match modifier.operation {
                ModifierOperation::AddValue => 0,
                ModifierOperation::AddMultipliedBase => 1,
                ModifierOperation::AddMultipliedTotal => 2,
            };
            let mut tag = Compound::new();
            tag.insert("id", Tag::String(modifier.id.into()));
            let amount = modifier.amount * (f64::from(amplifier) + 1.0);
            tag.insert("amount", Tag::Double(amount));
            tag.insert("operation", Tag::String(OPERATIONS[operation].into()));
            Tag::Compound(tag)
        });
        set_modifier(list, name, base, modifier.id, added);
    }
}

/// The default and bounds of the attribute `name` of a player.
pub(crate) fn player_range(name: &str) -> Option<Range> {
    let known = ATTRIBUTES.iter().find(|a| a.name == name);
    known.map(|a| a.range)
}

impl Player {
    /// Changes the file's list of attributes, and what is kept beside it.
    pub(crate) fn edit_attributes(&mut self, edit: impl FnOnce(&mut Vec<Tag>)) {
        let mut list = match self.file.get("attributes") {
            Some(Tag::List(list)) => list.clone(),
            _ => Vec::new(),
        };
        edit(&mut list);
        Arc::make_mut(&mut self.file).insert("attributes", Tag::List(list));
        self.recompute_attributes();
    }

    /// The modifiers of `effect` as it now stands, then `onAttributeUpdated`. The modifiers are
    /// permanent: the file keeps them.
    pub(crate) fn refresh_modifiers(&mut self, effect: MobEffect) {
        if !effect.data().modifiers.is_empty() {
            let amplifier = self.effects.get(effect).map(|i| i.amplifier);
            let default = |name: &str| player_range(name).map(|range| range.0);
            self.edit_attributes(|list| effect_modifiers(list, effect, amplifier, default));
        }
    }

    /// An attribute of [`ATTRIBUTES`], as the client is to know it: the file's, then what the
    /// equipment gives, which replaces a modifier of the same identifier.
    pub(crate) fn synced_attribute(&self, which: usize) -> Synced {
        let spec = ATTRIBUTES[which];
        let read = entry(self.file.get("attributes"), spec.name, spec.range.0);
        self.applied(spec, read)
    }

    /// The attributes a client is told of, each as [`Player::synced_attribute`] gives it, the file
    /// read once for all of them.
    pub(crate) fn synced_attributes(&self) -> impl Iterator<Item = (usize, Synced)> + '_ {
        let mut read: [Option<Synced>; COUNT] = std::array::from_fn(|_| None);
        for (which, entry) in every_entry(self.file.get("attributes")) {
            read[which] = Some(entry);
        }
        let all = read.into_iter().zip(ATTRIBUTES).enumerate();
        let synced = all.filter(|(_, (_, spec))| spec.synced);
        synced.map(|(which, (read, spec))| {
            let read = read.unwrap_or_else(|| (spec.range.0, Vec::new()));
            (which, self.applied(spec, read))
        })
    }

    /// What the file says of an attribute, with what is not in the file.
    fn applied(&self, spec: Spec, (base, mut modifiers): Synced) -> Synced {
        let worn = self.equipped.modifiers.iter();
        let worn: Vec<_> = worn.filter(|m| m.attribute.name() == spec.name).collect();
        if !worn.is_empty() {
            let replaced: HashSet<_> = worn.iter().map(|m| &m.id).collect();
            modifiers.retain(|m| !replaced.contains(&m.0));
            modifiers.extend(worn.iter().map(|m| (m.id.clone(), m.operation, m.amount)));
        }
        // `updateFrozenEffectMovementSpeedPenalty`: never saved.
        if spec.name == "minecraft:movement_speed"
            && self.ticks_frozen > 0
            && let Ok(id) = Identifier::parse("minecraft:powder_snow")
        {
            let frozen = self.ticks_frozen.min(FULLY_FROZEN) as f32 / FULLY_FROZEN as f32;
            modifiers.push((id, 0, f64::from(-0.05 * frozen)));
        }
        (base, modifiers)
    }

    /// `getAttributeValue`.
    pub(crate) fn value(&self, which: usize) -> f64 {
        calculate(self.synced_attribute(which), ATTRIBUTES[which].range)
    }

    /// The values kept beside the attributes, then `onAttributeUpdated`.
    pub(super) fn recompute_attributes(&mut self) {
        self.max_health = self.value(const { index_of("minecraft:max_health") }) as f32;
        self.max_absorption = self.value(const { index_of("minecraft:max_absorption") }) as f32;
        self.safe_fall_distance = self.value(const { index_of("minecraft:safe_fall_distance") });
        self.scale = self.value(const { index_of("minecraft:scale") }) as f32;
        self.movement_efficiency =
            self.value(const { index_of("minecraft:movement_efficiency") }) as f32;
        self.fall_damage_multiplier =
            self.value(const { index_of("minecraft:fall_damage_multiplier") });
        self.oxygen_bonus = self.value(const { index_of("minecraft:oxygen_bonus") });
        self.burning_time = self.value(const { index_of("minecraft:burning_time") });
        self.health = self.health.min(self.max_health);
        self.absorption = self.absorption.min(self.max_absorption);
    }
}

#[cfg(test)]
mod tests;
