//! What an explosion does to the entities around it (`ServerExplosion.hurtEntities`).

use blazerod_data::synced::DAMAGE_TYPE;
use blazerod_nbt::Tag;
use blazerod_protocol::VarInt;
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::entity::AddEntityMotion;
use blazerod_text::Text;
use blazerod_world::save::GameType;

use super::Source;
use crate::collision::{BlockView, Bounds};
use crate::entities::Entity;
use crate::entities::flying::{Flying, by_flight};
use crate::game::Game;
use crate::game::damage::{Placed, Through};
use crate::game::movement::View;
use crate::game::wear::resists;
use crate::inventory::{Slot, Stack, read_slot};
use crate::mirror::lp;
use crate::mob::dragon::PARTS;
use crate::player::index_of;
use crate::raycast::clip_colliders;

const RESISTANCE: &str = "minecraft:explosion_knockback_resistance";

/// Where an entity stands to one explosion.
#[derive(Clone, Copy)]
struct Reach {
    /// The distance of its feet, in diameters: 1 at most.
    distance: f64,
    /// The share of it which the middle sees.
    exposure: f32,
    /// From the middle to its eyes, of length 1.
    direction: [f64; 3],
}

impl Reach {
    /// `getEntityDamageAmount`.
    fn damage(self, power: f32) -> f32 {
        let double = f64::from(power * 2.0);
        let close = (1.0 - self.distance) * f64::from(self.exposure);
        ((close * close + close) / 2.0 * 7.0 * double + 1.0) as f32
    }

    /// The push on an entity which keeps `resistance` of it to itself.
    fn push(self, resistance: f64) -> [f64; 3] {
        let by = (1.0 - self.distance) * f64::from(self.exposure) * (1.0 - resistance);
        self.direction.map(|way| way * by)
    }
}

impl Game {
    /// Hurts and throws what is around `center`; `destroys` is whether the blocks go.
    pub(in crate::game) fn hurt_entities(
        &mut self,
        center: [f64; 3],
        power: f32,
        destroys: bool,
        source: &Source,
    ) {
        if power < 1.0e-5 {
            return;
        }
        let double = f64::from(power * 2.0);
        // `shouldAffectBlocklikeEntities`: else items and what hangs are left alone, as by a wind
        // charge.
        let items = !source.wind && (destroys || self.game_rules.values.mob_griefing);
        let [low, high] = [-double - 1.0, double + 1.0]
            .map(|by| [center[0], center[2]].map(|at| ((at + by).floor() as i32) >> 4));
        let itself = source.direct.as_ref().map(|direct| direct.0);
        let mut near = Vec::new();
        let store = &self.entities.store;
        for x in low[0]..=high[0] {
            for z in low[1]..=high[1] {
                for at in store.in_chunk([x, z]) {
                    let entity = &store.entry(at).entity;
                    let left_alone = entity.removed()
                        || Some(entity.id()) == itself
                        || !items
                            && matches!(
                                entity,
                                Entity::Item(_) | Entity::Frame(_) | Entity::ArmorStand(_)
                            )
                        || matches!(entity, Entity::ArmorStand(stand) if stand.invisible || stand.marker);
                    if !left_alone {
                        near.push(entity.id());
                    }
                }
            }
        }
        for &id in &near {
            self.hurt_entity(id, center, power, source);
        }
        self.hurt_dragon_parts(center, power, source);
        let store = &self.entities.store;
        near.retain(|&id| {
            let at = store.index(id);
            at.is_some_and(|at| store.entry(at).entity.removed())
        });
        // Those destroyed go at once.
        self.remove_entities(&near);
        let mut players: Vec<i32> = self.players.keys().copied().collect();
        players.sort_unstable();
        for id in players {
            self.hurt_player(id, center, power, source);
        }
    }

    /// The parts of a dragon are in a blast each for itself (`Level.getEntities`), so that one
    /// at its head or neck counts whole.
    fn hurt_dragon_parts(&mut self, center: [f64; 3], power: f32, source: &Source) {
        if source.wind {
            return;
        }
        let itself = source.direct.as_ref().map(|direct| direct.0);
        let dragons = self.mobs().iter();
        let dragons = dragons.filter(|mob| mob.is_dragon() && Some(mob.id) != itself);
        let parts: Vec<(i32, [f64; 3], Bounds)> = dragons
            .flat_map(|mob| {
                let part = |part: usize| {
                    let id = mob.id + 1 + part as i32;
                    (id, mob.dragon.parts[part], mob.part_bounds(part))
                };
                (0..PARTS.len()).map(part)
            })
            .collect();
        for (id, position, bounds) in parts {
            // The eyes of an entity which says nothing of them.
            let eyes = (bounds.max[1] - bounds.min[1]) * f64::from(0.85_f32);
            let Some(reach) = self.reach_of(center, power, position, eyes, &bounds) else {
                continue;
            };
            let damage = reach.damage(power);
            let (kind, through, placed) = blame(center, source);
            let direct = through.map(|through| (through.id, through.velocity));
            if let Some(kind) = kind {
                self.hurt_mob_from(id, kind, damage, source.owner, direct, &placed);
            }
        }
    }

    /// None when `position` is too far.
    fn reach_of(
        &self,
        center: [f64; 3],
        power: f32,
        position: [f64; 3],
        eyes: f64,
        bounds: &Bounds,
    ) -> Option<Reach> {
        let apart: f64 = (0..3).map(|a| (position[a] - center[a]).powi(2)).sum();
        let distance = apart.sqrt() / f64::from(power * 2.0);
        if distance > 1.0 {
            return None;
        }
        let eye = [position[0], position[1] + eyes, position[2]];
        let way: [f64; 3] = std::array::from_fn(|a| eye[a] - center[a]);
        let length = way.iter().map(|by| by * by).sum::<f64>().sqrt();
        let direction = if length < f64::from(1.0e-5_f32) {
            [0.0; 3]
        } else {
            way.map(|by| by / length)
        };
        Some(Reach {
            distance,
            exposure: exposure(&View::new(&self.chunks), center, bounds),
            direction,
        })
    }

    fn hurt_entity(&mut self, id: i32, center: [f64; 3], power: f32, source: &Source) {
        let store = &self.entities.store;
        let Some(at) = store.index(id) else {
            return;
        };
        let entity = &store.entry(at).entity;
        // `VehicleEntity.ignoreExplosion`, `BlockAttachedEntity.hurtServer`.
        let spares = source.creature && !self.game_rules.values.mob_griefing;
        if matches!(
            entity,
            Entity::Boat(_) | Entity::Minecart(_) | Entity::Frame(_)
        ) && spares
        {
            return;
        }
        let body = entity.body();
        // A TNT is taken by its feet.
        let eyes = match entity {
            Entity::Tnt(_) => 0.0,
            _ => entity.eyes(),
        };
        let Some(reach) = self.reach_of(center, power, body.position, eyes, &body.bounds()) else {
            return;
        };
        if matches!(entity, Entity::ArmorStand(_)) {
            if !spares {
                self.armor_stand_in_blast(id, source.owner);
            }
            return;
        }
        if matches!(entity, Entity::Frame(_)) {
            return self.frame_in_blast(id, source.owner);
        }
        let damage = reach.damage(power);
        let resistance = match entity {
            Entity::Mob(mob) => mob.value(RESISTANCE, 0.0, [0.0, 1.0]),
            _ => 0.0,
        };
        if source.wind {
            // Nothing is hurt.
        } else if matches!(entity, Entity::Mob(_)) {
            let (kind, through, placed) = blame(center, source);
            let direct = through.map(|through| (through.id, through.velocity));
            if let Some(kind) = kind {
                self.hurt_mob_from(id, kind, damage, source.owner, direct, &placed);
            }
        } else {
            self.hurt_thing(id, damage, source.owner);
        }
        let store = &mut self.entities.store;
        let Some(at) = store.index(id) else {
            return;
        };
        let push = reach.push(resistance).map(|by| by * knockback(source));
        let entity = &mut store.entry_mut(at).entity;
        let still = by_flight!(&*entity, one => !one.blown(), {
            Entity::Cloud(_) | Entity::Bolt(_) | Entity::OminousItem(_) => true,
            Entity::Item(_) | Entity::Orb(_) | Entity::Mob(_) => false,
            Entity::Boat(_) | Entity::Minecart(_) => false,
            Entity::Falling(_) | Entity::Tnt(_) => false,
            Entity::Frame(_) | Entity::ArmorStand(_) => true,
        });
        if still || entity.removed() || !push.iter().all(|by| by.is_finite()) {
            return;
        }
        // A boat with somebody at the oars is moved by their client, which is told the push of
        // the boat (`getControllingPassengerOrSelf`): the server does not move it.
        if let Entity::Boat(boat) = &*entity
            && let Some(steerer) = boat.riders.first()
            && let Some(playing) = self.players.get_mut(steerer)
        {
            let motion = AddEntityMotion {
                entity_id: VarInt(id),
                impulse: lp(push),
            };
            playing.send(&Clientbound::AddEntityMotion(motion));
            return;
        }
        let body = entity.body_mut();
        body.velocity = std::array::from_fn(|a| body.velocity[a] + push[a]);
        by_flight!(entity, one => *one.steer().2 = true, {
            Entity::Item(item) => item.needs_sync = true,
            Entity::Orb(orb) => orb.needs_sync = true,
            Entity::Mob(mob) => mob.needs_sync = true,
            Entity::Falling(block) => block.needs_sync = true,
            Entity::Tnt(tnt) => tnt.needs_sync = true,
            Entity::Boat(boat) => boat.needs_sync = true,
            Entity::Minecart(cart) => cart.needs_sync = true,
            Entity::Cloud(_) | Entity::Bolt(_) => {},
            Entity::OminousItem(_) | Entity::Frame(_) | Entity::ArmorStand(_) => {},
        })
    }

    /// An item or an orb wears out; the others take no harm from it.
    fn hurt_thing(&mut self, id: i32, damage: f32, owner: Option<i32>) {
        // In creative, what is broken by their TNT leaves nothing.
        let creative = owner
            .and_then(|owner| self.players.get(&owner))
            .is_some_and(|by| by.player.game_mode == GameType::Creative);
        let Some(kind) = DAMAGE_TYPE.registry.id("minecraft:explosion") else {
            return;
        };
        let Some(at) = self.entities.store.index(id) else {
            return;
        };
        let entity = &mut self.entities.store.entry_mut(at).entity;
        let spared = entity.tag("Invulnerable").and_then(Tag::as_int) == Some(1);
        let mut spilt = None;
        let mut broken = false;
        match entity {
            Entity::Boat(boat) if !spared => broken = boat.knock(damage) || creative,
            Entity::Minecart(cart) if !spared => broken = cart.knock(damage) || creative,
            Entity::Item(item) if !spared && !resists(&item.stack, kind) => {
                if item.hurt(damage) {
                    spilt = Some((item.position, contents(&item.stack)));
                    entity.remove();
                }
            }
            Entity::Orb(orb) if !spared => {
                orb.health = (orb.health as f32 - damage) as i32;
                if orb.health <= 0 {
                    entity.remove();
                }
            }
            _ => {}
        }
        if let Some((position, held)) = spilt {
            for stack in held {
                self.spawn_item(position, stack);
            }
        }
        if broken {
            self.break_boat(id, !creative);
            self.break_cart(id, !creative);
        }
    }

    fn hurt_player(&mut self, id: i32, center: [f64; 3], power: f32, source: &Source) {
        let Some(playing) = self.players.get(&id) else {
            return;
        };
        let player = &playing.player;
        let eyes = f64::from(playing.size().eye);
        let bounds = playing.bounds();
        let Some(reach) = self.reach_of(center, power, player.position, eyes, &bounds) else {
            return;
        };
        let pushed = player.game_mode != GameType::Spectator
            && !(player.game_mode == GameType::Creative && player.abilities.flying);
        let resistance = player.value(const { index_of(RESISTANCE) });
        let (kind, through, placed) = blame(center, source);
        if let Some(kind) = kind.filter(|_| !source.wind) {
            let damage = reach.damage(power);
            self.damaged_from(id, kind, damage, source.owner, through, placed);
        }
        // The client of a player moves it: it is told the push. The server's velocity holds it
        // too: the motion of the hurt, sent after, sets the client's to it.
        // Vanilla's explosion does not look at spectators.
        if let Some(playing) = self.players.get_mut(&id)
            && playing.player.game_mode != GameType::Spectator
        {
            // `ServerPlayer.onExplosionHit`: after a wind charge, a fall counts from here, for
            // 40 ticks of grace.
            if source.wind {
                playing.damage.impulse = Some(playing.player.position);
                playing.damage.grace = playing.damage.grace.max(40);
            } else {
                playing.damage.grace = 0;
            }
        }
        if pushed && let Some(playing) = self.players.get_mut(&id) {
            let push = reach.push(resistance).map(|by| by * knockback(source));
            let velocity = playing.body.velocity;
            playing
                .body
                .push_to(std::array::from_fn(|a| velocity[a] + push[a]));
            let motion = AddEntityMotion {
                entity_id: VarInt(id),
                impulse: lp(push),
            };
            playing.send(&Clientbound::AddEntityMotion(motion));
        }
    }
}

/// What the push is multiplied by (`getKnockbackMultiplier`).
fn knockback(source: &Source) -> f64 {
    if source.wind && !source.breeze {
        f64::from(1.22_f32)
    } else {
        1.0
    }
}

/// The damage type of the explosion, and what stands behind it.
fn blame(center: [f64; 3], source: &Source) -> (Option<u16>, Option<Through>, Placed) {
    let meant = source.direct.is_some() && (source.owner.is_some() || source.creature);
    let meant = meant || source.by.is_some();
    let kind = if let Some(kind) = source.kind {
        kind
    } else if meant {
        "minecraft:player_explosion"
    } else {
        "minecraft:explosion"
    };
    let through = source
        .direct
        .as_ref()
        .map(|(id, name): &(i32, Text)| Through {
            id: *id,
            position: center,
            velocity: [0.0; 3],
            name: name.clone(),
            knocks: false,
            pierces: false,
        });
    let placed = Placed {
        cause: source.by.clone(),
        creature: source.creature,
        no_projectile: true,
        uncaused: !source.creature,
        ..Placed::default()
    };
    (DAMAGE_TYPE.registry.id(kind), through, placed)
}

/// `getSeenPercent`: the share of the points of a grid in `bounds` from which nothing stands
/// between them and `center`.
fn exposure(view: &impl BlockView, center: [f64; 3], bounds: &Bounds) -> f32 {
    let Bounds { min, max } = *bounds;
    let step: [f64; 3] = std::array::from_fn(|a| 1.0 / ((max[a] - min[a]) * 2.0 + 1.0));
    if step.iter().any(|by| !by.is_finite() || *by <= 0.0) {
        return 0.0;
    }
    // The grid is centred across, not up.
    let shift = |a: usize| (1.0 - (1.0 / step[a]).floor() * step[a]) / 2.0;
    let shift = [shift(0), 0.0, shift(2)];
    let along = |a: usize| {
        let shares = std::iter::successors(Some(0.0), move |share| Some(share + step[a]));
        let points = shares.take_while(|share| *share <= 1.0);
        points.map(move |share| min[a] + share * (max[a] - min[a]) + shift[a])
    };
    let (mut seen, mut count) = (0_u32, 0_u32);
    for x in along(0) {
        for y in along(1) {
            for z in along(2) {
                seen += u32::from(clip_colliders(view, [x, y, z], center).is_none());
                count += 1;
            }
        }
    }
    seen as f32 / count as f32
}

/// `ItemStack.onDestroyed`: a shulker box or a bundle lets out what it holds.
pub(in crate::game) fn contents(stack: &Stack) -> Vec<Stack> {
    let listed = |name| match stack.component(name) {
        Some(Tag::List(entries)) => entries.as_slice(),
        _ => &[],
    };
    let boxed = listed("container").iter().filter_map(|slot| match slot {
        Tag::Compound(slot) => slot.get("item"),
        _ => None,
    });
    let held = boxed.chain(listed("bundle_contents"));
    held.filter_map(|entry| match read_slot(entry) {
        Slot::Stack(stack) => Some(stack),
        _ => None,
    })
    .collect()
}
