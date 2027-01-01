//! A creature (`Mob`): what one tick does to its body. What its kind decides is its [`Species`].
//!
//! What vanilla's tick does here, in its order: the fluids around (`baseTick`), small speeds
//! dropped, its goals then its head and jumps (`serverAiStep`), `travel` (air, water or lava),
//! the body turning after, then growing up (`AgeableMob.aiStep`).
//!
//! Not handled: currents of fluids, pushes between entities, rain
//! on a fire, and the blocks other than fire and lava which act on what is inside them or on them.
//! A player is looked at as far off when sneaking or invisible as otherwise.

mod anger;
mod blaze;
mod bow;
mod brain;
mod breeze;
pub(crate) mod crossbow;
mod enderman;
mod ghast;
mod hoglin;
pub(crate) use brain::Ask;
mod control;
pub(crate) mod convert;
mod creeper;
mod cube;
mod despawn;
pub(crate) mod dragon;
pub(crate) mod effects;
pub(crate) mod equipment;
pub(crate) mod family;
mod fowl;
pub(crate) mod goals;
pub(crate) mod gossip;
pub(crate) mod harm;
pub(crate) mod love;
pub(crate) mod nbt;
mod noise;
mod others;
mod panic;
mod path;
mod shulker;
pub(crate) mod silverfish;
mod species;
mod steering;
mod strider;
mod swim;
mod target;
mod villager;
mod walk;
mod witch;
pub(crate) mod wither;
mod wool;

use std::collections::HashMap;
use std::ops::{Deref, DerefMut};
use std::sync::LazyLock;

use blazerod_data::synced::{SyncedRegistry, TAGS};
use blazerod_data::{Block, BlockState, EntityType, Fluid, Item, MobEffect};
use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::Identifier;
use blazerod_worldgen::mth;
use blazerod_worldgen::random::{LegacyRandom, RandomSource};

pub(crate) use anger::Anger;
pub(crate) use cube::CubeNews;
pub(crate) use fowl::laying_wait;
pub(crate) use path::opened_by_mobs;
/// The cost of the cells a body of half width and height `size` takes at `at`.
#[cfg(test)]
pub(crate) fn path_kind_for_body(world: &impl BlockView, at: [i32; 3], size: [f64; 2]) -> f32 {
    path::kind_for_body(world, at, size, false).malus()
}
pub(crate) use shulker::NO_COLOR;
pub use species::*;
pub(crate) use witch::{News, potion_components};
pub(crate) use wool::{Graze, drawn_color};

use crate::body::{Body, cell, state_at};
use crate::collision::{BlockView, Collider};
use crate::effect::Effects;
use crate::experience_orb::Follower;
use crate::game::{CLIMBABLE, after_armor, block_tagged};
use crate::inventory::{Slot, Stack, read_slot};
use crate::player::{attribute as value_of, attribute_with, player_range};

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
    /// `InLove`: the ticks left of its love, and the player who fed it (`LoveCause`).
    pub(crate) love: i32,
    /// The partner beside which it is to have a young one, until the game has made it.
    pub(crate) bred_with: Option<i32>,
    /// Those of its species around it, gathered before its tick.
    pub(crate) kin: Vec<family::Kin>,
    /// The creatures of another kind it minds.
    pub(crate) others: Vec<Follower>,
    /// A villager's.
    pub(crate) brain: brain::Brain,
    /// What a strider alone keeps.
    pub(crate) strider: strider::Strider,
    /// The shell of a shulker.
    pub(crate) shell: shulker::Shell,
    /// Who steers it and its boost.
    pub(crate) steering: steering::Steering,
    /// The time of the day, as last ticked.
    pub(crate) day_time: i64,
    /// The rank in `LEVELS` of the dimension it is in, as of its last tick.
    /// The ticks a hoglin still goes after nobody (`PACIFIED`).
    pub(crate) pacified: u32,
    pub(crate) dimension: usize,
    /// The player who is trading with it (`getTradingPlayer`).
    pub(crate) customer: Option<i32>,
    /// The head of the bed it sleeps in (`sleeping_pos`).
    pub(crate) asleep: Option<[i32; 3]>,
    pub(crate) love_cause: Option<u128>,
    /// `ForcedAge`, the age food has taken off a young one, and `forcedAgeTimer`.
    pub(crate) forced_age: i32,
    growth_shown: u8,
    pub(crate) shows_growth: bool,
    pub left_handed: bool,
    pub no_ai: bool,
    /// `PersistenceRequired`: it never goes by distance, and counts against no cap.
    pub persistent: bool,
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
    /// The flames players see: `fire` as the last tick left it, not as a hit sets it.
    pub(crate) burning: bool,
    pub(crate) effects: Effects,
    /// How far each of [`Species::conversions`] has come.
    pub(crate) converting: [convert::Tracker; 2],
    /// What the world did to it in the last tick, for the game to apply.
    pub(crate) harms: Vec<harm::Harm>,
    /// What it was heard to do in the last tick, for the game to send.
    pub(crate) noises: Vec<noise::Noise>,
    stride: noise::Stride,
    /// The entity it sits in, who sits there with it, and whether that has changed.
    pub(crate) vehicle: Option<i32>,
    pub(crate) mates: Vec<i32>,
    /// The creatures which sit on it (`Entity.passengers`).
    pub(crate) riders: Vec<i32>,
    /// Those who watch it are to be told who sits on it.
    pub(crate) riders_changed: bool,
    /// The one `finalizeSpawn` made to sit on it, until both are in the world.
    pub(crate) jockey: Option<Box<Mob>>,
    /// Whether it sits on a strider which is not cold.
    pub(crate) warmed: bool,
    pub(crate) reseated: bool,
    /// The ticks until a bird lays.
    pub(crate) egg_time: i32,
    /// The colour and the shearing of a sheep, as the byte players are told.
    wool: u8,
    /// What the last tick asks about the grass it eats.
    pub(crate) graze: Option<wool::Graze>,
    /// The ticks for which the last hit of a player still counts for them.
    player_memory: u32,
    /// `lastHurtByMob`: the last creature which hurt it, and the ticks it is remembered.
    mob_memory: Option<(i32, u32)>,
    pub(crate) ai: goals::Ai,
    pub(crate) hunt: target::Hunt,
    pub(crate) bow: bow::Bow,
    pub(crate) witch: witch::Witch,
    pub(crate) wither: wither::Wither,
    pub(crate) dragon: dragon::Dragon,
    pub(crate) cube: cube::Cube,
    pub(crate) blaze: blaze::Blaze,
    pub(crate) ghast: ghast::Ghast,
    pub(crate) enderman: enderman::Enderman,
    /// The ticks an endermite has lasted (`Lifetime`).
    pub(crate) lifetime: i32,
    pub(crate) anger: anger::Anger,
    pub(crate) breeze: breeze::Breeze,
    pub(crate) crossbow: crossbow::Crossbow,
    pub(crate) silverfish: silverfish::Silverfish,
    /// Ticks a villager still shakes its head for.
    pub(crate) unhappy: u8,
    pub(crate) fuse: creeper::Fuse,
    pub(crate) control: control::Control,
    pub(crate) walk: walk::Walker,
    /// `DATA_FLAGS_ID` of a spider: it walked into something, and may climb it.
    pub(crate) climbing: bool,
    /// `noActionTime`: ticks with no player near, after which it strolls no more.
    idle: u32,
    /// Whether the difficulty is peaceful, as of this tick.
    pub(crate) peaceful: bool,
    /// The id of the difficulty, as of this tick.
    pub(crate) difficulty: u8,
    /// The ticks during which the last hit is still remembered as one to run from.
    fear: u8,
    /// The game rule `mob_griefing`, as of this tick.
    pub(crate) griefs: bool,
    /// `getSkyDarken`, as of this tick.
    pub(crate) darken: u8,
    /// `ambientSoundTime`: the longer it is quiet, the likelier it speaks.
    pub(crate) ambient_time: i32,
    /// Ticks lived.
    pub(crate) ticks: u32,
    pub(crate) removed: bool,
    /// Its entry in the entity files: what is not simulated is written back.
    data: Box<Compound>,
    /// `Attributes.SCALE`, kept as [`Mob::refit`] read it: the box and the eyes are asked for
    /// at every tick.
    scale: f32,
    /// Whether some of it was in water when its tick began.
    pub(crate) in_water: bool,
    /// Whether its eyes were too.
    under_water: bool,
    /// The level of the sea where it is, as of this tick.
    pub(crate) sea_level: i32,
    swim: swim::Swim,
    /// The width and the height it had before it grew, until it has been given room.
    grown: Option<[f32; 2]>,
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
pub(crate) fn fluid_heights(world: &impl BlockView, body: &Body) -> [f64; 2] {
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
pub(crate) fn surface(world: &impl BlockView, [x, y, z]: [i32; 3], state: BlockState) -> f64 {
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
pub(crate) fn met_water(world: &impl BlockView, body: &Body, from: [f64; 3]) -> bool {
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
pub(crate) fn tagged(block: Block, tag: &str) -> bool {
    #[cfg(test)]
    tests::BY_NAME.with(|times| times.set(times.get() + 1));
    // Found by their names once: the paths ask for several of each of the block states.
    static NAMED: LazyLock<HashMap<&str, &[u16]>> = LazyLock::new(|| {
        TAGS.iter()
            .filter(|registry| registry.registry == Block::REGISTRY.name)
            .flat_map(|registry| registry.tags.iter().copied())
            .collect()
    });
    NAMED.get(tag).is_some_and(|ids| ids.contains(&block.id()))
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
        let mut body = Body::alive(width.into(), height.into(), position, [0.0; 3]);
        // `STEP_HEIGHT`: an enderman climbs a whole block.
        if species.kind == EntityType::ENDERMAN {
            body.step = 1.0;
        }
        let rank = |registry: &SyncedRegistry, name| registry.registry.id(name).unwrap_or(0);
        let looks = species.variants.as_ref();
        let mut mob = Self {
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
            love: 0,
            bred_with: None,
            kin: Vec::new(),
            others: Vec::new(),
            brain: brain::Brain::default(),
            strider: strider::Strider::default(),
            shell: shulker::Shell::default(),
            steering: steering::Steering::default(),
            day_time: 0,
            dimension: 0,
            pacified: 0,
            customer: None,
            asleep: None,
            love_cause: None,
            forced_age: 0,
            growth_shown: 0,
            shows_growth: false,
            left_handed: false,
            no_ai: false,
            persistent: false,
            no_gravity: false,
            variant: looks.map_or(0, |looks| rank(looks.looks.0, looks.defaults[0])),
            sound: looks.map_or(0, |looks| rank(looks.voices.0, looks.defaults[1])),
            cooldown: 0,
            last_hurt: 0.0,
            hurt_time: 0,
            death_time: 0,
            needs_sync: false,
            air: harm::MAX_AIR,
            fire: 0,
            burning: false,
            effects: Effects::default(),
            converting: Default::default(),
            harms: Vec::new(),
            noises: Vec::new(),
            stride: noise::Stride::default(),
            vehicle: None,
            mates: Vec::new(),
            riders: Vec::new(),
            riders_changed: false,
            jockey: None,
            warmed: false,
            reseated: false,
            wool: 0,
            egg_time: 0,
            graze: None,
            ai: goals::Ai::new(uuid as i64),
            hunt: target::Hunt::default(),
            bow: bow::Bow::default(),
            witch: witch::Witch::default(),
            wither: wither::Wither::default(),
            dragon: dragon::Dragon::default(),
            cube: cube::Cube::default(),
            blaze: blaze::Blaze::default(),
            ghast: ghast::Ghast::default(),
            enderman: enderman::Enderman::default(),
            lifetime: 0,
            anger: anger::Anger::default(),
            breeze: breeze::Breeze::default(),
            crossbow: crossbow::Crossbow::default(),
            silverfish: silverfish::Silverfish::default(),
            unhappy: 0,
            fuse: creeper::Fuse::default(),
            control: control::Control::default(),
            walk: walk::Walker::default(),
            climbing: false,
            idle: 0,
            peaceful: false,
            difficulty: 2,
            fear: 0,
            griefs: false,
            darken: 0,
            player_memory: 0,
            mob_memory: None,
            ambient_time: 0,
            ticks: 0,
            removed: false,
            data: Box::new(nbt::fresh(species)),
            scale: 1.0,
            in_water: false,
            under_water: false,
            sea_level: 0,
            swim: swim::Swim::default(),
            grown: None,
        };
        // Drawn by the constructor, before anything else of its own.
        if species.lays.is_some() {
            mob.egg_time = laying_wait(&mut mob.ai.random);
        }
        mob.set_size(1);
        mob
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
            // `Hoglin.ageBoundaryReached`: the base, which its file keeps, follows the age.
            if self.species.kind == EntityType::HOGLIN {
                let base = if self.baby() { 0.5 } else { 6.0 };
                self.set_base("minecraft:attack_damage", base);
            }
            self.refit();
        }
    }

    /// `getDimensions`: the width, the height and that of the eyes, as its age and its
    /// `scale` make them.
    pub(crate) fn dimensions(&self) -> [f32; 3] {
        // `SLEEPING_DIMENSIONS`, whatever its size awake.
        if self.asleep.is_some() {
            return [0.2; 3];
        }
        let size = self.species.size[usize::from(self.baby())];
        let cubes = self.cube_size().map_or(1.0, f32::from);
        let [width, mut height, eyes] = size.map(|by| by * cubes * self.scale);
        // One which holds on to a floor grows upwards as it opens.
        if self.is_shulker() && self.shell.face == 0 {
            height *= 1.0 + self.shell.reach();
        }
        [width, height, eyes]
    }

    /// Gives up the way it was taking.
    pub(crate) fn halt(&mut self) {
        self.walk.stop();
        self.brain.walk_target.erase();
    }

    /// It has been put where it has room: growing back does not move it.
    pub(crate) fn stand_as_put(&mut self) {
        self.grown = None;
    }

    /// `refreshDimensions`: after anything which changes them.
    pub(crate) fn refit(&mut self) {
        let old = [2.0 * self.body.half_width(), self.body.height()].map(|by| by as f32);
        let range = (1.0, 0.0625, 16.0);
        self.scale = value_of(self.attributes(), "minecraft:scale", range) as f32;
        let [width, height, _] = self.dimensions();
        self.body.resize(width.into(), height.into());
        // `firstTick`: what has not lived a tick, as when it is read, stays where it is put.
        if self.ticks > 0 && (width > old[0] || height > old[1]) {
            self.grown.get_or_insert(old);
        }
    }

    /// A creature which grew, to at most 4 by 4, is moved to where it is free.
    fn make_room(&mut self, world: &impl BlockView, collider: &mut Collider) {
        let Some(old) = self.grown.take() else {
            return;
        };
        let [width, height, _] = self.dimensions();
        let larger = width > old[0] || height > old[1];
        if larger && width <= 4.0 && height <= 4.0 {
            self.make_room_from(world, collider, old);
        }
    }

    /// `fudgePositionAfterSizeChange`, from the width and the height it had. Whether a place
    /// was found.
    pub(crate) fn make_room_from(
        &mut self,
        world: &impl BlockView,
        collider: &mut Collider,
        [old_width, old_height]: [f32; 2],
    ) -> bool {
        let [width, height, _] = self.dimensions();
        let [x, y, z] = self.body.position;
        let center = [x, y + f64::from(old_height) / 2.0, z];
        let more = |new: f32, old: f32| f64::from((new - old).max(0.0)) + 1.0e-6;
        let (wider, higher) = (more(width, old_width), more(height, old_height));
        let mover = self.body.mover();
        let room = [wider, higher, wider];
        let size = [width, height, width].map(f64::from);
        if let Some([x, y, z]) = collider.free_position(world, mover, center, room, size) {
            self.body.position = [x, y - f64::from(height) / 2.0, z];
            return true;
        } else if width > old_width && height > old_height {
            // Failing that, as high as it was, and no higher or lower.
            let room = [wider, 1.0e-6, wider];
            let size = [width, old_height, width].map(f64::from);
            if let Some([x, y, z]) = collider.free_position(world, mover, center, room, size) {
                self.body.position = [x, y - f64::from(old_height) / 2.0 + 1.0e-6, z];
                return true;
            }
        }
        false
    }

    #[must_use]
    pub fn eye_height(&self) -> f64 {
        self.dimensions()[2].into()
    }

    /// `getMaxHealth`, as its attributes make it.
    pub(crate) fn max_health(&self) -> f32 {
        let range = (self.species.max_health, 1.0, 1024.0);
        value_of(self.attributes(), "minecraft:max_health", range) as f32
    }

    /// `getAttributeValue` of one which `base` and what its file adds make.
    pub(crate) fn value(&self, name: &str, base: f64, [least, most]: [f64; 2]) -> f64 {
        value_of(self.attributes(), name, (base, least, most))
    }

    /// `KNOCKBACK_RESISTANCE` of its attributes.
    pub(crate) fn knockback_resistance(&self) -> f64 {
        let base = match self.species.kind {
            EntityType::HOGLIN | EntityType::ZOGLIN => f64::from(0.6_f32),
            _ => 0.0,
        };
        self.value("minecraft:knockback_resistance", base, [0.0, 1.0])
    }

    /// `ATTACK_DAMAGE` of its attributes.
    pub(crate) fn attack_damage(&self) -> f32 {
        let mut base = self.species.attack_damage;
        // `Hoglin.ageBoundaryReached`, `Zoglin.setBaby`.
        if matches!(self.species.kind, EntityType::HOGLIN | EntityType::ZOGLIN) && self.baby() {
            base = 0.5;
        }
        self.value("minecraft:attack_damage", base, [0.0, 2048.0]) as f32
    }

    pub(crate) fn piglin(&self) -> bool {
        self.species.kind == EntityType::PIGLIN
    }

    pub(crate) fn brute(&self) -> bool {
        self.species.kind == EntityType::PIGLIN_BRUTE
    }

    /// `AbstractPiglin`: either kind.
    pub(crate) fn piglin_kind(&self) -> bool {
        self.piglin() || self.brute()
    }

    pub(crate) fn holds_in_offhand(&self) -> bool {
        matches!(self.tag("equipment"), Some(Tag::Compound(worn)) if worn.get("offhand").is_some())
    }

    /// `isBarterCurrency` of its other hand: a gold ingot there is paid for.
    pub(crate) fn holds_currency(&self) -> bool {
        self.holds("offhand", Item::GOLD_INGOT)
    }

    /// Whether `item` is held or worn at `at`, going by the id alone, so that nothing is built.
    /// An id without a namespace is one of `minecraft`.
    pub(crate) fn holds(&self, at: &str, item: Item) -> bool {
        let Some(Tag::Compound(worn)) = self.tag("equipment") else {
            return false;
        };
        let Some(Tag::Compound(held)) = worn.get(at) else {
            return false;
        };
        let Some(Tag::String(id)) = held.get("id") else {
            return false;
        };
        fn path(name: &[u8]) -> &[u8] {
            let bare = name.strip_prefix(b"minecraft:");
            bare.or_else(|| name.strip_prefix(b":")).unwrap_or(name)
        }
        path(id.as_bytes()) == path(item.name().as_bytes())
    }

    /// The stack of its other hand.
    pub(crate) fn offhand(&self) -> Option<Stack> {
        let Some(Tag::Compound(worn)) = self.tag("equipment") else {
            return None;
        };
        match read_slot(worn.get("offhand")?) {
            Slot::Stack(stack) => Some(stack),
            _ => None,
        }
    }

    /// What is in its other hand, or nothing.
    pub(crate) fn set_offhand(&mut self, stack: Option<Compound>) {
        self.set_worn("offhand", stack);
    }

    /// Puts `stack` where it holds or wears at `at`, and nothing there if there is none.
    pub(crate) fn set_worn(&mut self, at: &str, stack: Option<Compound>) {
        let mut worn = Compound::new();
        if let Some(Tag::Compound(all)) = self.tag("equipment") {
            for (slot, item) in all.iter() {
                if slot.as_bytes() != at.as_bytes() {
                    worn.insert(slot.clone(), item.clone());
                }
            }
        }
        if let Some(stack) = stack {
            worn.insert(at, Tag::Compound(stack));
        }
        self.set_tag("equipment", Tag::Compound(worn));
    }

    /// What a young monster gains, which is not saved (`Zombie.SPEED_MODIFIER_BABY`).
    pub(crate) fn young_boost(&self) -> Option<(Identifier, usize, f64)> {
        // Every young monster with the flag but the zoglin is a `Zombie` or a piglin.
        let zoglin = self.species.kind == EntityType::ZOGLIN;
        let young = self.species.young_flag && !zoglin && self.baby();
        young
            .then(|| Identifier::parse("baby").ok())?
            .map(|id| (id, 1, if self.piglin() { 0.2 } else { 0.5 }))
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
            "minecraft:follow_range" => Some((self.species.follow_range, 0.0, 2048.0)),
            "minecraft:armor" => Some((self.species.armor, 0.0, 30.0)),
            // Animals alone (`Animal.createAnimalAttributes`).
            "minecraft:tempt_range" if self.species.ages() => Some((10.0, 0.0, 2048.0)),
            "minecraft:tempt_range" => None,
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
        // `SPEED_MODIFIER_DRINKING`, an amount added: it acts before any proportion, so
        // swiftness gives nothing back. A witch is never young.
        let drinking = self.drinks().then(|| Identifier::parse("drinking").ok());
        let extra = match drinking.flatten() {
            Some(id) => Some((id, 0, -witch::SLOWED)),
            None => self
                .anger_boost()
                .or_else(|| self.young_boost())
                .or_else(|| self.cold_speed()),
        };
        attribute_with(self.attributes(), "minecraft:movement_speed", range, extra)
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
        self.refit();
    }

    /// Set through this, whoever sets it: what players see of it follows.
    pub(crate) fn set_health(&mut self, health: f32) {
        let health = health.clamp(0.0, self.max_health());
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

    /// `setLastHurtByMob`.
    pub(crate) fn hurt_by_mob(&mut self, by: i32) {
        self.mob_memory = Some((by, PLAYER_MEMORY));
    }

    /// `getKillCredit` where no player has it: the creature which does.
    pub(crate) fn mob_credit(&self) -> Option<i32> {
        let (by, _) = self.mob_memory.filter(|_| !self.player_kill())?;
        Some(by)
    }

    /// Whether a death now is a player's doing.
    pub(crate) fn player_kill(&self) -> bool {
        self.player_memory > 0
    }

    /// The hit of `LivingEntity.hurtServer` on the health: whether it was a full one, `None` for
    /// what does nothing. `forced` is a hit which the cooldown does not soften (the tag
    /// `bypasses_cooldown`), `pierces` one which no armor softens, `weapon` what Breach takes
    /// from the armor (see [`after_armor`]). `share` what its
    /// magic resistance leaves of it. Absorption is not there.
    pub(crate) fn hurt(
        &mut self,
        damage: f32,
        forced: bool,
        pierces: bool,
        weapon: f32,
        share: f32,
    ) -> Option<bool> {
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
        let armor = self.value("minecraft:armor", self.species.armor, [0.0, 30.0]) as f32;
        let taken = if pierces || armor <= 0.0 {
            taken
        } else {
            let toughness = self.value("minecraft:armor_toughness", 0.0, [0.0, 20.0]) as f32;
            after_armor(taken, armor, toughness, weapon)
        };
        self.love = 0;
        self.set_health(self.health - taken * share);
        Some(full)
    }

    /// `Entity.push`: `[x, z]` added to its speed.
    pub(crate) fn pushed(&mut self, [x, z]: [f64; 2]) {
        let [vx, vy, vz] = self.velocity;
        self.body.push_to([vx + x, vy, vz + z]);
        self.needs_sync = true;
    }

    /// `LivingEntity.knockback`: thrown away from the direction `[x, z]`.
    pub(crate) fn knockback(
        &mut self,
        power: f64,
        [mut x, mut z]: [f64; 2],
        random: &mut LegacyRandom,
    ) {
        let resistance = self.knockback_resistance();
        let power = power * (1.0 - resistance);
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
        if self.check_despawn(players) || self.worn_out() {
            return;
        }
        let from = self.position;
        self.ticks = self.ticks.wrapping_add(1);
        self.hurt_time = self.hurt_time.saturating_sub(1);
        self.unhappy = self.unhappy.saturating_sub(1);
        self.cooldown = self.cooldown.saturating_sub(1);
        self.player_memory = self.player_memory.saturating_sub(1);
        let left = |(by, ticks): (i32, u32)| Some((by, ticks.checked_sub(1)?));
        self.mob_memory = self.mob_memory.and_then(left);
        self.fear = self.fear.saturating_sub(1);
        self.make_room(world, collider);
        if self.dead() {
            self.death_time = self.death_time.saturating_add(1);
            self.removed |= self.death_time >= DEATH_TICKS;
        }
        if self.creeper() && !self.dead() {
            self.tick_fuse();
        }
        if self.is_shulker() && !self.dead() {
            self.tick_shell(world, collider, min_y);
        }
        let [water, lava] = fluid_heights(world, &self.body);
        self.in_water = water > 0.0;
        self.under_water = self.in_water && self.eyes_in_water(world);
        if !self.dead() {
            self.breathe(world, collider, (water, lava));
            if !self.no_ai {
                self.tick_conversions(world);
                self.tick_zombification();
            }
        } else if water > 0.0 {
            self.set_fire(self.fire.min(0));
        } else if self.fire > 0 {
            // A body burns out, unharmed.
            self.set_fire(self.fire - 1);
        }
        self.burning = self.fire > 0;
        if !self.effects.is_empty() {
            self.tick_effects();
        }
        if !self.dead() {
            self.speak();
        }
        if !self.dead() {
            self.tick_steering();
        }
        if self.is_strider() && !self.dead() {
            self.warble();
            if !self.no_ai {
                self.feel_cold(world, lava);
            }
        }
        if self.no_ai {
            // It moves no further by itself: not even gravity.
            self.velocity = self.velocity.map(|v| v * f64::from(DRAG[1]));
        }
        // It flies as none other does, and nothing else moves it.
        if self.is_dragon() && !self.dead() {
            if !self.no_ai {
                self.fly_dragon();
            }
            return;
        }
        if self.is_wither() {
            self.wither_drag();
        }
        for speed in &mut self.body.velocity {
            if speed.abs() < STILL {
                *speed = 0.0;
            }
        }
        if self.species.kind == EntityType::WITCH && !self.dead() {
            self.sip(world, players);
        }
        if !self.no_ai && !self.dead() {
            let fluids = (water, lava);
            let kin = std::mem::take(&mut self.kin);
            let others = std::mem::take(&mut self.others);
            let seen = goals::Seen {
                world,
                players,
                others: &others,
                kin: &kin,
                fluids,
                min_y,
            };
            self.idle = self.idle.saturating_add(1);
            if self.is_blaze() {
                self.hover(&seen);
            }
            // While it is born it does nothing (`WitherDoNothingGoal`).
            if self.wither.birth == 0 {
                self.tick_goals(&seen, collider);
            }
            self.tick_hoglin(&seen, collider);
            if self.villager() {
                self.tick_brain(&seen, collider);
            }
            if self.piglin_kind() {
                self.tick_piglin(&seen, collider);
            }
            if self.is_breeze() {
                self.tick_breeze(&seen, collider);
            }
            if self.is_ghast() {
                self.push_on(&seen, collider);
            }
            self.watch_target(&seen);
            self.navigate(&seen);
            if self.is_wither() {
                self.wither_step(&seen);
            }
            // A strider walks on lava as on the ground (`canStandOnFluid`).
            let legs = (water, if self.is_strider() { 0.0 } else { lava });
            // One who sits looks about and fights, and goes nowhere by itself.
            if self.vehicle.is_none() {
                if self.cube_size().is_some() {
                    self.hop();
                } else {
                    self.steer(world, legs.0 > 0.0 || legs.1 > 0.0);
                }
                self.jump(fluids);
            }
            self.turn_head();
            // Kept, so that the next gathering finds its room.
            self.kin = kin;
            self.others = others;
        }
        if self.dead() {
            self.walk.forward = 0.0;
        }
        // Who sits goes nowhere by itself, and one a player steers is moved by their client.
        if self.vehicle.is_some() || self.steering.steered || self.is_shulker() {
            self.body.velocity = [0.0; 3];
            self.body.fall_distance = 0.0;
        } else if !self.no_ai {
            let held = |effect| self.effects.get(effect).is_some();
            // `aiStep`: neither lets a fall add up.
            if held(MobEffect::SLOW_FALLING) || held(MobEffect::LEVITATION) {
                self.body.fall_distance = 0.0;
            }
            let whole = if self.no_gravity { 0.0 } else { GRAVITY };
            let strides = self.is_strider();
            let covered = if self.is_ghast() {
                self.glide(world, collider, (water, lava))
            } else if water > 0.0 || lava > 0.0 && !strides {
                self.swim(
                    world,
                    collider,
                    self.effective_gravity(whole),
                    (water, lava),
                )
            } else if strides {
                let feet = self.position[1];
                self.walk(&strider::LavaFloor { world, feet }, collider, whole)
            } else {
                self.walk(world, collider, whole)
            };
            self.settle(world, from, covered, lava > 0.0);
            if strides && lava > 0.0 {
                self.body.fall_distance = 0.0;
                self.float_on_lava(world);
            }
            self.footfall(world, from);
            self.body.step_on(world, false);
        }
        self.flutter();
        // `Spider.tick`, once it has moved.
        if self.species.climbs() {
            self.climbing = self.horizontal_collision;
        }
        if !self.dead() {
            self.touch(world, from);
        }
        let moved = [0, 2].map(|a| (self.position[a] - from[a]).powi(2));
        self.turn_body(moved[0] + moved[1] > f64::from(2.500_000_3e-7_f32));
        if self.species.ages() {
            if self.age < 0 && !self.age_locked {
                self.set_age(self.age + 1);
            } else if self.age > 0 {
                self.set_age(self.age - 1);
            }
        }
        self.pass_love();
        if self.cube_size().is_some() {
            let seen = goals::Seen {
                world,
                players,
                others: &[],
                kin: &[],
                fluids: (water, lava),
                min_y,
            };
            self.squash(&seen);
        }
    }

    /// `isInWater`, or in powder snow: nothing catches fire from the sun there.
    pub(crate) fn drenched(&self, world: &impl BlockView) -> bool {
        let here = state_at(world, cell(self.position)).block();
        fluid_heights(world, &self.body)[0] > 0.0 || here == Block::POWDER_SNOW
    }

    #[cfg(test)]
    pub(crate) fn idle(&self) -> u32 {
        self.idle
    }

    /// `Silent`: its own sounds are not heard.
    pub(crate) fn silent(&self) -> bool {
        matches!(self.tag("Silent"), Some(Tag::Byte(silent)) if *silent != 0)
    }

    /// `noActionTime`, from outside the tick.
    pub(crate) fn tire(&mut self, ticks: u32) {
        self.idle = self.idle.saturating_add(ticks);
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
        let [mut side, mut forward] = [self.walk.side, self.walk.forward * 0.98];
        let length = f64::from(side).hypot(f64::from(forward));
        if length * length < 1.0e-7 {
            return;
        }
        if length > 1.0 {
            [side, forward] = [side, forward].map(|v| (f64::from(v) / length) as f32);
        }
        let [side, push] = [side, forward].map(|v| f64::from(v) * f64::from(by));
        let turn = self.yaw * (std::f32::consts::PI / 180.0);
        let [sin, cos] = [mth::sin(turn), mth::cos(turn)];
        self.body.velocity[0] += side * f64::from(cos) - push * f64::from(sin);
        self.body.velocity[2] += push * f64::from(cos) + side * f64::from(sin);
    }

    /// `getEffectiveGravity`: what pulls it at the velocity it has.
    fn effective_gravity(&self, whole: f64) -> f64 {
        let slowed = self.effects.get(MobEffect::SLOW_FALLING).is_some();
        match slowed && self.velocity[1] <= 0.0 {
            true => whole.min(SLOW_FALL),
            false => whole,
        }
    }

    /// `onClimbable`: a spider holds on to what it walked into, and to no ladder.
    pub(crate) fn on_climbable(&self, world: &impl BlockView) -> bool {
        if self.species.climbs() {
            return self.climbing;
        }
        climbable(state_at(world, cell(self.position)).block())
    }

    /// `travelInAir`; the height covered.
    fn walk(&mut self, world: &impl BlockView, collider: &mut Collider, whole: f64) -> f64 {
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
        if self.on_climbable(world) {
            let limit = f64::from(0.15_f32);
            let [x, y, z] = self.velocity;
            self.velocity = [
                x.clamp(-limit, limit),
                y.max(-limit),
                z.clamp(-limit, limit),
            ];
            self.body.fall_distance = 0.0;
        }
        let gravity = self.effective_gravity(whole);
        let covered = self.body.travel(world, collider, false, gravity);
        // Picked again: the move may have ended the fall, or turned it round.
        let gravity = self.effective_gravity(whole);
        let [x, mut y, z] = self.velocity;
        let pressed = self.horizontal_collision || self.species.climbs() && self.control.jumping;
        if pressed && self.on_climbable(world) {
            y = 0.2;
        }
        match self.effects.get(MobEffect::LEVITATION) {
            // It tends to a speed upwards instead of falling.
            Some(held) => y += (0.05 * (f64::from(held.amplifier) + 1.0) - y) * 0.2,
            None => y -= gravity,
        }
        let drag = |base: f32, friction: f32| f64::from(friction * (1.0 - (1.0 - base)));
        let level = drag(DRAG[0], friction);
        self.velocity = match self.leaping() {
            true => [x, y, z],
            false => [x * level, y * drag(DRAG[1], 1.0), z * level],
        };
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
        // `Drowned.travelInWater`: one which swims is hardly held back, and does not sink.
        if self.under_water && self.wants_to_swim() {
            self.step_forward(0.01);
            let covered = self.body.travel(world, collider, false, gravity);
            self.velocity = self.velocity.map(|v| v * 0.9);
            return covered;
        }
        self.step_forward(0.02);
        let covered = self.body.travel(world, collider, false, gravity);
        let [x, y, z] = self.velocity;
        if water > 0.0 {
            let drag = f64::from(WATER_DRAG);
            // `travelInWater`: a spider climbs out of it what it walks into.
            let climbs = self.species.climbs() && self.horizontal_collision && self.climbing;
            let y = if climbs { 0.2 } else { y };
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
