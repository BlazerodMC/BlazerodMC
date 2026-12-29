//! Hunger and natural healing (`FoodData`, `ServerPlayer.tickRegeneration`), and what exhausts.
//!
//! Sprinting at 6 food or less is refused by the client alone: the server only tells the food.

use blazerod_nbt::Tag;
use blazerod_protocol::play::entity::EntityValue;
use blazerod_world::save::Difficulty;

use super::Game;
use crate::entity_data::HEALTH;
use crate::player::Player;

const MAX_FOOD: i32 = 20;
/// `FoodData.addExhaustion` keeps no more than this.
const MOST_EXHAUSTION: f32 = 40.0;
/// The exhaustion that costs a point of saturation, or else of food.
const EXHAUSTION_DROP: f32 = 4.0;

impl Player {
    /// `causeFoodExhaustion`: nothing tires who cannot be hurt.
    pub(super) fn exhaust(&mut self, amount: f32) {
        if !self.abilities.invulnerable {
            self.add_exhaustion(amount);
        }
    }

    /// `FoodData.addExhaustion`.
    fn add_exhaustion(&mut self, amount: f32) {
        // `Math.min`, which keeps a NaN read from the file, unlike `f32::min`.
        let sum = self.exhaustion + amount;
        self.exhaustion = if sum > MOST_EXHAUSTION {
            MOST_EXHAUSTION
        } else {
            sum
        };
    }

    /// `FoodData.add`: the food up to 20, the saturation up to the food.
    pub fn eat(&mut self, nutrition: i32, saturation: f32) {
        self.food = nutrition.saturating_add(self.food).clamp(0, MAX_FOOD);
        self.saturation = (saturation + self.saturation).clamp(0.0, self.food as f32);
    }

    /// `LivingEntity.heal`: not for the dead.
    pub(super) fn heal(&mut self, amount: f32) {
        if self.health > 0.0 {
            self.health = (self.health + amount).clamp(0.0, self.max_health);
        }
    }

    fn can_heal(&self) -> bool {
        self.health > 0.0 && self.health < self.max_health
    }

    /// `ServerPlayer.tickRegeneration`, in peaceful; `ticks` of the player.
    fn regenerate(&mut self, ticks: u32, difficulty: Difficulty, natural: bool) {
        if difficulty != Difficulty::Peaceful || !natural {
            return;
        }
        if ticks % 20 == 0 {
            self.heal(1.0);
            if self.saturation < 20.0 {
                self.saturation += 1.0;
            }
        }
        if ticks % 10 == 0 && self.food < MAX_FOOD {
            self.food = self.food.saturating_add(1);
        }
    }

    /// `FoodData.tick`; whether the player starves this time.
    fn tick_food(&mut self, difficulty: Difficulty, natural: bool) -> bool {
        if self.exhaustion > EXHAUSTION_DROP {
            self.exhaustion -= EXHAUSTION_DROP;
            if self.saturation > 0.0 {
                self.saturation = (self.saturation - 1.0).max(0.0);
            } else if difficulty != Difficulty::Peaceful {
                self.food = self.food.saturating_sub(1).max(0);
            }
        }
        let saturated = self.saturation > 0.0 && self.food >= MAX_FOOD;
        let heals = natural && self.can_heal() && (saturated || self.food >= 18);
        if !heals && self.food > 0 {
            self.food_timer = 0;
            return false;
        }
        self.food_timer = self.food_timer.saturating_add(1);
        if heals && saturated {
            if self.food_timer >= 10 {
                let spent = self.saturation.min(6.0);
                self.heal(spent / 6.0);
                self.add_exhaustion(spent);
                self.food_timer = 0;
            }
        } else if self.food_timer >= 80 {
            self.food_timer = 0;
            if !heals {
                return self.health > 10.0
                    || difficulty == Difficulty::Hard
                    || self.health > 1.0 && difficulty == Difficulty::Normal;
            }
            self.heal(1.0);
            self.add_exhaustion(6.0);
        }
        false
    }
}

/// The `exhaustion` of the damage type `kind`.
pub(super) fn damage_exhaustion(kind: u16) -> f32 {
    match super::damage::type_value(kind, "exhaustion") {
        Some(Tag::Float(value)) => value,
        _ => 0.0,
    }
}

impl Game {
    /// The game rule `natural_health_regeneration`.
    pub fn set_natural_regeneration(&mut self, natural: bool) {
        self.natural_regeneration = natural;
    }

    /// The game rule `natural_health_regeneration`.
    #[must_use]
    pub fn natural_regeneration(&self) -> bool {
        self.natural_regeneration
    }

    /// The food of each player, after their movement (`doTick`).
    pub(super) fn tick_hunger(&mut self) {
        let (difficulty, natural) = (self.rules.difficulty, self.natural_regeneration);
        for id in self.ids() {
            let Some(playing) = self.players.get_mut(&id) else {
                continue;
            };
            if playing.waits_for_terrain(&self.chunks) {
                continue;
            }
            let player = &mut playing.player;
            let health = player.health;
            player.regenerate(playing.ticks, difficulty, natural);
            let starves = player.tick_food(difficulty, natural);
            if player.health != health {
                let health = EntityValue::Float(player.health);
                playing.body.data.set(HEALTH, health);
            }
            if starves {
                self.hurt(id, "minecraft:starve", 1.0);
            }
        }
    }
}

#[cfg(test)]
mod tests;
