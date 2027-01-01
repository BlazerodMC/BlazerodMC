//! Dispensers (`DispenserBlock`): what they do with the item of a slot drawn at random is named
//! by the item. Here they throw it, shoot it, put it on a player, drop it, or use it as a tool
//! ([`tools`]). What places or summons is not done yet: the item stays.

use blazerod_data::{Block, BlockState, Item, SoundEvent, properties};
use blazerod_world::save::GameType;

use super::Game;
use super::equipping::dispensed_slot;
use super::place::BLOCKS_SOURCE;
use super::thrown::NEUTRAL_SOURCE;
use crate::arrow::{Arrow, Pickup, spread};
use crate::block::Direction;
use crate::collision::BlockView;
use crate::collision::Bounds;
use crate::inventory::{Slot, Stack};
use crate::rocket::Rocket;
use crate::thrown::{Thrown, kind_of};
use crate::world_change::UPDATE_ALL;

/// `power` and `uncertainty` of the two lists which shoot.
const PLAIN_SHOT: (f32, f32) = (1.1, 6.0);
const POTION_SHOT: (f32, f32) = (1.375, 3.0);
const ROCKET_SHOT: (f32, f32) = (0.5, 1.0);
/// How far from the middle of the dispenser a rocket starts (`positionJustOutside`).
const ROCKET_MUZZLE: f64 = 0.500_009_999_999_747_4;
/// Where the projectile starts: this far towards the face, then this much higher.
const MUZZLE: f64 = 0.699_999_988_079_071;
const LIFT: f64 = 0.1;
/// The pitch of the launch.
const LAUNCH_PITCH: f32 = 1.2;

impl Game {
    /// What a dispenser does with the `stack` of its slot `slot`, drawn.
    pub(super) fn dispense(
        &mut self,
        pos: [i32; 3],
        facing: Direction,
        slot: usize,
        stack: &Stack,
    ) {
        if !self.use_tool((pos, slot), facing, stack) && self.send_out(pos, facing, stack) {
            self.take_drawn(pos, slot, stack);
        }
    }

    /// Throws, shoots, dresses or drops one item of `stack`, and says whether one is gone.
    fn send_out(&mut self, pos: [i32; 3], facing: Direction, stack: &Stack) -> bool {
        let one = stack.with_count(1);
        match stack.kind.item.defaults().dispense {
            // Sulfur cubes and pack animals are not dressed yet. The others are the tools which
            // found nothing to do.
            Some(
                "minecraft:default"
                | "minecraft:chest"
                | "minecraft:empty_bucket"
                | "minecraft:glowstone"
                | "minecraft:filled_bucket"
                | "minecraft:glass_bottle"
                | "minecraft:potion",
            ) => {}
            // Where no water is, it is dropped.
            Some("minecraft:boat") => {
                if self.launch_boat(pos, facing, &one) {
                    self.clicked(pos, facing);
                    return true;
                }
            }
            Some("minecraft:spawn_egg") => {
                let settle = (facing != Direction::Up).then_some(false);
                let spawned = self.spawn_from_egg(&one, facing.from(pos), settle);
                if spawned {
                    self.clicked(pos, facing);
                } else {
                    self.failed(pos, facing);
                }
                return spawned;
            }
            // Where it waxes nothing, it is dropped.
            Some("minecraft:honeycomb") => {
                if self.wax_from_dispenser(pos, facing) {
                    self.clicked(pos, facing);
                    return true;
                }
            }
            Some("minecraft:default_projectile") => {
                return self.shoot(pos, facing, one, PLAIN_SHOT);
            }
            Some("minecraft:thrown_potion") => return self.shoot(pos, facing, one, POTION_SHOT),
            Some("minecraft:firework_rocket") => {
                self.shoot_rocket(pos, facing, one);
                return true;
            }
            Some("minecraft:wind_charge") => {
                self.shoot_wind_charge(pos, facing);
                return true;
            }
            Some("minecraft:fire_charge") => {
                self.shoot_fire_charge(pos, facing);
                return true;
            }
            Some("minecraft:armor_stand") => {
                self.dispense_armor_stand(facing.from(pos), facing);
                self.clicked(pos, facing);
                return true;
            }
            Some("minecraft:equipment") => {
                if self.dress(facing.from(pos), &one) {
                    self.clicked(pos, facing);
                    return true;
                }
            }
            // A skull which would finish a wither is placed; else it is worn, as the pumpkin
            // is. No golem is made yet. Neither is ever dropped.
            Some("minecraft:carved_pumpkin" | "minecraft:wither_skeleton_skull") => {
                if stack.kind.item == Item::WITHER_SKELETON_SKULL && self.place_skull(pos, facing) {
                    self.clicked(pos, facing);
                    return true;
                }
                let worn = self.dress(facing.from(pos), &one);
                if worn {
                    self.clicked(pos, facing);
                } else {
                    self.failed(pos, facing);
                }
                return worn;
            }
            _ => {
                self.failed(pos, facing);
                return false;
            }
        }
        self.spit(pos, facing, one);
        self.clicked(pos, facing);
        true
    }

    /// `SpawnWitherFromWitherSkeletonSkullDispenseBehavior`.
    fn place_skull(&mut self, pos: [i32; 3], facing: Direction) -> bool {
        let at @ [x, y, z] = facing.from(pos);
        let empty = self
            .chunks
            .block_state(x, y, z)
            .is_some_and(BlockState::air);
        if !empty || !self.may_build_wither(at) {
            return false;
        }
        // `RotationSegment.convertToSegment` of a direction.
        let turn = match facing {
            Direction::West => 4,
            Direction::North => 8,
            Direction::East => 12,
            Direction::Down | Direction::Up | Direction::South => 0,
        };
        let skull = Block::WITHER_SKELETON_SKULL.default_state();
        let turned = skull.set(properties::ROTATION, turn);
        self.chunks
            .change_block(at, turned.unwrap_or(skull), UPDATE_ALL);
        self.build_wither(at);
        true
    }

    /// An arrow or a thrown item out of the face of the dispenser, of nobody
    /// (`ShootProjectileDispenseBehavior`).
    fn shoot(&mut self, pos: [i32; 3], facing: Direction, stack: Stack, shot: (f32, f32)) -> bool {
        let step = facing.from([0; 3]).map(f64::from);
        let centre = pos.map(|c| f64::from(c) + 0.5);
        let at = [0, 1, 2].map(|a| {
            let lift = if a == 1 { LIFT } else { 0.0 };
            centre[a] + (MUZZLE * step[a] + lift)
        });
        if !self.projectile(at, step, shot, stack) {
            self.failed(pos, facing);
            return false;
        }
        self.launched(pos, facing, SoundEvent::BLOCK_DISPENSER_LAUNCH);
        true
    }

    /// A fire charge, a block on from the middle of the dispenser.
    fn shoot_fire_charge(&mut self, pos: [i32; 3], facing: Direction) {
        let step = facing.from([0; 3]).map(f64::from);
        let at = [0, 1, 2].map(|a| f64::from(pos[a]) + 0.5 + step[a]);
        self.let_go_fire_charge(at, step);
        let heard = [0, 1, 2].map(|a| f64::from(pos[a]) + 0.5 + 0.5 * step[a]);
        self.fire_charge_sound(heard, BLOCKS_SOURCE);
        self.smoke(pos, facing);
    }

    /// A wind charge, a block on from the middle of the dispenser.
    fn shoot_wind_charge(&mut self, pos: [i32; 3], facing: Direction) {
        let step = facing.from([0; 3]).map(f64::from);
        let at = [0, 1, 2].map(|a| f64::from(pos[a]) + 0.5 + step[a]);
        self.blow_off(at, step);
        let heard = [0, 1, 2].map(|a| f64::from(pos[a]) + 0.5 + 0.5 * step[a]);
        self.blown_off_sound(heard, BLOCKS_SOURCE);
        self.smoke(pos, facing);
    }

    /// What flies of `stack`, shot from `at` as its item is dispensed, with no dispenser.
    pub(super) fn loose(&mut self, at: [f64; 3], step: [f64; 3], stack: Stack) {
        let shot = match stack.kind.item.defaults().dispense {
            Some("minecraft:thrown_potion") => POTION_SHOT,
            Some("minecraft:firework_rocket") => return self.rocket(at, step, stack),
            Some("minecraft:fire_charge") => {
                self.fire_charge_sound(at, NEUTRAL_SOURCE);
                return self.let_go_fire_charge(at, step);
            }
            Some("minecraft:wind_charge") => {
                self.blown_off_sound(at, NEUTRAL_SOURCE);
                return self.blow_off(at, step);
            }
            _ => PLAIN_SHOT,
        };
        self.projectile(at, step, shot, stack);
    }

    /// An arrow or a thrown item at `at`, flying towards `step`; false for what is neither.
    fn projectile(
        &mut self,
        at: [f64; 3],
        step: [f64; 3],
        (power, uncertainty): (f32, f32),
        stack: Stack,
    ) -> bool {
        let arrow = super::arrows::is_arrow(&stack);
        let kind = kind_of(stack.kind.item);
        if !arrow && kind.is_none() {
            return false;
        }
        self.last_entity_id += 1;
        let id = self.last_entity_id;
        // The velocity is drawn first, then the identifier of what has it.
        if let Some(kind) = kind {
            let velocity = spread(step, power, uncertainty, &mut self.entities.random);
            let mut thrown = Thrown::new(id, self.random_uuid(), kind, at, stack);
            thrown.launch(velocity);
            self.add_entity(thrown);
        } else {
            let mut shot = Arrow::new(id, 0, at, stack);
            shot.shoot_along(step, power, uncertainty, &mut self.entities.random);
            shot.uuid = self.random_uuid();
            shot.pickup = Pickup::Allowed;
            self.add_entity(shot);
        }
        true
    }

    /// A rocket, just outside the face, flying straight (`FireworkRocketItem.asProjectile`).
    fn shoot_rocket(&mut self, pos: [i32; 3], facing: Direction, stack: Stack) {
        let step = facing.from([0; 3]).map(f64::from);
        let at = [0, 1, 2].map(|a| f64::from(pos[a]) + 0.5 + ROCKET_MUZZLE * step[a]);
        self.rocket(at, step, stack);
        self.launched(pos, facing, SoundEvent::ENTITY_FIREWORK_ROCKET_SHOOT);
    }

    fn rocket(&mut self, at: [f64; 3], step: [f64; 3], stack: Stack) {
        self.last_entity_id += 1;
        let id = self.last_entity_id;
        let uuid = self.random_uuid();
        let mut rocket = Rocket::new(id, uuid, at, stack, &mut self.entities.random);
        let (power, uncertainty) = ROCKET_SHOT;
        rocket.shoot(spread(step, power, uncertainty, &mut self.entities.random));
        self.add_entity(rocket);
    }

    /// The smoke and the sound of a shot.
    fn launched(&mut self, pos: [i32; 3], facing: Direction, sound: SoundEvent) {
        self.smoke(pos, facing);
        let step = facing.from([0; 3]).map(f64::from);
        let heard = [0, 1, 2].map(|a| f64::from(pos[a]) + 0.5 + 0.5 * step[a]);
        let sound = i32::from(sound.id());
        self.play_sound(None, heard, sound, BLOCKS_SOURCE, 1.0, LAUNCH_PITCH);
    }

    /// Puts `stack` on the first player in the cell `target` who may wear it there and wears
    /// nothing (`EquipDispenseBehavior`). Mobs are not dressed yet.
    fn dress(&mut self, target: [i32; 3], stack: &Stack) -> bool {
        let cell = Bounds {
            min: target.map(f64::from),
            max: target.map(|c| f64::from(c) + 1.0),
        };
        let Some(slot) = dispensed_slot(stack) else {
            return self.dress_armor_stand(&cell, stack);
        };
        let found = self.players.iter_mut().find_map(|(&id, playing)| {
            let body = playing.size().bounds(playing.player.position);
            let inside = (0..3).all(|a| body.min[a] < cell.max[a] && body.max[a] > cell.min[a]);
            let there = inside
                && playing.player.game_mode != GameType::Spectator
                && playing.player.health > 0.0;
            let inventory = there.then(|| playing.player.inventory_mut())?;
            let free = inventory.slots[slot] == Slot::Empty && inventory.may_change(slot);
            free.then_some((id, playing))
        });
        let Some((id, playing)) = found else {
            return self.dress_armor_stand(&cell, stack);
        };
        let before = playing.worn_stacks();
        playing.player.inventory_mut().fill(slot, stack.clone());
        playing.send_slots(&[slot]);
        playing.heard_equipping(&before);
        self.play_equip_sounds(id);
        true
    }
}

mod tools;

#[cfg(test)]
pub(super) mod tests;
#[cfg(test)]
mod tool_tests;
