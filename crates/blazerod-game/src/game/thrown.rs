//! Snowballs, eggs, ender pearls and splash potions: thrown by a use (`SnowballItem.use` and its
//! kin), broken by what they meet. A pearl brings its thrower there, a potion splashes. No chicken
//! comes out of an egg yet.

use std::sync::Arc;

use blazerod_data::synced::DAMAGE_TYPE;
use blazerod_data::{EntityType, SoundEvent};
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::clientbound::EntityEvent;
use blazerod_protocol::play::clientbound::Relatives;
use blazerod_protocol::play::entity::EntityValue;
use blazerod_text::Text;
use blazerod_worldgen::random::RandomSource;

use super::Game;
use super::damage::Through;
use super::eating::PLAYERS_SOURCE;
use super::equipment::for_others;
use super::travel::Travel;
use crate::arrow::{along_look, spread};
use crate::block::redstone::OTHER_ON_TARGET;
use crate::entities::{Entity, Of};
use crate::inventory::{Stack, item_tagged, wire_stack};
use crate::mob::ENDERMITE;
use crate::mob::Mob;
use crate::thrown::{Struck, Thrown, kind_of};
use blazerod_world::save::Difficulty;

/// `Player.getDimensionChangingDelay`.
const PLAYER_COOLDOWN: i32 = 10;

/// `SoundSource.NEUTRAL`.
pub(super) const NEUTRAL_SOURCE: i32 = 6;
/// `ThrowableItemProjectile.DATA_ITEM_STACK`.
const DATA_ITEM: u8 = 8;
/// The entity event at which the client draws the pieces.
const BROKEN: i8 = 3;
/// What a teleport by a pearl costs.
const PEARL_DAMAGE: f32 = 5.0;
/// The bits of a position packet for a yaw and a pitch which are added to the client's own.
const KEEPS_ITS_LOOK: u16 = 1 << 3 | 1 << 4;
/// The speed of a throw.
const POWER: f32 = 1.5;
/// The speed of a potion, and how much above the look it is thrown (`ThrowablePotionItem.use`).
const POTION_POWER: f32 = 0.5;
const POTION_RISE: f32 = -20.0;
const BOTTLE_POWER: f32 = 0.7;
/// The level events of a broken bottle of experience: its pieces, in the colour of water, and
/// their noise.
const BOTTLE_PIECES: i32 = 2002;
const BOTTLE_BREAKS: i32 = 1053;
const WATER_COLOR: i32 = -13_083_194;

fn is_potion(kind: EntityType) -> bool {
    matches!(
        kind,
        EntityType::SPLASH_POTION | EntityType::LINGERING_POTION
    )
}

/// The item, told even when it is the plain default: vanilla's stacks are never equal to the
/// default they are compared with.
pub(super) fn data(thrown: &Thrown) -> Vec<(u8, EntityValue<'static>)> {
    let stack = for_others(&Arc::new(wire_stack(&thrown.stack)));
    vec![(
        DATA_ITEM,
        EntityValue::ItemStack(Arc::unwrap_or_clone(stack)),
    )]
}

impl Game {
    /// The thrown items in flight, in ID order.
    #[must_use]
    pub fn thrown(&self) -> Of<'_, Thrown> {
        self.entities.store.of()
    }

    /// The throw of the snowball or egg `id` has just used.
    pub(super) fn throw_item(&mut self, id: i32) {
        let Some(playing) = self.players.get_mut(&id) else {
            return;
        };
        let Some(offhand) = playing.throws.take() else {
            return;
        };
        let slot = playing.hand_slot(offhand);
        let Some(stack) = playing.held(offhand) else {
            return;
        };
        if stack.kind.item == blazerod_data::Item::FISHING_ROD {
            return self.use_rod(id, offhand);
        }
        if stack.kind.item == blazerod_data::Item::FIREWORK_ROCKET {
            return self.rocket_in_glide(id, slot);
        }
        if stack.kind.item == blazerod_data::Item::WIND_CHARGE {
            return self.throw_wind_charge(id, slot);
        }
        let Some(kind) = kind_of(stack.kind.item) else {
            return;
        };
        if !playing.player.abilities.instabuild {
            if !playing.player.inventory_mut().take_one(slot) {
                playing.body.equipment.refresh();
                return;
            }
            playing.send_slots(&[slot]);
        }
        playing.start_cooldown(&stack);
        let player = &playing.player;
        let at @ [x, y, z] = player.position;
        let eyes = y + f64::from(playing.size().eye);
        let mut aim = along_look([player.yaw, player.pitch]);
        let (power, rise) = match kind {
            EntityType::EXPERIENCE_BOTTLE => (BOTTLE_POWER, POTION_RISE),
            kind if is_potion(kind) => (POTION_POWER, POTION_RISE),
            _ => (POWER, 0.0),
        };
        // Only the height is raised, not the way along the ground.
        aim[1] = along_look([player.yaw, player.pitch + rise])[1];
        let moved = playing.known_movement;
        let lift = if player.on_ground { 0.0 } else { moved[1] };
        let owner = playing.uuid;
        let (sound, source) = match kind {
            EntityType::EGG => (SoundEvent::ENTITY_EGG_THROW, PLAYERS_SOURCE),
            EntityType::ENDER_PEARL => (SoundEvent::ENTITY_ENDER_PEARL_THROW, NEUTRAL_SOURCE),
            EntityType::SPLASH_POTION => (SoundEvent::ENTITY_SPLASH_POTION_THROW, PLAYERS_SOURCE),
            EntityType::LINGERING_POTION => {
                (SoundEvent::ENTITY_LINGERING_POTION_THROW, NEUTRAL_SOURCE)
            }
            EntityType::EXPERIENCE_BOTTLE => {
                (SoundEvent::ENTITY_EXPERIENCE_BOTTLE_THROW, NEUTRAL_SOURCE)
            }
            _ => (SoundEvent::ENTITY_SNOWBALL_THROW, NEUTRAL_SOURCE),
        };
        let pitch = 0.4 / (self.entities.random.next_float() * 0.4 + 0.8);
        self.play_sound(None, at, i32::from(sound.id()), source, 0.5, pitch);
        let uuid = self.random_uuid();
        self.last_entity_id += 1;
        let from = [x, eyes - f64::from(0.1_f32), z];
        let mut thrown = Thrown::new(self.last_entity_id, uuid, kind, from, stack.with_count(1));
        thrown.launch(spread(aim, power, 1.0, &mut self.entities.random));
        for (velocity, moved) in thrown.velocity.iter_mut().zip([moved[0], lift, moved[2]]) {
            *velocity += moved;
        }
        (thrown.owner, thrown.owner_id) = (Some(owner), id);
        self.add_entity(thrown);
    }

    /// `onHit` of those which met something in this tick.
    pub(super) fn break_thrown(&mut self) {
        if self.thrown().is_empty() {
            return;
        }
        let struck: Vec<_> = self
            .entities
            .store
            .live_mut()
            .filter_map(|entry| match &mut entry.entity {
                Entity::Thrown(one) => {
                    let struck = one.struck.take()?;
                    let hit = Hit {
                        id: one.id,
                        kind: one.kind,
                        stack: one.stack.clone(),
                        ticks: one.ticks,
                        owner: one.owner,
                        position: one.position,
                        velocity: one.velocity,
                        yaw: one.yaw,
                        last: one.last,
                    };
                    Some((hit, struck))
                }
                _ => None,
            })
            .collect();
        let mut broken = Vec::with_capacity(struck.len());
        for (hit, struck) in struck {
            if let Struck::Block(cell, face) = struck {
                self.chunks
                    .hit_target(cell, hit.position, face, OTHER_ON_TARGET);
                self.chunks.projectile_hit_bell(cell, hit.position, face);
                self.chunks.projectile_hit_leaf(cell);
                // `#impact_projectiles`.
                if [EntityType::SNOWBALL, EntityType::EGG].contains(&hit.kind) {
                    self.shatter_pot(cell, hit.owner);
                }
            }
            // Sent back by a breeze, it goes on whole.
            if let Struck::Entity(target) = struck
                && self.deflects(target)
            {
                let random = &mut self.entities.random;
                if let Some(thrown) = self.entities.store.get_mut::<Thrown>(hit.id) {
                    thrown.turn_back(random);
                }
                continue;
            }
            if is_potion(hit.kind) {
                self.splash(&hit, struck);
            } else if hit.kind == EntityType::EXPERIENCE_BOTTLE {
                self.shatter_bottle(&hit, struck);
            } else if let Struck::Entity(target) = struck {
                self.hit_by_thrown(&hit, target);
            }
            if hit.kind == EntityType::EGG {
                self.hatch(&hit.stack, hit.position, hit.yaw);
            }
            if is_potion(hit.kind) || hit.kind == EntityType::EXPERIENCE_BOTTLE {
                // It tells of itself by its level events.
            } else if hit.kind == EntityType::ENDER_PEARL {
                // The client draws the pieces of a pearl by itself.
                self.bring_thrower(hit.owner, hit.last, self.cooling(hit.id));
            } else {
                let event = EntityEvent {
                    entity_id: hit.id,
                    event: BROKEN,
                };
                self.send_to_viewers(hit.id, &Clientbound::EntityEvent(event));
            }
            broken.push(hit.id);
        }
        self.remove_entities(&broken);
    }

    /// `ThrownExperienceBottle.onHit`: from 3 to 11 points, thrown away from the face met, or
    /// back the way it came from a body.
    fn shatter_bottle(&mut self, hit: &Hit, struck: Struck) {
        let cell = hit.position.map(|c| c.floor() as i32);
        self.level_event(BOTTLE_PIECES, cell, WATER_COLOR);
        self.level_event(BOTTLE_BREAKS, cell, 0);
        let random = &mut self.entities.random;
        let points = 3 + random.next_int_bounded(5) + random.next_int_bounded(5);
        let away = match struck {
            Struck::Block(_, face) => face.from([0; 3]).map(f64::from),
            Struck::Entity(_) => hit.velocity.map(|v| -v),
        };
        self.award_experience(hit.position, away, points);
    }

    /// Whether the entity `id` has yet to wait before a portal takes it.
    fn cooling(&self, id: i32) -> bool {
        let store = &self.entities.store;
        let at = store.index(id);
        at.is_some_and(|at| store.entry(at).entity.body().portal_cooldown > 0)
    }

    /// `ThrownEnderpearl.onHit`: the thrower, if alive and awake, is put where the pearl was
    /// before its latest move, their look unchanged, and hurt, from whatever dimension they
    /// are. `cooling`: the pearl has just come through a portal, and so has its thrower then.
    pub(super) fn bring_thrower(&mut self, owner: Option<u128>, to: [f64; 3], cooling: bool) {
        let mut players = self.players.iter_mut();
        let found = players.find(|(_, playing)| Some(playing.uuid) == owner);
        let Some((&id, playing)) = found else {
            return self.fetch_thrower(owner, to, cooling);
        };
        if playing.player.health <= 0.0 || playing.player.sleeping.is_some() {
            return;
        }
        let (at, yaw) = (playing.player.position, playing.player.yaw);
        self.mite_of_pearl(at, yaw);
        self.get_off(id);
        let Some(playing) = self.players.get_mut(&id) else {
            return;
        };
        (playing.player.position, playing.player.fall_distance) = (to, 0.0);
        if cooling {
            playing.player.portal_cooldown = PLAYER_COOLDOWN;
        }
        playing.teleport_relatively(to, [0.0; 2], Relatives(KEEPS_ITS_LOOK));
        playing.body.moved = true;
        playing.damage.forget();
        self.hurt(id, "minecraft:ender_pearl", PEARL_DAMAGE);
        let sound = i32::from(SoundEvent::ENTITY_PLAYER_TELEPORT.id());
        self.play_sound(None, to, sound, PLAYERS_SOURCE, 1.0, 1.0);
    }

    /// `ThrownEnderpearl.onHit`: one time in twenty an endermite is left where the thrower
    /// stood.
    fn mite_of_pearl(&mut self, at: [f64; 3], yaw: f32) {
        let drawn = self.entities.random.next_float() < 0.05;
        let monsters =
            self.game_rules.values.spawn_monsters && self.rules.difficulty != Difficulty::Peaceful;
        if drawn && monsters {
            let mut mite = self.new_mob(&ENDERMITE, at);
            (mite.yaw, mite.head_yaw) = (yaw, yaw);
            self.add_entity(mite);
        }
    }

    fn fetch_thrower(&mut self, owner: Option<u128>, to: [f64; 3], cooling: bool) {
        let others = self.others.iter_mut();
        let mut elsewhere = others.flat_map(|level| &mut level.players);
        let found = elsewhere.find(|(_, playing)| Some(playing.uuid) == owner);
        let Some((&id, playing)) = found else {
            return;
        };
        if playing.player.health <= 0.0 || playing.player.sleeping.is_some() {
            return;
        }
        if cooling {
            playing.player.portal_cooldown = PLAYER_COOLDOWN;
        }
        let look = [playing.player.yaw, playing.player.pitch];
        let stood = playing.player.position;
        // Of two pearls which land at once, the latest says where.
        self.travels
            .retain(|travel| !(travel.pearl && travel.id == id));
        self.travels.push(Travel {
            pearl: true,
            id,
            to: self.dimension,
            place: Some((to, look)),
            portal: None,
        });
        // In the pearl's dimension, at the numbers of where they stand in theirs.
        self.mite_of_pearl(stood, look[0]);
        let sound = i32::from(SoundEvent::ENTITY_PLAYER_TELEPORT.id());
        self.play_sound(None, to, sound, PLAYERS_SOURCE, 1.0, 1.0);
    }

    /// The hurt of a pearl which has brought its thrower from another dimension: the one harm
    /// which the change does not spare them (`ServerPlayer.isInvulnerableTo`).
    pub(super) fn hurt_by_pearl_across(&mut self, id: i32) {
        let Some(playing) = self.players.get_mut(&id) else {
            return;
        };
        let loading = std::mem::take(&mut playing.loading);
        playing.damage.forget();
        self.hurt(id, "minecraft:ender_pearl", PEARL_DAMAGE);
        if let Some(playing) = self.players.get_mut(&id) {
            playing.loading = loading;
        }
    }

    /// The pearls of the dead go, unless `ender_pearls_vanish_on_death` is off.
    pub(super) fn lose_pearls(&mut self) {
        if !self.game_rules.values.ender_pearls_vanish_on_death || self.thrown().is_empty() {
            return;
        }
        let everywhere = self.others.iter().flat_map(|level| level.players.values());
        let dead: Vec<u128> = self
            .players
            .values()
            .chain(everywhere)
            .filter(|playing| playing.player.health <= 0.0)
            .map(|playing| playing.uuid)
            .collect();
        if dead.is_empty() {
            return;
        }
        let lost: Vec<i32> = self
            .thrown()
            .iter()
            .filter(|one| one.kind == EntityType::ENDER_PEARL)
            .filter(|one| one.owner.is_some_and(|owner| dead.contains(&owner)))
            .map(|one| one.id)
            .collect();
        self.remove_entities(&lost);
    }

    /// `onHitEntity`: no damage, yet a creature flinches and is pushed. A player does too if
    /// the item is one of those which do (`Player.hurtServer`), as a snowball.
    fn hit_by_thrown(&mut self, hit: &Hit, target: i32) {
        let mut owners = self.players.iter();
        let shooter = owners
            .find(|(_, playing)| Some(playing.uuid) == hit.owner)
            .map(|(&id, _)| id);
        let Some(cause) = DAMAGE_TYPE.registry.id("minecraft:thrown") else {
            return;
        };
        if self.players.contains_key(&target) {
            // Only a `ThrowableBallProjectile` has its item as its weapon, not the egg.
            let tag = "minecraft:knocks_back_players_even_with_zero_damage";
            let name = hit.kind.name().replace("minecraft:", "entity.minecraft.");
            let through = Through {
                id: hit.id,
                position: hit.position,
                velocity: hit.velocity,
                name: Text::translatable(name),
                knocks: hit.kind == EntityType::SNOWBALL && item_tagged(hit.stack.kind.item, tag),
                pierces: false,
            };
            self.damaged_by(target, cause, 0.0, shooter, Some(through));
        } else {
            let direct = Some((hit.id, hit.velocity));
            // `Snowball.onHitEntity`: a blaze is hurt by one.
            let blaze = self.mobs().get(target).is_some_and(Mob::is_blaze);
            let damage = match blaze && hit.kind == EntityType::SNOWBALL {
                true => 3.0,
                false => 0.0,
            };
            self.hurt_mob_by(target, cause, damage, shooter, direct);
        }
    }
}

/// What a projectile which met something was.
pub(super) struct Hit {
    pub(super) id: i32,
    pub(super) kind: EntityType,
    pub(super) stack: Stack,
    /// Ticks it has lived.
    pub(super) ticks: u32,
    pub(super) owner: Option<u128>,
    pub(super) position: [f64; 3],
    pub(super) velocity: [f64; 3],
    pub(super) yaw: f32,
    /// Where it was before its latest move.
    pub(super) last: [f64; 3],
}

pub(super) mod splash;

#[cfg(test)]
mod tests;
