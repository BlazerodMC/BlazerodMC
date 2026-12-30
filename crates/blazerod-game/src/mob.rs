//! A creature (`Mob`): what one tick does to its body, and what its species decides. The pig and
//! the sheep to come are a [`Species`] each, not a kind of entity of their own.
//!
//! What vanilla's tick does here, in its order: the fluids around (`baseTick`), small speeds
//! dropped, its goals then its head and jumps (`serverAiStep`), `travel` (air, water or lava),
//! the body turning after, then growing up (`AgeableMob.aiStep`).
//!
//! Not handled: currents of fluids, pushes between entities, rain
//! on a fire, and the blocks other than fire and lava which act on what is inside them or on them.
//! A player is looked at as far off when sneaking or invisible as otherwise.

mod control;
mod effects;
pub(crate) mod goals;
pub(crate) mod harm;
pub(crate) mod nbt;
mod panic;
mod path;
mod walk;

use std::ops::{Deref, DerefMut};

use blazerod_data::synced::{COW_SOUND_VARIANT, COW_VARIANT, SyncedRegistry, TAGS};
use blazerod_data::{Block, BlockState, EntityType, Fluid, MobEffect, SoundEvent};
use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::play::entity::EntityValue;
use blazerod_worldgen::mth;
use blazerod_worldgen::random::{LegacyRandom, RandomSource};

use goals::Goal;

use crate::body::{Body, cell, state_at};
use crate::collision::{BlockView, Collider};
use crate::effect::Effects;
use crate::experience_orb::Follower;
use crate::game::mobs::biome_tagged;
use crate::game::{CLIMBABLE, block_tagged};
use crate::player::{attribute as value_of, player_range};

/// `getGravity` of a creature (`Attributes.GRAVITY`).
const GRAVITY: f64 = 0.08;
/// The most gravity of one which falls slowly.
const SLOW_FALL: f64 = 0.01;
/// `getAirDrag` of the horizontal and of the vertical speed.
const DRAG: [f32; 2] = [0.91, 0.98];
/// `Fluid.getDrag`.
const WATER_DRAG: f32 = 0.8;
const LAVA_DRAG: f32 = 0.5;
/// What `aiStep` drops of each component of the speed.
const STILL: f64 = 0.003;
/// `damageCooldownTime` after a hit; during its first half only a stronger one adds damage.
const COOLDOWN: u32 = 20;
/// `hurtDuration`.
const HURT_TIME: u32 = 10;
/// `lastHurtByPlayerMemoryTime` after a hit of a player.
const PLAYER_MEMORY: u32 = 100;
/// The ticks a dead creature stays (`tickDeath`).
pub(crate) const DEATH_TICKS: u32 = 20;
/// `getBabyStartAge`.
pub const BABY_AGE: i32 = -24000;

/// What all the creatures of one entity type share.
#[derive(Debug)]
pub struct Species {
    pub kind: EntityType,
    /// `getDescriptionId`.
    pub name: &'static str,
    /// Width, height and height of the eyes, of an adult then of a baby.
    size: [[f32; 3]; 2],
    pub(crate) max_health: f64,
    /// `Attributes.MOVEMENT_SPEED`.
    pub(crate) speed: f64,
    /// The registry of its looks and that of its voices, and how each is told to players.
    pub(crate) variants: (&'static SyncedRegistry, fn(i32) -> EntityValue<'static>),
    pub(crate) sounds: (&'static SyncedRegistry, fn(i32) -> EntityValue<'static>),
    /// The names of the variant and of the voice of one just defined.
    defaults: [&'static str; 2],
    /// `getSoundVolume`.
    pub(crate) volume: f32,
    /// The sounds of each sound variant: hurt, then death.
    pub(crate) voices: &'static [(&'static str, [SoundEvent; 2])],
    /// The table of what one drops.
    pub(crate) loot: &'static str,
    /// The spawn conditions of its variants (`data/minecraft/<species>_variant`): those of a tag
    /// of biomes come before the others.
    climates: &'static [(&'static str, Option<&'static str>)],
    /// The tag of what it follows a player for (`isFood`).
    pub food: &'static str,
    /// Its goals with their priorities, in the order vanilla adds them; eight at most.
    pub goals: &'static [(u8, Goal)],
}

pub static COW: Species = Species {
    kind: EntityType::COW,
    name: "entity.minecraft.cow",
    size: [[0.9, 1.4, 1.3], [0.45, 0.7, 0.69]],
    max_health: 10.0,
    speed: 0.2_f32 as f64,
    variants: (&COW_VARIANT, EntityValue::CowVariant),
    sounds: (&COW_SOUND_VARIANT, EntityValue::CowSoundVariant),
    defaults: ["minecraft:temperate", "minecraft:classic"],
    volume: 0.4,
    voices: &[
        (
            "minecraft:classic",
            [SoundEvent::ENTITY_COW_HURT, SoundEvent::ENTITY_COW_DEATH],
        ),
        (
            "minecraft:moody",
            [
                SoundEvent::ENTITY_COW_MOODY_HURT,
                SoundEvent::ENTITY_COW_MOODY_DEATH,
            ],
        ),
    ],
    loot: "minecraft:entities/cow",
    climates: &[
        (
            "minecraft:cold",
            Some("minecraft:spawns_cold_variant_farm_animals"),
        ),
        ("minecraft:temperate", None),
        (
            "minecraft:warm",
            Some("minecraft:spawns_warm_variant_farm_animals"),
        ),
    ],
    food: "minecraft:cow_food",
    goals: &[
        (0, Goal::Float),
        (1, Goal::Panic(2.0)),
        (3, Goal::Tempt(1.25)),
        (5, Goal::Stroll(1.0)),
        (6, Goal::LookAtPlayer(6.0)),
        (7, Goal::LookAround),
    ],
};

impl Species {
    /// The species of the entity type named `id`.
    #[must_use]
    pub fn of(id: &str) -> Option<&'static Self> {
        [&COW].into_iter().find(|species| species.kind.name() == id)
    }

    pub(crate) fn default_names(&self) -> [&'static str; 2] {
        self.defaults
    }

    /// `selectVariantToSpawn`: the variants among which one is drawn in the biome `biome`, in
    /// the order of their registry.
    pub(crate) fn variants_for(&self, biome: Option<u16>) -> Vec<u16> {
        let fits = |tag| biome.is_some_and(|biome| biome_tagged(biome, tag));
        let matching = self.climates.iter().filter(|(_, tag)| tag.is_none_or(fits));
        let special = matching.clone().any(|(_, tag)| tag.is_some());
        let mut found: Vec<u16> = matching
            .filter(|(_, tag)| tag.is_some() == special)
            .filter_map(|(name, _)| self.variants.0.registry.id(name))
            .collect();
        found.sort_unstable();
        found
    }
}

#[derive(Debug, Clone)]
pub struct Mob {
    pub id: i32,
    pub uuid: u128,
    pub species: &'static Species,
    pub body: Body,
    pub yaw: f32,
    pub pitch: f32,
    pub head_yaw: f32,
    pub health: f32,
    /// Below zero for a baby (`Age`).
    pub age: i32,
    pub age_locked: bool,
    pub left_handed: bool,
    pub no_ai: bool,
    pub no_gravity: bool,
    /// Ranks in the registries of the species.
    pub variant: u16,
    pub sound: u16,
    /// `damageCooldownTime`, `lastHurt`, `hurtTime` and `deathTime`.
    cooldown: u32,
    last_hurt: f32,
    pub(crate) hurt_time: u32,
    pub(crate) death_time: u32,
    /// Thrown by a hit: to be announced without waiting for the interval (`needsSync`).
    pub(crate) needs_sync: bool,
    /// `Air` and `Fire`.
    pub(crate) air: i32,
    pub(crate) fire: i32,
    pub(crate) effects: Effects,
    /// What the world did to it in the last tick, for the game to apply.
    pub(crate) harms: Vec<harm::Harm>,
    /// The ticks for which the last hit of a player still counts for them.
    player_memory: u32,
    pub(crate) ai: goals::Ai,
    pub(crate) control: control::Control,
    pub(crate) walk: walk::Walker,
    /// `noActionTime`: ticks with no player near, after which it strolls no more.
    idle: u32,
    /// The ticks during which the last hit is still remembered as one to run from.
    fear: u8,
    /// `getSkyDarken`, as of this tick.
    pub(crate) darken: u8,
    /// Ticks lived.
    pub(crate) ticks: u32,
    /// What players are told of it has changed.
    pub(crate) dirty: bool,
    pub(crate) removed: bool,
    /// Its entry in the entity files: what is not simulated is written back.
    data: Box<Compound>,
}

impl Deref for Mob {
    type Target = Body;

    fn deref(&self) -> &Body {
        &self.body
    }
}

impl DerefMut for Mob {
    fn deref_mut(&mut self) -> &mut Body {
        &mut self.body
    }
}

/// How high water and lava stand above the feet, 0 without any.
fn fluid_heights(world: &impl BlockView, body: &Body) -> [f64; 2] {
    let bounds = body.bounds();
    let min = bounds.min.map(|c| c + 0.001);
    let max = bounds.max.map(|c| c - 0.001);
    let first = cell(min);
    let last = max.map(|c| c.ceil() as i32 - 1);
    let mut heights = [0.0_f64; 2];
    for x in first[0]..=last[0] {
        for y in first[1]..=last[1] {
            for z in first[2]..=last[2] {
                let state = state_at(world, [x, y, z]);
                if state.fluid() == Fluid::EMPTY {
                    continue;
                }
                let top = surface(world, [x, y, z], state);
                if top >= min[1] {
                    let lava = usize::from(state.fluid().name().ends_with("lava"));
                    heights[lava] = heights[lava].max(top - body.position[1]);
                }
            }
        }
    }
    heights
}

/// `FluidState.getHeight` above the bottom of the cell `at`, which holds `state`: a full cell
/// under the same fluid.
fn surface(world: &impl BlockView, [x, y, z]: [i32; 3], state: BlockState) -> f64 {
    let above = state_at(world, [x, y + 1, z]);
    let depth = if above.fluid() == state.fluid() {
        1.0
    } else {
        f32::from(state.fluid_amount()) / 9.0
    };
    f64::from(y) + f64::from(depth)
}

/// Whether the movement of `body` from `from` to where it is met water. What is looked at is the
/// box around both ends: exact for a fall, wide for a movement which also goes sideways.
fn met_water(world: &impl BlockView, body: &Body, from: [f64; 3]) -> bool {
    let bounds = body.bounds();
    let back: [f64; 3] = std::array::from_fn(|a| from[a] - body.position[a]);
    let min: [f64; 3] = std::array::from_fn(|a| bounds.min[a] + back[a].min(0.0) + 0.001);
    let max: [f64; 3] = std::array::from_fn(|a| bounds.max[a] + back[a].max(0.0) - 0.001);
    let (first, last) = (cell(min), cell(max));
    (first[0]..=last[0]).any(|x| {
        (first[1]..=last[1]).any(|y| {
            (first[2]..=last[2]).any(|z| {
                let state = state_at(world, [x, y, z]);
                state.fluid().name().ends_with("water")
                    && surface(world, [x, y, z], state) >= min[1]
            })
        })
    })
}

/// Whether the block tag `tag` holds `block`.
fn tagged(block: Block, tag: &str) -> bool {
    #[cfg(test)]
    tests::BY_NAME.with(|times| times.set(times.get() + 1));
    TAGS.iter()
        .filter(|registry| registry.registry == Block::REGISTRY.name)
        .flat_map(|registry| registry.tags)
        .any(|(name, ids)| *name == tag && ids.contains(&block.id()))
}

/// The tag `climbable`: every creature asks for it at every tick.
fn climbable(block: Block) -> bool {
    block_tagged(block, CLIMBABLE)
}

/// `getFluidFallingAdjustedMovement`: the gravity in a fluid.
fn sink(velocity: &mut [f64; 3], gravity: f64, falling: bool) {
    if gravity != 0.0 {
        let slowed = velocity[1] - gravity / 16.0;
        let hovering = falling
            && (velocity[1] - 0.005).abs() >= STILL
            && (velocity[1] - gravity / 16.0).abs() < STILL;
        velocity[1] = if hovering { -STILL } else { slowed };
    }
}

impl Mob {
    /// One just made: standing still, at full health.
    #[must_use]
    pub fn new(species: &'static Species, id: i32, uuid: u128, position: [f64; 3]) -> Self {
        let [width, height, _] = species.size[0];
        let body = Body::alive(width.into(), height.into(), position, [0.0; 3]);
        let rank = |registry: &SyncedRegistry, name| registry.registry.id(name).unwrap_or(0);
        Self {
            id,
            uuid,
            species,
            body,
            yaw: 0.0,
            pitch: 0.0,
            head_yaw: 0.0,
            health: species.max_health as f32,
            age: 0,
            age_locked: false,
            left_handed: false,
            no_ai: false,
            no_gravity: false,
            variant: rank(species.variants.0, species.defaults[0]),
            sound: rank(species.sounds.0, species.defaults[1]),
            cooldown: 0,
            last_hurt: 0.0,
            hurt_time: 0,
            death_time: 0,
            needs_sync: false,
            air: harm::MAX_AIR,
            fire: 0,
            effects: Effects::default(),
            harms: Vec::new(),
            ai: goals::Ai::new(uuid as i64),
            control: control::Control::default(),
            walk: walk::Walker::default(),
            idle: 0,
            fear: 0,
            darken: 0,
            player_memory: 0,
            ticks: 0,
            dirty: false,
            removed: false,
            data: Box::new(nbt::fresh(species)),
        }
    }

    #[must_use]
    pub fn baby(&self) -> bool {
        self.age < 0
    }

    /// `setAge`: crossing zero changes its size.
    pub fn set_age(&mut self, age: i32) {
        let was = self.baby();
        self.age = age;
        if was != self.baby() {
            let [width, height, _] = self.species.size[usize::from(self.baby())];
            self.body.resize(width.into(), height.into());
            self.dirty = true;
        }
    }

    #[must_use]
    pub fn eye_height(&self) -> f64 {
        self.species.size[usize::from(self.baby())][2].into()
    }

    /// `getMaxHealth`, as its attributes make it.
    pub(crate) fn max_health(&self) -> f32 {
        let range = (self.species.max_health, 1.0, 1024.0);
        value_of(self.attributes(), "minecraft:max_health", range) as f32
    }

    /// The default and bounds of an attribute a creature has: those of every living entity, and of
    /// a mob and an animal (`Cow.createAttributes`).
    pub(crate) fn attribute_range(&self, name: &str) -> Option<(f64, f64, f64)> {
        const PLAYERS_ONLY: [&str; 10] = [
            "minecraft:attack_damage",
            "minecraft:attack_speed",
            "minecraft:block_break_speed",
            "minecraft:block_interaction_range",
            "minecraft:luck",
            "minecraft:mining_efficiency",
            "minecraft:sneaking_speed",
            "minecraft:submerged_mining_speed",
            "minecraft:sweeping_damage_ratio",
            "minecraft:waypoint_receive_range",
        ];
        match name {
            "minecraft:follow_range" => Some((16.0, 0.0, 2048.0)),
            "minecraft:tempt_range" => Some((10.0, 0.0, 2048.0)),
            "minecraft:movement_speed" => Some((self.species.speed, 0.0, 1024.0)),
            "minecraft:max_health" => Some((self.species.max_health, 1.0, 1024.0)),
            "minecraft:waypoint_transmit_range" => Some((0.0, 0.0, 6.0e7)),
            name if PLAYERS_ONLY.contains(&name) => None,
            name => player_range(name),
        }
    }

    /// What it walks at, as its attributes make it.
    pub(crate) fn movement_speed(&self) -> f64 {
        let range = (self.species.speed, 0.0, 1024.0);
        value_of(self.attributes(), "minecraft:movement_speed", range)
    }

    /// Changes the list of attributes, and holds the health within the maximum they make.
    pub(crate) fn edit_attributes(&mut self, edit: impl FnOnce(&mut Vec<Tag>)) {
        let mut list = match self.attributes() {
            Some(Tag::List(list)) => list.clone(),
            _ => Vec::new(),
        };
        edit(&mut list);
        self.set_tag("attributes", Tag::List(list));
        self.set_health(self.health);
    }

    /// Set through this, whoever sets it: what players see of it follows.
    pub(crate) fn set_health(&mut self, health: f32) {
        let health = health.clamp(0.0, self.max_health());
        self.dirty |= health != self.health;
        self.health = health;
    }

    /// `heal`: nothing for the dead.
    pub(crate) fn heal(&mut self, amount: f32) {
        if !self.dead() {
            self.set_health(self.health + amount);
        }
    }

    /// `isDeadOrDying`.
    #[must_use]
    pub fn dead(&self) -> bool {
        self.health <= 0.0
    }

    /// `setLastHurtByPlayer`.
    pub(crate) fn hurt_by_player(&mut self) {
        self.player_memory = PLAYER_MEMORY;
    }

    /// Whether a death now is a player's doing.
    pub(crate) fn player_kill(&self) -> bool {
        self.player_memory > 0
    }

    /// The hit of `LivingEntity.hurtServer` on the health: whether it was a full one, `None` for
    /// what does nothing. `forced` is a hit which the cooldown does not soften (the tag
    /// `bypasses_cooldown`). Armor and absorption are not there.
    pub(crate) fn hurt(&mut self, damage: f32, forced: bool) -> Option<bool> {
        if self.dead() {
            return None;
        }
        let damage = if damage.is_finite() {
            damage.max(0.0)
        } else {
            f32::MAX
        };
        self.idle = 0;
        let full = forced || self.cooldown <= COOLDOWN / 2;
        let taken = if full {
            self.cooldown = COOLDOWN;
            self.hurt_time = HURT_TIME;
            damage
        } else if damage <= self.last_hurt {
            return None;
        } else {
            damage - self.last_hurt
        };
        self.last_hurt = damage;
        self.set_health(self.health - taken);
        self.dirty = true;
        Some(full)
    }

    /// `LivingEntity.knockback`: thrown away from the direction `[x, z]`. The attribute of
    /// resistance is not read.
    pub(crate) fn knockback(
        &mut self,
        power: f64,
        [mut x, mut z]: [f64; 2],
        random: &mut LegacyRandom,
    ) {
        if power <= 0.0 {
            return;
        }
        // Too short to say a direction: any will do.
        while x * x + z * z < f64::from(1.0e-5_f32) {
            x = (random.next_double() - random.next_double()) * 0.01;
            z = (random.next_double() - random.next_double()) * 0.01;
        }
        let length = (x * x + z * z).sqrt();
        let [x, z] = [x / length * power, z / length * power];
        let [vx, vy, vz] = self.velocity;
        let up = if self.on_ground {
            (vy / 2.0 + power).min(0.4)
        } else {
            vy
        };
        self.body.push_to([vx / 2.0 - x, up, vz / 2.0 - z]);
        self.needs_sync = true;
    }

    pub(crate) fn tick(
        &mut self,
        world: &impl BlockView,
        collider: &mut Collider,
        players: &[Follower],
        min_y: i32,
    ) {
        let from = self.position;
        self.ticks = self.ticks.wrapping_add(1);
        self.hurt_time = self.hurt_time.saturating_sub(1);
        self.cooldown = self.cooldown.saturating_sub(1);
        self.player_memory = self.player_memory.saturating_sub(1);
        self.fear = self.fear.saturating_sub(1);
        if self.dead() {
            self.death_time = self.death_time.saturating_add(1);
            self.removed |= self.death_time >= DEATH_TICKS;
        }
        let [water, lava] = fluid_heights(world, &self.body);
        if !self.dead() {
            self.breathe(world, collider, (water, lava));
        }
        if !self.effects.is_empty() {
            self.tick_effects();
        }
        if self.no_ai {
            // It moves no further by itself: not even gravity.
            self.velocity = self.velocity.map(|v| v * f64::from(DRAG[1]));
        }
        for speed in &mut self.body.velocity {
            if speed.abs() < STILL {
                *speed = 0.0;
            }
        }
        if !self.no_ai && !self.dead() {
            let fluids = (water, lava);
            let seen = goals::Seen {
                world,
                players,
                fluids,
                min_y,
            };
            // `checkDespawn`, as far as it resets `noActionTime`.
            let near = |player: &Follower| {
                let far = [0, 1, 2].map(|a| player.position[a] - self.position[a]);
                far.iter().map(|d| d * d).sum::<f64>() < 32.0 * 32.0
            };
            self.idle = if players.iter().any(near) {
                0
            } else {
                self.idle.saturating_add(1)
            };
            self.tick_goals(&seen, collider);
            self.navigate(&seen);
            self.steer(world, water > 0.0 || lava > 0.0);
            self.turn_head();
            self.jump(fluids);
        }
        if self.dead() {
            self.walk.forward = 0.0;
        }
        if !self.no_ai {
            let mut gravity = if self.no_gravity { 0.0 } else { GRAVITY };
            let held = |effect| self.effects.get(effect).is_some();
            // `getEffectiveGravity`, then `aiStep`: neither lets a fall add up.
            let slowed = held(MobEffect::SLOW_FALLING);
            if slowed || held(MobEffect::LEVITATION) {
                self.body.fall_distance = 0.0;
            }
            if slowed && self.velocity[1] <= 0.0 {
                gravity = gravity.min(SLOW_FALL);
            }
            let covered = if water > 0.0 || lava > 0.0 {
                self.swim(world, collider, gravity, (water, lava))
            } else {
                self.walk(world, collider, gravity)
            };
            self.settle(world, from, covered, lava > 0.0);
            self.body.step_on(world, false);
        }
        if !self.dead() {
            self.touch(world);
        }
        let moved = [0, 2].map(|a| (self.position[a] - from[a]).powi(2));
        self.turn_body(moved[0] + moved[1] > f64::from(2.500_000_3e-7_f32));
        if self.age < 0 && !self.age_locked {
            self.set_age(self.age + 1);
        } else if self.age > 0 {
            self.set_age(self.age - 1);
        }
    }

    /// `getFluidJumpThreshold`.
    fn shallow(&self) -> f64 {
        if self.eye_height() < 0.4 { 0.0 } else { 0.4 }
    }

    /// `updateFallDistanceAndCheckFallDamage`, after a movement from `from` which went
    /// `covered` in height: water met on the way ends the fall, lava stood in halves it.
    fn settle(&mut self, world: &impl BlockView, from: [f64; 3], covered: f64, in_lava: bool) {
        let mut fallen = self.body.fall_distance - covered.min(0.0);
        if fallen <= 0.0 {
            return;
        }
        if met_water(world, &self.body, from) {
            fallen = 0.0;
        } else if in_lava {
            fallen *= 0.5;
        }
        self.body.fall_distance = fallen;
        if self.on_ground {
            self.body.fall_distance = 0.0;
            if fallen > 0.0 && !self.dead() {
                let under = state_at(world, self.below(0.2));
                self.harms.push(harm::Harm::Fall(fallen, under));
            }
        }
    }

    /// `moveRelative`: the push of the legs, `by` times their input, the way the body faces.
    fn step_forward(&mut self, by: f32) {
        // `applyInput` takes two hundredths off.
        let forward = self.walk.forward * 0.98;
        if f64::from(forward) * f64::from(forward) < 1.0e-7 {
            return;
        }
        let push = f64::from(forward.min(1.0)) * f64::from(by);
        let turn = self.yaw * (std::f32::consts::PI / 180.0);
        let [sin, cos] = [mth::sin(turn), mth::cos(turn)];
        self.body.velocity[0] -= push * f64::from(sin);
        self.body.velocity[2] += push * f64::from(cos);
    }

    /// `travelInAir`; the height covered.
    fn walk(&mut self, world: &impl BlockView, collider: &mut Collider, gravity: f64) -> f64 {
        let friction = if self.on_ground {
            state_at(world, self.below(0.500_001)).block().friction()
        } else {
            1.0
        };
        // `getFrictionInfluencedSpeed`.
        let speed = self.walk.speed;
        self.step_forward(if !self.on_ground {
            0.02
        } else if friction > 0.6 {
            speed * (0.216_000_02 / (friction * friction * friction))
        } else {
            speed
        });
        let here = state_at(world, cell(self.position)).block();
        if climbable(here) {
            let limit = f64::from(0.15_f32);
            let [x, y, z] = self.velocity;
            self.velocity = [
                x.clamp(-limit, limit),
                y.max(-limit),
                z.clamp(-limit, limit),
            ];
            self.body.fall_distance = 0.0;
        }
        let covered = self.body.travel(world, collider, false, gravity);
        let [x, mut y, z] = self.velocity;
        if self.horizontal_collision && climbable(state_at(world, cell(self.position)).block()) {
            y = 0.2;
        }
        match self.effects.get(MobEffect::LEVITATION) {
            // It tends to a speed upwards instead of falling.
            Some(held) => y += (0.05 * (f64::from(held.amplifier) + 1.0) - y) * 0.2,
            None => y -= gravity,
        }
        let drag = |base: f32, friction: f32| f64::from(friction * (1.0 - (1.0 - base)));
        let level = drag(DRAG[0], friction);
        self.velocity = [x * level, y * drag(DRAG[1], 1.0), z * level];
        covered
    }

    /// `travelInFluid`; the height covered.
    fn swim(
        &mut self,
        world: &impl BlockView,
        collider: &mut Collider,
        gravity: f64,
        (water, lava): (f64, f64),
    ) -> f64 {
        let falling = self.velocity[1] <= 0.0;
        let from = self.position[1];
        self.step_forward(0.02);
        let covered = self.body.travel(world, collider, false, gravity);
        let [x, y, z] = self.velocity;
        if water > 0.0 {
            let drag = f64::from(WATER_DRAG);
            self.velocity = [x * drag, y * drag, z * drag];
            sink(&mut self.body.velocity, gravity, falling);
            self.leave_fluid(world, collider, from);
            return covered;
        }
        let drag = f64::from(LAVA_DRAG);
        if lava > self.shallow() {
            self.velocity = [x * drag, y * drag, z * drag];
        } else {
            self.velocity = [x * drag, y * f64::from(0.8_f32), z * drag];
            sink(&mut self.body.velocity, gravity, falling);
        }
        self.body.velocity[1] -= gravity / 4.0;
        self.leave_fluid(world, collider, from);
        covered
    }
}

#[cfg(test)]
mod tests;
