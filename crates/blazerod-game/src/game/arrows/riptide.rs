//! Riptide (`TridentItem.releaseUsing`, `LivingEntity.checkAutoSpinAttack`): who is wet lets go of
//! the trident and goes with it, spinning, and hits the first creature in the way. The client moves
//! itself; the server follows, shows the spin and strikes.

use blazerod_data::SoundEvent;
use blazerod_worldgen::mth::{cos, sin};

use super::PLAYERS_SOURCE;
use crate::entity_data::LIVING_FLAGS;
use crate::game::movement::Terrain;
use crate::game::{Game, Playing};
use blazerod_world::save::GameType;

/// The ticks a spin lasts, what it hits with, and its bit in the flags of the living.
const TICKS: i32 = 20;
pub(in crate::game) const SPIN_DAMAGE: f32 = 8.0;
const SPINNING: u8 = 4;

#[derive(Debug, Clone, Copy)]
pub(in crate::game) struct Spin {
    ticks: i32,
    /// The slot of the trident.
    pub(in crate::game) slot: usize,
}

impl Playing {
    /// The bit of the spin, which the other flags leave alone.
    pub(in crate::game) fn spinning(&self) -> u8 {
        match self.spin {
            Some(_) => SPINNING,
            None => 0,
        }
    }

    fn show_spin(&mut self) {
        let flags = self.body.data.byte(LIVING_FLAGS) & !SPINNING | self.spinning();
        self.body.data.set_byte(LIVING_FLAGS, flags);
    }
}

impl Game {
    fn drenched(&self, id: i32) -> bool {
        let Some(playing) = self.players.get(&id) else {
            return false;
        };
        // `isInWaterOrRain`: it may rain at the feet or at the head.
        let bounds = playing.bounds();
        let [x, y, z] = playing.player.position;
        let rained = |height: f64| {
            let cell = [x, height, z].map(|c| c.floor() as i32);
            self.is_raining_at(cell)
        };
        playing.body.wet.water || rained(y) || rained(bounds.max[1])
    }

    /// The release of a trident with `level` of Riptide.
    pub(super) fn launch(&mut self, id: i32, slot: usize, level: i32) {
        if !self.drenched(id) {
            return;
        }
        self.damage_item(id, slot, 1);
        let Some(playing) = self.players.get_mut(&id) else {
            return;
        };
        // `trident_spin_attack_strength`: 1.5, and 0.75 for each level above the first.
        let strength = 1.5 + 0.75 * (level - 1) as f32;
        let turn = std::f32::consts::PI / 180.0;
        let (yaw, pitch) = (playing.player.yaw * turn, playing.player.pitch * turn);
        let way = [-sin(yaw) * cos(pitch), -sin(pitch), cos(yaw) * cos(pitch)];
        let length = way.iter().map(|v| v * v).sum::<f32>().sqrt();
        for (speed, part) in playing.body.velocity.iter_mut().zip(way) {
            *speed += f64::from(part * (strength / length));
        }
        playing.spin = Some(Spin { ticks: TICKS, slot });
        playing.show_spin();
        if playing.player.on_ground {
            playing.hop(&self.chunks, &mut self.collider);
        }
        let at = playing.player.position;
        let sound = match level {
            1 => SoundEvent::ITEM_TRIDENT_RIPTIDE_1,
            2 => SoundEvent::ITEM_TRIDENT_RIPTIDE_2,
            _ => SoundEvent::ITEM_TRIDENT_RIPTIDE_3,
        };
        let sound = i32::from(sound.id());
        self.play_entity_sound(None, id, at, sound, PLAYERS_SOURCE, 1.0, 1.0);
    }

    /// A tick of each player: how wet they are, and their spin.
    pub(in crate::game) fn tick_riptide(&mut self, id: i32) {
        let drenched = self.drenched(id);
        let Some(playing) = self.players.get_mut(&id) else {
            return;
        };
        playing.drenched = drenched;
        let Some(mut spin) = playing.spin else {
            return;
        };
        spin.ticks -= 1;
        playing.spin = Some(spin);
        let around = playing.bounds();
        let touches = |min: [f64; 3], max: [f64; 3]| {
            (0..3).all(|a| min[a] < around.max[a] && max[a] > around.min[a])
        };
        let player = self.players.iter().find(|&(&other, them)| {
            let bounds = them.bounds();
            other != id
                && them.player.game_mode != GameType::Spectator
                && them.player.health > 0.0
                && touches(bounds.min, bounds.max)
        });
        let met = player.map(|(&other, _)| other).or_else(|| {
            let mut mobs = self.mobs().iter();
            let mob = mobs.find(|mob| {
                let bounds = mob.body.bounds();
                mob.health > 0.0 && touches(bounds.min, bounds.max)
            });
            mob.map(|mob| mob.id)
        });
        if let Some(target) = met {
            let weapon = self.players.get_mut(&id).and_then(|playing| {
                match &playing.player.inventory_mut().slots[spin.slot] {
                    crate::inventory::Slot::Stack(stack) => Some(stack.clone()),
                    _ => None,
                }
            });
            self.attack(id, target, weapon.as_ref());
        }
        let Some(playing) = self.players.get_mut(&id) else {
            return;
        };
        if met.is_some() {
            playing.body.velocity = playing.body.velocity.map(|v| v * -0.2);
        }
        if met.is_some() || spin.ticks <= 0 {
            playing.spin = None;
            playing.show_spin();
            // `updatePlayerPose` follows in the same tick: both go in one packet.
            playing.settle_pose(Terrain {
                chunks: &self.chunks,
                collider: &mut self.collider,
                load: &mut self.load,
                check_movement: self.movement_check,
            });
        }
    }
}
