//! The thrown trident (`TridentItem`, `ThrownTrident`): an arrow in flight and in the ground, but
//! it hits one body for the same harm at any speed, turns off it and stays in the world. Its
//! enchantments are those of the trident itself.

use blazerod_data::synced::DAMAGE_TYPE;
use blazerod_data::{EntityType, Item, SoundEvent};
use blazerod_nbt::Tag;
use blazerod_text::Text;

use super::NEUTRAL_SOURCE;
use crate::arrow::{Arrow, Pickup, TRIDENT_TURN};
use crate::game::Game;
use crate::game::combat::enchanted::{DAMAGE, enchanted};
use crate::game::damage::Through;
use crate::game::eating::{PLAYERS_SOURCE, about_to_break};
use crate::game::movement::View;
use crate::inventory::Stack;
use crate::tool;

/// `TridentItem.THROW_THRESHOLD_TIME` and `PROJECTILE_SHOOT_POWER`.
const DRAWN: i32 = 10;
const POWER: f32 = 2.5;

/// `hasFoil`: enchanted, unless the stack says otherwise.
pub(super) fn glints(arrow: &Arrow) -> bool {
    if arrow.kind != EntityType::TRIDENT {
        return false;
    }
    let enchanted = || {
        let list = arrow.stack.component("enchantments");
        matches!(list, Some(Tag::Compound(levels)) if !levels.is_empty())
    };
    let forced = arrow.stack.patch("enchantment_glint_override").flatten();
    forced.map_or_else(enchanted, |forced| forced.as_int() != Some(0))
}

impl Game {
    /// `TridentItem.releaseUsing`, for the trident `id` has let go after `ticks`.
    pub(super) fn throw_trident(&mut self, id: i32, offhand: bool, ticks: i32) {
        let Some(playing) = self.players.get_mut(&id) else {
            return;
        };
        let slot = playing.hand_slot(offhand);
        let ready = |stack: &Stack| stack.kind.item == Item::TRIDENT && !about_to_break(stack);
        if ticks < DRAWN || !playing.held(offhand).is_some_and(|stack| ready(&stack)) {
            return;
        }
        let riptide = playing.held(offhand).map_or(0, |stack| {
            tool::enchantment(Some(&stack), "minecraft:riptide")
        });
        if riptide > 0 {
            self.launch(id, slot, riptide);
            return;
        }
        // It wears first, and is thrown as worn.
        self.damage_item(id, slot, 1);
        let Some(playing) = self.players.get_mut(&id) else {
            return;
        };
        let Some(stack) = playing.held(offhand) else {
            return;
        };
        let infinite = playing.player.abilities.instabuild;
        if !infinite {
            if !playing.player.inventory_mut().take_one(slot) {
                playing.body.equipment.refresh();
                return;
            }
            playing.send_slots(&[slot]);
            playing.body.equipment.touch();
        }
        let player = &playing.player;
        let [x, y, z] = player.position;
        let eyes = y + f64::from(playing.size().eye);
        let from = [x, eyes - f64::from(0.1_f32), z];
        let looks = [player.yaw, player.pitch];
        let moving = (playing.known_movement, player.on_ground);
        let owner = playing.uuid;
        let uuid = self.random_uuid();
        self.last_entity_id += 1;
        let mut trident = Arrow::new(self.last_entity_id, uuid, from, stack.with_count(1));
        trident.shoot(looks, POWER, 1.0, moving, &mut self.entities.random);
        trident.pickup = match infinite {
            true => Pickup::CreativeOnly,
            false => Pickup::Allowed,
        };
        (trident.owner, trident.owner_id) = (Some(owner), id);
        let (thrown, from) = (trident.id, trident.position);
        self.add_entity(trident);
        let sound = i32::from(SoundEvent::ITEM_TRIDENT_THROW.id());
        self.play_entity_sound(None, thrown, from, sound, PLAYERS_SOURCE, 1.0, 1.0);
    }

    /// `ThrownTrident.onHitEntity`: its one hit, then it turns off whom it met and falls.
    pub(super) fn strike_with_trident(&mut self, trident_id: i32, target: i32) {
        let Some(trident) = self.entities.store.get_mut::<Arrow>(trident_id) else {
            return;
        };
        trident.dealt = true;
        let stack = trident.stack.clone();
        let (at, velocity, owner) = (trident.position, trident.velocity, trident.owner);
        let base = trident.damage(0.0, &mut self.entities.random) as f32;
        let struck = self.kind_of(target);
        let damage = enchanted(Some(&stack), DAMAGE, struck, EntityType::TRIDENT, base);
        let mut owners = self.players.iter();
        let shooter = owners
            .find(|(_, playing)| Some(playing.uuid) == owner)
            .map(|(&id, _)| id);
        if let Some(kind) = DAMAGE_TYPE.registry.id("minecraft:trident") {
            let hurt = if self.players.contains_key(&target) {
                let direct = Some(Through {
                    id: trident_id,
                    position: at,
                    velocity,
                    name: Text::translatable("entity.minecraft.trident"),
                    knocks: false,
                    pierces: false,
                });
                self.damaged_by(target, kind, damage, shooter, direct)
            } else {
                let direct = Some((trident_id, velocity));
                self.hurt_mob_by(target, kind, damage, shooter, direct)
            };
            if hurt {
                self.channel_into_body(&stack, target);
            }
        }
        let sound = i32::from(SoundEvent::ITEM_TRIDENT_HIT.id());
        self.play_sound(None, at, sound, NEUTRAL_SOURCE, 1.0, 1.0);
        let min_y = self.min_y();
        let random = &mut self.entities.random;
        if let Some(trident) = self.entities.store.get_mut::<Arrow>(trident_id) {
            trident.turn_back(TRIDENT_TURN, random);
            trident.coast(&View::new(&self.chunks), min_y);
        }
    }
}
