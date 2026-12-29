//! Freezing in powder snow (`LivingEntity.aiStep`, `Entity.freezeForTicks`).

use blazerod_data::MobEffect;
use blazerod_protocol::play::entity::EntityValue;

use super::wear::item_in;
use super::{Game, Playing};
use crate::entity_data::FROZEN;
use crate::inventory::Slot;
use crate::player::{EQUIPMENT, FULLY_FROZEN};
use blazerod_world::save::GameType;

impl Playing {
    /// `LivingEntity.canFreeze`: no spectator, nobody on fire, and no leather on.
    fn can_freeze(&self) -> bool {
        let player = &self.player;
        if player.game_mode == GameType::Spectator || player.fire_ticks > 0 {
            return false;
        }
        let inventory = player.inventory();
        // The armor: after the hands in `EQUIPMENT`.
        !(2..EQUIPMENT.len()).any(|index| {
            matches!(
                inventory.slots.get(player.equipment_slot(index)),
                Some(Slot::Stack(stack))
                    if item_in("#minecraft:freeze_immune_wearables", stack.kind.item)
            )
        })
    }

    /// `setTicksFrozen`, which others see and which slows.
    pub(super) fn set_frozen(&mut self, ticks: i32) {
        if self.player.ticks_frozen == ticks {
            return;
        }
        self.player.ticks_frozen = ticks;
        self.body.data.set(FROZEN, EntityValue::Int(ticks));
        self.body.attributes.refresh(&self.player);
    }

    /// `freezeForTicks` of one tick: powder snow and the freezing effect.
    pub(super) fn freeze(&mut self) {
        if self.can_freeze() {
            // A file may hold any number.
            let ticks = self.player.ticks_frozen.saturating_add(1);
            self.set_frozen(ticks.min(FULLY_FROZEN));
        }
    }
}

impl Game {
    /// The thaw outside powder snow, then the damage of being frozen through.
    pub(super) fn thaw(&mut self, id: i32, in_powder_snow: bool) {
        let Some(playing) = self.players.get_mut(&id) else {
            return;
        };
        if playing.player.health <= 0.0 {
            return;
        }
        let effect = playing.player.effects.get(MobEffect::FREEZING).is_some();
        if effect {
            playing.freeze();
        }
        let can_freeze = playing.can_freeze();
        if !can_freeze || !in_powder_snow && !effect {
            let ticks = playing.player.ticks_frozen.saturating_sub(2);
            playing.set_frozen(ticks.max(0));
        }
        if can_freeze && playing.ticks % 40 == 0 && playing.player.ticks_frozen >= FULLY_FROZEN {
            let damage = if effect { 1.5 } else { 1.0 };
            self.hurt(id, "minecraft:freeze", damage);
        }
    }
}

#[cfg(test)]
mod tests;
