//! What surrounds a hit: the sweep of a sword (`Player.doSweepAttack`), the particles and the
//! flash of a critical hit.

use std::sync::LazyLock;

use blazerod_data::synced::TAGS;
use blazerod_data::{CustomStat, EntityType, Item, ParticleType, SoundEvent};
use blazerod_protocol::VarInt;
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::clientbound::LevelParticles;
use blazerod_protocol::play::entity::Animate;
use blazerod_protocol::play::particle::Particle;
use blazerod_world::save::GameType;

use super::enchanted::{DAMAGE, enchanted};
use crate::collision::Bounds;
use crate::game::Game;
use crate::inventory::Stack;
use crate::mirror::Update;
use crate::player::index_of;

/// How far a player sees a particle, from the middle of the block they are in.
const PARTICLES_SEEN: f64 = 32.0;
/// How far from the attacker the sweep reaches.
const SWEEP_REACH: f64 = 3.0;
/// How far around the box of the target the sweep looks, on each axis.
const SWEEP_AROUND: [f64; 3] = [1.0, 0.25, 1.0];

/// The items of the tag `minecraft:swords`.
static SWORDS: LazyLock<&[u16]> = LazyLock::new(|| {
    let items = TAGS.iter().find(|t| t.registry == "minecraft:item");
    let swords = items.and_then(|t| t.tags.iter().find(|tag| tag.0 == "minecraft:swords"));
    swords.map_or(&[], |tag| tag.1)
});

pub(super) fn is_sword(item: Item) -> bool {
    SWORDS.contains(&item.id())
}

impl Game {
    /// `doSweepAttack`: the players and creatures next to `target`, from an attack of `damage` at the charge
    /// `scale`, thrown `toward` where the attacker looks.
    pub(super) fn sweep(
        &mut self,
        id: i32,
        target: i32,
        weapon: Option<&Stack>,
        kind: u16,
        (damage, scale): (f32, f32),
        toward: [f64; 2],
    ) {
        let Some(playing) = self.players.get(&id) else {
            return;
        };
        let hit = match self.players.get(&target) {
            Some(them) => Some(them.hit_box()),
            None => self.mobs().get(target).map(|mob| mob.body.bounds()),
        };
        let Some(mut around) = hit else {
            return;
        };
        let at = playing.player.position;
        let ratio = const { index_of("minecraft:sweeping_damage_ratio") };
        let swept = 1.0 + playing.player.value(ratio) as f32 * damage;
        let height = f64::from(playing.size().height);
        for (axis, by) in SWEEP_AROUND.into_iter().enumerate() {
            around.min[axis] -= by;
            around.max[axis] += by;
        }
        self.attack_sound(id, SoundEvent::ENTITY_PLAYER_ATTACK_SWEEP);
        let touches = |bounds: Bounds| {
            (0..3).all(|a| bounds.min[a] < around.max[a] && bounds.max[a] > around.min[a])
        };
        let close = |position: [f64; 3]| {
            let far: f64 = (0..3).map(|a| (position[a] - at[a]).powi(2)).sum();
            far < SWEEP_REACH * SWEEP_REACH
        };
        let creatures: Vec<i32> = self
            .mobs()
            .iter()
            .filter(|mob| mob.id != target && close(mob.position) && touches(mob.body.bounds()))
            .map(|mob| mob.id)
            .collect();
        let near: Vec<i32> = self
            .players
            .iter()
            .filter(|&(&other, them)| {
                other != id
                    && other != target
                    && !them.death.buried
                    && them.player.game_mode != GameType::Spectator
                    && touches(them.hit_box())
                    && close(them.player.position)
            })
            .map(|(&other, _)| other)
            .collect();
        // Each is weighed by its own enchantment damage, then by the charge.
        for other in near.into_iter().chain(creatures) {
            let struck = self.kind_of(other);
            let damage = enchanted(weapon, DAMAGE, struck, EntityType::PLAYER, swept) * scale;
            if self.players.contains_key(&other) {
                if !self.damaged(other, kind, damage, Some(id)) {
                    continue;
                }
                self.knockback(other, super::HURT_KNOCKBACK, toward);
            } else {
                if !self.hurt_mob(other, kind, damage, Some(id)) {
                    continue;
                }
                self.throw_mob(other, super::HURT_KNOCKBACK, toward);
            }
            self.after_blow(other, weapon);
        }
        // The arc of the blade, where the attacker looks.
        let [dx, dz] = toward.map(|c| -c);
        let middle = [at[0] + dx, at[1] + height * 0.5, at[2] + dz];
        let spread = [dx as f32, 0.0, dz as f32];
        self.send_particles(ParticleType::SWEEP_ATTACK, middle, spread, 0.0, 0);
    }

    /// The hearts which fly off `target`, whose health was `before` the hit
    /// (`damageStatsAndHearts`).
    pub(super) fn damage_dealt(&mut self, id: i32, target: i32, before: f32) {
        let found = match self.players.get(&target) {
            Some(them) => {
                let height = f64::from(them.size().height);
                Some((them.player.health, them.player.position, height))
            }
            None => self.mobs().get(target).map(|mob| {
                let bounds = mob.body.bounds();
                (mob.health, mob.position, bounds.max[1] - bounds.min[1])
            }),
        };
        let Some((health, [x, y, z], height)) = found else {
            return;
        };
        let lost = before - health;
        if let Some(playing) = self.players.get_mut(&id) {
            playing.count_damage(CustomStat::DAMAGE_DEALT, lost);
        }
        if lost <= 2.0 {
            return;
        }
        let middle = [x, y + height * 0.5, z];
        let count = (f64::from(lost) * 0.5) as i32;
        let kind = ParticleType::DAMAGE_INDICATOR;
        self.send_particles(kind, middle, [0.1, 0.0, 0.1], 0.2, count);
    }

    /// `ServerLevel.sendParticles`: to those close enough to see them.
    pub(in crate::game) fn send_particles(
        &mut self,
        kind: ParticleType,
        at: [f64; 3],
        spread: [f32; 3],
        speed: f32,
        count: i32,
    ) {
        self.send_particles_drawn(kind, at, spread, speed, count, 0);
    }

    /// [`Self::send_particles`] with the way the client draws their places
    /// (`RandomizationType`).
    pub(in crate::game) fn send_particles_drawn(
        &mut self,
        kind: ParticleType,
        at: [f64; 3],
        [x_dist, y_dist, z_dist]: [f32; 3],
        speed: f32,
        count: i32,
        randomization: i32,
    ) {
        let packet = Clientbound::LevelParticles(LevelParticles {
            particle: Particle::simple(kind.id().into()),
            override_limiter: false,
            always_show: false,
            x: at[0],
            y: at[1],
            z: at[2],
            x_dist,
            y_dist,
            z_dist,
            x_speed: speed,
            y_speed: speed,
            z_speed: speed,
            count: VarInt(count),
            randomization: VarInt(randomization),
        });
        for playing in self.players.values_mut() {
            let from = playing.player.position;
            let squared: f64 = (0..3)
                .map(|a| (from[a].floor() + 0.5 - at[a]).powi(2))
                .sum();
            if squared < PARTICLES_SEEN * PARTICLES_SEEN {
                playing.send(&packet);
            }
        }
    }

    /// The flash of a hit on `target`, for who sees the attacker `id` and the attacker
    /// themselves (`ServerPlayer.crit`).
    pub(super) fn animate(&mut self, id: i32, target: i32, action: u8) {
        let flash = Update {
            to_self: true,
            packet: Clientbound::Animate(Animate {
                entity_id: VarInt(target),
                action,
            }),
        };
        self.deliver(id, &[flash]);
    }
}
