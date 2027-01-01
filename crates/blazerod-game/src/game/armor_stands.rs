//! Armor stands: placed from their item, dressed by clicks, broken by blows.

use blazerod_data::{Block, Item, ParticleType, SoundEvent};
use blazerod_protocol::VarInt;
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::clientbound::{EntityEvent, LevelParticles};
use blazerod_protocol::play::entity::{EntityValue, EquipmentSlot, SetEquipment};
use blazerod_protocol::play::particle::{Particle, ParticleData};
use blazerod_world::save::GameType;
use std::sync::Arc;

use super::Game;
use super::equipment::for_others;
use super::equipping::equippable;
use super::place::{Click, towards};
use crate::armor_stand::{
    ArmorStand, CHEST, FEET, HEAD, HEIGHT, LEGS, MAIN_HAND, OFF_HAND, STANDING, WIDTH,
};
use crate::block::Direction;
use crate::collision::{BlockView, Bounds, Collider, Mover};
use crate::entities::{Entity, section};
use crate::inventory::{Slot, Stack, wire_stack};

/// `Entity`'s flags, and the bit which hides it.
const FLAGS: u8 = 0;
const INVISIBLE: i8 = 0x20;
const ON_FIRE: i8 = 0x01;
/// The stand's own: its shape, then the six angles of its pose.
const DATA_SHAPE: u8 = 15;
const DATA_POSE: u8 = 16;
/// `entity_event` of a blow which does not break it.
const HIT: i8 = 32;
/// The ticks within which a second blow breaks it.
const AGAIN: i64 = 5;
/// `SoundSource.NEUTRAL` and `BLOCKS`.
const NEUTRAL_SOURCE: i32 = 6;
const BLOCKS_SOURCE: i32 = 4;

/// The places as the client numbers them.
const SLOTS: [EquipmentSlot; 6] = [
    EquipmentSlot::Head,
    EquipmentSlot::Chest,
    EquipmentSlot::Legs,
    EquipmentSlot::Feet,
    EquipmentSlot::MainHand,
    EquipmentSlot::OffHand,
];
/// The bit of each place in `DisabledSlots` (`EquipmentSlot.getFilterBit`).
const BITS: [i32; 6] = [4, 3, 2, 1, 0, 5];

/// What players are told of a stand: what is not as it starts.
pub(super) fn data(stand: &ArmorStand) -> Vec<(u8, EntityValue<'static>)> {
    let mut data = Vec::new();
    let mut flags = 0;
    if stand.invisible {
        flags |= INVISIBLE;
    }
    if stand.fire > 0 {
        flags |= ON_FIRE;
    }
    // Sent when it changes too, to say that the flames are out.
    if flags != 0 || stand.dirty {
        data.push((FLAGS, EntityValue::Byte(flags)));
    }
    let shape = i8::from(stand.small)
        | i8::from(stand.show_arms) << 2
        | i8::from(stand.no_base_plate) << 3
        | i8::from(stand.marker) << 4;
    if shape != 0 {
        data.push((DATA_SHAPE, EntityValue::Byte(shape)));
    }
    for (index, (part, standing)) in stand.pose.iter().zip(STANDING).enumerate() {
        if *part != standing {
            let angles = EntityValue::Rotations(*part);
            data.push((DATA_POSE + index as u8, angles));
        }
    }
    data
}

fn told(stack: Option<&Stack>) -> blazerod_protocol::play::item::ItemStack {
    let Some(stack) = stack else {
        return blazerod_protocol::play::item::ItemStack::EMPTY;
    };
    Arc::unwrap_or_clone(for_others(&Arc::new(wire_stack(stack))))
}

fn equipment(stand: &ArmorStand, places: &[usize]) -> Clientbound<'static> {
    let slots = places
        .iter()
        .map(|&place| (SLOTS[place], told(stand.equipment[place].as_ref())));
    Clientbound::SetEquipment(SetEquipment {
        entity_id: VarInt(stand.id),
        slots: slots.collect(),
    })
}

/// What those who see it have yet to be told of what it wears.
pub(super) fn changes(stand: &mut ArmorStand) -> Option<Clientbound<'static>> {
    let changed = std::mem::take(&mut stand.changed);
    let places: Vec<usize> = (0..6).filter(|place| changed >> place & 1 != 0).collect();
    (!places.is_empty()).then(|| equipment(stand, &places))
}

/// What a newcomer is told after the data: what it wears.
pub(super) fn after_data(stand: &ArmorStand) -> Vec<Clientbound<'static>> {
    let worn: Vec<usize> = (0..6)
        .filter(|&place| stand.equipment[place].is_some())
        .collect();
    if worn.is_empty() {
        return Vec::new();
    }
    vec![equipment(stand, &worn)]
}

/// The place for which `stack` is made (`getEquipmentSlotForItem`).
fn place_of(stack: &Stack) -> usize {
    match stack.kind.equips.as_deref() {
        Some("head") => HEAD,
        Some("chest") => CHEST,
        Some("legs") => LEGS,
        Some("feet") => FEET,
        Some("offhand") => OFF_HAND,
        _ => MAIN_HAND,
    }
}

/// `isDisabled`.
fn disabled(stand: &ArmorStand, place: usize) -> bool {
    stand.disabled >> BITS[place] & 1 != 0 || place >= MAIN_HAND && !stand.show_arms
}

/// The place a bare hand means at `height` of a stand (`getClickedSlot`).
fn clicked(stand: &ArmorStand, height: f64) -> usize {
    let small = stand.small;
    let y = height / if small { 0.5 } else { 1.0 };
    let pick = |grown: f64, little: f64| if small { little } else { grown };
    let has = |place: usize| stand.equipment[place].is_some();
    if y >= 0.1 && y < 0.1 + pick(0.45, 0.8) && has(FEET) {
        FEET
    } else if y >= 0.9 + pick(0.0, 0.3) && y < 0.9 + pick(0.7, 1.0) && has(CHEST) {
        CHEST
    } else if y >= 0.4 && y < 0.4 + pick(0.8, 1.0) && has(LEGS) {
        LEGS
    } else if y >= 1.6 && has(HEAD) {
        HEAD
    } else if !has(MAIN_HAND) && has(OFF_HAND) {
        OFF_HAND
    } else {
        MAIN_HAND
    }
}

impl Game {
    /// Those which stand in this world.
    #[must_use]
    pub fn armor_stands(&self) -> crate::entities::Of<'_, ArmorStand> {
        self.entities.store.of()
    }

    /// `ArmorStandItem.useOn`. False where nothing comes of the click.
    pub(super) fn place_armor_stand(
        &mut self,
        id: i32,
        click: Click,
        slot: usize,
        heights: &std::ops::RangeInclusive<i32>,
    ) -> bool {
        let face = towards(click.face);
        if face == Direction::Down {
            return false;
        }
        let blazerod_protocol::BlockPos { x, y, z } = click.pos;
        // `BlockPlaceContext`: the clicked cell where it gives way, else the one beside it.
        let clicked = self.chunks.block_state(x, y, z);
        let cell = match clicked {
            Some(state) if state.replaceable() => [x, y, z],
            _ => face.from([x, y, z]),
        };
        if !heights.contains(&cell[1]) {
            return false;
        }
        let position = [
            f64::from(cell[0]) + 0.5,
            f64::from(cell[1]),
            f64::from(cell[2]) + 0.5,
        ];
        let half = WIDTH / 2.0;
        let bounds = Bounds {
            min: [position[0] - half, position[1], position[2] - half],
            max: [position[0] + half, position[1] + HEIGHT, position[2] + half],
        };
        if Collider::default().touches(&self.chunks, Mover::default(), bounds)
            || self.occupied(&bounds)
        {
            return false;
        }
        let Some(playing) = self.players.get_mut(&id) else {
            return false;
        };
        let looks = playing.player.yaw;
        if !playing.player.abilities.instabuild {
            let mut inventory = playing.player.inventory();
            if inventory.take_one(slot) {
                *playing.player.inventory_mut() = inventory;
                playing.body.equipment.touch();
            }
        }
        let uuid = self.random_uuid();
        self.last_entity_id += 1;
        let mut stand = ArmorStand::new(self.last_entity_id, uuid, position);
        // Facing back to whoever puts it down, by eighths of a turn.
        let back = (looks - 180.0).rem_euclid(360.0);
        stand.yaw = ((back + 22.5) / 45.0).floor() * 45.0;
        stand.yaw = (stand.yaw + 180.0).rem_euclid(360.0) - 180.0;
        self.add_entity(stand);
        let sound = SoundEvent::ENTITY_ARMOR_STAND_PLACE.id();
        self.play_sound(None, position, i32::from(sound), BLOCKS_SOURCE, 0.75, 0.8);
        self.swing_arm(id, click.offhand);
        true
    }

    /// Whether a player but a spectator, or any entity, is partly in `bounds`.
    fn occupied(&self, bounds: &Bounds) -> bool {
        let meets = |other: Bounds| {
            (0..3).all(|a| other.min[a] < bounds.max[a] && other.max[a] > bounds.min[a])
        };
        let players = self.players.values().any(|other| {
            other.player.game_mode != GameType::Spectator
                && !other.death.buried
                && meets(other.size().bounds(other.player.position))
        });
        if players {
            return true;
        }
        let mut found = Vec::new();
        self.entities.store.find(
            section(bounds.min.map(|c| c - 4.0)),
            section(bounds.max.map(|c| c + 4.0)),
            None,
            |_, entity: &Entity| !entity.removed() && meets(entity.body().bounds()),
            &mut found,
        );
        !found.is_empty()
    }

    /// `PlaceArmorStandDispenseBehavior`: one stands in `cell`, facing as the dispenser does,
    /// whatever is there.
    pub(super) fn dispense_armor_stand(&mut self, cell: [i32; 3], facing: Direction) {
        let position = [
            f64::from(cell[0]) + 0.5,
            f64::from(cell[1]),
            f64::from(cell[2]) + 0.5,
        ];
        let uuid = self.random_uuid();
        self.last_entity_id += 1;
        let mut stand = ArmorStand::new(self.last_entity_id, uuid, position);
        // `Direction.toYRot`: up and down count as east.
        stand.yaw = match facing {
            Direction::South => 0.0,
            Direction::West => 90.0,
            Direction::North => 180.0,
            Direction::East | Direction::Up | Direction::Down => -90.0,
        };
        self.add_entity(stand);
        let sound = SoundEvent::ENTITY_ARMOR_STAND_PLACE.id();
        self.play_sound(None, position, i32::from(sound), BLOCKS_SOURCE, 0.75, 0.8);
    }

    /// `EquipDispenseBehavior` for the first stand in `cell` which may wear `stack` and wears
    /// nothing in its place.
    pub(super) fn dress_armor_stand(&mut self, cell: &Bounds, stack: &Stack) -> bool {
        if !equippable(stack).is_some_and(|one| one.dispensable) {
            return false;
        }
        let place = place_of(stack);
        let meets = |other: Bounds| {
            (0..3).all(|a| other.min[a] < cell.max[a] && other.max[a] > cell.min[a])
        };
        let mut found = Vec::new();
        self.entities.store.find(
            section(cell.min.map(|c| c - 4.0)),
            section(cell.max.map(|c| c + 4.0)),
            None,
            |_, entity: &Entity| match entity {
                Entity::ArmorStand(stand) => {
                    !stand.removed
                        && !disabled(stand, place)
                        && stand.equipment[place].is_none()
                        && meets(stand.body.bounds())
                }
                _ => false,
            },
            &mut found,
        );
        let Some(&at) = found.first() else {
            return false;
        };
        let id = self.entities.store.entry(at).entity.id();
        self.dress_stand(id, place, Some(stack.clone()));
        true
    }

    /// `ArmorStand.interact`: what is held goes on, a bare hand takes off what is at `height`.
    pub(super) fn use_armor_stand(&mut self, id: i32, target: i32, offhand: bool, height: f64) {
        let Some(stand) = self.entities.store.get::<ArmorStand>(target) else {
            return;
        };
        let [x, _, z] = stand.position.map(|c| c.floor() as i32);
        if stand.marker || !self.border.holds_block(x, z) {
            return;
        }
        let bounds = stand.body.bounds();
        let Some(playing) = self.players.get_mut(&id) else {
            return;
        };
        if playing.player.game_mode == GameType::Spectator || !playing.reaches_to_use(&bounds, 3.0)
        {
            return;
        }
        playing.answer_use(offhand, None, None);
        let hand = playing.held(offhand);
        if hand
            .as_ref()
            .is_some_and(|stack| stack.kind.item == Item::NAME_TAG)
        {
            return;
        }
        let slot = playing.hand_slot(offhand);
        let creative = playing.player.abilities.instabuild;
        let place = match &hand {
            None => {
                let at = clicked(stand, height);
                let at = if disabled(stand, at) { MAIN_HAND } else { at };
                if stand.equipment[at].is_none() {
                    return;
                }
                at
            }
            Some(stack) => {
                let made = place_of(stack);
                // `getEquipmentSlotForItem`: a place the stand cannot use sends it to the hand.
                let at = if disabled(stand, made) {
                    MAIN_HAND
                } else {
                    made
                };
                if disabled(stand, at) {
                    return;
                }
                at
            }
        };
        let worn = stand.equipment[place].clone();
        let bit = BITS[place];
        // `swapItem`: 8 bits on, what may not be changed, 16, what may not be put.
        if worn.is_some() && stand.disabled >> (bit + 8) & 1 != 0
            || worn.is_none() && stand.disabled >> (bit + 16) & 1 != 0
        {
            return;
        }
        let (on, back) = match hand {
            Some(mut stack) if creative && worn.is_none() => {
                stack.count = 1;
                (Some(stack), None)
            }
            Some(stack) if stack.count > 1 => {
                if worn.is_some() {
                    return;
                }
                let mut one = stack.clone();
                one.count = 1;
                let mut left = stack;
                left.count -= 1;
                (Some(one), Some(Some(left)))
            }
            hand => (hand, Some(worn)),
        };
        if let Some(back) = back
            && let Some(playing) = self.players.get_mut(&id)
        {
            playing.player.inventory_mut().slots[slot] = back.map_or(Slot::Empty, Slot::Stack);
            playing.send_slots(&[slot]);
            playing.body.equipment.touch();
        }
        self.dress_stand(target, place, on);
        self.swing_arm(id, offhand);
    }

    /// Puts `stack` in `place` of the stand `target` and tells those who see it.
    fn dress_stand(&mut self, target: i32, place: usize, stack: Option<Stack>) {
        let Some(stand) = self.entities.store.get_mut::<ArmorStand>(target) else {
            return;
        };
        stand.equipment[place] = stack;
        stand.changed |= 1 << place;
    }

    /// The stand at `at` of the list, if it is one a fire has finished: what it wore falls.
    pub(super) fn burn_armor_stand(&mut self, at: usize) -> bool {
        let Some(stand) = self.entities.store.at::<ArmorStand>(at) else {
            return false;
        };
        if stand.burned {
            self.break_armor_stand(stand.id, false, true);
        }
        true
    }

    /// A blast breaks it outright: what it wore falls, its own item does not. An
    /// `Invulnerable` one yields to that of `owner` if a creative player.
    pub(super) fn armor_stand_in_blast(&mut self, target: i32, owner: Option<i32>) {
        let Some(stand) = self.entities.store.get::<ArmorStand>(target) else {
            return;
        };
        let owner = owner.and_then(|id| self.players.get(&id));
        let creative = owner.is_some_and(|playing| playing.player.abilities.instabuild);
        if creative || !stand.invulnerable() {
            self.break_armor_stand(target, false, true);
        }
    }

    /// `ArmorStand.hurtServer` for the blow of a player.
    pub(super) fn punch_armor_stand(&mut self, id: i32, target: i32) {
        let Some(stand) = self.entities.store.get::<ArmorStand>(target) else {
            return;
        };
        let cell = stand.position.map(|c| c.floor() as i32);
        let bounds = stand.body.bounds();
        let (marker, invisible, last) = (stand.marker, stand.invisible, stand.last_hit);
        let invulnerable = stand.invulnerable();
        let Some(playing) = self.players.get(&id) else {
            return;
        };
        let creative = playing.player.abilities.instabuild;
        let may_build = playing.player.game_mode != GameType::Adventure;
        let [x, y, z] = cell;
        if marker
            || invisible
            || invulnerable && !creative
            || !may_build
            || !self.border.holds_block(x, z)
            || self.protected(playing, blazerod_protocol::BlockPos { x, y, z })
            || !playing.reaches(playing.held_stack().as_ref(), &bounds)
        {
            return;
        }
        let now = self.time;
        if !creative && last.is_none_or(|at| now - at > AGAIN) {
            let event = Clientbound::EntityEvent(EntityEvent {
                entity_id: target,
                event: HIT,
            });
            self.send_to_viewers(target, &event);
            if let Some(stand) = self.entities.store.get_mut::<ArmorStand>(target) {
                stand.last_hit = Some(now);
            }
            return;
        }
        self.break_armor_stand(target, !creative, !creative);
    }

    /// Breaks the stand `target`: its item falls if `own`, and what it wears if `worn`.
    pub(super) fn break_armor_stand(&mut self, target: i32, own: bool, worn: bool) {
        let Some(stand) = self.entities.store.get_mut::<ArmorStand>(target) else {
            return;
        };
        if stand.removed {
            return;
        }
        stand.removed = true;
        let position = stand.position;
        let height = stand.height();
        let width = if stand.small { WIDTH / 2.0 } else { WIDTH };
        let wore: Vec<Stack> = stand
            .equipment
            .iter_mut()
            .filter_map(Option::take)
            .collect();
        let sound = SoundEvent::ENTITY_ARMOR_STAND_BREAK.id();
        self.play_sound(None, position, i32::from(sound), NEUTRAL_SOURCE, 1.0, 1.0);
        self.splinters(position, height, width);
        // `Block.popResource`: nothing under `block_drops` off.
        if !self.block_drops() {
            return self.remove_entities(&[target]);
        }
        let [x, y, z] = position.map(|c| c.floor() as i32);
        if own {
            let item = Stack::plain(Item::ARMOR_STAND, 1);
            self.pop_resource(blazerod_protocol::BlockPos { x, y, z }, item);
        }
        if worn {
            // `prevent_equipment_drop`: the Curse of Vanishing goes with the stand.
            for stack in wore.into_iter().filter(|stack| !stack.kind.vanishes) {
                let above = blazerod_protocol::BlockPos { x, y: y + 1, z };
                self.pop_resource(above, stack);
            }
        }
        self.remove_entities(&[target]);
    }

    /// `showBreakingParticles`.
    fn splinters(&mut self, [x, y, z]: [f64; 3], height: f64, width: f64) {
        let quarter = |size: f64| size as f32 / 4.0;
        let at = [x, y + height * 2.0 / 3.0, z];
        let packet = Clientbound::LevelParticles(LevelParticles {
            particle: Particle {
                kind: i32::from(ParticleType::BLOCK.id()),
                data: ParticleData::VarInt(i32::from(Block::OAK_PLANKS.default_state().id())),
            },
            override_limiter: false,
            always_show: false,
            x: at[0],
            y: at[1],
            z: at[2],
            x_dist: quarter(width),
            y_dist: quarter(height),
            z_dist: quarter(width),
            x_speed: 0.05,
            y_speed: 0.05,
            z_speed: 0.05,
            count: VarInt(10),
            randomization: VarInt(0),
        });
        let players = self.players.keys().copied().collect();
        self.show_particles(&packet, at, false, players);
    }
}

#[cfg(test)]
mod tests;
