//! What an entity shows others besides its position: synced data
//! (`network/syncher/SynchedEntityData`) and attributes, limited to what a player changes.

use blazerod_data::Attribute;
use blazerod_protocol::common::serverbound::MainHand;
use blazerod_protocol::play::entity::{
    AttributeKind, AttributeSnapshot, EntityValue, Modifier, Operation, Pose,
};
use blazerod_protocol::{Identifier, List};

use crate::player::{ATTRIBUTE_COUNT, ATTRIBUTES, MOST_SENT, Player, Synced, index_of};

/// `defineId` numbers: `Entity`, `LivingEntity`, `Avatar`, `Player`, in that order.
pub const FLAGS: u8 = 0;
/// `DATA_AIR_SUPPLY_ID`.
pub const AIR: u8 = 1;
pub const POSE: u8 = 6;
/// `DATA_TICKS_FROZEN`.
pub const FROZEN: u8 = 7;
/// `DATA_LIVING_ENTITY_FLAGS`.
pub const LIVING_FLAGS: u8 = 8;
pub const HEALTH: u8 = 9;
/// The particles of the effects, and whether all of them are ambient.
pub const EFFECT_PARTICLES: u8 = 10;
pub const EFFECT_AMBIENT: u8 = 11;
/// `DATA_ARROW_COUNT_ID`: the arrows drawn stuck in the body.
pub const ARROW_COUNT: u8 = 12;
pub const SLEEPING_POS: u8 = 14;
pub const MAIN_HAND: u8 = 15;
pub const CUSTOMISATION: u8 = 16;
pub const ABSORPTION: u8 = 17;
pub const SCORE: u8 = 18;

/// Bits of [`FLAGS`] (`Entity.FLAG_*`).
pub const SHIFT: u8 = 1 << 1;
pub const SPRINT: u8 = 1 << 3;
pub const SWIMMING: u8 = 1 << 4;
pub const INVISIBLE: u8 = 1 << 5;
pub const GLOWING: u8 = 1 << 6;
pub const FALL_FLYING: u8 = 1 << 7;

const FIELD_COUNT: usize = 14;
const FIELDS: [(u8, EntityValue<'static>); FIELD_COUNT] = [
    (FLAGS, EntityValue::Byte(0)),
    (AIR, EntityValue::Int(300)),
    (POSE, EntityValue::Pose(Pose::Standing)),
    (FROZEN, EntityValue::Int(0)),
    (LIVING_FLAGS, EntityValue::Byte(0)),
    (HEALTH, EntityValue::Float(1.0)),
    (EFFECT_PARTICLES, EntityValue::Particles(Vec::new())),
    (EFFECT_AMBIENT, EntityValue::Boolean(false)),
    (ARROW_COUNT, EntityValue::Int(0)),
    (SLEEPING_POS, EntityValue::OptionalBlockPos(None)),
    (MAIN_HAND, EntityValue::HumanoidArm(MainHand::Right)),
    (CUSTOMISATION, EntityValue::Byte(0)),
    (ABSORPTION, EntityValue::Float(0.0)),
    (SCORE, EntityValue::Int(0)),
];

pub type Values = Vec<(u8, EntityValue<'static>)>;

#[derive(Debug, Clone)]
pub struct SyncedData {
    values: [EntityValue<'static>; FIELD_COUNT],
    /// What a newcomer receives: the values as of the last send.
    sent: [EntityValue<'static>; FIELD_COUNT],
    /// One bit per field still to be sent.
    changed: u16,
}

/// The index of a field of [`FIELDS`]. Any other number is a programming error: abort in debug
/// builds, otherwise nothing is written.
fn slot(index: u8) -> Option<usize> {
    let slot = FIELDS.iter().position(|field| field.0 == index);
    debug_assert!(slot.is_some(), "unknown synced field: {index}");
    slot
}

impl SyncedData {
    /// The values an entity has when it enters tracking: they remain to be sent.
    #[must_use]
    pub fn new(initial: Values) -> Self {
        let values = FIELDS.map(|field| field.1);
        let mut data = Self {
            sent: values.clone(),
            values,
            changed: 0,
        };
        for (index, value) in initial {
            data.set(index, value);
        }
        data.sent = data.values.clone();
        data
    }

    pub fn set(&mut self, index: u8, value: EntityValue<'static>) {
        let Some(slot) = slot(index) else {
            return;
        };
        if self.values[slot] != value {
            self.values[slot] = value;
            self.changed |= 1 << slot;
        }
    }

    /// A value changed then restored before sending is sent anyway.
    pub fn touch(&mut self, index: u8) {
        if let Some(slot) = slot(index) {
            self.changed |= 1 << slot;
        }
    }

    fn flags(&self) -> u8 {
        match self.values[0] {
            EntityValue::Byte(flags) => flags as u8,
            _ => 0,
        }
    }

    #[must_use]
    pub fn flag(&self, flag: u8) -> bool {
        self.flags() & flag != 0
    }

    /// A byte field; 0 for another.
    #[must_use]
    pub fn byte(&self, index: u8) -> u8 {
        match slot(index).map(|slot| &self.values[slot]) {
            Some(EntityValue::Byte(value)) => *value as u8,
            _ => 0,
        }
    }

    pub fn set_byte(&mut self, index: u8, value: u8) {
        self.set(index, EntityValue::Byte(value as i8));
    }

    pub fn set_flag(&mut self, flag: u8, on: bool) {
        let flags = self.flags();
        let flags = if on { flags | flag } else { flags & !flag };
        self.set(FLAGS, EntityValue::Byte(flags as i8));
    }

    #[must_use]
    pub fn has_changes(&self) -> bool {
        self.changed != 0
    }

    /// What remains to be sent, in number order.
    pub fn take_changes(&mut self) -> Values {
        let changed = std::mem::take(&mut self.changed);
        if changed == 0 {
            return Vec::new();
        }
        self.sent = self.values.clone();
        (0..FIELDS.len())
            .filter(|slot| changed & 1 << slot != 0)
            .map(|slot| (FIELDS[slot].0, self.values[slot].clone()))
            .collect()
    }

    /// The sent values that differ from the default.
    #[must_use]
    pub fn for_newcomer(&self) -> Values {
        FIELDS
            .iter()
            .zip(&self.sent)
            .filter(|(field, value)| field.1 != **value)
            .map(|(field, value)| (field.0, value.clone()))
            .collect()
    }
}

const MOVEMENT_SPEED: usize = index_of("minecraft:movement_speed");
const BLOCK_RANGE: usize = index_of("minecraft:block_interaction_range");
const ENTITY_RANGE: usize = index_of("minecraft:entity_interaction_range");
const COUNT: usize = ATTRIBUTE_COUNT;

/// The synced attributes of a player: those the server creates (speed and sprinting, both reaches
/// and creative mode) and those which the file, the effects and the equipment change.
#[derive(Debug, Clone)]
pub struct Attributes {
    walking_speed: f32,
    sprinting: bool,
    creative: bool,
    /// Those of [`ATTRIBUTES`], as the player has them.
    held: Box<[Synced; COUNT]>,
    /// Only already-created attributes are sent with the spawn. Creating one marks it to be sent.
    created: [bool; COUNT],
    changed: [bool; COUNT],
}

impl Attributes {
    /// `loaded`: the player has a file, and reading it sets the base speed.
    #[must_use]
    pub fn new(walking_speed: f32, loaded: bool) -> Self {
        let mut created = [false; COUNT];
        created[MOVEMENT_SPEED] = loaded;
        Self {
            walking_speed,
            sprinting: false,
            creative: false,
            held: Box::new(std::array::from_fn(|which| {
                (ATTRIBUTES[which].range.0, Vec::new())
            })),
            created,
            changed: created,
        }
    }

    /// Takes what the player's file, effects and equipment give, and marks what changed.
    pub(crate) fn refresh(&mut self, player: &Player) {
        for (which, now) in player.synced_attributes() {
            if self.held[which] != now {
                self.held[which] = now;
                self.created[which] = true;
                self.changed[which] = true;
            }
        }
    }

    fn create(&mut self, which: usize) {
        self.changed[which] |= !std::mem::replace(&mut self.created[which], true);
    }

    /// The first `doTick` reads the speed (`updateFrozenEffectMovementSpeedPenalty`).
    pub fn create_speed(&mut self) {
        self.create(MOVEMENT_SPEED);
    }

    /// `LivingEntity.setSprinting`: the modifier is removed then added back.
    pub fn set_sprinting(&mut self, sprinting: bool) {
        self.create(MOVEMENT_SPEED);
        self.changed[MOVEMENT_SPEED] |= self.sprinting || sprinting;
        self.sprinting = sprinting;
    }

    /// `ServerPlayer.updatePlayerAttributes`, on every tick.
    pub fn tick(&mut self, creative: bool) {
        self.create(BLOCK_RANGE);
        self.create(ENTITY_RANGE);
        if self.creative != creative {
            self.creative = creative;
            self.changed[BLOCK_RANGE] = true;
            self.changed[ENTITY_RANGE] = true;
        }
    }

    fn snapshots(&self, wanted: [bool; COUNT]) -> Vec<AttributeSnapshot> {
        let modifier = |id: &str, amount, operation| {
            let id = Identifier::parse(id).ok()?;
            Some(Modifier {
                id,
                amount,
                operation,
            })
        };
        let snapshot = |which: usize| {
            let (base, held) = &self.held[which];
            let operations = [
                Operation::AddValue,
                Operation::AddMultipliedBase,
                Operation::AddMultipliedTotal,
            ];
            let told = held.iter().skip(held.len().saturating_sub(MOST_SENT));
            let held = told.map(|(id, operation, amount)| Modifier {
                id: id.clone(),
                amount: *amount,
                operation: operations[*operation],
            });
            let mut modifiers: Vec<Modifier> = held.collect();
            let (name, base) = (ATTRIBUTES[which].name, *base);
            let base = match which {
                MOVEMENT_SPEED => f64::from(self.walking_speed),
                _ => base,
            };
            let own = match which {
                MOVEMENT_SPEED if self.sprinting => {
                    let amount = f64::from(0.3f32);
                    modifier("minecraft:sprinting", amount, Operation::AddMultipliedTotal)
                }
                BLOCK_RANGE if self.creative => modifier(
                    "minecraft:creative_mode_block_range",
                    0.5,
                    Operation::AddValue,
                ),
                ENTITY_RANGE if self.creative => modifier(
                    "minecraft:creative_mode_entity_range",
                    2.0,
                    Operation::AddValue,
                ),
                _ => None,
            };
            modifiers.extend(own);
            Some(AttributeSnapshot {
                attribute: AttributeKind(Attribute::from_name(name)?),
                base,
                modifiers: List(modifiers),
            })
        };
        (0..COUNT)
            .filter(|&i| wanted[i])
            .filter_map(snapshot)
            .collect()
    }

    /// All created attributes.
    #[must_use]
    pub fn all(&self) -> Vec<AttributeSnapshot> {
        self.snapshots(self.created)
    }

    /// Those still to be sent.
    pub fn take_changes(&mut self) -> Vec<AttributeSnapshot> {
        let changed = std::mem::replace(&mut self.changed, [false; COUNT]);
        self.snapshots(changed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[cfg(debug_assertions)]
    fn an_unknown_field_fails_instead_of_overwriting_the_flags() {
        let mut data = SyncedData::new(Vec::new());
        data.set_flag(SHIFT, true);
        let set = std::panic::AssertUnwindSafe(|| data.set(2, EntityValue::Int(3)));
        assert!(std::panic::catch_unwind(set).is_err());
        assert!(data.flag(SHIFT));
    }
}
