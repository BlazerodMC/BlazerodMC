//! What hurts a player where their head and body are: the air under water, a wall, the world
//! border and the void (`LivingEntity.baseTick`, `Entity.checkBelowWorld`).

use blazerod_data::{Block, Item, MobEffect};
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::clientbound::EntityEvent;
use blazerod_protocol::play::entity::{EntityValue, Pose};
use blazerod_world::save::GameType;
use blazerod_worldgen::random::RandomSource;

use super::Game;
use super::hazards::{lava, liquid_over};
use super::movement::{View, cell};
use super::posture;
use super::prediction::chunk_of;
use crate::collision::Bounds;
use crate::effect::Instance;
use crate::entity_data::AIR;
use crate::player::{HEAD_SLOT, MAX_AIR, index_of};

/// What one breath out of water gives back.
const REFILL: i32 = 4;
/// The air at which a player drowns once.
const DROWNS: i32 = -20;
/// The entity event of the bubbles of drowning.
const DROWN_EVENT: i8 = 67;
/// Half the width of the box of the eyes: 0.8 of that of a player.
const EYE_HALF: f64 = 0.24;
/// How far under the world the void starts.
const VOID_DEPTH: i32 = 64;
impl Game {
    /// `checkBelowWorld`, which spares nobody.
    pub(super) fn fall_out_of_world(&mut self, id: i32) {
        let Some(playing) = self.players.get(&id) else {
            return;
        };
        let at = playing.player.position;
        let [x, y, z] = cell(at);
        let Some(chunk) = self
            .chunks
            .get(chunk_of(blazerod_protocol::BlockPos { x, y, z }))
        else {
            return;
        };
        if at[1] < f64::from(chunk.chunk.min_y() - VOID_DEPTH) {
            self.hurt(id, "minecraft:out_of_world", 4.0);
        }
    }

    /// The head in a wall, else the body past the border, then the air.
    pub(super) fn breathe(&mut self, id: i32) {
        let alive = |playing: &super::Playing| playing.player.health > 0.0;
        if !self.players.get(&id).is_some_and(alive) {
            return;
        }
        if self.in_wall(id) {
            self.hurt(id, "minecraft:in_wall", 1.0);
        } else if let Some(damage) = self.past_border(id) {
            self.hurt(id, "minecraft:outside_border", damage);
        }
        self.air(id);
    }

    /// `isInWall`: a block which suffocates is where the eyes are.
    fn in_wall(&mut self, id: i32) -> bool {
        let Some(playing) = self.players.get(&id) else {
            return false;
        };
        // A spectator passes through walls, and a sleeper is spared.
        if playing.player.game_mode == GameType::Spectator || playing.body.pose == Pose::Sleeping {
            return false;
        }
        let [x, y, z] = playing.player.position;
        let eye = y + f64::from(posture::size(playing.body.pose).1);
        let mover = playing.mover();
        let low = [x - EYE_HALF, eye - 5.0e-7, z - EYE_HALF];
        let high = [x + EYE_HALF, eye + 5.0e-7, z + EYE_HALF];
        let view = View::new(&self.chunks);
        let ([x0, row, z0], [x1, _, z1]) = (cell(low), cell(high));
        (x0..=x1).any(|x| {
            (z0..=z1).any(|z| {
                if !view.state([x, row, z]).suffocating() {
                    return false;
                }
                // The part of the eyes in this cell.
                let within = Bounds {
                    min: [low[0].max(x.into()), low[1], low[2].max(z.into())],
                    max: [
                        high[0].min(f64::from(x) + 1.0),
                        high[1],
                        high[2].min(f64::from(z) + 1.0),
                    ],
                };
                self.collider.touches(&view, mover, within)
            })
        })
    }

    /// The damage of being further past the border than its safe zone.
    fn past_border(&self, id: i32) -> Option<f32> {
        let playing = self.players.get(&id)?;
        let [x, _, z] = playing.player.position;
        // `Avatar.POSES`: only a sleeper is narrower.
        let width: f32 = match playing.body.pose {
            Pose::Sleeping => 0.2,
            _ => 0.6,
        };
        let half = f64::from(width / 2.0);
        self.border.damage([x, z], half)
    }

    /// `turtleHelmetTick`: out of water, the helmet keeps ten seconds of water breathing ready.
    fn turtle_helmet(&mut self, id: i32) {
        let wears = |playing: &super::Playing| playing.player.wears(HEAD_SLOT, Item::TURTLE_HELMET);
        if self.players.get(&id).is_some_and(wears) {
            let mut breathing = Instance::new(200, 0);
            breathing.visible = false;
            self.add_effect(id, MobEffect::WATER_BREATHING, breathing);
        }
    }

    /// The air of a player: lost under water, given back out of it.
    fn air(&mut self, id: i32) {
        let Some(playing) = self.players.get(&id) else {
            return;
        };
        let player = &playing.player;
        let [x, y, z] = player.position;
        let eye = y + f64::from(posture::size(playing.body.pose).1);
        let view = View::new(&self.chunks);
        let at = cell([x, eye, z]);
        let eyes_in_water = liquid_over(&view, at, eye).is_some_and(|liquid| !lava(liquid));
        let under_water = eyes_in_water && view.state(at).block() != Block::BUBBLE_COLUMN;
        let has = |effect| player.effects.get(effect).is_some();
        let water_breathing = has(MobEffect::WATER_BREATHING) || has(MobEffect::CONDUIT_POWER);
        let nautilus = has(MobEffect::BREATH_OF_THE_NAUTILUS);
        let drowns = under_water && !water_breathing && !nautilus && !player.abilities.invulnerable;
        // The breath of the nautilus alone keeps the air as it is under water.
        let refills = !drowns && (!under_water || !nautilus || water_breathing);
        let bonus = player.value(const { index_of("minecraft:oxygen_bonus") });
        let before = player.air;
        let mut air = before;
        if drowns {
            // Respiration spares a breath now and then.
            let spared = bonus > 0.0 && self.entities.random.next_double() >= 1.0 / (bonus + 1.0);
            // A file may hold any number.
            air = air.saturating_sub(i32::from(!spared));
        } else if refills && air < MAX_AIR {
            air = air.saturating_add(REFILL).min(MAX_AIR);
        }
        let drowned = drowns && air <= DROWNS;
        if drowned {
            air = 0;
        }
        let Some(playing) = self.players.get_mut(&id) else {
            return;
        };
        if air != before {
            playing.player.air = air;
            playing.body.data.set(AIR, EntityValue::Int(air));
        }
        if drowned {
            let event = EntityEvent {
                entity_id: id,
                event: DROWN_EVENT,
            };
            self.show_to_viewers_and_self(id, Clientbound::EntityEvent(event));
            self.hurt(id, "minecraft:drown", 2.0);
        }
        if !eyes_in_water {
            self.turtle_helmet(id);
        }
    }
}

#[cfg(test)]
mod tests;
