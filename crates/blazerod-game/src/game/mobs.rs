//! The creatures of the world: how one is made, and what players are told of it. What all
//! entities share is in `game::entities`, what one does in [`crate::mob`].

use crate::entity_data::SLEEPING_POS;
use blazerod_protocol::BlockPos;
use std::sync::Arc;

use blazerod_data::synced::{TAGS, WORLDGEN_BIOME};
use blazerod_data::{Attribute, EntityType, MobEffect};
use blazerod_nbt::Tag;
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::entity::{
    AttributeKind, AttributeSnapshot, EntityValue, EquipmentSlot, Modifier, Operation, Pose,
    SetEquipment,
};
use blazerod_protocol::{List, VarInt};
use blazerod_world::ChunkPos;
use blazerod_world::save::Difficulty;
use blazerod_worldgen::random::RandomSource;
use blazerod_worldgen::structure::hoglin_young;

use super::Game;
use super::effects::shown;
use super::equipment::for_others;
use crate::entities::Of;
use crate::entity_data::{
    AIR, EFFECT_AMBIENT, EFFECT_PARTICLES, FLAGS, GLOWING, HEALTH, INVISIBLE, SWIMMING,
};
use crate::inventory::{Slot, read_slot, wire_stack};
use crate::mob::convert::{Conversion, Tracker};
use crate::mob::harm::MAX_AIR;
use crate::mob::{BABY_AGE, Mob, Pack, Species, drawn_color};
use crate::player::{ATTRIBUTES, MOST_SENT, every_entry};

mod anger;
pub(in crate::game) mod attack;
mod beds;
mod breed;
mod breeze;
mod career;
mod combat;
mod crossbow;
mod cube;
mod effects;
mod enderman;
mod fowl;
pub(super) mod habits;
mod harm;
mod interact;
mod piglin;
mod silverfish;
mod witch;
mod wool;

/// `Entity.DATA_POSE`.
const POSE: u8 = 6;
/// `DATA_LIVING_ENTITY_FLAGS`, whose first bit says an item is in use.
const CHARGING_CROSSBOW: u8 = 18;
const LIVING_FLAGS: u8 = 8;
/// `Mob.DATA_MOB_FLAGS_ID`, after the seven fields of `LivingEntity`.
const MOB_FLAGS: u8 = 15;
/// `AgeableMob.DATA_BABY_ID` and `AGE_LOCKED`.
const BABY: u8 = 16;
/// Those of a creeper, after those of every mob.
const SWELL_DIR: u8 = 16;
const POWERED: u8 = 17;
const IGNITED: u8 = 18;
/// `Spider.DATA_FLAGS_ID`, where the young flag of the others is.
const CLIMBING: u8 = 16;
/// `Witch.DATA_USING_ITEM`, after what a raider is told.
const USING_ITEM: u8 = 17;
/// Whether a bogged has lost its mushrooms.
const SHEARED: u8 = 16;
const BLAZE_FLAGS: u8 = 16;
/// `Ghast.DATA_IS_CHARGING`.
const CHARGING: u8 = 16;
/// `WitherBoss.DATA_ID_INV`, after the targets of its three heads.
const BIRTH: u8 = 19;
/// `EnderDragon.DATA_PHASE`.
const DRAGON_PHASE: u8 = 16;
/// `DATA_TARGET_A`, `B` and `C`: whom each head looks at.
const HEADS: [u8; 3] = [16, 17, 18];
/// `Strider.DATA_SUFFOCATING`, after the ticks of a boost.
const SUFFOCATING: u8 = 19;
/// `Shulker.DATA_ATTACH_FACE_ID`, `DATA_PEEK_ID` and `DATA_COLOR_ID`.
const ATTACH_FACE: u8 = 16;
const PEEK: u8 = 17;
const COLOR: u8 = 18;
/// `DATA_BOOST_TIME` of a pig and of a strider: the ticks its boost lasts.
const BOOST_TIME: u8 = 18;
const AGE_LOCKED: u8 = 17;
/// `Enderman.DATA_CARRY_STATE`, `DATA_CREEPY` and `DATA_STARED_AT`.
const CARRIED: u8 = 16;
const CREEPY: u8 = 17;
const STARED_AT: u8 = 18;
/// `Hoglin.DATA_IMMUNE_TO_ZOMBIFICATION`: a hoglin which is not shakes outside the Nether.
const IMMUNE: u8 = 18;
/// `AbstractPiglin.DATA_IMMUNE_TO_ZOMBIFICATION`.
const PIGLIN_IMMUNE: u8 = 16;
/// `AbstractCubeMob.ID_SIZE`, after those two.
const SIZE: u8 = 18;
/// `DATA_UNHAPPY_COUNTER`, `DATA_VILLAGER_DATA` and whether it has been settled.
const UNHAPPY: u8 = 18;
const VILLAGER_DATA: u8 = 19;
const VILLAGER_SETTLED: u8 = 20;
/// `DATA_WOOL_ID` of a sheep, the first of its own.
const WOOL: u8 = 18;
const LEFT_HANDED: u8 = 2;
const NO_AI: u8 = 1;
const AGGRESSIVE: i8 = 4;
/// `random.triangle(0, …)` of `Mob.finalizeSpawn`.
const FOLLOW_SPREAD: f64 = 0.114_850_000_000_000_01;
/// The chance of a baby in a pack, but for its first: `AgeableMobGroupData`.
const BABY_CHANCE: f32 = 0.05;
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

impl Game {
    /// `Entity.playSound` of the creature `id`: nothing from a silent one.
    pub(super) fn creature_sound(
        &mut self,
        id: i32,
        at: [f64; 3],
        sound: i32,
        source: i32,
        (volume, pitch): (f32, f32),
    ) {
        if !self.mobs().get(id).is_some_and(Mob::silent) {
            self.play_sound(None, at, sound, source, volume, pitch);
        }
    }
}

/// One field of a creature: its index, its value, and the one it has when just defined.
type Field = (u8, EntityValue<'static>, EntityValue<'static>);

/// Every field a creature may show. Kept off the heap: each one which changes is asked twice.
fn fields(mob: &Mob) -> impl Iterator<Item = Field> {
    use EntityValue::{Boolean, Byte, Float, Int, Particles};
    let flags = i8::from(mob.no_ai) * NO_AI as i8
        + i8::from(mob.left_handed) * LEFT_HANDED as i8
        + i8::from(mob.hunt.aggressive) * AGGRESSIVE;
    let pose = if mob.dead() {
        Pose::Dying
    } else if mob.asleep.is_some() {
        Pose::Sleeping
    } else {
        mob.pose()
    };
    let has = |effect| mob.effects.get(effect).is_some();
    // A charged blaze shows flames (`isOnFire`).
    let shared = i8::from(mob.burning || mob.blaze.charged)
        | (i8::from(mob.swimming()) * SWIMMING as i8)
        | (i8::from(has(MobEffect::INVISIBILITY)) * INVISIBLE as i8)
        | (i8::from(has(MobEffect::GLOWING)) * GLOWING as i8);
    let (particles, ambient) = shown(&mob.effects);
    let ambient = ambient && !mob.effects.is_empty();
    let ages = mob.species.ages();
    let young = ages || mob.species.young_flag;
    let variant = mob.species.variants.as_ref().map(|variants| {
        let rank = |registry: &blazerod_data::synced::SyncedRegistry, name| {
            i32::from(registry.registry.id(name).unwrap_or(0))
        };
        let [first, voice] = variants.defaults;
        let ((looks, look), (voices, sound)) = (variants.looks, variants.voices);
        [
            (
                variants.at,
                look(mob.variant.into()),
                look(rank(looks, first)),
            ),
            (
                variants.at + 1,
                sound(mob.sound.into()),
                sound(rank(voices, voice)),
            ),
        ]
    });
    let using = mob.bow.drawn.is_some() || mob.crossbow.drawing.is_some();
    let fields = [
        Some((FLAGS, Byte(shared), Byte(0))),
        Some((AIR, Int(mob.air), Int(MAX_AIR))),
        // A bow or a crossbow being drawn, for the arm which is raised.
        Some((LIVING_FLAGS, Byte(using.into()), Byte(0))),
        Some((
            POSE,
            EntityValue::Pose(pose),
            EntityValue::Pose(Pose::Standing),
        )),
        Some((HEALTH, Float(mob.health), Float(1.0))),
        Some((
            EFFECT_PARTICLES,
            Particles(particles),
            Particles(Vec::new()),
        )),
        Some((EFFECT_AMBIENT, Boolean(ambient), Boolean(false))),
        Some((MOB_FLAGS, Byte(flags), Byte(0))),
        mob.cube_size()
            .map(|size| (SIZE, Int(i32::from(size)), Int(1))),
        // `Blaze.DATA_FLAGS_ID`, whose first bit says it is charged.
        mob.is_blaze()
            .then(|| (BLAZE_FLAGS, Byte(i8::from(mob.blaze.charged)), Byte(0))),
        mob.is_ghast().then(|| {
            let charging = Boolean(mob.ghast.charging);
            (CHARGING, charging, Boolean(false))
        }),
        mob.is_enderman().then(|| {
            let carried = mob
                .enderman
                .carried
                .map_or(0, |state| i32::from(state.id()));
            let none = EntityValue::OptionalBlockState(0);
            (CARRIED, EntityValue::OptionalBlockState(carried), none)
        }),
        mob.is_enderman().then(|| {
            let creepy = Boolean(mob.hunt.target.is_some());
            (CREEPY, creepy, Boolean(false))
        }),
        mob.is_enderman()
            .then_some((STARED_AT, Boolean(mob.enderman.stared_at), Boolean(false))),
        mob.is_dragon().then(|| {
            let hovering = Int(crate::mob::dragon::HOVERING);
            (DRAGON_PHASE, Int(mob.dragon.phase), hovering)
        }),
        mob.is_wither()
            .then_some((BIRTH, Int(mob.wither.birth), Int(0))),
        mob.species
            .wool
            .then(|| (WOOL, Byte(mob.wool_byte()), Byte(0))),
        // `Piglin.DATA_IS_CHARGING_CROSSBOW`.
        mob.piglin().then(|| {
            let charging = Boolean(mob.crossbow.drawing.is_some());
            (CHARGING_CROSSBOW, charging, Boolean(false))
        }),
        // A piglin's comes after that of `AbstractPiglin`.
        young.then_some((
            BABY + u8::from(mob.piglin()),
            Boolean(mob.baby()),
            Boolean(false),
        )),
        mob.species
            .climbs()
            .then_some((CLIMBING, Byte(i8::from(mob.climbing)), Byte(0))),
        (mob.species.kind == EntityType::WITCH).then_some((
            USING_ITEM,
            Boolean(mob.drinks()),
            Boolean(false),
        )),
        ages.then_some((AGE_LOCKED, Boolean(mob.age_locked), Boolean(false))),
        mob.saddle()
            .is_some()
            .then_some((BOOST_TIME, Int(mob.steering.boost_total), Int(0))),
        mob.is_shulker().then(|| {
            let face = EntityValue::Direction(mob.shell.face.into());
            (ATTACH_FACE, face, EntityValue::Direction(0))
        }),
        mob.is_shulker()
            .then_some((PEEK, Byte(mob.shell.peek), Byte(0))),
        mob.is_shulker()
            .then_some((COLOR, Byte(mob.shell.color), Byte(crate::mob::NO_COLOR))),
        mob.is_strider()
            .then_some((SUFFOCATING, Boolean(mob.strider.cold), Boolean(false))),
        mob.zombified().map(|_| {
            let immune = mob.tag("IsImmuneToZombification").and_then(Tag::as_int);
            // `AbstractPiglin`'s comes before what its kinds add.
            let field = if mob.piglin_kind() {
                PIGLIN_IMMUNE
            } else {
                IMMUNE
            };
            (field, Boolean(immune.unwrap_or(0) != 0), Boolean(false))
        }),
        (mob.species.kind == EntityType::BOGGED).then_some((
            SHEARED,
            Boolean(mob.shorn()),
            Boolean(false),
        )),
    ];
    let villager = mob.villager().then(|| {
        let [kind, profession, level] = mob.villager_data();
        let [plains, none, first] = Mob::UNSETTLED;
        // A file which says its data has settled it too.
        let settled = mob.tag("VillagerDataFinalized").and_then(Tag::as_int);
        let settled = settled.unwrap_or(0) != 0 || mob.tag("VillagerData").is_some();
        [
            (UNHAPPY, Int(mob.unhappy.into()), Int(0)),
            (
                VILLAGER_DATA,
                EntityValue::VillagerData {
                    kind,
                    profession,
                    level,
                },
                EntityValue::VillagerData {
                    kind: plains,
                    profession: none,
                    level: first,
                },
            ),
            (VILLAGER_SETTLED, Boolean(settled), Boolean(false)),
            (
                SLEEPING_POS,
                EntityValue::OptionalBlockPos(mob.asleep.map(|[x, y, z]| BlockPos { x, y, z })),
                EntityValue::OptionalBlockPos(None),
            ),
        ]
    });
    let heads = mob.is_wither().then(|| {
        std::array::from_fn::<_, 3, _>(|head| (HEADS[head], Int(mob.wither.heads[head]), Int(0)))
    });
    let heads = heads.into_iter().flatten();
    let fuse = mob.creeper().then(|| {
        [
            (SWELL_DIR, Int(mob.fuse.dir), Int(-1)),
            (POWERED, Boolean(mob.powered()), Boolean(false)),
            (IGNITED, Boolean(mob.ignited()), Boolean(false)),
        ]
    });
    let variant = variant.into_iter().flatten();
    let fuse = fuse.into_iter().flatten();
    let villager = villager.into_iter().flatten();
    let conversions = mob.species.conversions().iter().zip(&mob.converting);
    let shakes = |(conversion, tracker): (&Conversion, &Tracker)| {
        let under_way = Boolean(tracker.left.is_some());
        (conversion.field, under_way, Boolean(false))
    };
    let fields = fields.into_iter().flatten().chain(variant);
    let fields = fields.chain(conversions.map(shakes));
    fields.chain(heads).chain(fuse).chain(villager)
}

/// What a newcomer is told of `mob`: what differs from what is defined.
pub(super) fn data(mob: &Mob) -> Vec<(u8, EntityValue<'static>)> {
    let fields = fields(mob);
    let changed = fields.filter(|(_, value, defined)| value != defined);
    changed.map(|(index, value, _)| (index, value)).collect()
}

/// What those who see `mob` are told when `before` is what newcomers were: the fields which have
/// another value now.
pub(super) fn changes(
    mob: &Mob,
    before: &[(u8, EntityValue<'static>)],
) -> Vec<(u8, EntityValue<'static>)> {
    let now = fields(mob);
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
        let mut modifiers = modifiers;
        if spec.name == "minecraft:movement_speed" {
            modifiers.extend(mob.young_boost().or_else(|| mob.cold_speed()));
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
        self.new_mob_of_pack(species, position, 0, &mut Pack::default())
    }

    /// [`Self::new_mob`] for one made after `others` of a pack: `AgeableMobGroupData`.
    pub(super) fn new_mob_of_pack(
        &mut self,
        species: &'static Species,
        position: [f64; 3],
        others: u32,
        pack: &mut Pack,
    ) -> Mob {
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
        let voices = species.variants.as_ref().map(|variants| variants.voices.0);
        if let Some(at) = pick(voices.map_or(0, |voices| voices.registry.entries.len())) {
            mob.sound = u16::try_from(at).unwrap_or(0);
        }
        let random = &mut self.entities.random;
        if species.wool {
            mob.set_color(drawn_color(biome, random));
        }
        if mob.villager() {
            mob.born_in(biome);
        }
        if species.kind == EntityType::HOGLIN && hoglin_young(random) {
            mob.set_age(BABY_AGE);
        }
        // A strider makes its group anew, whose first is never young.
        let grouped = species.ages() && species.kind != EntityType::STRIDER;
        if grouped && others > 0 && random.next_float() <= BABY_CHANCE {
            mob.set_age(BABY_AGE);
        }
        if species.kind == EntityType::STRIDER {
            self.strider_jockey(&mut mob, position, pack);
        }
        let random = &mut self.entities.random;
        // `CaveSpider.finalizeSpawn` does not reach that of every creature.
        if species.kind != EntityType::CAVE_SPIDER {
            let bonus = FOLLOW_SPREAD * (random.next_double() - random.next_double());
            mob.set_spawn_bonus(bonus);
            mob.left_handed = random.next_float() < 0.05;
        }
        if let Some(spawn) = species.spawn {
            let special = self.special_difficulty(position);
            pack.hard = self.rules.difficulty == Difficulty::Hard;
            spawn(&mut mob, &mut self.entities.random, special, pack);
        }
        mob.brain.home_in = self.dimension;
        mob
    }

    /// The ID of the biome of `pos`, in a loaded chunk.
    pub(super) fn biome_at(&self, [x, y, z]: [i32; 3]) -> Option<u16> {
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

mod jockey;
mod saddle;
mod stick;

#[cfg(test)]
mod animal_tests;
#[cfg(test)]
mod blaze_tests;
#[cfg(test)]
mod cube_tests;
#[cfg(test)]
mod drowned_tests;
#[cfg(test)]
mod enderman_block_tests;
#[cfg(test)]
mod enderman_tests;
#[cfg(test)]
mod endermite_tests;
#[cfg(test)]
mod equipment_tests;
#[cfg(test)]
mod ghast_tests;
#[cfg(test)]
mod goals_tests;
#[cfg(test)]
mod hoglin_tests;
#[cfg(test)]
mod husk_tests;
#[cfg(test)]
mod kinds_tests;
#[cfg(test)]
mod magma_tests;
#[cfg(test)]
mod pig_tests;
#[cfg(test)]
mod pushing_tests;
#[cfg(test)]
mod saddle_tests;
#[cfg(test)]
mod shulker_tests;
#[cfg(test)]
mod skeleton_kinds_tests;
#[cfg(test)]
mod spider_tests;
#[cfg(test)]
mod stick_tests;
#[cfg(test)]
mod strider_tests;
#[cfg(test)]
pub(super) mod tests;
#[cfg(test)]
mod villager_tests;
#[cfg(test)]
mod voice_tests;
#[cfg(test)]
mod witch_tests;
#[cfg(test)]
mod wither_tests;
#[cfg(test)]
mod zoglin_tests;
