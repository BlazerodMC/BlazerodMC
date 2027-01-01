//! What a kind of creature is. One [`Species`] holds all that is the cow's own, so that a pig
//! or a zombie is a new description and not a new branch wherever a creature does something.

use blazerod_data::synced::SyncedRegistry;
use blazerod_data::{EntityType, Item, MobEffect, SoundEvent};
use blazerod_protocol::play::entity::EntityValue;
use blazerod_worldgen::random::{LegacyRandom, RandomSource};

use super::Mob;
use super::goals::Goal;
use crate::game::mobs::biome_tagged;

mod blaze;
mod bogged;
mod breeze;
mod chicken;
mod cow;
mod creeper;
mod drowned;
mod ender_dragon;
mod enderman;
mod endermite;
mod ghast;
mod hoglin;
mod husk;
mod magma_cube;
mod pig;
mod piglin;
mod piglin_brute;
mod sheep;
mod shulker;
mod silverfish;
mod skeleton;
mod slime;
mod spider;
mod stray;
mod strider;
mod villager;
mod witch;
mod wither;
mod wither_skeleton;
mod zoglin;
mod zombie;
mod zombified_piglin;

pub use blaze::BLAZE;
pub use bogged::BOGGED;
pub use breeze::BREEZE;
pub use chicken::CHICKEN;
pub use cow::COW;
pub use creeper::CREEPER;
pub use drowned::DROWNED;
pub(crate) use drowned::IN_WATER as DROWNED_IN_WATER;
pub use ender_dragon::ENDER_DRAGON;
pub use enderman::ENDERMAN;
pub use endermite::ENDERMITE;
pub use ghast::GHAST;
pub use hoglin::HOGLIN;
pub use husk::HUSK;
pub use magma_cube::MAGMA_CUBE;
pub use pig::PIG;
pub use piglin::PIGLIN;
pub use piglin_brute::PIGLIN_BRUTE;
pub use sheep::SHEEP;
pub use shulker::SHULKER;
pub use silverfish::SILVERFISH;
pub use skeleton::SKELETON;
pub use slime::SLIME;
pub use spider::{CAVE_SPIDER, SPIDER};
pub use stray::STRAY;
pub use strider::STRIDER;
pub use villager::VILLAGER;
pub use witch::WITCH;
pub use wither::WITHER;
pub use wither_skeleton::WITHER_SKELETON;
pub use zoglin::ZOGLIN;
pub use zombie::ZOMBIE;
pub(crate) use zombie::handle_attributes;
pub use zombified_piglin::ZOMBIFIED_PIGLIN;

/// `SoundSource`, as the sound packet numbers them.
const HOSTILE: i32 = 5;
const NEUTRAL: i32 = 6;

/// `MobCategory`, those which a species described here has, with what its creatures (`Animal`)
/// or its monsters (`Monster`) all do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Category {
    Creature,
    Monster,
    /// `MobCategory.MISC`, as villagers are: none appears by itself.
    Misc,
}

impl Category {
    /// Those which a species described here has.
    pub(crate) const COUNT: usize = 3;
    pub(crate) const ALL: [Self; Self::COUNT] = [Self::Creature, Self::Monster, Self::Misc];

    /// Its place in [`Self::ALL`].
    pub(crate) fn index(self) -> usize {
        self as usize
    }

    /// `getMaxInstancesPerChunk`: the cap for a square of 17 chunks around a player.
    pub(crate) fn cap(self) -> u32 {
        match self {
            Self::Creature => 10,
            Self::Monster => 70,
            Self::Misc => 0,
        }
    }

    /// `isFriendly`.
    pub(crate) fn friendly(self) -> bool {
        self != Self::Monster
    }

    /// `isPersistent`: only tried now and then.
    pub(crate) fn persistent(self) -> bool {
        self != Self::Monster
    }

    /// `getDespawnDistance`.
    pub(crate) fn despawn_distance(self) -> f64 {
        match self {
            Self::Creature | Self::Monster | Self::Misc => 128.0,
        }
    }

    /// `getSoundSource`, of its voice and of what it makes heard.
    pub(crate) fn sound_source(self) -> i32 {
        match self {
            Self::Creature | Self::Misc => NEUTRAL,
            Self::Monster => HOSTILE,
        }
    }

    /// `getAmbientSoundInterval`: the ticks it is quiet for after speaking.
    pub(crate) fn ambient_interval(self) -> i32 {
        match self {
            Self::Creature => 120,
            Self::Monster | Self::Misc => 80,
        }
    }

    /// `getSwimSound`.
    pub(crate) fn swim_sound(self) -> SoundEvent {
        match self {
            Self::Creature | Self::Misc => SoundEvent::ENTITY_GENERIC_SWIM,
            Self::Monster => SoundEvent::ENTITY_HOSTILE_SWIM,
        }
    }

    /// `getFallSounds`: of a small fall, then of a big one.
    pub(crate) fn fall_sounds(self) -> [SoundEvent; 2] {
        match self {
            Self::Creature | Self::Misc => [
                SoundEvent::ENTITY_GENERIC_SMALL_FALL,
                SoundEvent::ENTITY_GENERIC_BIG_FALL,
            ],
            Self::Monster => [
                SoundEvent::ENTITY_HOSTILE_SMALL_FALL,
                SoundEvent::ENTITY_HOSTILE_BIG_FALL,
            ],
        }
    }

    /// `AgeableMob`: whether it has an age, which grows up and is saved, and a love to make.
    pub(crate) fn ages(self) -> bool {
        self != Self::Monster
    }

    /// `getBaseExperienceReward` of an adult.
    pub(crate) fn experience(self, random: &mut LegacyRandom) -> i32 {
        match self {
            Self::Creature => 1 + random.next_int_bounded(3),
            Self::Monster => 5,
            Self::Misc => 0,
        }
    }
}

/// What one voice of a species is heard to do.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Voice {
    pub(crate) hurt: SoundEvent,
    pub(crate) death: SoundEvent,
    /// Now and then, for no reason; none where it is silent when idle.
    pub(crate) ambient: Option<SoundEvent>,
    /// None where nothing is heard yet.
    pub(crate) step: Option<SoundEvent>,
    /// `playEatingSound`; none where it eats in silence.
    pub(crate) eat: Option<SoundEvent>,
}

/// The looks and the voices of a species which has several, drawn when one is made.
#[derive(Debug, Clone, Copy)]
pub struct Variants {
    /// The index of the field which holds the look; that of the voice follows.
    pub(crate) at: u8,
    /// The registry of its looks and that of its voices, and how each is told to players.
    pub(crate) looks: (&'static SyncedRegistry, fn(i32) -> EntityValue<'static>),
    pub(crate) voices: (&'static SyncedRegistry, fn(i32) -> EntityValue<'static>),
    /// The names of the look and of the voice of one just defined.
    pub(crate) defaults: [&'static str; 2],
    /// The spawn conditions of the looks (`data/minecraft/<species>_variant`): those of a tag
    /// of biomes come before the others.
    pub(crate) climates: &'static [(&'static str, Option<&'static str>)],
}

/// What the ground and the light of a place must be for one to spawn there by itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SpawnRule {
    /// `Animal.checkAnimalSpawnRules`, on the ground.
    Animal,
    /// `Monster.checkMonsterSpawnRules`, on the ground.
    Monster,
    /// `Monster.checkSurfaceMonstersSpawnRules`: a monster's, under the open sky.
    SurfaceMonster,
    /// `Piglin.checkPiglinSpawnRules`: anywhere but on nether wart.
    Piglin,
    /// `ZombifiedPiglin.checkZombifiedPiglinSpawnRules`: any light, but not on nether wart.
    ZombifiedPiglin,
    /// `Monster.checkAnyLightMonsterSpawnRules`: any light, on a ground which takes one.
    AnyLight,
    /// `Ghast.checkGhastSpawnRules`: one try in twenty, but on peaceful.
    Ghast,
    /// `Monster.checkColdVariantSpawnRules`: a monster's, under the open sky or the powder
    /// snow below it, or anywhere in the biomes which have them underground.
    ColdMonster,
    /// `Slime.checkSlimeSpawnRules`, on the ground.
    Slime,
    /// `Drowned.checkDrownedSpawnRules`, in water over water.
    Drowned,
    /// `Strider.checkStriderSpawnRules`, in lava with air over it.
    Strider,
    /// `MagmaCube.checkMagmaCubeSpawnRules`, on the ground: anywhere a monster may be.
    MagmaCube,
}

/// What those of a pack have alike, drawn by the first of them (`SpawnGroupData`).
#[derive(Debug, Default)]
pub(crate) struct Pack {
    /// Whether the difficulty is hard.
    pub(crate) hard: bool,
    pub(crate) young: Option<bool>,
    pub(crate) effect: Option<Option<MobEffect>>,
}

/// What a species draws for a new creature: with the special multiplier of the difficulty
/// where it is, and what its pack has alike.
pub(crate) type Draws = fn(&mut Mob, &mut LegacyRandom, f32, &mut Pack);

/// What all the creatures of one entity type share.
#[derive(Debug, Clone, Copy)]
pub struct Species {
    pub kind: EntityType,
    /// `getDescriptionId`.
    pub name: &'static str,
    pub category: Category,
    /// `EntityType.isAllowedInPeaceful`.
    pub(crate) peaceful: bool,
    /// `removeWhenFarAway`: `false` for the animals.
    pub(crate) despawns_far: bool,
    /// `None`: natural spawning makes none yet.
    pub(crate) spawn_rule: Option<SpawnRule>,
    /// Width, height and height of the eyes, of an adult then of a baby.
    pub(crate) size: [[f32; 3]; 2],
    pub(crate) max_health: f64,
    /// `Attributes.MOVEMENT_SPEED` and `FOLLOW_RANGE`.
    pub(crate) speed: f64,
    pub(crate) follow_range: f64,
    /// `Attributes.ATTACK_DAMAGE`.
    pub(crate) attack_damage: f64,
    /// `Attributes.ARMOR`.
    pub(crate) armor: f64,
    pub(crate) variants: Option<Variants>,
    /// `getSoundVolume`.
    pub(crate) volume: f32,
    /// Each voice by its name; without variants, the one.
    pub(crate) voices: &'static [(&'static str, Voice)],
    /// That of every young one, where it has its own whatever its voice.
    pub(crate) young_voice: Option<Voice>,
    /// The table of what one drops.
    pub(crate) loot: &'static str,
    /// Whether a young one is a flag of its own (`IsBaby`), which it never grows out of: it is
    /// faster and worth more.
    pub(crate) young_flag: bool,
    /// The tag `burn_in_daylight`.
    pub(crate) burns_in_day: bool,
    /// What `finalizeSpawn` draws for one more than for every creature, with the multiplier of
    /// the difficulty where it is.
    pub(crate) spawn: Option<Draws>,
    /// The tag of what it follows a player for (`isFood`), for one which does.
    pub food: Option<&'static str>,
    /// What it follows a player for besides its food, and cannot be fed.
    pub(crate) lure: Option<Item>,
    /// The table of what it lays, for a bird: it also flutters down and takes no fall.
    pub(crate) lays: Option<&'static str>,
    /// Whether it has a coat of wool: a colour, to be shorn, dyed and grown back.
    pub(crate) wool: bool,
    /// Its goals with their priorities, in the order vanilla adds them; sixteen at most.
    pub goals: &'static [(u8, Goal)],
}

/// The species the server has, by name.
pub(crate) const SPECIES: &[&Species] = &[
    &BLAZE,
    &GHAST,
    &BOGGED,
    &BREEZE,
    &CAVE_SPIDER,
    &CHICKEN,
    &COW,
    &CREEPER,
    &DROWNED,
    &ENDER_DRAGON,
    &ENDERMAN,
    &ENDERMITE,
    &HOGLIN,
    &HUSK,
    &MAGMA_CUBE,
    &PIG,
    &PIGLIN,
    &PIGLIN_BRUTE,
    &SHEEP,
    &SHULKER,
    &SILVERFISH,
    &SKELETON,
    &SLIME,
    &SPIDER,
    &STRAY,
    &STRIDER,
    &VILLAGER,
    &WITCH,
    &WITHER,
    &WITHER_SKELETON,
    &ZOGLIN,
    &ZOMBIE,
    &ZOMBIFIED_PIGLIN,
];

impl Species {
    /// `AgeableMob`: every creature of `Category`, and the hoglin, a monster which is an animal.
    pub(crate) fn ages(&self) -> bool {
        self.category.ages() || self.kind == EntityType::HOGLIN
    }

    /// Whether its ways lead through water as over land (`AmphibiousPathNavigation`).
    pub(crate) fn amphibious(&self) -> bool {
        self.kind == EntityType::DROWNED
    }

    /// Whether it climbs what it walks into (`Spider`), and so does a cave spider.
    pub(crate) fn climbs(&self) -> bool {
        matches!(self.kind, EntityType::SPIDER | EntityType::CAVE_SPIDER)
    }

    /// The effect its arrows give, and for how long (`getArrow`).
    pub(crate) fn arrow_effect(&self) -> Option<(MobEffect, i32)> {
        match self.kind {
            EntityType::STRAY => Some((MobEffect::SLOWNESS, 600)),
            EntityType::BOGGED => Some((MobEffect::POISON, 100)),
            _ => None,
        }
    }

    /// The ticks between two of its arrows (`getAttackInterval`), sooner on hard.
    pub(crate) fn bow_interval(&self, hard: bool) -> i32 {
        match (self.kind, hard) {
            (EntityType::BOGGED, false) => 70,
            (EntityType::BOGGED, true) => 50,
            (_, false) => 40,
            (_, true) => 20,
        }
    }

    /// `EntityType.fireImmune`: no fire nor lava does it any harm.
    pub(crate) fn fire_immune(&self) -> bool {
        matches!(
            self.kind,
            EntityType::BLAZE
                | EntityType::ENDER_DRAGON
                | EntityType::GHAST
                | EntityType::SHULKER
                | EntityType::MAGMA_CUBE
                | EntityType::STRIDER
                | EntityType::WITHER
                | EntityType::WITHER_SKELETON
                | EntityType::ZOGLIN
                | EntityType::ZOMBIFIED_PIGLIN
        )
    }

    /// Whether it is a `Zombie`, which hunts villagers and calls for help.
    pub(crate) fn is_zombie(&self) -> bool {
        matches!(
            self.kind,
            EntityType::ZOMBIE | EntityType::HUSK | EntityType::DROWNED
        )
    }

    /// The species of the entity type named `id`.
    #[must_use]
    pub fn of(id: &str) -> Option<&'static Self> {
        SPECIES
            .iter()
            .copied()
            .find(|species| species.kind.name() == id)
    }

    /// The voice `sound` of a creature of this kind.
    pub(crate) fn voice(&self, sound: u16, baby: bool) -> Option<Voice> {
        if baby && self.young_voice.is_some() {
            return self.young_voice;
        }
        let found = match &self.variants {
            Some(variants) => {
                let name = variants.voices.0.registry.entries.get(usize::from(sound))?;
                self.voices.iter().find(|one| one.0 == *name)
            }
            None => self.voices.first(),
        };
        found.map(|one| one.1)
    }

    /// `selectVariantToSpawn`: the variants among which one is drawn in the biome `biome`, in
    /// the order of their registry.
    pub(crate) fn variants_for(&self, biome: Option<u16>) -> Vec<u16> {
        let Some(variants) = &self.variants else {
            return Vec::new();
        };
        let fits = |tag| biome.is_some_and(|biome| biome_tagged(biome, tag));
        let climates = variants.climates.iter();
        let matching = climates.filter(|(_, tag)| tag.is_none_or(fits));
        let special = matching.clone().any(|(_, tag)| tag.is_some());
        let mut found: Vec<u16> = matching
            .filter(|(_, tag)| tag.is_some() == special)
            .filter_map(|(name, _)| variants.looks.0.registry.id(name))
            .collect();
        found.sort_unstable();
        found
    }
}
