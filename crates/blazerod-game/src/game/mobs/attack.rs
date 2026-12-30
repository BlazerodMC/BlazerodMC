//! What the tick of the creatures noted of their fights: the blows on players
//! (`Mob.doHurtTarget`) and the calls for help (`HurtByTargetGoal.alertOthers`).

use blazerod_data::synced::DAMAGE_TYPE;
use blazerod_data::{EntityType, MobEffect};
use blazerod_nbt::Tag;
use blazerod_protocol::VarInt;
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::entity::{Hand, SwingAnimation, SwingKind};
use blazerod_world::save::Difficulty;
use blazerod_worldgen::random::RandomSource;

use super::super::Game;
use super::super::damage::Placed;
use super::super::entities::MIN_Y;
use crate::effect::Instance;
use crate::game::commands::kill::mob_name;
use crate::mob::Mob;

/// `getCurrentSwingDuration` of an empty hand.
const SWING: i32 = 6;
/// How far up and down the others are called (`ALERT_RANGE_Y`).
const ALERT_HEIGHT: f64 = 10.0;

impl Game {
    pub(in crate::game) fn mob_attacks(&mut self) {
        let found: Vec<i32> = self
            .mobs()
            .iter()
            .filter(|mob| mob.hunt.blow.is_some() || mob.hunt.alarm.is_some())
            .map(|mob| mob.id)
            .collect();
        for id in found {
            let Some(mob) = self.entities.store.get_mut::<Mob>(id) else {
                continue;
            };
            let (blow, alarm) = (mob.hunt.blow.take(), mob.hunt.alarm.take());
            if let Some(by) = alarm {
                self.call_for_help(id, by);
            }
            if let Some(player) = blow {
                self.strike_player(id, player);
            }
        }
    }

    /// The others of its kind around who have no target take its attacker.
    fn call_for_help(&mut self, id: i32, attacker: i32) {
        let Some(mob) = self.mobs().get(id) else {
            return;
        };
        let (kind, [x, y, z]) = (mob.species.kind, mob.position);
        let range = mob.value(
            "minecraft:follow_range",
            mob.species.follow_range,
            [0.0, 2048.0],
        );
        let min = [x - range, y - ALERT_HEIGHT, z - range];
        let max = [x + 1.0 + range, y + 1.0 + ALERT_HEIGHT, z + 1.0 + range];
        let chunk = |at: f64| (at.floor() as i32) >> 4;
        // Only the chunks of the box are looked at, not every creature. A box may stick out of
        // its chunk.
        for cx in chunk(min[0] - 1.0)..=chunk(max[0] + 1.0) {
            for cz in chunk(min[2] - 1.0)..=chunk(max[2] + 1.0) {
                for at in self.entities.store.in_chunk([cx, cz]) {
                    let Some(other) = self.entities.store.at_mut::<Mob>(at) else {
                        continue;
                    };
                    let bounds = other.body.bounds();
                    let inside = (0..3).all(|a| bounds.min[a] < max[a] && bounds.max[a] > min[a]);
                    let free = other.species.kind == kind && other.id != id && !other.dead();
                    if inside && free && other.hunt.target.is_none() {
                        other.call(attacker);
                    }
                }
            }
        }
    }

    /// `CaveSpider.doHurtTarget`: none on easy, longer on hard.
    fn poison(&mut self, player: i32) {
        let seconds = match self.rules.difficulty {
            Difficulty::Normal => 7,
            Difficulty::Hard => 15,
            Difficulty::Peaceful | Difficulty::Easy => return,
        };
        self.add_effect(player, MobEffect::POISON, Instance::new(seconds * 20, 0));
    }

    /// The arm swings, the player is hurt, and may catch the fire of the one who struck.
    fn strike_player(&mut self, id: i32, player: i32) {
        let Some(mob) = self.mobs().get(id) else {
            return;
        };
        let (at, damage, burning) = (mob.position, mob.attack_damage(), mob.fire > 0);
        let venomous = mob.species.kind == EntityType::CAVE_SPIDER;
        let empty_handed = !matches!(
            mob.tag("equipment"),
            Some(Tag::Compound(worn)) if worn.get("mainhand").is_some()
        );
        let name = mob_name(mob);
        let swing = Clientbound::SwingAnimation(SwingAnimation {
            entity_id: VarInt(id),
            hand: Hand::Main,
            kind: SwingKind::Whack,
            duration: VarInt(SWING),
        });
        self.send_to_viewers(id, &swing);
        let Some(kind) = DAMAGE_TYPE.registry.id("minecraft:mob_attack") else {
            return;
        };
        let placed = Placed {
            at: Some(at),
            cause: Some((id, name)),
            creature: true,
            no_projectile: true,
        };
        if !self.damaged_from(player, kind, damage, None, None, placed) {
            return;
        }
        if venomous {
            self.poison(player);
        }
        if !burning {
            return;
        }
        let hard = self.effective_difficulty([at[0], at[1].max(f64::from(MIN_Y)), at[2]]);
        if empty_handed && self.entities.random.next_float() < hard * 0.3 {
            let ticks = 2 * hard as i32 * 20;
            if let Some(playing) = self.players.get_mut(&player) {
                playing.ignite(ticks);
            }
        }
    }
}

#[cfg(test)]
mod tests;
