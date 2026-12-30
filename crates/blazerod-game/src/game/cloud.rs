//! The clouds of lingering potions: left where one breaks, told to the client, and giving their
//! effects to those standing in them (`AreaEffectCloud.serverTick`).

use blazerod_data::ParticleType;
use blazerod_protocol::play::entity::{EffectParticle, EntityValue};

use super::Game;
use super::potions::{contents_of, duration_scale, scaled};
use super::thrown::Hit;
use super::thrown::splash::{Around, Cause};
use crate::cloud::{Cloud, RADIUS};
use crate::collision::Bounds;
use crate::entities::Entity;
use crate::thrown::Struck;

/// `AreaEffectCloud.DATA_RADIUS`, `DATA_WAITING` and `DATA_PARTICLE`.
const DATA_RADIUS: u8 = 8;
const DATA_WAITING: u8 = 9;
const DATA_PARTICLE: u8 = 10;
/// What a lingering potion leaves (`ThrownLingeringPotion.onHitAsPotion`).
const LASTS: i32 = 600;
const WAITS: i32 = 10;
const SHRINKS_BY_USE: f32 = -0.5;
/// How much of an instant effect a cloud gives.
const INSTANT_SCALE: f64 = 0.5;

fn particle(color: i32) -> EntityValue<'static> {
    EntityValue::Particle(EffectParticle {
        kind: ParticleType::ENTITY_EFFECT,
        color: Some(color),
    })
}

/// The data of `cloud`, each with what the client already takes it to be.
fn values(cloud: &Cloud) -> [(u8, EntityValue<'static>, EntityValue<'static>); 3] {
    let color = contents_of(cloud.contents.as_ref()).color() | !0x00FF_FFFF;
    [
        (
            DATA_RADIUS,
            EntityValue::Float(cloud.radius),
            EntityValue::Float(RADIUS),
        ),
        (
            DATA_WAITING,
            EntityValue::Boolean(cloud.waiting),
            EntityValue::Boolean(false),
        ),
        (DATA_PARTICLE, particle(color), particle(-1)),
    ]
}

/// What a newcomer must be told.
pub(super) fn data(cloud: &Cloud) -> Vec<(u8, EntityValue<'static>)> {
    let set = values(cloud)
        .into_iter()
        .filter(|(_, now, plain)| now != plain);
    set.map(|(at, now, _)| (at, now)).collect()
}

/// What has changed since `old`.
pub(super) fn changes(
    cloud: &Cloud,
    old: &[(u8, EntityValue<'static>)],
) -> Vec<(u8, EntityValue<'static>)> {
    let changed = values(cloud).into_iter().filter(|(at, now, plain)| {
        let held = old.iter().find(|(of, _)| of == at);
        held.map_or(plain, |(_, value)| value) != now
    });
    changed.map(|(at, now, _)| (at, now)).collect()
}

impl Game {
    /// Where a lingering potion broke, or under what it struck.
    pub(super) fn leave_cloud(&mut self, hit: &Hit, struck: Struck) {
        let struck = match struck {
            Struck::Entity(id) => match self.players.get(&id) {
                Some(playing) => Some(playing.player.position),
                None => self.entities.store.index(id).map(|at| {
                    let entry = self.entities.store.entry(at);
                    entry.entity.body().position
                }),
            },
            Struck::Block(..) => None,
        };
        let uuid = self.random_uuid();
        self.last_entity_id += 1;
        let position = struck.unwrap_or(hit.position);
        let mut cloud = Cloud::new(self.last_entity_id, uuid, position);
        cloud.owner = hit.owner;
        cloud.radius_on_use = SHRINKS_BY_USE;
        cloud.duration = LASTS;
        cloud.wait = WAITS;
        cloud.radius_per_tick = -RADIUS / LASTS as f32;
        cloud.contents = hit.stack.patch("potion_contents").flatten().cloned();
        cloud.scale = duration_scale(&hit.stack);
        self.add_entity(cloud);
    }

    /// The clouds whose turn it is give their effects.
    pub(super) fn look_from_clouds(&mut self) {
        let clouds = self.entities.store.live_mut();
        let looking: Vec<i32> = clouds
            .filter_map(|entry| match &mut entry.entity {
                Entity::Cloud(cloud) => std::mem::take(&mut cloud.looks).then_some(cloud.id),
                _ => None,
            })
            .collect();
        let gone: Vec<i32> = looking.into_iter().filter(|&id| self.look(id)).collect();
        self.remove_entities(&gone);
    }

    /// One look of the cloud `id` around itself; true if it is used up.
    fn look(&mut self, id: i32) -> bool {
        let Some(cloud) = self.entities.store.get_mut::<Cloud>(id) else {
            return false;
        };
        let age = cloud.age;
        cloud.victims.retain(|_, &mut until| age < until);
        let contents = contents_of(cloud.contents.as_ref());
        if contents.effects.is_empty() {
            cloud.victims.clear();
            return false;
        }
        let effects = scaled(contents.effects, cloud.scale);
        let [x, y, z] = cloud.position;
        let reach = f64::from(cloud.radius);
        let owner = cloud.owner;
        let area = Bounds {
            min: [x - reach, y, z - reach],
            max: [x + reach, y + 0.5, z + reach],
        };
        let around: Vec<Around> = self.living_in(area);
        let mut owners = self.players.iter();
        let shooter = owners
            .find(|(_, playing)| Some(playing.uuid) == owner)
            .map(|(&id, _)| id);
        let cause = Cause {
            id,
            position: [x, y, z],
            name: "entity.minecraft.area_effect_cloud",
        };
        for one in around {
            let Some(cloud) = self.entities.store.get_mut::<Cloud>(id) else {
                return false;
            };
            let [a, _, c] = one.feet;
            let radius = f64::from(cloud.radius);
            let square = (a - x) * (a - x) + (c - z) * (c - z);
            if cloud.victims.contains_key(&one.id) || square > radius * radius {
                continue;
            }
            let again = cloud.age.saturating_add(cloud.reapplication);
            cloud.victims.insert(one.id, again);
            for &(effect, ref instance) in &effects {
                let given = instance.clone();
                self.potion_effect(&cause, &one, shooter, effect, given, INSTANT_SCALE);
            }
            let Some(cloud) = self.entities.store.get_mut::<Cloud>(id) else {
                return false;
            };
            if !cloud.widen(cloud.radius_on_use) {
                return true;
            }
            if cloud.duration_on_use != 0 && cloud.duration != crate::cloud::FOREVER {
                cloud.duration = cloud.duration.saturating_add(cloud.duration_on_use);
                if cloud.duration <= 0 {
                    return true;
                }
            }
        }
        false
    }
}

#[cfg(test)]
mod tests;
