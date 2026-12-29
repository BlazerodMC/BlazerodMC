//! The status effects of a player (`MobEffectInstance`, `LivingEntity.activeEffects`).

use std::collections::BTreeMap;

use blazerod_data::MobEffect;
use blazerod_nbt::{Compound, Tag};

use crate::player::{identifier, number};

/// The duration of an effect which does not end.
pub const INFINITE: i32 = -1;

/// An effect and how it applies (`MobEffectInstance`, without the effect which is its key).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Instance {
    /// In ticks; [`INFINITE`], or else nothing is left at 0 and below.
    pub duration: i32,
    pub amplifier: u8,
    pub ambient: bool,
    /// `show_particles`.
    pub visible: bool,
    pub show_icon: bool,
    /// A weaker and longer one, which comes back when this one ends.
    pub hidden: Option<Box<Instance>>,
}

impl Instance {
    /// With particles and an icon, as most sources give it.
    #[must_use]
    pub fn new(duration: i32, amplifier: u8) -> Self {
        Self {
            duration,
            amplifier,
            ambient: false,
            visible: true,
            show_icon: true,
            hidden: None,
        }
    }

    fn shorter_than(&self, other: &Self) -> bool {
        self.duration != INFINITE && (self.duration < other.duration || other.duration == INFINITE)
    }

    /// Merges `other`, a new instance of the same effect (`MobEffectInstance.update`); whether
    /// what applies now changed.
    ///
    /// The stronger one applies, at equal strength the longer one. A longer one which does not
    /// apply, or no longer does, waits underneath.
    pub fn update(&mut self, other: &Self) -> bool {
        let outlasts = self.shorter_than(other);
        let strength = other.amplifier.cmp(&self.amplifier);
        let applies = strength.is_gt() || strength.is_eq() && outlasts;
        if applies {
            // Only a stronger one can end before this one does, which then waits, with all it
            // already had underneath.
            if other.shorter_than(self) {
                self.hidden = Some(Box::new(self.clone()));
            }
            (self.amplifier, self.duration) = (other.amplifier, other.duration);
        } else if outlasts {
            self.put_under(other);
        }
        // Particles and icon are as the newcomer says. So is the ambient mark if it applies;
        // otherwise it can only take the mark off.
        let shown = (
            other.ambient && (applies || self.ambient),
            other.visible,
            other.show_icon,
        );
        let changed = applies || shown != (self.ambient, self.visible, self.show_icon);
        (self.ambient, self.visible, self.show_icon) = shown;
        changed
    }

    /// Keeps a weaker and longer `other` for later: merged with the one already waiting, or else
    /// taken without what `other` itself keeps underneath.
    fn put_under(&mut self, other: &Self) {
        match &mut self.hidden {
            Some(waiting) => {
                waiting.update(other);
            }
            None => {
                let alone = Self {
                    hidden: None,
                    ..other.clone()
                };
                self.hidden = Some(Box::new(alone));
            }
        }
    }

    #[must_use]
    pub fn lasts(&self) -> bool {
        self.duration == INFINITE || self.duration > 0
    }

    /// The hidden ones count down too.
    fn count_down(&mut self) {
        if let Some(hidden) = &mut self.hidden {
            hidden.count_down();
        }
        if self.duration != INFINITE && self.duration != 0 {
            self.duration = self.duration.wrapping_sub(1);
        }
    }

    /// A tick of an effect which lasts; whether the hidden one takes its place.
    pub fn tick(&mut self) -> bool {
        self.count_down();
        if self.duration != 0 {
            return false;
        }
        let Some(hidden) = self.hidden.take() else {
            return false;
        };
        *self = *hidden;
        true
    }

    /// `MobEffectInstance.Details.MAP_CODEC`: a field of the wrong type takes its default.
    fn read(tag: &Compound) -> Self {
        // `Number.byteValue` of the amplifier; `NbtOps.getBooleanValue`, a number other than 0.
        let amplifier = tag.get("amplifier").and_then(Tag::as_int);
        let flag = |key, or| tag.get(key).and_then(number).map_or(or, |v| v != 0.0);
        let visible = flag("show_particles", true);
        Self {
            duration: tag.get("duration").and_then(Tag::as_int).unwrap_or(0),
            amplifier: amplifier.map_or(0, |v| v as u8),
            ambient: flag("ambient", false),
            visible,
            show_icon: flag("show_icon", visible),
            hidden: match tag.get("hidden_effect") {
                Some(Tag::Compound(hidden)) => Some(Box::new(Self::read(hidden))),
                _ => None,
            },
        }
    }

    /// The codec writes a field which has its default only for `show_icon`.
    fn write(&self, tag: &mut Compound) {
        if self.amplifier != 0 {
            tag.insert("amplifier", Tag::Byte(self.amplifier as i8));
        }
        if self.duration != 0 {
            tag.insert("duration", Tag::Int(self.duration));
        }
        if self.ambient {
            tag.insert("ambient", Tag::Byte(1));
        }
        if !self.visible {
            tag.insert("show_particles", Tag::Byte(0));
        }
        tag.insert("show_icon", Tag::Byte(self.show_icon.into()));
        if let Some(hidden) = &self.hidden {
            let mut inner = Compound::new();
            hidden.write(&mut inner);
            tag.insert("hidden_effect", Tag::Compound(inner));
        }
    }
}

/// What [`Effects::add`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Added {
    New,
    Updated,
    Unchanged,
}

/// What a tick of [`Effects`] has to tell.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    /// The hidden effect took its place, or thirty more seconds went by: what it is then, even if
    /// it ends on the same tick.
    Updated(Instance),
    Ended,
}

/// One `MobEffectInstance` as `active_effects` and the items write it: none without a known `id`.
pub(crate) fn entry(tag: &Tag) -> Option<(MobEffect, Instance)> {
    let Tag::Compound(tag) = tag else {
        return None;
    };
    let id = tag.get("id").and_then(identifier)?;
    Some((MobEffect::from_name(id.as_str())?, Instance::read(tag)))
}

/// The effects of an entity, one instance each. Vanilla's order is that of a `HashMap` keyed by
/// identity, different at each run: here it is that of the registry.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Effects(BTreeMap<MobEffect, Instance>);

impl Effects {
    /// `addEffect`, for a player, whom no effect spares.
    pub fn add(&mut self, effect: MobEffect, instance: Instance) -> Added {
        let Some(old) = self.0.get_mut(&effect) else {
            self.0.insert(effect, instance);
            return Added::New;
        };
        if old.update(&instance) {
            Added::Updated
        } else {
            Added::Unchanged
        }
    }

    pub fn remove(&mut self, effect: MobEffect) -> Option<Instance> {
        self.0.remove(&effect)
    }

    pub fn clear(&mut self) {
        self.0.clear();
    }

    #[must_use]
    pub fn get(&self, effect: MobEffect) -> Option<&Instance> {
        self.0.get(&effect)
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = (MobEffect, &Instance)> {
        self.0.iter().map(|(&effect, instance)| (effect, instance))
    }

    /// The countdown of `tickEffects`, without what the effects do.
    pub fn tick(&mut self) -> Vec<(MobEffect, Change)> {
        let held: Vec<MobEffect> = self.0.keys().copied().collect();
        let of = |effect| self.tick_one(effect).into_iter().map(move |c| (effect, c));
        held.into_iter().flat_map(of).collect()
    }

    /// The countdown of one effect, after what it does on this tick.
    pub fn tick_one(&mut self, effect: MobEffect) -> Vec<Change> {
        let mut changes = Vec::new();
        let Some(instance) = self.0.get_mut(&effect) else {
            return changes;
        };
        if instance.lasts() {
            if instance.tick() {
                changes.push(Change::Updated(instance.clone()));
            }
            if instance.lasts() {
                // Sent again every 600 ticks.
                if instance.duration % 600 == 0 {
                    changes.push(Change::Updated(instance.clone()));
                }
                return changes;
            }
        }
        changes.push(Change::Ended);
        self.0.remove(&effect);
        changes
    }

    /// `active_effects`: the entries without a known `id` are left out, a repeat replaces.
    #[must_use]
    pub fn read(tag: Option<&Tag>) -> Self {
        let Some(Tag::List(list)) = tag else {
            return Self::default();
        };
        Self(list.iter().filter_map(entry).collect())
    }

    /// The list of `active_effects`, which is not written when empty.
    #[must_use]
    pub fn write(&self) -> Option<Tag> {
        let entry = |(effect, instance): (MobEffect, &Instance)| {
            let mut tag = Compound::new();
            tag.insert("id", Tag::String(effect.name().into()));
            instance.write(&mut tag);
            Tag::Compound(tag)
        };
        (!self.is_empty()).then(|| Tag::List(self.iter().map(entry).collect()))
    }
}

#[cfg(test)]
mod tests;
