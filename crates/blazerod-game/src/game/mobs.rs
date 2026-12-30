//! The creatures of the world: how one is made, and what players are told of it. What all
//! entities share is in `game::entities`, what one does in [`crate::mob`].

use std::sync::Arc;

use blazerod_data::synced::{TAGS, WORLDGEN_BIOME};
use blazerod_data::{Attribute, MobEffect};
use blazerod_nbt::Tag;
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::entity::{
    AttributeKind, AttributeSnapshot, EntityValue, EquipmentSlot, Modifier, Operation, Pose,
    SetEquipment,
};
use blazerod_protocol::{List, VarInt};
use blazerod_world::ChunkPos;
use blazerod_worldgen::random::RandomSource;

use super::Game;
use super::effects::shown;
use super::equipment::for_others;
use crate::entities::Of;
use crate::entity_data::{
    AIR, EFFECT_AMBIENT, EFFECT_PARTICLES, FLAGS, GLOWING, HEALTH, INVISIBLE,
};
use crate::inventory::{Slot, read_slot, wire_stack};
use crate::mob::harm::MAX_AIR;
use crate::mob::{Mob, Species};
use crate::player::{ATTRIBUTES, MOST_SENT, every_entry};

mod combat;
mod effects;
mod harm;

/// `Entity.DATA_POSE`.
const POSE: u8 = 6;
/// `Mob.DATA_MOB_FLAGS_ID`, after the seven fields of `LivingEntity`.
const MOB_FLAGS: u8 = 15;
/// `AgeableMob.DATA_BABY_ID` and `AGE_LOCKED`.
const BABY: u8 = 16;
const AGE_LOCKED: u8 = 17;
/// The variant and the sound variant of a species.
const VARIANT: u8 = 18;
const SOUND: u8 = 19;
const LEFT_HANDED: u8 = 2;
const NO_AI: u8 = 1;
/// `random.triangle(0, …)` of `Mob.finalizeSpawn`.
const FOLLOW_SPREAD: f64 = 0.114_850_000_000_000_01;
const SLOTS: [(&str, EquipmentSlot); 8] = [
    ("mainhand", EquipmentSlot::MainHand),
    ("offhand", EquipmentSlot::OffHand),
    ("feet", EquipmentSlot::Feet),
    ("legs", EquipmentSlot::Legs),
    ("chest", EquipmentSlot::Chest),
    ("head", EquipmentSlot::Head),
    ("body", EquipmentSlot::Body),
    ("saddle", EquipmentSlot::Saddle),
];

/// Every field a creature may show, with the value one just defined has.
fn fields(mob: &Mob) -> [(u8, EntityValue<'static>, EntityValue<'static>); 11] {
    use EntityValue::{Boolean, Byte, Float, Int, Particles};
    let flags = i8::from(mob.no_ai) * NO_AI as i8 + i8::from(mob.left_handed) * LEFT_HANDED as i8;
    let (registry, variant) = mob.species.variants;
    let (sounds, sound) = mob.species.sounds;
    let rank = |registry: &blazerod_data::synced::SyncedRegistry, name| {
        i32::from(registry.registry.id(name).unwrap_or(0))
    };
    let [first, voice] = mob.species.default_names();
    let has = |effect| mob.effects.get(effect).is_some();
    let shared = i8::from(mob.fire > 0)
        | (i8::from(has(MobEffect::INVISIBILITY)) * INVISIBLE as i8)
        | (i8::from(has(MobEffect::GLOWING)) * GLOWING as i8);
    let (particles, ambient) = shown(&mob.effects);
    let ambient = ambient && !mob.effects.is_empty();
    [
        (FLAGS, Byte(shared), Byte(0)),
        (AIR, Int(mob.air), Int(MAX_AIR)),
        (
            POSE,
            EntityValue::Pose(if mob.dead() {
                Pose::Dying
            } else {
                Pose::Standing
            }),
            EntityValue::Pose(Pose::Standing),
        ),
        (HEALTH, Float(mob.health), Float(1.0)),
        (
            EFFECT_PARTICLES,
            Particles(particles),
            Particles(Vec::new()),
        ),
        (EFFECT_AMBIENT, Boolean(ambient), Boolean(false)),
        (MOB_FLAGS, Byte(flags), Byte(0)),
        (BABY, Boolean(mob.baby()), Boolean(false)),
        (AGE_LOCKED, Boolean(mob.age_locked), Boolean(false)),
        (
            VARIANT,
            variant(mob.variant.into()),
            variant(rank(registry, first)),
        ),
        (SOUND, sound(mob.sound.into()), sound(rank(sounds, voice))),
    ]
}

/// What a newcomer is told of `mob`: what differs from what is defined.
pub(super) fn data(mob: &Mob) -> Vec<(u8, EntityValue<'static>)> {
    let fields = fields(mob).into_iter();
    let changed = fields.filter(|(_, value, defined)| value != defined);
    changed.map(|(index, value, _)| (index, value)).collect()
}

/// What those who see `mob` are told when `before` is what newcomers were: the fields which have
/// another value now.
pub(super) fn changes(
    mob: &Mob,
    before: &[(u8, EntityValue<'static>)],
) -> Vec<(u8, EntityValue<'static>)> {
    let now = fields(mob).into_iter();
    let now = now.filter(|(index, value, defined)| {
        let known = before.iter().find(|(known, _)| known == index);
        known.map_or(defined, |(_, known)| known) != value
    });
    now.map(|(index, value, _)| (index, value)).collect()
}

/// The attributes a client is told of: those of the creature which are synced.
pub(super) fn attributes(mob: &Mob, lived: bool) -> Vec<AttributeSnapshot> {
    let operations = [
        Operation::AddValue,
        Operation::AddMultipliedBase,
        Operation::AddMultipliedTotal,
    ];
    let all = every_entry(mob.attributes()).into_iter();
    all.filter_map(|(which, (base, modifiers))| {
        let spec = ATTRIBUTES[which];
        // The speed is only there once the creature has ticked.
        let early = !lived && spec.name == "minecraft:movement_speed";
        if !spec.synced || early {
            return None;
        }
        let older = modifiers.len().saturating_sub(MOST_SENT);
        let modifiers = modifiers.into_iter().skip(older);
        let modifiers = modifiers.map(|(id, operation, amount)| Modifier {
            id,
            amount,
            operation: operations[operation],
        });
        Some(AttributeSnapshot {
            attribute: AttributeKind(Attribute::from_name(spec.name)?),
            base,
            modifiers: List(modifiers.collect()),
        })
    })
    .collect()
}

/// What follows `add_entity` and the data for a newcomer: the attributes, then what it holds.
pub(super) fn after_data(mob: &Mob) -> Vec<Clientbound<'static>> {
    let mut packets = Vec::new();
    let attributes = attributes(mob, mob.ticks > 0);
    if !attributes.is_empty() {
        let update = blazerod_protocol::play::entity::UpdateAttributes {
            entity_id: VarInt(mob.id),
            attributes: List(attributes),
        };
        packets.push(Clientbound::UpdateAttributes(update));
    }
    let Some(Tag::Compound(equipment)) = mob.tag("equipment") else {
        return packets;
    };
    let worn = SLOTS.iter().filter_map(|&(name, slot)| {
        let Slot::Stack(stack) = read_slot(equipment.get(name)?) else {
            return None;
        };
        let stack = for_others(&Arc::new(wire_stack(&stack)));
        Some((slot, Arc::unwrap_or_clone(stack)))
    });
    let slots: Vec<_> = worn.collect();
    if !slots.is_empty() {
        packets.push(Clientbound::SetEquipment(SetEquipment {
            entity_id: VarInt(mob.id),
            slots,
        }));
    }
    packets
}

impl Game {
    /// The creatures, in ID order.
    #[must_use]
    pub fn mobs(&self) -> Of<'_, Mob> {
        self.entities.store.of()
    }

    /// Makes a creature at `position` as `finalizeSpawn` does: the variant of the biome, a voice,
    /// the bonus on the follow range and the hand, drawn in that order. It is not in the world yet.
    pub(super) fn new_mob(&mut self, species: &'static Species, position: [f64; 3]) -> Mob {
        let uuid = self.random_uuid();
        self.last_entity_id += 1;
        let mut mob = Mob::new(species, self.last_entity_id, uuid, position);
        let biome = self.biome_at(position.map(|c| c.floor() as i32));
        let fitting = species.variants_for(biome);
        let random = &mut self.entities.random;
        let mut pick = |len: usize| {
            let bound = i32::try_from(len).unwrap_or(i32::MAX);
            (len > 0).then(|| usize::try_from(random.next_int_bounded(bound)).unwrap_or(0))
        };
        if let Some(at) = pick(fitting.len()) {
            mob.variant = fitting[at];
        }
        let voices = species.sounds.0.registry.entries.len();
        if let Some(at) = pick(voices) {
            mob.sound = u16::try_from(at).unwrap_or(0);
        }
        let random = &mut self.entities.random;
        let bonus = FOLLOW_SPREAD * (random.next_double() - random.next_double());
        mob.set_spawn_bonus(bonus);
        mob.left_handed = random.next_float() < 0.05;
        mob
    }

    /// The ID of the biome of `pos`, in a loaded chunk.
    fn biome_at(&self, [x, y, z]: [i32; 3]) -> Option<u16> {
        let pos = ChunkPos {
            x: x >> 4,
            z: z >> 4,
        };
        Some(self.chunks.get(pos)?.chunk.biome(x, y, z))
    }
}

/// Whether the biome `id` is in the tag `tag`.
pub(crate) fn biome_tagged(id: u16, tag: &str) -> bool {
    TAGS.iter()
        .filter(|registry| registry.registry == WORLDGEN_BIOME.registry.name)
        .flat_map(|registry| registry.tags)
        .any(|(name, ids)| *name == tag && ids.contains(&id))
}

#[cfg(test)]
mod goals_tests;
#[cfg(test)]
mod tests;
