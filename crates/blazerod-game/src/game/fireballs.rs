//! Fireballs (`SmallFireball`, `LargeFireball`): those of a blaze and of a ghast, and the fire
//! charge which a dispenser shoots.

use std::sync::Arc;

use blazerod_data::synced::DAMAGE_TYPE;
use blazerod_data::{EntityType, Item, MobEffect, SoundEvent};
use blazerod_nbt::Compound;
use blazerod_protocol::play::entity::EntityValue;
use blazerod_text::Text;
use blazerod_worldgen::random::RandomSource;

use super::Game;
use super::commands::kill::mob_name;
use super::damage::{Placed, Through};
use super::equipment::for_others;
use super::explosion::{Interaction, Source};
use crate::arrow::along_look;
use crate::block::redstone::OTHER_ON_TARGET;
use crate::collision::BlockView;
use crate::effect::Instance;
use crate::fireball::Fireball;
use crate::inventory::{Stack, wire_stack};
use crate::mob::Mob;
use crate::thrown::Struck;

/// `Entity.DATA_SHARED_FLAGS_ID`, and its bit of one who burns.
const DATA_SHARED: u8 = 0;
const ON_FIRE: i8 = 1;
/// `Fireball.DATA_ITEM_STACK`.
const DATA_ITEM: u8 = 8;
/// `WitherSkull.DATA_DANGEROUS`.
const DATA_DANGEROUS: u8 = 8;
/// How far over the top of the world one goes before it is gone.
const CEILING: i32 = 30;
/// The spread of each part of the way of one which is dispensed.
const SPREAD: f64 = 0.114_850_000_000_000_01;
/// What a small one and a large one do to who they fly into.
const SMALL_DAMAGE: f32 = 5.0;
const LARGE_DAMAGE: f32 = 6.0;
/// What a large one sent back does to a ghast.
const SENT_BACK: f32 = 1000.0;
/// A skull of a wither, and one of nobody.
const SKULL_DAMAGE: f32 = 8.0;
const LONE_SKULL_DAMAGE: f32 = 5.0;
/// What its owner gets back for a kill.
const SKULL_HEAL: f32 = 5.0;
/// The ticks of the wither it leaves, by the id of the difficulty.
const WITHERED: [i32; 4] = [0, 0, 200, 800];
const SKULL_BLAST: f32 = 1.0;

/// What the clients are told of `ball`.
pub(super) fn data_of(ball: &Fireball) -> Vec<(u8, EntityValue<'static>)> {
    if ball.kind != EntityType::WITHER_SKULL {
        return data();
    }
    let blue = (DATA_DANGEROUS, EntityValue::Boolean(true));
    ball.dangerous.then_some(blue).into_iter().collect()
}

/// What the clients are told of a fireball: it burns as long as it flies.
pub(super) fn data() -> Vec<(u8, EntityValue<'static>)> {
    let charge = Stack::new(Item::FIRE_CHARGE, 1, Compound::new());
    let stack = for_others(&Arc::new(wire_stack(&charge)));
    vec![
        (DATA_SHARED, EntityValue::Byte(ON_FIRE)),
        (
            DATA_ITEM,
            EntityValue::ItemStack(Arc::unwrap_or_clone(stack)),
        ),
    ]
}

/// One which has met something, and what is needed to say what comes of it.
struct Due {
    id: i32,
    kind: EntityType,
    struck: Option<Struck>,
    position: [f64; 3],
    velocity: [f64; 3],
    owner: Option<u128>,
    power: i8,
    dangerous: bool,
}

impl Game {
    /// `SmallFireball` of the creature `owner_id` at `from`, towards `direction`, of which only
    /// the way counts.
    pub(super) fn shoot_small_fireball(
        &mut self,
        owner_id: i32,
        from: [f64; 3],
        direction: [f64; 3],
    ) {
        self.shoot_fireball(
            Some(owner_id),
            EntityType::SMALL_FIREBALL,
            from,
            direction,
            1,
        );
    }

    /// `LargeFireball` of the creature `owner_id`, whose explosion has `power`.
    pub(super) fn shoot_large_fireball(
        &mut self,
        owner_id: i32,
        from: [f64; 3],
        direction: [f64; 3],
        power: i32,
    ) {
        // Saved as a byte.
        let power = power as i8;
        self.shoot_fireball(Some(owner_id), EntityType::FIREBALL, from, direction, power);
    }

    /// A skull of the wither `owner_id` from `from` towards `direction`.
    pub(super) fn shoot_wither_skull(
        &mut self,
        owner_id: i32,
        from: [f64; 3],
        direction: [f64; 3],
        dangerous: bool,
    ) {
        let Some(owner) = self.mobs().get(owner_id).map(|mob| mob.uuid) else {
            return;
        };
        let uuid = self.random_uuid();
        self.last_entity_id += 1;
        let mut skull = Fireball::new(self.last_entity_id, uuid, EntityType::WITHER_SKULL, from);
        skull.launch(direction);
        skull.dangerous = dangerous;
        (skull.owner, skull.owner_id) = (Some(owner), owner_id);
        self.add_entity(skull);
    }

    fn shoot_fireball(
        &mut self,
        owner_id: Option<i32>,
        kind: EntityType,
        from: [f64; 3],
        direction: [f64; 3],
        power: i8,
    ) {
        let mob = owner_id.and_then(|id| self.mobs().get(id));
        let mob = mob.map(|mob| (mob.uuid, mob.yaw, mob.pitch));
        let player = owner_id.and_then(|id| self.players.get(&id));
        let player = player.map(|one| (one.uuid, one.player.yaw, one.player.pitch));
        let owner = mob.or(player);
        let uuid = self.random_uuid();
        self.last_entity_id += 1;
        let mut ball = Fireball::new(self.last_entity_id, uuid, kind, from);
        ball.launch(direction);
        ball.power = power;
        if let Some((uuid, yaw, pitch)) = owner {
            (ball.owner, ball.owner_id) = (Some(uuid), owner_id.unwrap_or(0));
            (ball.yaw, ball.pitch) = (yaw, pitch);
        }
        self.add_entity(ball);
    }

    /// The fire charge which a dispenser or an ominous item spawner lets go at `at` towards
    /// `step` (`FireChargeItem.asProjectile`): a small fireball of nobody.
    pub(super) fn let_go_fire_charge(&mut self, at: [f64; 3], step: [f64; 3]) {
        let random = &mut self.entities.random;
        let way = step.map(|way| random.triangle(way, SPREAD));
        self.shoot_fireball(None, EntityType::SMALL_FIREBALL, at, way, 1);
    }

    /// The sound of a fire charge which a dispenser shoots, at `at`.
    pub(super) fn fire_charge_sound(&mut self, at: [f64; 3], source: i32) {
        // A trapezoid between 0.8 and 1.2 with no flat top: a triangle.
        let random = &mut self.entities.random;
        let pitch = 0.8 + (random.next_float() + random.next_float()) * 0.2;
        let sound = i32::from(SoundEvent::ENTITY_BLAZE_SHOOT.id());
        self.play_sound(None, at, sound, source, 2.0, pitch);
    }

    /// Does what comes of the fireballs which met something in this tick, or left the world by
    /// its top.
    pub(super) fn strike_with_fireballs(&mut self) {
        if self.entities.store.of::<Fireball>().is_empty() {
            return;
        }
        let mut due = Vec::new();
        for ball in self.entities.store.of::<Fireball>().iter() {
            let cell = ball.position.map(|c| c.floor() as i32);
            let heights = self.chunks.heights(cell);
            let gone = heights.is_some_and(|h| cell[1] > h.end() + CEILING);
            if ball.struck.is_some() || gone {
                due.push(Due {
                    id: ball.id,
                    kind: ball.kind,
                    struck: ball.struck,
                    position: ball.position,
                    velocity: ball.velocity,
                    owner: ball.owner,
                    power: ball.power,
                    dangerous: ball.dangerous,
                });
            }
        }
        for ball in due {
            // Sent back by a breeze, it goes on whole (`hitTargetOrDeflectSelf`).
            if let Some(Struck::Entity(target)) = ball.struck
                && self.deflects(target)
            {
                let random = &mut self.entities.random;
                if let Some(one) = self.entities.store.get_mut::<Fireball>(ball.id) {
                    one.turn_back(random);
                }
                continue;
            }
            self.strike_with_fireball(&ball);
        }
    }

    fn strike_with_fireball(&mut self, ball: &Due) {
        let player = ball.owner.and_then(|owner| {
            let mut players = self.players.iter();
            players
                .find(|(_, one)| one.uuid == owner)
                .map(|(&id, _)| id)
        });
        let mob = ball.owner.and_then(|owner| {
            let mut mobs = self.mobs().iter();
            mobs.find(|mob| mob.uuid == owner).map(|mob| mob.id)
        });
        let small = ball.kind == EntityType::SMALL_FIREBALL;
        let skull = ball.kind == EntityType::WITHER_SKULL;
        match ball.struck {
            Some(Struck::Entity(target)) if skull => self.hit_by_skull(ball, target, mob),
            Some(Struck::Entity(target)) => {
                self.hit_by_fireball(ball, target, player, mob);
            }
            Some(Struck::Block(cell, face)) => {
                // What a burning projectile lights, then what any rings or turns.
                // A skull does not burn.
                if !skull {
                    self.light_by_projectile(cell, ball.owner);
                }
                self.chunks
                    .hit_target(cell, ball.position, face, OTHER_ON_TARGET);
                self.chunks.projectile_hit_bell(cell, ball.position, face);
                self.chunks.projectile_hit_leaf(cell);
                // Both fireballs are among the `impact_projectiles`.
                self.shatter_pot(cell, ball.owner);
                // A creature sets nothing alight where creatures may change no block.
                if small && (mob.is_none() || self.game_rules.values.mob_griefing) {
                    let at = face.from(cell);
                    let [x, y, z] = at;
                    if self.chunks.block_state(x, y, z).is_some_and(|s| s.air()) {
                        self.set_fire(at);
                    }
                }
            }
            None => {}
        }
        self.remove_entities(&[ball.id]);
        if skull {
            self.burst_skull(ball, mob);
        } else if !small {
            let grief = self.game_rules.values.mob_griefing;
            let name = Text::translatable("entity.minecraft.fireball");
            let source = Source {
                direct: Some((ball.id, name)),
                owner: player,
                creature: mob.is_some(),
                fire: grief,
                ..Source::default()
            };
            let power = f32::from(ball.power).max(0.0);
            self.explode_from(ball.position, power, Interaction::Mob, &source);
        }
    }

    /// A blow or a projectile of `owner` on the fireball `target`: a large one is sent the way
    /// they look (`REDIRECTABLE_PROJECTILE`). Whether `target` is such a one.
    pub(super) fn redirect_fireball(&mut self, target: i32, owner: Option<u128>) -> bool {
        let large = |ball: &Fireball| ball.kind == EntityType::FIREBALL;
        if !self
            .entities
            .store
            .get::<Fireball>(target)
            .is_some_and(large)
        {
            return false;
        }
        let player = owner.and_then(|owner| {
            let mut players = self.players.iter();
            players
                .find(|(_, one)| one.uuid == owner)
                .map(|(&id, one)| {
                    let look = along_look([one.player.yaw, one.player.pitch]);
                    (id, owner, look)
                })
        });
        let by = player.or_else(|| {
            let mob = self.mobs().iter().find(|mob| Some(mob.uuid) == owner)?;
            Some((mob.id, mob.uuid, along_look([mob.yaw, mob.pitch])))
        });
        if let Some(ball) = self.entities.store.get_mut::<Fireball>(target) {
            ball.redirect(by);
        }
        true
    }

    /// `WitherSkull.onHitEntity`: it hurts and withers, and heals its owner for a kill.
    fn hit_by_skull(&mut self, ball: &Due, target: i32, owner: Option<i32>) {
        let (kind, damage) = match owner {
            Some(_) => ("minecraft:wither_skull", SKULL_DAMAGE),
            None => ("minecraft:magic", LONE_SKULL_DAMAGE),
        };
        let Some(kind) = DAMAGE_TYPE.registry.id(kind) else {
            return;
        };
        let cause = owner.and_then(|id| Some((id, mob_name(self.mobs().get(id)?))));
        let placed = Placed {
            creature: cause.is_some(),
            cause,
            ..Placed::default()
        };
        let hurt = if self.players.contains_key(&target) {
            let through = Through {
                id: ball.id,
                position: ball.position,
                velocity: ball.velocity,
                name: Text::translatable("entity.minecraft.wither_skull"),
                knocks: false,
                pierces: false,
            };
            self.damaged_from(target, kind, damage, None, Some(through), placed)
        } else {
            let direct = Some((ball.id, ball.velocity));
            self.hurt_mob_from(target, kind, damage, None, direct, &placed)
        };
        if !hurt {
            return;
        }
        let player = self.players.get(&target).map(|one| one.player.health);
        if let Some(one) = self.players.get(&target)
            && one.player.health <= 0.0
            && owner.is_some()
        {
            let at = one.player.position;
            self.leave_rose(at);
        }
        let health = player.or_else(|| self.mobs().get(target).map(|mob| mob.health));
        if health.is_some_and(|health| health <= 0.0) {
            if let Some(owner) = owner.and_then(|id| self.entities.store.get_mut::<Mob>(id)) {
                owner.heal(SKULL_HEAL);
            }
            return;
        }
        let ticks = WITHERED[usize::from(self.rules.difficulty as u8).min(3)];
        if ticks > 0 {
            self.add_effect(target, MobEffect::WITHER, Instance::new(ticks, 1));
        }
    }

    /// `WitherSkull.explode`.
    fn burst_skull(&mut self, ball: &Due, owner: Option<i32>) {
        let by = owner.and_then(|id| Some((id, mob_name(self.mobs().get(id)?))));
        let name = Text::translatable("entity.minecraft.wither_skull");
        let source = Source {
            direct: Some((ball.id, name)),
            creature: by.is_some(),
            by,
            softens: ball.dangerous,
            ..Source::default()
        };
        self.explode_from(ball.position, SKULL_BLAST, Interaction::Mob, &source);
    }

    /// `onHitEntity`: the small one sets alight and hurts, and takes the fire back if it does
    /// not; the large one hurts.
    fn hit_by_fireball(&mut self, ball: &Due, target: i32, player: Option<i32>, mob: Option<i32>) {
        let small = ball.kind == EntityType::SMALL_FIREBALL;
        let kind = if ball.owner.is_some() {
            "minecraft:fireball"
        } else {
            "minecraft:unattributed_fireball"
        };
        let Some(kind) = DAMAGE_TYPE.registry.id(kind) else {
            return;
        };
        let name = Text::translatable(ball.kind.name().replace("minecraft:", "entity.minecraft."));
        let cause = mob.and_then(|mob| {
            let found = self.mobs().get(mob)?;
            Some((found.id, mob_name(found)))
        });
        let before = small.then(|| self.set_ablaze(target)).flatten();
        // `Ghast.hurtServer`: its own kind of fireball, sent back by a player, ends it.
        let sent_back =
            !small && player.is_some() && self.mobs().get(target).is_some_and(Mob::is_ghast);
        let damage = match (small, sent_back) {
            (true, _) => SMALL_DAMAGE,
            (false, false) => LARGE_DAMAGE,
            (false, true) => SENT_BACK,
        };
        let hurt = if self.players.contains_key(&target) {
            let through = Through {
                id: ball.id,
                position: ball.position,
                velocity: ball.velocity,
                name,
                knocks: false,
                pierces: false,
            };
            let placed = Placed {
                creature: cause.is_some(),
                cause,
                ..Placed::default()
            };
            self.damaged_from(target, kind, damage, player, Some(through), placed)
        } else {
            let placed = Placed {
                cause,
                ..Placed::default()
            };
            let direct = Some((ball.id, ball.velocity));
            self.hurt_mob_from(target, kind, damage, player, direct, &placed)
        };
        if !hurt && let Some(fire) = before {
            self.restore_fire(target, fire);
        }
    }
}

#[cfg(test)]
mod tests;
