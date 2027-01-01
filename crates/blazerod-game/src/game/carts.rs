//! Minecarts in the world: set on a rail by hand (`MinecartItem.useOn`), shaken by blows and
//! broken (`VehicleEntity.hurtServer`).

use blazerod_data::Item;
use blazerod_nbt::Tag;
use blazerod_protocol::BlockPos;
use blazerod_protocol::play::entity::EntityValue;
use blazerod_world::save::GameType;

use super::Game;
use super::place::Click;
use crate::block::rail::{Shape, is_rail};
use crate::collision::BlockView;
use crate::entities::Of;
use crate::inventory::{Slot, Stack};
use crate::minecart::Minecart;

/// The synced fields of a vehicle: the shake, its side and the damage.
const SHAKE: u8 = 8;
const SIDE: u8 = 9;
const DAMAGE: u8 = 10;

pub(super) fn data(cart: &Minecart) -> Vec<(u8, EntityValue<'static>)> {
    vec![
        (SHAKE, EntityValue::Int(cart.shake)),
        (SIDE, EntityValue::Int(cart.side)),
        (DAMAGE, EntityValue::Float(cart.damage)),
    ]
}

impl Game {
    #[must_use]
    pub fn minecarts(&self) -> Of<'_, Minecart> {
        self.entities.store.of()
    }

    /// The minecart in `slot` is set on the rail clicked.
    pub(super) fn cart_on_rail(&mut self, id: i32, click: Click, slot: usize) -> bool {
        let BlockPos { x, y, z } = click.pos;
        let Some(state) = self.chunks.block_state(x, y, z) else {
            return false;
        };
        if !is_rail(state) {
            return false;
        }
        let Some(playing) = self.players.get(&id) else {
            return false;
        };
        let Slot::Stack(stack) = &playing.player.inventory().slots[slot] else {
            return false;
        };
        let named = stack.component("custom_name").cloned();
        let slope = matches!(
            Shape::of(state),
            Some(
                Shape::AscendingEast
                    | Shape::AscendingWest
                    | Shape::AscendingNorth
                    | Shape::AscendingSouth
            )
        );
        let lift = if slope { 0.5 } else { 0.0 };
        let at = [
            f64::from(x) + 0.5,
            f64::from(y) + 0.0625 + lift,
            f64::from(z) + 0.5,
        ];
        let uuid = self.random_uuid();
        self.last_entity_id += 1;
        let mut cart = Minecart::new(self.last_entity_id, uuid, at);
        if let Some(named) = named {
            cart.set_name(named);
        }
        self.add_entity(cart);
        self.use_up(id, slot);
        true
    }

    /// Breaking a minecart: it goes, and leaves its item unless `drops` says not.
    pub(super) fn break_cart(&mut self, target: i32, drops: bool) {
        let cart = self.entities.store.get_mut::<Minecart>(target);
        let Some(cart) = cart.filter(|cart| !cart.removed) else {
            return;
        };
        cart.removed = true;
        let riders = cart.riders.clone();
        let at = cart.position;
        let named = cart.tag("CustomName").cloned();
        if drops && self.game_rules.values.entity_drops {
            let mut stack = Stack::plain(Item::MINECART, 1);
            if let Some(named) = named {
                stack = stack.with_component("custom_name", Some(named));
            }
            self.spawn_item(at, stack);
        }
        for rider in riders {
            self.dismount(rider, target);
        }
        self.remove_entities(&[target]);
    }

    /// A blow of a player on a minecart, as hard as their attack: gone at once in creative.
    pub(super) fn hit_cart(&mut self, id: i32, target: i32, weapon: Option<&Stack>) {
        let Some(damage) = self.blow(id, target, weapon) else {
            return;
        };
        let creative = self.players.get(&id);
        let creative = creative.is_some_and(|p| p.player.game_mode == GameType::Creative);
        let cart = self.entities.store.get_mut::<Minecart>(target);
        let Some(cart) = cart.filter(|cart| !cart.removed) else {
            return;
        };
        if cart.tag("Invulnerable").and_then(Tag::as_int) == Some(1) && !creative {
            return;
        }
        let broken = cart.knock(damage);
        // `causeFoodExhaustion`.
        if let Some(playing) = self.players.get_mut(&id)
            && !playing.player.abilities.invulnerable
        {
            playing.player.exhaust(0.1);
        }
        if creative || broken {
            self.break_cart(target, !creative);
        }
    }
}

#[cfg(test)]
mod tests;
