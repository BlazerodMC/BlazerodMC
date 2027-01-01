//! The creatures which turn into another kind after long enough somewhere
//! (`ConversionTracker`, `Mob.convertTo`): a husk under water or in powder snow, a
//! skeleton in powder snow.

use blazerod_data::{Block, EntityType};
use blazerod_nbt::Tag;
use blazerod_worldgen::random::LegacyRandom;

use super::{Mob, Species};
use crate::body::{cell, state_at};
use crate::collision::BlockView;
use crate::inventory::{Slot, item_tagged, read_slot};
use crate::mob::harm::Harm;
use crate::mob::{DROWNED, STRAY, ZOGLIN, ZOMBIE, ZOMBIFIED_PIGLIN, handle_attributes};

/// The ticks outside the Nether after which a piglin or a hoglin turns.
const ZOMBIFY: i32 = 300;
/// The ticks of the conversion itself, during which the creature shakes.
const LASTS: i32 = 300;
/// What the file of a creature says which the one it turns into keeps.
const KEPT: [&str; 11] = [
    "equipment",
    "drop_chances",
    "CustomName",
    "CustomNameVisible",
    "Silent",
    "Invulnerable",
    "Tags",
    "CanPickUpLoot",
    "CanBreakDoors",
    // `DataComponents.CUSTOM_DATA`.
    "data",
    "AbsorptionAmount",
];

/// What a creature has to stay in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Affliction {
    /// Its eyes are in water.
    Water,
    /// Some of it is in powder snow, and no armour keeps it warm.
    PowderSnow,
}

/// One way a kind has of turning into another.
pub(crate) struct Conversion {
    pub(crate) by: Affliction,
    pub(crate) into: &'static Species,
    /// The ticks of it before the conversion starts.
    pub(crate) after: i32,
    /// The names in a file of the ticks of it, and of the ticks left of the conversion.
    pub(crate) tags: [&'static str; 2],
    /// The field which says it is under way.
    pub(crate) field: u8,
    /// The level event heard when it is done.
    pub(crate) event: i32,
    /// What is drawn for the new creature.
    pub(crate) draws: Option<fn(&mut Mob, &mut LegacyRandom, f32) -> bool>,
}

/// How far one conversion of a creature has come.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Tracker {
    pub(crate) afflicted: i32,
    /// The ticks left, once under way.
    pub(crate) left: Option<i32>,
}

static HUSK: [Conversion; 2] = [
    Conversion {
        by: Affliction::Water,
        into: &ZOMBIE,
        after: 600,
        tags: ["InWaterTime", "DrownedConversionTime"],
        field: 18,
        event: 1041,
        draws: Some(handle_attributes),
    },
    Conversion {
        by: Affliction::PowderSnow,
        into: &ZOMBIE,
        after: 140,
        tags: ["FreezingTime", "FrostbiteConversionTime"],
        field: 19,
        event: 1041,
        draws: Some(handle_attributes),
    },
];

/// A zombie would turn into a frostbite in powder snow, which the server does not have.
static DROWNING: [Conversion; 1] = [Conversion {
    by: Affliction::Water,
    into: &DROWNED,
    after: 600,
    tags: ["InWaterTime", "DrownedConversionTime"],
    field: 18,
    event: 1040,
    draws: Some(handle_attributes),
}];

static THAWING: [Conversion; 1] = [Conversion {
    by: Affliction::PowderSnow,
    into: &ZOMBIE,
    after: 140,
    tags: ["FreezingTime", "FrostbiteConversionTime"],
    field: 19,
    event: 1058,
    draws: Some(handle_attributes),
}];

static SKELETON: [Conversion; 1] = [Conversion {
    by: Affliction::PowderSnow,
    into: &STRAY,
    after: 140,
    tags: ["FreezingTime", "StrayConversionTime"],
    field: 16,
    event: 1048,
    draws: None,
}];

impl Species {
    /// At most two, as [`Mob::converting`] has room for.
    pub(crate) fn conversions(&self) -> &'static [Conversion] {
        match self.kind {
            EntityType::HUSK => &HUSK,
            EntityType::ZOMBIE => &DROWNING,
            EntityType::DROWNED => &THAWING,
            EntityType::SKELETON => &SKELETON,
            _ => &[],
        }
    }
}

impl Mob {
    /// `ConversionTracker.tick`: one which has stayed long enough is noted for the game.
    pub(super) fn tick_conversions(&mut self, world: &impl BlockView) {
        for (at, conversion) in self.species.conversions().iter().enumerate() {
            let afflicted = self.afflicted(conversion.by, world);
            let tracker = &mut self.converting[at];
            if !afflicted {
                *tracker = Tracker {
                    afflicted: -1,
                    left: None,
                };
            } else if let Some(left) = &mut tracker.left {
                *left = left.saturating_sub(1);
                if *left < 0 {
                    self.harms.push(Harm::Convert(at));
                }
            } else {
                tracker.afflicted = tracker.afflicted.saturating_add(1);
                if tracker.afflicted >= conversion.after {
                    tracker.left = Some(LASTS);
                }
            }
        }
    }

    fn afflicted(&self, by: Affliction, world: &impl BlockView) -> bool {
        match by {
            Affliction::Water => self.eyes_in_water(world),
            Affliction::PowderSnow => self.in_powder_snow(world) && !self.dressed_warm(),
        }
    }

    fn in_powder_snow(&self, world: &impl BlockView) -> bool {
        let bounds = self.body.bounds();
        let low = cell(bounds.min.map(|c| c + 1.0e-5));
        let high = cell(bounds.max.map(|c| c - 1.0e-5));
        (low[0]..=high[0]).any(|x| {
            (low[1]..=high[1]).any(|y| {
                (low[2]..=high[2]).any(|z| state_at(world, [x, y, z]).block() == Block::POWDER_SNOW)
            })
        })
    }

    /// `isWearingFreezeImmuneWearables`.
    fn dressed_warm(&self) -> bool {
        let Some(Tag::Compound(worn)) = self.tag("equipment") else {
            return false;
        };
        ["feet", "legs", "chest", "head"]
            .into_iter()
            .filter_map(|slot| match read_slot(worn.get(slot)?) {
                Slot::Stack(stack) => Some(stack.kind.item),
                _ => None,
            })
            .any(|item| item_tagged(item, "minecraft:freeze_immune_wearables"))
    }

    /// What a piglin or a hoglin turns into outside the Nether.
    pub(crate) fn zombified(&self) -> Option<&'static Species> {
        match self.species.kind {
            EntityType::HOGLIN => Some(&ZOGLIN),
            EntityType::PIGLIN | EntityType::PIGLIN_BRUTE => Some(&ZOMBIFIED_PIGLIN),
            _ => None,
        }
    }

    /// `Hoglin.customServerAiStep`, `AbstractPiglin.customServerAiStep`: `TimeInOverworld`
    /// counts the ticks away from the Nether; past 300 the game is asked to turn it.
    pub(crate) fn tick_zombification(&mut self) {
        if self.zombified().is_none() || self.no_ai {
            return;
        }
        let count = |name| self.tag(name).and_then(Tag::as_int).unwrap_or(0);
        // The second level is the Nether.
        let converting = self.dimension != 1 && count("IsImmuneToZombification") == 0;
        let before = count("TimeInOverworld");
        let time = if converting {
            before.saturating_add(1)
        } else {
            0
        };
        if time != before {
            self.set_tag("TimeInOverworld", Tag::Int(time));
        }
        if time > ZOMBIFY {
            self.harms.push(Harm::Zombify);
        }
    }

    /// `ConversionType.SINGLE`: the `into` which takes this creature's place.
    pub(crate) fn converted(&self, into: &'static Species, id: i32, uuid: u128) -> Self {
        let mut new = Self::new(into, id, uuid, self.position);
        new.velocity = self.velocity;
        (new.yaw, new.pitch, new.head_yaw) = (self.yaw, self.pitch, self.head_yaw);
        new.control.body_yaw = self.control.body_yaw;
        new.fall_distance = self.fall_distance;
        new.on_ground = self.on_ground;
        (new.hurt_time, new.player_memory) = (self.hurt_time, self.player_memory);
        (new.left_handed, new.no_ai) = (self.left_handed, self.no_ai);
        (new.persistent, new.no_gravity) = (self.persistent, self.no_gravity);
        if self.baby() {
            new.set_age(-1);
        }
        for key in KEPT {
            if let Some(tag) = self.tag(key) {
                new.set_tag(key, tag.clone());
            }
        }
        for (effect, instance) in self.effects.iter() {
            new.add_effect(effect, instance.clone());
        }
        new
    }
}
