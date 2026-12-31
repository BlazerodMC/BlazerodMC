//! A potion where it breaks (`AbstractThrownPotion.onHit`): the fire it puts out, then the
//! effects a splash one gives to those around, weaker with the distance (`ThrownSplashPotion`), or
//! the cloud a lingering one leaves (`ThrownLingeringPotion`).

use blazerod_data::synced::DAMAGE_TYPE;
use blazerod_data::{Block, EntityType, MobEffect, SoundEvent, properties};
use blazerod_protocol::play::entity::EntityValue;
use blazerod_text::Text;
use blazerod_world::save::GameType;
use blazerod_worldgen::random::RandomSource;

use super::super::Game;
use super::super::damage::Through;
use super::super::eating::PLAYERS_SOURCE;
use super::super::place::BLOCKS_SOURCE;
use super::super::potions::{PotionContents, duration_scale, potion_contents};
use super::{Hit, NEUTRAL_SOURCE};
use crate::arrow::margin_of as margin;
use crate::block::Direction;
use crate::collision::{BlockView, Bounds};
use crate::effect::{INFINITE, Instance};
use crate::entities::{Entity, section};
use crate::entity_data::HEALTH;
use crate::mob::Mob;
use crate::thrown::Struck;
use crate::world_change::UPDATE_ALL;

/// `AbstractThrownPotion.SPLASH_RANGE`.
const RANGE: f64 = 4.0;
/// How far up and down those around are looked for.
const RANGE_UP: f64 = 2.0;
/// Level events: the splash of a potion, of an instant one, and the sounds of their glass.
const SPLASH: i32 = 2002;
const INSTANT_SPLASH: i32 = 2007;
const SPLASH_SOUND: i32 = 1053;
const INSTANT_SPLASH_SOUND: i32 = 1054;
/// The level event of a campfire put out.
const CAMPFIRE_OUT: i32 = 1009;
/// Those which last no longer than this are not given.
const TOO_SHORT: i32 = 20;

/// Somebody around the splash: a player or a creature, by entity ID.
pub(in crate::game) struct Around {
    pub(in crate::game) id: i32,
    pub(in crate::game) player: bool,
    pub(in crate::game) feet: [f64; 3],
    bounds: Bounds,
    burning: bool,
}

/// What an effect of a potion comes from: the flask or the cloud.
pub(in crate::game) struct Cause {
    pub(in crate::game) id: i32,
    pub(in crate::game) position: [f64; 3],
    /// Its translation key, for the death message.
    pub(in crate::game) name: &'static str,
    /// Who threw it.
    pub(in crate::game) owner: Option<u128>,
}

/// `AABB.distanceToSqr` between two boxes: 0 where they overlap.
fn apart(a: Bounds, b: Bounds) -> f64 {
    (0..3)
        .map(|i| (a.min[i] - b.max[i]).max(b.min[i] - a.max[i]).max(0.0))
        .map(|gap| gap * gap)
        .sum()
}

impl Game {
    pub(in crate::game) fn splash(&mut self, hit: &Hit, struck: Struck) {
        let contents = potion_contents(&hit.stack);
        if let Struck::Block(pos, face) = struck
            && contents.is("minecraft:douses_fire")
        {
            self.douse(pos, face);
        }
        let [x, y, z] = hit.position;
        let flask = Bounds {
            min: [x - 0.125, y, z - 0.125],
            max: [x + 0.125, y + 0.25, z + 0.125],
        };
        let around = self.around(flask);
        if contents.is("minecraft:extinguishes_entities") {
            for one in around.iter().filter(|one| one.burning) {
                let square: f64 = (0..3)
                    .map(|i| (one.feet[i] - hit.position[i]).powi(2))
                    .sum();
                if square < RANGE * RANGE {
                    self.put_out(one);
                }
            }
        }
        if !contents.effects.is_empty() {
            match hit.kind {
                EntityType::LINGERING_POTION => self.leave_cloud(hit, struck),
                _ => self.give_splash(hit, &contents, flask, &around),
            }
        }
        let potion = contents.potion;
        let instant = potion.is_some_and(|potion| {
            potion
                .effects()
                .iter()
                .any(|one| one.effect.data().instantaneous)
        });
        let (splash, sound) = match instant {
            true => (INSTANT_SPLASH, INSTANT_SPLASH_SOUND),
            false => (SPLASH, SPLASH_SOUND),
        };
        let cell = hit.position.map(|c| c.floor() as i32);
        self.level_event(splash, cell, contents.color());
        self.level_event(sound, cell, 0);
    }

    /// The living within 4 blocks around `flask` and 2 above and below, found by section.
    fn around(&self, flask: Bounds) -> Vec<Around> {
        let wider = [RANGE, RANGE_UP, RANGE];
        self.living_in(Bounds {
            min: std::array::from_fn(|a| flask.min[a] - wider[a]),
            max: std::array::from_fn(|a| flask.max[a] + wider[a]),
        })
    }

    /// The living whose box meets `area`: no spectator, nobody dead.
    pub(in crate::game) fn living_in(&self, area: Bounds) -> Vec<Around> {
        let inside = |other: Bounds| {
            (0..3).all(|i| area.min[i] < other.max[i] && area.max[i] > other.min[i])
        };
        let players = self.players.iter().filter_map(|(&id, playing)| {
            let player = &playing.player;
            let bounds = playing.size().bounds(player.position);
            let there = player.game_mode != GameType::Spectator && player.health > 0.0;
            (there && inside(bounds)).then_some(Around {
                id,
                player: true,
                feet: player.position,
                bounds,
                burning: player.fire_ticks > 0,
            })
        });
        let mut around: Vec<Around> = players.collect();
        // A creature is filed where its feet are: further than its box reaches.
        let [x, y, z] = area.min;
        let [a, b, c] = area.max;
        let mut found = Vec::new();
        self.entities.store.find(
            section([x - 2.0, y - 4.0, z - 2.0]),
            section([a + 2.0, b + 2.0, c + 2.0]),
            None,
            |_, entity| matches!(entity, Entity::Mob(mob) if !mob.dead() && inside(mob.bounds())),
            &mut found,
        );
        let creatures =
            found
                .iter()
                .filter_map(|&at| match &self.entities.store.entry(at).entity {
                    Entity::Mob(mob) => Some(Around {
                        id: mob.id,
                        player: false,
                        feet: mob.position,
                        bounds: mob.bounds(),
                        burning: mob.fire > 0,
                    }),
                    _ => None,
                });
        around.extend(creatures);
        around
    }

    fn put_out(&mut self, one: &Around) {
        if !one.player {
            if let Some(mob) = self.entities.store.get_mut::<Mob>(one.id) {
                mob.set_fire(0);
            }
        } else if let Some(playing) = self.players.get_mut(&one.id) {
            playing.clear_fire();
        }
        let random = &mut self.entities.random;
        let pitch = 1.6 + (random.next_float() - random.next_float()) * 0.4;
        let sound = i32::from(SoundEvent::ENTITY_GENERIC_EXTINGUISH_FIRE.id());
        // `getSoundSource`.
        let source = match one.player {
            true => PLAYERS_SOURCE,
            false => NEUTRAL_SOURCE,
        };
        self.play_sound(None, one.feet, sound, source, 0.7, pitch);
    }

    /// `ThrownSplashPotion.onHitAsPotion`.
    fn give_splash(
        &mut self,
        hit: &Hit,
        contents: &PotionContents,
        flask: Bounds,
        around: &[Around],
    ) {
        let mut owners = self.players.iter();
        let shooter = owners
            .find(|(_, playing)| Some(playing.uuid) == hit.owner)
            .map(|(&id, _)| id);
        let lasting = f64::from(duration_scale(&hit.stack));
        let margin = margin(hit.ticks);
        let cause = Cause {
            id: hit.id,
            position: hit.position,
            name: "entity.minecraft.splash_potion",
            owner: hit.owner,
        };
        for one in around {
            let wider = Bounds {
                min: one.bounds.min.map(|c| c - margin),
                max: one.bounds.max.map(|c| c + margin),
            };
            let square = apart(flask, wider);
            if square >= RANGE * RANGE {
                continue;
            }
            let scale = 1.0 - square.sqrt() / RANGE;
            for &(effect, ref instance) in &contents.effects {
                if effect.data().instantaneous {
                    self.potion_effect(&cause, one, shooter, effect, instance.clone(), scale);
                    continue;
                }
                let duration = match instance.duration {
                    INFINITE | 0 => instance.duration,
                    ticks => (scale * f64::from(ticks) * lasting + 0.5) as i32,
                };
                if duration != INFINITE && duration <= TOO_SHORT {
                    continue;
                }
                let given = Instance {
                    duration,
                    ..instance.clone()
                };
                self.potion_effect(&cause, one, shooter, effect, given, scale);
            }
        }
    }

    /// One effect of a potion on one around it, an instant one `scale` of its strength. Nothing
    /// is given to the dead, whom an effect before this one may have killed.
    pub(in crate::game) fn potion_effect(
        &mut self,
        cause: &Cause,
        one: &Around,
        shooter: Option<i32>,
        effect: MobEffect,
        instance: Instance,
        scale: f64,
    ) {
        let alive = match one.player {
            true => self
                .players
                .get(&one.id)
                .map(|them| them.player.health > 0.0),
            false => self
                .entities
                .store
                .get::<Mob>(one.id)
                .map(|mob| !mob.dead()),
        };
        if alive != Some(true) {
            return;
        }
        if effect.data().instantaneous {
            self.potion_instant(cause, one, shooter, effect, instance.amplifier, scale);
        } else if one.player {
            self.add_effect(one.id, effect, instance);
        } else {
            self.add_mob_effect(one.id, effect, instance);
        }
    }

    /// `applyInstantaneousEffect` of a potion, `scale` of its strength.
    fn potion_instant(
        &mut self,
        cause: &Cause,
        one: &Around,
        shooter: Option<i32>,
        effect: MobEffect,
        amplifier: u8,
        scale: f64,
    ) {
        // Java's shift takes the amplifier modulo 32.
        let scaled =
            |base: i32| (scale * f64::from(base.wrapping_shl(amplifier.into())) + 0.5) as i32;
        let mob = self.mobs().get(one.id);
        let effect = mob.map_or(effect, |mob| mob.as_felt(effect));
        if effect == MobEffect::INSTANT_HEALTH {
            let amount = scaled(4).max(0) as f32;
            if !one.player {
                if let Some(mob) = self.entities.store.get_mut::<Mob>(one.id) {
                    mob.heal(amount);
                }
            } else if let Some(playing) = self.players.get_mut(&one.id) {
                playing.player.heal(amount);
                let health = EntityValue::Float(playing.player.health);
                playing.body.data.set(HEALTH, health);
            }
        } else if effect == MobEffect::INSTANT_DAMAGE {
            let Some(kind) = DAMAGE_TYPE.registry.id("minecraft:indirect_magic") else {
                return;
            };
            let amount = scaled(6).max(0) as f32;
            // It throws those hurt away from where it broke.
            let away = std::array::from_fn(|a| one.feet[a] - cause.position[a]);
            if one.player {
                let name = Text::translatable(cause.name);
                let through = Through {
                    id: cause.id,
                    position: cause.position,
                    velocity: away,
                    name,
                    knocks: false,
                    pierces: false,
                };
                self.damaged_by(one.id, kind, amount, shooter, Some(through));
            } else {
                let direct = Some((cause.id, away));
                if let Some(mob) = self.entities.store.get_mut::<Mob>(one.id) {
                    mob.witch.own_hit = cause.owner == Some(mob.uuid);
                }
                self.hurt_mob_by(one.id, kind, amount, shooter, direct);
                // Not left for the next hit if this one was refused.
                if let Some(mob) = self.entities.store.get_mut::<Mob>(one.id) {
                    mob.witch.own_hit = false;
                }
            }
        } else if one.player {
            self.apply_effect(one.id, effect, amplifier);
        }
    }

    /// `onHitBlock` of a water potion: the fire in the cell before the face, the block met and
    /// the cells beside the first.
    fn douse(&mut self, met: [i32; 3], face: Direction) {
        let before = face.from(met);
        self.douse_cell(before);
        self.douse_cell(met);
        for beside in [
            Direction::North,
            Direction::East,
            Direction::South,
            Direction::West,
        ] {
            self.douse_cell(beside.from(before));
        }
    }

    /// `douseFire`: a fire goes, a candle or a campfire goes out.
    fn douse_cell(&mut self, cell @ [x, y, z]: [i32; 3]) {
        let Some(state) = self.chunks.block_state(x, y, z) else {
            return;
        };
        if matches!(state.block(), Block::FIRE | Block::SOUL_FIRE) {
            let air = Block::AIR.default_state();
            self.chunks.change_block(cell, air, UPDATE_ALL);
            return;
        }
        if state.get(properties::LIT) != Some(true) {
            return;
        }
        let Some(out) = state.set(properties::LIT, false) else {
            return;
        };
        match state.block().interaction() {
            "CampfireBlock" => self.level_event(CAMPFIRE_OUT, cell, 0),
            "CandleBlock" | "CandleCakeBlock" => {
                let middle = cell.map(|c| f64::from(c) + 0.5);
                let sound = i32::from(SoundEvent::BLOCK_CANDLE_EXTINGUISH.id());
                self.play_sound(None, middle, sound, BLOCKS_SOURCE, 1.0, 1.0);
            }
            _ => return,
        }
        self.chunks.change_block(cell, out, UPDATE_ALL);
    }
}

#[cfg(test)]
mod tests;
