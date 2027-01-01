//! The fishing rod (`FishingRodItem`, `FishingHook`): casting, what the bobber holds on to, and
//! reeling it in with what bites.

use blazerod_data::synced::WORLDGEN_BIOME;
use blazerod_data::{EntityType, Item, ParticleType, SoundEvent};
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::clientbound::EntityEvent;
use blazerod_protocol::play::entity::EntityValue;
use blazerod_world::ChunkPos;
use blazerod_world::save::GameType;
use blazerod_worldgen::random::RandomSource;

use super::Game;
use super::combat::enchanted::enchanted;
use super::movement::View;
use super::thrown::NEUTRAL_SOURCE;
use super::weather::sees_sky;
use crate::bobber::Bobber;
use crate::bobber::catch::Ripple;
use crate::collision::Bounds;
use crate::fireball::Fireball;
use crate::item_entity::ItemEntity;
use crate::loot::{Context, Tool};
use crate::mob::Mob;
use crate::player::index_of;
use crate::tool;

/// The index of the data which names what a bobber holds, as its id plus one.
const HOOKED: u8 = 8;
/// That of whether a fish has it.
const BITING: u8 = 9;
/// The table of what is caught.
const CATCH: &str = "minecraft:gameplay/fishing";
/// The entity event which has the player who is held pull themselves.
const PULLED: i8 = 31;
/// The farthest its owner may be.
const LINE: f64 = 32.0;
/// How far around a flying bobber items are looked at.
const ITEMS_NEAR: f64 = 8.0;

/// What players are told a bobber holds.
pub(super) fn data(bobber: &Bobber) -> Vec<(u8, EntityValue<'static>)> {
    let held = bobber.hooked.map_or(0, |id| id + 1);
    vec![
        (HOOKED, EntityValue::Int(held)),
        (BITING, EntityValue::Boolean(bobber.biting)),
    ]
}

impl Game {
    /// The use of the rod in a hand of the player `id`: cast, or reel in what is out.
    pub(super) fn use_rod(&mut self, id: i32, offhand: bool) {
        let Some(playing) = self.players.get(&id) else {
            return;
        };
        let (uuid, slot) = (playing.uuid, playing.hand_slot(offhand));
        let at = playing.player.position;
        let eyes = [at[0], at[1] + f64::from(playing.size().eye), at[2]];
        let look = [playing.player.yaw, playing.player.pitch];
        let out = self.bobber_of(uuid);
        let (sound, volume) = match out {
            Some(bobber) => {
                let wear = self.reel(bobber, id, offhand);
                if wear > 0 {
                    self.damage_item(id, slot, wear);
                }
                (SoundEvent::ENTITY_FISHING_BOBBER_RETRIEVE, 1.0)
            }
            None => (SoundEvent::ENTITY_FISHING_BOBBER_THROW, 0.5),
        };
        let pitch = 0.4 / (self.entities.random.next_float() * 0.4 + 0.8);
        let sound = i32::from(sound.id());
        self.play_sound(None, at, sound, NEUTRAL_SOURCE, volume, pitch);
        if out.is_none() {
            let uuid_of_it = self.random_uuid();
            self.last_entity_id += 1;
            let rod = self.players.get_mut(&id).and_then(|one| one.held(offhand));
            let bonus =
                |component| enchanted(rod.as_ref(), component, None, EntityType::PLAYER, 0.0);
            let lure = (bonus("minecraft:fishing_time_reduction") * 20.0) as i32;
            let luck = bonus("minecraft:fishing_luck_bonus") as i32;
            let mut bobber = Bobber::cast(
                self.last_entity_id,
                uuid_of_it,
                (id, uuid),
                eyes,
                look,
                &mut self.entities.random,
            );
            (bobber.lure, bobber.luck) = (lure.max(0), luck.max(0));
            self.add_entity(bobber);
        }
    }

    fn bobber_of(&self, owner: u128) -> Option<i32> {
        let bobbers = self.entities.store.of::<Bobber>();
        let mut bobbers = bobbers.iter();
        bobbers.find(|one| one.owner == owner).map(|one| one.id)
    }

    /// `hitTargetOrDeflectSelf`, right after the tick in which the bobber at `at` met
    /// something: a breeze sends it back.
    pub(super) fn bobber_event(&mut self, at: usize) -> bool {
        let Some(bobber) = self.entities.store.at_mut::<Bobber>(at) else {
            return false;
        };
        let (id, hooked) = (bobber.id, bobber.hooked);
        if let Some(target) = hooked
            && self.deflects(target)
        {
            let random = &mut self.entities.random;
            if let Some(bobber) = self.entities.store.get_mut::<Bobber>(id) {
                bobber.turn_back(target, random);
            }
        }
        true
    }

    /// `FishingHook.retrieve` for the player `angler` with the rod in this hand: what the rod
    /// wears by.
    fn reel(&mut self, id: i32, angler: i32, offhand: bool) -> i32 {
        let Some(owner) = self.players.get(&angler).map(|one| one.player.position) else {
            return 0;
        };
        let Some(bobber) = self.entities.store.get::<Bobber>(id) else {
            return 0;
        };
        let (at, hooked, grounded) = (bobber.position, bobber.hooked, bobber.on_ground);
        let bobber_bites = bobber.nibble > 0;
        let mut wear = 0;
        if let Some(target) = hooked {
            let pull: [f64; 3] = std::array::from_fn(|a| (owner[a] - at[a]) * 0.1);
            let add = |velocity: &mut [f64; 3]| {
                for (v, by) in velocity.iter_mut().zip(pull) {
                    *v += by;
                }
            };
            wear = 5;
            if let Some(item) = self.entities.store.get_mut::<ItemEntity>(target) {
                add(&mut item.velocity);
                item.needs_sync = true;
                wear = 3;
            } else if let Some(mob) = self.entities.store.get_mut::<Mob>(target) {
                add(&mut mob.velocity);
                mob.needs_sync = true;
            }
            // A player moves by their own client, which this event tells to.
            let event = Clientbound::EntityEvent(EntityEvent {
                entity_id: id,
                event: PULLED,
            });
            self.send_to_viewers(id, &event);
        } else if bobber_bites {
            self.land_catch(id, angler, offhand);
            wear = 1;
        }
        if grounded {
            wear = 2;
        }
        self.remove_entities(&[id]);
        wear
    }

    /// What was on the line flies to the angler, with experience for each thing.
    fn land_catch(&mut self, id: i32, angler: i32, offhand: bool) {
        let Some(bobber) = self.entities.store.get::<Bobber>(id) else {
            return;
        };
        let (at, rod_luck, open_water) = (bobber.position, bobber.luck, bobber.open_water);
        let Some(playing) = self.players.get_mut(&angler) else {
            return;
        };
        let rod = playing.held(offhand);
        let owner = playing.player.position;
        let own = playing.player.value(const { index_of("minecraft:luck") }) as f32;
        let enchantments = tool::enchantments(rod.as_ref());
        let biome = self.biome_at(at.map(|c| c.floor() as i32));
        let biomes = WORLDGEN_BIOME.registry.entries;
        let context = Context {
            tool: Some(Tool {
                item: Item::FISHING_ROD,
                enchantments: &enchantments,
            }),
            luck: rod_luck as f32 + own,
            this_entity: true,
            open_water,
            biome: biome.and_then(|id| biomes.get(usize::from(id)).copied()),
            ..Context::default()
        };
        for stack in self.roll_entity_loot(CATCH, None, &context) {
            let mut item = self.new_item(at, stack);
            let to: [f64; 3] = std::array::from_fn(|a| owner[a] - at[a]);
            let far = to.iter().map(|v| v * v).sum::<f64>().sqrt();
            item.velocity = [to[0] * 0.1, to[1] * 0.1 + far.sqrt() * 0.08, to[2] * 0.1];
            self.add_item(item);
            let points = self.entities.random.next_int_bounded(6) + 1;
            let beside = [owner[0], owner[1] + 0.5, owner[2] + 0.5];
            self.award_experience(beside, [0.0; 3], points);
        }
    }

    /// The fish of the bobber `id`, in water, and what shows of it.
    fn tend_fish(&mut self, id: i32) {
        let Some(bobber) = self.entities.store.get::<Bobber>(id) else {
            return;
        };
        let at = bobber.position;
        let [x, y, z] = at.map(|c| c.floor() as i32);
        let above = [x, y + 1, z];
        let rain = self.is_raining_at(above);
        let pos = ChunkPos {
            x: x >> 4,
            z: z >> 4,
        };
        let chunk = self.chunks.get(pos);
        let open_sky = chunk.is_some_and(|chunk| sees_sky(&self.chunks, chunk, above));
        let Some(bobber) = self.entities.store.get_mut::<Bobber>(id) else {
            return;
        };
        let view = View::new(&self.chunks);
        let shown = bobber.fish(&view, &mut self.entities.random, rain, open_sky);
        for ripple in shown {
            self.show_ripple(at, ripple);
        }
    }

    fn show_ripple(&mut self, bobber: [f64; 3], ripple: Ripple) {
        match ripple {
            Ripple::Tease { at, count } => {
                self.send_particles(ParticleType::SPLASH, at, [0.1, 0.0, 0.1], 0.0, count);
            }
            Ripple::Wake {
                at,
                heading: [sin, cos],
                bubble,
            } => {
                if bubble {
                    let low = [at[0], at[1] - f64::from(0.1_f32), at[2]];
                    self.send_particles(ParticleType::BUBBLE, low, [sin, 0.1, cos], 0.0, 1);
                }
                let [x, z] = [sin * 0.04, cos * 0.04];
                self.send_particles(ParticleType::FISHING, at, [z, 0.01, -x], 1.0, 0);
                self.send_particles(ParticleType::FISHING, at, [-z, 0.01, x], 1.0, 0);
            }
            Ripple::Bite { pitch } => {
                let sound = i32::from(SoundEvent::ENTITY_FISHING_BOBBER_SPLASH.id());
                self.play_sound(None, bobber, sound, NEUTRAL_SOURCE, 0.25, pitch);
                let at = [bobber[0], bobber[1] + 0.5, bobber[2]];
                // One and twenty times the width of the bobber.
                let spread = [0.25, 0.0, 0.25];
                self.send_particles(ParticleType::BUBBLE, at, spread, 0.2, 6);
                self.send_particles(ParticleType::FISHING, at, spread, 0.2, 6);
            }
        }
    }

    /// Before the bobbers move: those whose owner fishes no more go, and each follows what it
    /// holds.
    pub(super) fn tend_bobbers(&mut self) {
        let bobbers = self.entities.store.of::<Bobber>();
        if bobbers.is_empty() {
            return;
        }
        let out: Vec<_> = bobbers
            .iter()
            .map(|one| {
                (
                    one.id,
                    one.owner,
                    one.position,
                    one.hooked,
                    one.floating,
                    one.wet,
                )
            })
            .collect();
        let mut over = Vec::new();
        for (id, owner, at, hooked, floating, wet) in out {
            if !self.still_fishes(owner, at) {
                over.push(id);
                continue;
            }
            if wet {
                self.tend_fish(id);
            }
            let held = hooked.map(|target| self.held_at(target));
            let near = match hooked.is_none() && !floating {
                true => self.items_near(at),
                false => Vec::new(),
            };
            let Some(bobber) = self.entities.store.get_mut::<Bobber>(id) else {
                continue;
            };
            bobber.near = near;
            match held {
                Some(Some(position)) => {
                    bobber.position = position;
                    bobber.needs_sync = true;
                }
                // It is gone: the bobber falls again.
                Some(None) => bobber.hook(None),
                None => {}
            }
        }
        self.remove_entities(&over);
    }

    /// `shouldStopFishing`, turned round: alive, a rod in a hand, and near enough.
    fn still_fishes(&mut self, owner: u128, bobber: [f64; 3]) -> bool {
        let mut players = self.players.values_mut();
        let Some(playing) = players.find(|playing| playing.uuid == owner) else {
            return false;
        };
        let player = &playing.player;
        if player.health <= 0.0 || player.game_mode == GameType::Spectator {
            return false;
        }
        let far: f64 = (0..3)
            .map(|a| (player.position[a] - bobber[a]).powi(2))
            .sum();
        let rod = |stack: Option<crate::inventory::Stack>| {
            stack.is_some_and(|stack| stack.kind.item == Item::FISHING_ROD)
        };
        far <= LINE * LINE && (rod(playing.held(false)) || rod(playing.held(true)))
    }

    /// Where a bobber sits on `target`, four fifths up it, if it is still there.
    fn held_at(&self, target: i32) -> Option<[f64; 3]> {
        let (mut at, height) = if let Some(them) = self.players.get(&target) {
            let there = them.player.health > 0.0 && them.player.game_mode != GameType::Spectator;
            there.then(|| (them.player.position, f64::from(them.size().height)))?
        } else if let Some(mob) = self.mobs().get(target) {
            (!mob.dead()).then(|| (mob.position, mob.height()))?
        } else if let Some(ball) = self.entities.store.get::<Fireball>(target) {
            let bounds = ball.bounds();
            (ball.position, bounds.max[1] - bounds.min[1])
        } else {
            let item = self.entities.store.get::<ItemEntity>(target)?;
            (item.position, item.height())
        };
        at[1] += height * 0.8;
        Some(at)
    }

    fn items_near(&self, at: [f64; 3]) -> Vec<(i32, Bounds)> {
        let near = |position: [f64; 3]| (0..3).all(|a| (position[a] - at[a]).abs() < ITEMS_NEAR);
        let items = self.entities.store.of::<ItemEntity>();
        let items = items.iter().filter(|item| near(item.position));
        items.map(|item| (item.id, item.bounds())).collect()
    }
}

#[cfg(test)]
mod tests;
