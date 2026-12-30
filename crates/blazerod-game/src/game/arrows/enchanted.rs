//! What the enchantments of a bow do where an arrow arrives: Flame and Punch
//! (`AbstractArrow.onHitEntity`, `doKnockback`).

use crate::arrow::Arrow;
use crate::entities::Of;
use crate::game::Game;
use crate::mob::Mob;
use crate::player::index_of;
use crate::tool;

/// The ticks of fire a burning arrow gives: 5 seconds.
const SETS_ALIGHT: i32 = 100;

/// The level of Punch of the weapon `arrow` left.
pub(super) fn punch_of(arrow: &Arrow) -> i32 {
    tool::enchantment(arrow.weapon.as_ref(), "minecraft:punch")
}

impl Game {
    /// Sets `target` alight and tells the fire it had.
    pub(super) fn set_ablaze(&mut self, target: i32) -> Option<i32> {
        if let Some(playing) = self.players.get_mut(&target) {
            let before = playing.player.fire_ticks;
            playing.ignite(SETS_ALIGHT);
            return Some(before);
        }
        let mob = self.entities.store.get_mut::<Mob>(target)?;
        let before = mob.fire;
        mob.ignite(SETS_ALIGHT);
        Some(before)
    }

    pub(super) fn restore_fire(&mut self, target: i32, ticks: i32) {
        if let Some(playing) = self.players.get_mut(&target) {
            playing.set_fire(ticks);
        } else if let Some(mob) = self.entities.store.get_mut::<Mob>(target) {
            mob.set_fire(ticks);
        }
    }

    /// `doKnockback`: Punch pushes `target` on along the flight, 0.6 a level, and up a little.
    pub(super) fn punch_back(&mut self, target: i32, [vx, _, vz]: [f64; 3], level: i32) {
        let length = (vx * vx + vz * vz).sqrt();
        let resisted = |resistance: f64| {
            let strength = f64::from(level as f32) * 0.6 * (1.0 - resistance).max(0.0);
            // `Vec3.normalize` has no direction for what hardly moves.
            (length >= f64::from(1.0e-5_f32) && strength > 0.0)
                .then(|| [vx / length * strength, vz / length * strength])
        };
        if let Some(playing) = self.players.get_mut(&target) {
            let resistance = playing
                .player
                .value(const { index_of("minecraft:knockback_resistance") });
            if let Some([x, z]) = resisted(resistance) {
                let [a, b, c] = playing.body.velocity;
                playing.body.push_to([a + x, b + 0.1, c + z]);
                playing.body.pushed = true;
            }
        } else if let Some(mob) = self.entities.store.get_mut::<Mob>(target) {
            let resistance = mob.value("minecraft:knockback_resistance", 0.0, [0.0, 1.0]);
            if let Some([x, z]) = resisted(resistance) {
                let [a, b, c] = mob.velocity;
                mob.body.push_to([a + x, b + 0.1, c + z]);
                mob.needs_sync = true;
            }
        }
    }

    /// Rain puts a burning arrow out (`isInWaterOrRain`); water does in its own tick.
    pub(in crate::game) fn douse_arrows(&mut self) {
        if !self.is_raining() {
            return;
        }
        let arrows: Of<'_, Arrow> = self.entities.store.of();
        let burning = arrows.iter().filter(|arrow| arrow.fire > 0);
        let wet = burning.filter(|arrow| {
            let at = arrow.position.map(|c| c.floor() as i32);
            self.is_raining_at(at)
        });
        let wet: Vec<i32> = wet.map(|arrow| arrow.id).collect();
        for id in wet {
            if let Some(arrow) = self.entities.store.get_mut::<Arrow>(id) {
                (arrow.fire, arrow.dirty) = (0, true);
            }
        }
    }
}
