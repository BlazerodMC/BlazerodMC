//! A player using something on a creature (`handleInteract`), and what a young one which was fed
//! shows.

use blazerod_data::{Item, ParticleType, SoundEvent, VillagerProfession, VillagerType};
use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::VarInt;
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::clientbound::{EntityEvent, LevelParticles};
use blazerod_protocol::play::particle::{Particle, ParticleData};
use blazerod_world::save::GameType;
use blazerod_worldgen::random::RandomSource;

use crate::entities::Key;
use crate::game::Game;
use crate::inventory::{Stack, item_tagged};
use crate::loot::{Offer, trade_set};
use crate::mob::Mob;
use crate::mob::love::Fed;

/// `IN_LOVE_HEARTS`.
const HEARTS: i8 = 18;
/// What `handleInteract` allows beyond the reach of the player.
const BEYOND: f64 = 3.0;

impl Game {
    /// `interact`: `target` is what the client says, which may be anything. Only food and spawn
    /// eggs do something yet.
    pub(in crate::game) fn interact_packet(
        &mut self,
        id: i32,
        target: i32,
        offhand: bool,
        height: f64,
    ) {
        if self.expelled.iter().any(|&(who, _)| who == id) {
            return;
        }
        let Some(playing) = self.players.get_mut(&id) else {
            return;
        };
        playing.watch.heard = true;
        if playing.predictions.broken || !playing.client_loaded() {
            return;
        }
        playing.acted();
        // `Entity.interact`, by kind.
        let store = &self.entities.store;
        match store.index(target).map(|at| store.entry(at).entity.key()) {
            Some(Key::Frame) => return self.use_frame(id, target, offhand),
            Some(Key::Minecart) => {
                return self.board_cart(id, target);
            }
            Some(Key::Boat(_)) => return self.board(id, target),
            Some(Key::ArmorStand) => return self.use_armor_stand(id, target, offhand, height),
            _ => {}
        }
        let Some(mob) = self.entities.store.get::<Mob>(target) else {
            return;
        };
        let at = mob.position.map(|c| c.floor() as i32);
        let (bounds, food, dead) = (mob.body.bounds(), mob.species.food, mob.dead());
        if dead || !self.border.holds_block(at[0], at[2]) {
            return;
        }
        let Some(playing) = self.players.get_mut(&id) else {
            return;
        };
        if playing.player.game_mode == GameType::Spectator
            || !playing.reaches_to_use(&bounds, BEYOND)
        {
            return;
        }
        // The client has milked, sheared or fed by itself: everything is sent back.
        playing.answer_use(offhand, None, None);
        let slot = playing.hand_slot(offhand);
        let stack = playing.held(offhand);
        if let Some(stack) = &stack {
            if playing.cooling_down(stack) {
                return;
            }
            // An egg of its kind comes before anything else the creature does with what is used.
            if self.young_from_egg(target, stack) {
                self.use_up(id, slot);
                // `SUCCESS_SERVER`.
                self.swing_arm_of_all(id, offhand);
                return;
            }
            if self.barter_with(id, target, stack, slot) {
                self.swing_arm_of_all(id, offhand);
                return;
            }
            if self.light_creeper(id, target, stack, slot) {
                // Its client swings by itself; the others are told.
                self.swing_arm(id, offhand);
                return;
            }
        }
        if self.trade_with(id, target, offhand) {
            return;
        }
        if self.tend_saddle(id, target, offhand, stack.as_ref()) {
            return;
        }
        let Some(stack) = stack else {
            return;
        };
        if self.tend_wool(id, target, offhand, &stack) {
            return;
        }
        let Some(playing) = self.players.get_mut(&id) else {
            return;
        };
        if !food.is_some_and(|food| item_tagged(stack.kind.item, food)) {
            return;
        }
        let by = playing.uuid;
        let Some(mob) = self.entities.store.get_mut::<Mob>(target) else {
            return;
        };
        let Some(fed) = mob.feed(by) else {
            return;
        };
        self.use_up(id, slot);
        match fed {
            Fed::InLove => {
                let event = EntityEvent {
                    entity_id: target,
                    event: HEARTS,
                };
                self.send_to_viewers(target, &Clientbound::EntityEvent(event));
                self.sound_eating(target);
                // The client leaves the swing to the server.
                self.swing_arm_of_all(id, offhand);
            }
            Fed::Grew => {
                self.sound_eating(target);
                self.swing_arm(id, offhand);
            }
        }
    }

    /// `Creeper.mobInteract`: flint and steel or a fire charge lights the fuse for good.
    fn light_creeper(&mut self, id: i32, target: i32, stack: &Stack, slot: usize) -> bool {
        let Some(mob) = self.entities.store.get_mut::<Mob>(target) else {
            return false;
        };
        if !mob.creeper() || !item_tagged(stack.kind.item, "minecraft:creeper_igniters") {
            return false;
        }
        mob.set_tag("ignited", Tag::Byte(1));
        let (at, source) = (mob.position, mob.species.category.sound_source());
        let sound = if stack.kind.item == Item::FIRE_CHARGE {
            SoundEvent::ITEM_FIRECHARGE_USE
        } else {
            SoundEvent::ITEM_FLINTANDSTEEL_USE
        };
        let pitch = self.entities.random.next_float() * 0.4 + 0.8;
        // The one who lights it plays the sound itself.
        self.play_sound(Some(id), at, i32::from(sound.id()), source, 1.0, pitch);
        if stack.kind.item == Item::FIRE_CHARGE {
            self.use_up(id, slot);
        } else {
            self.damage_item(id, slot, 1);
        }
        true
    }

    /// `Villager.mobInteract`: a young one, and one without offers clicked with the main hand,
    /// shake their heads and say no; the others show what they trade.
    fn trade_with(&mut self, id: i32, target: i32, offhand: bool) -> bool {
        let Some(mob) = self.entities.store.get::<Mob>(target) else {
            return false;
        };
        if !mob.villager() || mob.asleep.is_some() || self.has_customer(target) {
            return false;
        }
        let young = mob.baby();
        if !young {
            // Either hand makes the offers of one which has none yet, and opens the window.
            if self.offers(target) {
                self.start_trading(id, target);
                return true;
            }
            if offhand {
                return true;
            }
        }
        let Some(mob) = self.entities.store.get_mut::<Mob>(target) else {
            return false;
        };
        mob.shake_head();
        let pitch = mob.voice_pitch();
        let (at, volume) = (mob.position, mob.species.volume);
        let source = mob.species.category.sound_source();
        let sound = i32::from(SoundEvent::ENTITY_VILLAGER_NO.id());
        self.creature_sound(id, at, sound, source, (volume, pitch));
        if young {
            // Its client swings by itself; the others are told.
            self.swing_arm(id, offhand);
        }
        true
    }

    /// Whether the villager `id` has something to trade (`AbstractVillager.getOffers`): the
    /// first to ask draws its offers, of its profession and level alone, into its `Offers`.
    fn offers(&mut self, id: i32) -> bool {
        let Some(mob) = self.entities.store.get::<Mob>(id) else {
            return false;
        };
        if let Some(offers) = mob.tag("Offers") {
            let Tag::Compound(offers) = offers else {
                return false;
            };
            return matches!(offers.get("Recipes"), Some(Tag::List(all)) if !all.is_empty());
        }
        // One without trades of its own keeps no `Offers` here.
        let Some(drawn) = self.draw_offers(id) else {
            return false;
        };
        let any = !drawn.is_empty();
        let mut offers = Compound::new();
        if any {
            offers.insert("Recipes", Tag::List(drawn));
        }
        if let Some(mob) = self.entities.store.get_mut::<Mob>(id) {
            mob.set_tag("Offers", Tag::Compound(offers));
        }
        any
    }

    /// The offers of the profession and level of the villager `id`, drawn anew; `None` if it
    /// has no trades.
    pub(super) fn draw_offers(&mut self, id: i32) -> Option<Vec<Tag>> {
        let [kind, job, level] = self.entities.store.get::<Mob>(id)?.villager_data();
        let kind = u16::try_from(kind).ok().and_then(VillagerType::from_id)?;
        let job = u16::try_from(job)
            .ok()
            .and_then(VillagerProfession::from_id)?;
        let set = trade_set(job.name(), level)?;
        let loot = &mut self.loot;
        let random = loot.sequences.get(&set.sequence, loot.world_seed);
        let offers = set.offers(kind.name(), random);
        Some(offers.iter().map(Offer::save).collect())
    }

    /// `playEatingSound`, in the voice and at the pitch of the one fed: all hear it.
    fn sound_eating(&mut self, id: i32) {
        let Some(mob) = self.entities.store.get_mut::<Mob>(id) else {
            return;
        };
        let Some(sound) = mob.voice().and_then(|voice| voice.eat) else {
            return;
        };
        let pitch = mob.voice_pitch();
        let (at, volume) = (mob.position, mob.species.volume);
        let source = mob.species.category.sound_source();
        self.creature_sound(id, at, i32::from(sound.id()), source, (volume, pitch));
    }

    /// The happy particles of the young ones which were fed (`AgeableMob.aiStep`).
    pub(in crate::game) fn show_growth(&mut self) {
        let growing: Vec<i32> = self
            .mobs()
            .iter()
            .filter(|mob| mob.shows_growth)
            .map(|mob| mob.id)
            .collect();
        let Some(kind) = ParticleType::REGISTRY.id("minecraft:happy_villager") else {
            return;
        };
        for id in growing {
            let Some(mob) = self.entities.store.get_mut::<Mob>(id) else {
                continue;
            };
            // Shown once, also where the creature does not tick again for a while.
            mob.shows_growth = false;
            let [x, y, z] = mob.somewhere();
            let packet = Clientbound::LevelParticles(LevelParticles {
                particle: Particle {
                    kind: i32::from(kind),
                    data: ParticleData::None,
                },
                override_limiter: false,
                always_show: false,
                x,
                y,
                z,
                x_dist: 0.0,
                y_dist: 0.0,
                z_dist: 0.0,
                x_speed: 0.0,
                y_speed: 0.0,
                z_speed: 0.0,
                count: VarInt(1),
                randomization: VarInt(0),
            });
            let players = self.players.keys().copied().collect();
            self.show_particles(&packet, [x, y, z], false, players);
        }
    }
}

#[cfg(test)]
mod tests;
