//! What silverfish do to the world (`Silverfish`), and what makes one appear besides spawners:
//! an infested block which breaks (`InfestedBlock.spawnAfterBreak`) and the Infested effect
//! (`InfestedMobEffect`).

use blazerod_data::{MobEffect, SoundEvent};
use blazerod_protocol::BlockPos;
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::clientbound::EntityEvent;
use blazerod_worldgen::mth::{cos, sin};
use blazerod_worldgen::random::{LegacyRandom, RandomSource};

use super::super::Game;
use super::super::posture::size;
use crate::body::cell;
use crate::collision::BlockView;
use crate::loot::{Broken, Cause};
use crate::mob::silverfish::{News, host, infested};
use crate::mob::{Mob, SILVERFISH};
use crate::world_change::UPDATE_ALL;

/// The entity event of the puff of smoke of a new creature (`spawnAnim`).
const PUFF: i8 = 20;
/// How far it looks for the others: up and down, then sideways.
const WAKES: (i32, i32) = (5, 10);

/// 0, then 1, -1, 2, -2... up to `far`.
fn around(far: i32) -> impl Iterator<Item = i32> {
    std::iter::once(0).chain((1..=far).flat_map(|by| [by, -by]))
}

/// The turns of those which a hurt lets out: one time in ten, one or two, each within a quarter
/// turn of where the victim looks.
fn let_out(random: &mut LegacyRandom) -> Vec<f32> {
    if random.next_float() > 0.1 {
        return Vec::new();
    }
    let count = 1 + random.next_int_bounded(2);
    let quarter = std::f32::consts::FRAC_PI_2;
    let turn = |_| random.next_float() * (quarter - -quarter) + -quarter;
    (0..count).map(turn).collect()
}

/// The speed one leaves with: a third of the look of the victim, turned by `turn`.
fn leap(yaw: f32, pitch: f32, turn: f32) -> [f64; 3] {
    let (yaw, pitch) = (yaw.to_radians(), pitch.to_radians());
    let flat = cos(pitch) * 0.3;
    let (x, z) = (-sin(yaw) * flat, cos(yaw) * flat);
    let y = -sin(pitch) * 0.3 * 1.5;
    let (sine, cosine) = turn.sin_cos();
    [x * cosine + z * sine, y, z * cosine - x * sine].map(f64::from)
}

impl Game {
    pub(in crate::game) fn silverfish_news(&mut self, id: i32, news: News) {
        match news {
            News::Wake => self.wake_friends(id),
            News::Hide(at) => self.hide_in(id, at),
        }
    }

    /// The stone at `at` takes the silverfish in.
    fn hide_in(&mut self, id: i32, at: [i32; 3]) {
        let [x, y, z] = at;
        let state = self.chunks.block_state(x, y, z);
        let Some((state, into)) = state.and_then(|state| Some((state, infested(state.block())?)))
        else {
            return;
        };
        let hidden = into.default_state().with_properties_of(state);
        self.chunks.change_block(at, hidden, UPDATE_ALL);
        self.puff(id);
        self.remove_entities(&[id]);
    }

    /// Breaks the infested blocks around it, which lets the others out, or without
    /// `mob_griefing` turns them back into stone: one after another, at each a coin to stop.
    fn wake_friends(&mut self, id: i32) {
        let Some(mob) = self.mobs().get(id).filter(|mob| !mob.dead()) else {
            return;
        };
        let [x, y, z] = cell(mob.position);
        let griefs = self.game_rules.values.mob_griefing;
        for up in around(WAKES.0) {
            for east in around(WAKES.1) {
                for south in around(WAKES.1) {
                    let at = [x + east, y + up, z + south];
                    let state = self.chunks.block_state(at[0], at[1], at[2]);
                    let Some(state) = state else {
                        continue;
                    };
                    let Some(back) = host(state.block()) else {
                        continue;
                    };
                    if griefs {
                        self.destroy_by_command(at);
                    } else {
                        let back = back.default_state().with_properties_of(state);
                        self.chunks.change_block(at, back, UPDATE_ALL);
                    }
                    let mob = self.entities.store.get_mut::<Mob>(id);
                    if mob.is_none_or(|mob| mob.ai.random.next_bool()) {
                        return;
                    }
                }
            }
        }
    }

    fn puff(&mut self, id: i32) {
        let event = EntityEvent {
            entity_id: id,
            event: PUFF,
        };
        self.send_to_viewers(id, &Clientbound::EntityEvent(event));
    }

    /// A silverfish as something which is not a spawner makes it: with no draw of its own.
    fn silverfish_at(&mut self, at: [f64; 3]) -> Mob {
        let uuid = self.random_uuid();
        self.last_entity_id += 1;
        Mob::new(&SILVERFISH, self.last_entity_id, uuid, at)
    }

    /// An infested block which breaks without silk touch lets its silverfish out, under
    /// `block_drops` (`#prevents_infested_spawns`).
    pub(in crate::game) fn infestation(&mut self, pos: BlockPos, broken: &Broken) {
        let silk = match broken.cause {
            Cause::Player(tool) => {
                let mut held = tool.enchantments.iter();
                held.any(|e| e.0 == "minecraft:silk_touch")
            }
            _ => false,
        };
        if host(broken.state.block()).is_none() || !self.loot.block_drops || silk {
            return;
        }
        let at = [pos.x, pos.y, pos.z].map(f64::from);
        let mob = self.silverfish_at([at[0] + 0.5, at[1], at[2] + 0.5]);
        let id = mob.id;
        self.add_entity(mob);
        self.puff(id);
    }

    /// The Infested effect of a creature which was just hurt.
    pub(in crate::game) fn infested_mob(&mut self, id: i32) {
        let Some(mob) = self.entities.store.get_mut::<Mob>(id) else {
            return;
        };
        if mob.effects.get(MobEffect::INFESTED).is_none() {
            return;
        }
        let turns = let_out(&mut mob.ai.random);
        let [x, y, z] = mob.position;
        let middle = [x, y + f64::from(mob.dimensions()[1]) / 2.0, z];
        let (yaw, pitch) = (mob.yaw, mob.pitch);
        self.come_out(middle, yaw, pitch, &turns);
    }

    /// The same for a player.
    pub(in crate::game) fn infested_player(&mut self, id: i32) {
        let Some(playing) = self.players.get(&id) else {
            return;
        };
        if playing.player.effects.get(MobEffect::INFESTED).is_none() {
            return;
        }
        let player = &playing.player;
        let [x, y, z] = player.position;
        let height = size(playing.body.pose, player.scale).height;
        let middle = [x, y + f64::from(height) / 2.0, z];
        let (yaw, pitch) = (player.yaw, player.pitch);
        let turns = let_out(&mut self.entities.random);
        self.come_out(middle, yaw, pitch, &turns);
    }

    fn come_out(&mut self, at: [f64; 3], yaw: f32, pitch: f32, turns: &[f32]) {
        for &turn in turns {
            let mut mob = self.silverfish_at(at);
            mob.yaw = self.entities.random.next_float() * 360.0;
            mob.head_yaw = mob.yaw;
            mob.velocity = leap(yaw, pitch, turn);
            let (id, source) = (mob.id, mob.species.category.sound_source());
            self.add_entity(mob);
            let sound = i32::from(SoundEvent::ENTITY_SILVERFISH_HURT.id());
            self.creature_sound(id, at, sound, source, (1.0, 1.0));
        }
    }
}

#[cfg(test)]
mod tests;
