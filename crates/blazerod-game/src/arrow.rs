//! An arrow (`world/entity/projectile/arrow/AbstractArrow`): its flight, what stops it in a
//! block and what makes it fall again.
//!
//! Not handled: what it hits other than blocks, the push of flowing water, what blocks do when an
//! arrow strikes them.

use std::collections::BTreeMap;
use std::ops::{Deref, DerefMut};

use blazerod_data::{BlockState, EntityType, Fluid, Item, SoundEvent};
use blazerod_nbt::{Compound, Tag};
use blazerod_worldgen::mth;
use blazerod_worldgen::random::{LegacyRandom, RandomSource};

use crate::block::Direction;
use crate::body::{Body, cell, state_at};
use crate::collision::{BlockView, Bounds, Collider, parts};
use crate::game::potions::arrow_color;
use crate::inventory::Stack;
use crate::raycast::{clip_collider, clip_including_border, enter_box};
use crate::tool::enchantment;

/// `sized(0.5F, 0.5F)`.
const SIZE: f64 = 0.5;
const GRAVITY: f64 = 0.05;
const AIR_INERTIA: f32 = 0.99;
const WATER_INERTIA: f32 = 0.6;
/// `ThrownTrident`: what it does at any speed, how water slows it, how hard it turns off a body
/// (`ProjectileDeflection.REVERSE`), and the ticks in the ground after which it hurts no more.
const TRIDENT_DAMAGE: i32 = 8;
const TRIDENT_WATER_INERTIA: f32 = 0.99;
pub(crate) const TRIDENT_TURN: [f64; 3] = [0.02, 0.2, 0.02];
const HARMLESS_AFTER: i32 = 4;
/// Ticks in a block before it is gone.
pub const LIFETIME: i32 = 1200;
/// `shakeTime` of an arrow which has just struck.
const SHAKE: i32 = 7;
/// What it starts with (`ARROW_BASE_DAMAGE`).
pub const BASE_DAMAGE: f64 = 2.0;
/// No shot goes this fast; a ray stays short whatever its owner was doing.
pub(crate) const FASTEST: f64 = 100.0;

/// Who each arrow can meet in a tick: the players, and the creatures around its flight.
#[derive(Debug, Default)]
pub struct Targets {
    pub players: Vec<Target>,
    /// The players and those creatures, for the arrows which have any around.
    pub near: BTreeMap<i32, Vec<Target>>,
    /// The creatures the index was asked about: the cost of the search.
    pub looked: usize,
    /// The entities walked to find those in flight.
    pub walked: usize,
}

impl Targets {
    #[must_use]
    pub fn of(&self, arrow: i32) -> &[Target] {
        self.near.get(&arrow).unwrap_or(&self.players)
    }
}

/// What an arrow may strike besides blocks: a living thing and its box.
#[derive(Debug, Clone, Copy)]
pub struct Target {
    pub id: i32,
    pub uuid: u128,
    pub position: [f64; 3],
    pub bounds: Bounds,
    /// What an arrow can hit: not a spectator nor the dead.
    pub hittable: bool,
    pub player: bool,
    /// A player no other player can harm: the `pvp` rule (`canHarmPlayer`).
    pub spared: bool,
}

/// Who may take it from the ground (`AbstractArrow.Pickup`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Pickup {
    #[default]
    Disallowed,
    Allowed,
    CreativeOnly,
}

#[derive(Debug, Clone)]
pub struct Arrow {
    pub id: i32,
    pub uuid: u128,
    /// `arrow`, `spectral_arrow` or `trident`.
    pub kind: EntityType,
    pub body: Body,
    pub yaw: f32,
    pub pitch: f32,
    pub life: i32,
    /// Ticks it has stuck since it was read or last fell (`inGroundTime`).
    pub(crate) ground_time: i32,
    /// How long a spectral arrow makes glow (`Duration`).
    pub(crate) glow: i32,
    /// A trident which has had its one hit (`DealtDamage`).
    pub(crate) dealt: bool,
    /// Loyalty is flying it back, through everything (`noPhysics`).
    pub(crate) returning: bool,
    /// Of the potion of its item, read once; -1 without one.
    pub(crate) color: i32,
    /// `shake`: it cannot be picked up while it lasts.
    pub shake: i32,
    pub in_ground: bool,
    /// `lastState`: the block it struck.
    pub(crate) struck: Option<BlockState>,
    /// The block it has just struck: its cell, where and by which face, for the game to tell.
    pub(crate) hit: Option<([i32; 3], [f64; 3], Direction)>,
    pub pickup: Pickup,
    pub base_damage: f64,
    pub critical: bool,
    /// What it gives back to who picks it up.
    pub stack: Stack,
    /// The bow or crossbow it was shot from.
    pub weapon: Option<Stack>,
    /// The ticks it burns for (`Fire`).
    pub(crate) fire: i32,
    /// Shot by a crossbow: it lands with that sound (`SoundEvent`).
    pub crossbow: bool,
    pub owner: Option<u128>,
    /// The entity ID of the owner, for the spawn packet; 0 if unknown.
    pub(crate) owner_id: i32,
    /// `LeftOwner`: it has been clear of its shooter, whom it may now strike.
    pub(crate) left_owner: bool,
    /// Those met in this tick, the nearest first, and where, for the game to hurt before the
    /// arrow goes on.
    pub(crate) met: Vec<(i32, [f64; 3])>,
    /// The level of Piercing (`PierceLevel`): it goes on through one body more than that, and
    /// stops unfelt at the one after.
    pub(crate) pierce: u8,
    /// Those it has gone through, which it does not meet again.
    pub(crate) pierced: Vec<i32>,
    /// Ticks lived (`tickCount`).
    pub(crate) ticks: u32,
    pub(crate) in_water: bool,
    /// The pitch of the sound of the strike, until it is played.
    pub(crate) thud: Option<(f32, SoundEvent)>,
    /// To be announced without waiting for the interval (`needsSync`).
    pub(crate) needs_sync: bool,
    /// Its data have changed since the trackers last read them.
    pub(crate) dirty: bool,
    pub(crate) removed: bool,
    /// The saved entity it was read from: what we do not know of is written back.
    saved: Option<Box<Compound>>,
}

impl Deref for Arrow {
    type Target = Body;

    fn deref(&self) -> &Body {
        &self.body
    }
}

impl DerefMut for Arrow {
    fn deref_mut(&mut self) -> &mut Body {
        &mut self.body
    }
}

/// The fire of Flame: 100 seconds.
const FLAME: i32 = 2000;
/// `SpectralArrow.DEFAULT_DURATION`.
pub(crate) const GLOW: i32 = 200;

/// The type of the entity which the item `item` shoots.
pub(crate) fn kind_of(item: Item) -> EntityType {
    match item {
        Item::SPECTRAL_ARROW => EntityType::SPECTRAL_ARROW,
        Item::TRIDENT => EntityType::TRIDENT,
        _ => EntityType::ARROW,
    }
}

/// `BowItem.getPowerForTime`: how hard a bow drawn for `ticks` shoots, up to 1.
pub(crate) fn power(ticks: i32) -> f32 {
    let drawn = ticks as f32 / 20.0;
    ((drawn * drawn + drawn * 2.0) / 3.0).min(1.0)
}

/// `Mth.atan2` of a velocity, in degrees: its yaw and its pitch.
pub(crate) fn facing([x, y, z]: [f64; 3]) -> [f32; 2] {
    let degrees = |y, x| (mth::atan2(y, x) * 180.0 / f64::from(std::f32::consts::PI)) as f32;
    [degrees(x, z), degrees(y, (x * x + z * z).sqrt())]
}

/// `ProjectileUtil.computeMargin`: how much wider a target is for a projectile of this age.
pub(crate) fn margin_of(ticks: u32) -> f64 {
    let age = i32::try_from(ticks).unwrap_or(i32::MAX);
    f64::from((age.saturating_sub(2) as f32 / 20.0).clamp(0.0, 0.3))
}

/// The way a shooter looking at `yaw` and `pitch` shoots.
pub(crate) fn along_look([yaw, pitch]: [f32; 2]) -> [f64; 3] {
    let radians = |degrees: f32| degrees * (std::f32::consts::PI / 180.0);
    let (yaw, pitch) = (radians(yaw), radians(pitch));
    [
        -mth::sin(yaw) * mth::cos(pitch),
        -mth::sin(pitch),
        mth::cos(yaw) * mth::cos(pitch),
    ]
    .map(f64::from)
}

/// `Projectile.shoot`: the velocity of a shot along `aim` at `speed`, spread by `uncertainty`.
pub(crate) fn spread(
    aim: [f64; 3],
    speed: f32,
    uncertainty: f32,
    random: &mut LegacyRandom,
) -> [f64; 3] {
    let length = aim.iter().map(|c| c * c).sum::<f64>().sqrt();
    let spread = 0.017_227_5 * f64::from(uncertainty);
    aim.map(|c| {
        let towards = if length < 1.0e-5 { 0.0 } else { c / length };
        let off = spread * (random.next_double() - random.next_double());
        (towards + off) * f64::from(speed)
    })
}

/// `checkLeftOwner`: nothing of its shooter is near the way a projectile goes.
pub(crate) fn clear_of_owner(
    owner: Option<u128>,
    mut reach: Bounds,
    velocity: [f64; 3],
    targets: &[Target],
) -> bool {
    for a in 0..3 {
        reach.min[a] += velocity[a].min(0.0) - 1.0;
        reach.max[a] += velocity[a].max(0.0) + 1.0;
    }
    !targets.iter().any(|target| {
        Some(target.uuid) == owner
            && (0..3)
                .all(|a| reach.min[a] < target.bounds.max[a] && reach.max[a] > target.bounds.min[a])
    })
}

/// `Projectile.lerpRotation`: a fifth of the short way from `old` to `new`.
pub(crate) fn lerp_rotation(mut old: f32, new: f32) -> f32 {
    // An angle out of an entity file may be any number of turns away.
    if old.abs() > 360.0 {
        old %= 360.0;
    }
    while new - old < -180.0 {
        old -= 360.0;
    }
    while new - old >= 180.0 {
        old += 360.0;
    }
    old + 0.2 * (new - old)
}

impl Arrow {
    /// An arrow at `position`, still.
    #[must_use]
    pub fn new(id: i32, uuid: u128, position: [f64; 3], stack: Stack) -> Self {
        Self {
            id,
            uuid,
            kind: kind_of(stack.kind.item),
            body: Body::new(SIZE, SIZE, position, [0.0; 3]),
            yaw: 0.0,
            pitch: 0.0,
            life: 0,
            ground_time: 0,
            glow: GLOW,
            dealt: false,
            returning: false,
            color: arrow_color(&stack),
            shake: 0,
            in_ground: false,
            struck: None,
            hit: None,
            pickup: Pickup::Disallowed,
            base_damage: BASE_DAMAGE,
            critical: false,
            stack,
            weapon: None,
            fire: 0,
            crossbow: false,
            owner: None,
            owner_id: 0,
            left_owner: false,
            met: Vec::new(),
            pierce: 0,
            pierced: Vec::new(),
            ticks: 0,
            in_water: false,
            thud: None,
            needs_sync: false,
            dirty: false,
            removed: false,
            saved: None,
        }
    }

    /// `isOnFire`: what it meets may catch from it.
    pub(crate) fn burning(&self) -> bool {
        self.fire > 0
    }

    /// What it sounds like when it lands.
    pub(crate) fn hit_sound(&self) -> SoundEvent {
        match self.crossbow {
            true => SoundEvent::ITEM_CROSSBOW_HIT,
            false => SoundEvent::ENTITY_ARROW_HIT,
        }
    }

    /// `Projectile.shoot`: along `aim` at `speed`, spread by `uncertainty`.
    pub(crate) fn shoot_along(
        &mut self,
        aim: [f64; 3],
        speed: f32,
        uncertainty: f32,
        random: &mut LegacyRandom,
    ) {
        let velocity = spread(aim, speed, uncertainty, random);
        [self.yaw, self.pitch] = facing(velocity);
        self.velocity = velocity.map(|v| v.clamp(-FASTEST, FASTEST));
        self.needs_sync = true;
        self.life = 0;
    }

    /// `Projectile.shootFromRotation`: towards where the shooter looks, at `speed`, spread by
    /// `uncertainty`, plus the movement of the shooter, the height of it only in the air.
    pub(crate) fn shoot(
        &mut self,
        [yaw, pitch]: [f32; 2],
        speed: f32,
        uncertainty: f32,
        (moved, on_ground): ([f64; 3], bool),
        random: &mut LegacyRandom,
    ) {
        let aim = along_look([yaw, pitch]);
        self.shoot_along(aim, speed, uncertainty, random);
        let inherited = [moved[0], if on_ground { 0.0 } else { moved[1] }, moved[2]];
        let velocity = self.velocity;
        self.velocity =
            std::array::from_fn(|a| (velocity[a] + inherited[a]).clamp(-FASTEST, FASTEST));
    }

    fn set_in_ground(&mut self, in_ground: bool) {
        if self.in_ground != in_ground {
            self.in_ground = in_ground;
            self.dirty = true;
        }
    }

    fn set_critical(&mut self, critical: bool) {
        if self.critical != critical {
            self.critical = critical;
            self.dirty = true;
        }
    }

    /// Whether the point it is at lies in a box of the block there.
    fn inside_block(&self, world: &impl BlockView) -> bool {
        let at @ [x, y, z] = cell(self.position);
        let state = state_at(world, at);
        let origin = [x, y, z].map(f64::from);
        let mut shaped = parts(world, at, state).into_iter().flatten();
        shaped.any(|(state, by)| {
            state.collision_shape().iter().any(|shape| {
                (0..3).all(|a| {
                    let from = origin[a] + by[a];
                    from + shape[a] <= self.position[a] && self.position[a] < from + shape[a + 3]
                })
            })
        })
    }

    /// One tick. `min_y` is the lowest height of the dimension.
    pub(crate) fn tick(
        &mut self,
        world: &impl BlockView,
        collider: &mut Collider,
        random: &mut LegacyRandom,
        min_y: i32,
        targets: &[Target],
    ) {
        let first = self.ticks == 0;
        if self.fire > 0 {
            self.fire = match self.in_water {
                true => 0,
                false => self.fire - 1,
            };
            self.dirty |= self.fire <= 0;
        }
        self.ticks = self.ticks.wrapping_add(1);
        self.dealt = self.spent();
        if self.returning {
            return self.fly_back(world, min_y);
        }
        let movement = self.velocity;
        let state = state_at(world, cell(self.position));
        if self.inside_block(world) {
            self.velocity = [0.0; 3];
            if !self.in_ground && !first && self.shake <= 0 {
                self.shake = SHAKE;
            }
            self.set_in_ground(true);
        }
        self.shake = (self.shake - 1).max(0);
        if self.in_ground {
            // `shouldFall`: nothing is left around it.
            let point = Bounds {
                min: self.position.map(|c| c - 0.06),
                max: self.position.map(|c| c + 0.06),
            };
            if self.struck != Some(state) && !collider.touches(world, self.mover(), point) {
                self.start_falling(random);
            } else {
                // `ThrownTrident.tickDespawn`: what is to come back does not age.
                let kept = self.pickup == Pickup::Allowed && self.loyalty() > 0;
                if !kept {
                    self.life += 1;
                    self.removed |= self.life >= LIFETIME;
                }
            }
            self.ground_time = self.ground_time.saturating_add(1);
            return;
        }
        self.ground_time = 0;
        let from = self.position;
        if self.in_water {
            let inertia = match self.kind == EntityType::TRIDENT {
                true => TRIDENT_WATER_INERTIA,
                false => WATER_INERTIA,
            };
            self.velocity = self.velocity.map(|v| v * f64::from(inertia));
        }
        let [yaw, pitch] = facing(movement);
        self.pitch = lerp_rotation(self.pitch, pitch);
        self.yaw = lerp_rotation(self.yaw, yaw);
        self.left_owner =
            self.left_owner || clear_of_owner(self.owner, self.bounds(), self.velocity, targets);
        let to = std::array::from_fn(|a| from[a] + movement[a]);
        let block = clip_including_border(world, from, to);
        let end = block.as_ref().map_or(to, |stop| stop.at);
        self.met = self.meets(world, targets, from, end);
        if let Some(&(_, at)) = self.met.first() {
            // One which pierces stays where it was until the game knows how far it gets.
            if self.pierce == 0 {
                self.position = at;
                self.met.truncate(1);
            }
            self.needs_sync = true;
            return;
        }
        self.go_on(world, movement, min_y, random);
    }

    /// The rest of a tick for one which nobody stops: to the end of `movement` or to the block
    /// in the way, then [`Arrow::coast`].
    pub(crate) fn go_on(
        &mut self,
        world: &impl BlockView,
        movement: [f64; 3],
        min_y: i32,
        random: &mut LegacyRandom,
    ) {
        let from = self.position;
        let to = std::array::from_fn(|a| from[a] + movement[a]);
        let block = clip_including_border(world, from, to);
        self.position = block.as_ref().map_or(to, |stop| stop.at);
        // `shouldBounceOnWorldBorder`: the border turns it back, a block holds it.
        match block {
            Some(stop) if stop.border => self.bounce_off(random),
            Some(stop) => {
                self.hit = Some((stop.cell, stop.at, stop.face));
                self.strike(state_at(world, stop.cell), random);
                self.needs_sync = true;
            }
            None => {}
        }
        self.coast(world, min_y);
    }

    /// A trident which has had its hit, or has lain long enough to have none left
    /// (`inGroundTime > 4`).
    pub(crate) fn spent(&self) -> bool {
        self.dealt || self.ground_time > HARMLESS_AFTER
    }

    /// A tick of one without physics: no block holds it, it meets nobody and nothing pulls it
    /// down.
    fn fly_back(&mut self, world: &impl BlockView, min_y: i32) {
        self.shake = (self.shake - 1).max(0);
        self.ground_time = 0;
        let movement = self.velocity;
        if self.in_water {
            let inertia = f64::from(TRIDENT_WATER_INERTIA);
            self.velocity = self.velocity.map(|v| v * inertia);
        }
        // It looks away from where it goes.
        let [_, pitch] = facing(movement);
        let [yaw, _] = facing(movement.map(|v| -v));
        self.pitch = lerp_rotation(self.pitch, pitch);
        self.yaw = lerp_rotation(self.yaw, yaw);
        self.position = std::array::from_fn(|a| self.position[a] + movement[a]);
        if !self.in_water {
            self.velocity = self.velocity.map(|v| v * f64::from(AIR_INERTIA));
        }
        self.in_water = wet(self.bounds(), world);
        self.removed |= self.position[1] < f64::from(min_y - 64);
    }

    /// The rest of a tick of flight: drag, gravity and the water it is now in.
    pub(crate) fn coast(&mut self, world: &impl BlockView, min_y: i32) {
        if !self.in_water {
            self.velocity = self.velocity.map(|v| v * f64::from(AIR_INERTIA));
        }
        if !self.in_ground {
            let [x, y, z] = self.velocity;
            // Adding a vector turns a -0.0 into 0.0.
            self.velocity = [x + 0.0, y - GRAVITY, z + 0.0];
        }
        self.in_water = wet(self.bounds(), world);
        self.removed |= self.position[1] < f64::from(min_y - 64);
    }

    /// `findHitEntities`: the nearest target on the way from `from` to `to`, and where. A box is
    /// widened by up to 0.3 as the arrow ages, but a near miss must still see the box.
    fn meets(
        &self,
        world: &impl BlockView,
        targets: &[Target],
        from: [f64; 3],
        to: [f64; 3],
    ) -> Vec<(i32, [f64; 3])> {
        if self.kind == EntityType::TRIDENT && self.dealt {
            return Vec::new();
        }
        let age = i32::try_from(self.ticks).unwrap_or(i32::MAX);
        let margin = f64::from(((age.saturating_sub(2)) as f32 / 20.0).clamp(0.0, 0.3));
        let along =
            |a: [f64; 3], b: [f64; 3], t: f64| std::array::from_fn(|i| a[i] + t * (b[i] - a[i]));
        let square = |p: [f64; 3]| (0..3).map(|i| (p[i] - from[i]).powi(2)).sum::<f64>();
        let shot_by_player = targets
            .iter()
            .any(|target| target.player && Some(target.uuid) == self.owner);
        let met = targets.iter().filter_map(|target| {
            let own = !self.left_owner && Some(target.uuid) == self.owner;
            // `canHitEntity`: the arrow flies through those it cannot harm.
            if own || !target.hittable || target.spared && shot_by_player {
                return None;
            }
            if self.pierced.contains(&target.id) {
                return None;
            }
            let Bounds { min, max } = target.bounds;
            if let Some(t) = enter_box(min, max, from, to) {
                return Some((target, along(from, to, t)));
            }
            if margin <= 0.0 {
                return None;
            }
            let wide = enter_box(min.map(|c| c - margin), max.map(|c| c + margin), from, to)?;
            let outside = along(from, to, wide);
            let middle = std::array::from_fn(|i| (min[i] + max[i]) / 2.0);
            let towards = match clip_collider(world, outside, middle) {
                Some((_, t)) => along(outside, middle, t),
                None => middle,
            };
            // The box itself says whether there is a hit; the arrow stays where it came near.
            enter_box(min, max, outside, towards)?;
            Some((target, outside))
        });
        let mut met: Vec<_> = met.collect();
        met.sort_by(|a, b| square(a.0.position).total_cmp(&square(b.0.position)));
        met.into_iter()
            .map(|(target, at)| (target.id, at))
            .collect()
    }

    /// `ProjectileDeflection.REVERSE` with the power of a hit which did not hurt.
    pub(crate) fn bounce_off(&mut self, random: &mut LegacyRandom) {
        self.turn_back([0.2; 3], random);
    }

    /// `ProjectileDeflection.REVERSE` with `power`.
    pub(crate) fn turn_back(&mut self, power: [f64; 3], random: &mut LegacyRandom) {
        let turned = 170.0 + random.next_float() * 20.0;
        self.velocity = std::array::from_fn(|a| self.velocity[a] * -0.5 * power[a]);
        self.yaw += turned;
        self.needs_sync = true;
    }

    /// `getLoyaltyFromItem`, of a trident.
    pub(crate) fn loyalty(&self) -> i8 {
        if self.kind != EntityType::TRIDENT {
            return 0;
        }
        let level = crate::tool::enchantment(Some(&self.stack), "minecraft:loyalty");
        level.clamp(0, i32::from(i8::MAX)) as i8
    }

    /// `onHitEntity`: what a hit at its speed does, drawn again for a critical arrow.
    pub(crate) fn damage(&self, base: f64, random: &mut LegacyRandom) -> i32 {
        if self.kind == EntityType::TRIDENT {
            return TRIDENT_DAMAGE;
        }
        let speed = self.velocity.iter().map(|v| v * v).sum::<f64>().sqrt() as f32;
        // `Mth.ceil` of the product, which no number escapes.
        let damage = (f64::from(speed) * base)
            .clamp(0.0, f64::from(i32::MAX))
            .ceil() as i32;
        match self.critical {
            true => damage.saturating_add(random.next_int_bounded(damage / 2 + 2)),
            false => damage,
        }
    }

    /// Shot from `weapon`: Flame sets it alight as it leaves (`enchantment/flame.json`).
    pub(crate) fn fired_from(&mut self, weapon: Stack) {
        if enchantment(Some(&weapon), "minecraft:flame") > 0 {
            self.fire = FLAME;
        }
        self.weapon = Some(weapon);
    }

    /// `onHitBlock`: it backs off a little along the way it came and stays there.
    fn strike(&mut self, state: BlockState, random: &mut LegacyRandom) {
        // A trident has a sound of its own the first time (`getDefaultHitGroundSoundEvent`).
        let first_of_trident = self.kind == EntityType::TRIDENT && self.struck.is_none();
        self.struck = Some(state);
        (self.pierce, self.pierced) = (0, Vec::new());
        for a in 0..3 {
            let v = self.velocity[a];
            let sign = if v == 0.0 { 0.0 } else { v.signum() };
            self.position[a] -= sign * f64::from(0.05_f32);
        }
        self.velocity = [0.0; 3];
        let pitch = 1.2 / (random.next_float() * 0.2 + 0.9);
        let sound = match first_of_trident {
            true => SoundEvent::ITEM_TRIDENT_HIT_GROUND,
            false => self.hit_sound(),
        };
        self.thud = Some((pitch, sound));
        // Once it has stuck, it sounds as any arrow does.
        self.crossbow = false;
        if let Some(saved) = &mut self.saved {
            let sound = Tag::String("minecraft:entity.arrow.hit".into());
            saved.insert("SoundEvent", sound);
        }
        self.set_in_ground(true);
        self.shake = SHAKE;
        self.set_critical(false);
    }

    /// `startFalling`.
    fn start_falling(&mut self, random: &mut LegacyRandom) {
        self.set_in_ground(false);
        self.velocity = self
            .velocity
            .map(|v| v * f64::from(random.next_float() * 0.2));
        self.life = 0;
    }
}

/// Whether its box, shrunk a little, reaches into water.
pub(crate) fn wet(bounds: Bounds, world: &impl BlockView) -> bool {
    let min = bounds.min.map(|c| c + 0.001);
    let max = bounds.max.map(|c| c - 0.001);
    let [low, high] = [min, max].map(cell);
    (low[0]..=high[0]).any(|x| {
        (low[1]..=high[1]).any(|y| {
            (low[2]..=high[2]).any(|z| {
                let water = |fluid| fluid == Fluid::WATER;
                let state = state_at(world, [x, y, z]);
                if !water(state.fluid()) {
                    return false;
                }
                let above = state_at(world, [x, y + 1, z]).fluid();
                let height = match water(above) {
                    true => 1.0,
                    false => f32::from(state.fluid_amount()) / 9.0,
                };
                f64::from(y) + f64::from(height) >= min[1]
            })
        })
    })
}

pub(crate) mod nbt;

#[cfg(test)]
mod tests;
