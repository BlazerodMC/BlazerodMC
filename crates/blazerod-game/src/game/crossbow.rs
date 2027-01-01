//! The crossbow (`CrossbowItem`): held until it is loaded, then shot by the next use. It takes
//! arrows, and a rocket held in a hand.

use blazerod_data::{EntityType, Item, SoundEvent};
use blazerod_nbt::{Compound, Tag};
use blazerod_worldgen::random::RandomSource;

use super::arrows::is_arrow;
use super::buckets::view;
use super::combat::enchanted::enchanted;
use super::eating::{HELD_UP, PLAYERS_SOURCE};
use super::{Game, Playing};
use crate::arrow::{Arrow, Pickup, spread};
use crate::entities::Entity;
use crate::inventory::{Slot, Stack, read_slot};
use crate::rocket::Rocket;
use crate::tool;

const CHARGED: &str = "charged_projectiles";
const INTANGIBLE: &str = "intangible_projectile";
/// The speed of what a crossbow shoots, and of a shot with a rocket in it.
const POWER: f32 = 3.15;
const ROCKET_POWER: f32 = 1.6;
/// What a rocket takes of the crossbow (`getDurabilityUse`).
const ROCKET_WEAR: i32 = 3;
/// The arrows one shot can take from a stack written by hand: the rest stay loaded.
const MOST: usize = 64;

/// What the `component` of the enchantments of `stack` makes of `base`: how many it shoots,
/// how far apart, how many bodies it goes through.
fn counted(stack: &Stack, component: &str, base: f32) -> f32 {
    enchanted(Some(stack), component, None, EntityType::PLAYER, base)
}

/// `getChargeDuration`: 1.25 seconds, a quarter less for each level of quick charge.
pub(crate) fn charge_time(stack: &Stack) -> i32 {
    let level = tool::enchantment(Some(stack), "minecraft:quick_charge");
    let seconds = 1.25_f32 - 0.25 * level.clamp(0, 255) as f32;
    (seconds * 20.0).floor().max(0.0) as i32
}

/// The entries of what is loaded.
fn loaded(stack: &Stack) -> &[Tag] {
    match stack.component(CHARGED) {
        Some(Tag::List(list)) => list,
        _ => &[],
    }
}

/// The sounds of the draw which come with this tick of it, `held` counting the ticks before.
pub(super) fn draw_sounds(stack: &Stack, held: i32) -> impl Iterator<Item = SoundEvent> {
    let time = charge_time(stack);
    // Whether this tick is the first at which the draw is this far.
    let past = move |ticks: i32, part: f32| ticks as f32 / time as f32 >= part;
    // Quick charge has its own sound for the start, and none for the middle.
    let quick = [
        SoundEvent::ITEM_CROSSBOW_QUICK_CHARGE_1,
        SoundEvent::ITEM_CROSSBOW_QUICK_CHARGE_2,
        SoundEvent::ITEM_CROSSBOW_QUICK_CHARGE_3,
    ];
    let level = tool::enchantment(Some(stack), "minecraft:quick_charge");
    let sounds = match usize::try_from(level) {
        Ok(level @ 1..) => [Some(quick[level.min(quick.len()) - 1]), None],
        _ => [
            Some(SoundEvent::ITEM_CROSSBOW_LOADING_START),
            Some(SoundEvent::ITEM_CROSSBOW_LOADING_MIDDLE),
        ],
    };
    let due = move |(part, sound): (f32, Option<SoundEvent>)| {
        sound.filter(|_| past(held, part) && !past(held - 1, part))
    };
    [0.2, 0.5].into_iter().zip(sounds).filter_map(due)
}

/// Whether the draw is over, and nothing is in it yet.
pub(super) fn ready_to_load(stack: &Stack, held: i32) -> bool {
    held as f32 / charge_time(stack) as f32 >= 1.0 && loaded(stack).is_empty()
}

/// What goes into the crossbow for the one `ammunition`: with multishot the others cost nothing
/// and cannot be picked up.
pub(super) fn charge(crossbow: &Stack, ammunition: &Stack) -> Tag {
    let count = counted(crossbow, "minecraft:projectile_count", 1.0) as usize;
    let free = ammunition.with_component(INTANGIBLE, Some(Tag::Compound(Compound::new())));
    let mut list = vec![Tag::Compound(ammunition.with_count(1).entry())];
    list.resize(
        count.clamp(1, MOST),
        Tag::Compound(free.with_count(1).entry()),
    );
    Tag::List(list)
}

/// What is shot out of `crossbow`, and what stays in it.
pub(super) fn unload(crossbow: &Stack) -> (Vec<Stack>, Stack) {
    let mut shots = Vec::new();
    let mut kept = Vec::new();
    for entry in loaded(crossbow) {
        match read_slot(entry) {
            Slot::Stack(stack) if shots.len() < MOST && (is_arrow(&stack) || is_rocket(&stack)) => {
                shots.push(stack);
            }
            _ => kept.push(entry.clone()),
        }
    }
    let kept = (!kept.is_empty()).then_some(Tag::List(kept));
    (shots, crossbow.with_component(CHARGED, kept))
}

/// `performShooting`: the degrees aside of each of `shots`, the first along the aim, then on
/// either side in turn.
pub(super) fn fan(weapon: &Stack, shots: usize) -> impl Iterator<Item = f32> {
    let spread = counted(weapon, "minecraft:projectile_spread", 0.0);
    let others = shots.saturating_sub(1);
    let step = match others {
        0 => 0.0,
        _ => 2.0 * spread / others as f32,
    };
    let offset = (others % 2) as f32 * step / 2.0;
    (0..shots).map(move |index| {
        let side = if index % 2 == 1 { -1.0 } else { 1.0 };
        offset + side * index.div_ceil(2) as f32 * step
    })
}

/// `getShotPitch`: the arrows beside the first one are higher and lower.
pub(super) fn shot_pitch(index: usize, random: &mut impl RandomSource) -> f32 {
    match index {
        0 => 1.0,
        _ => {
            let part = if index & 1 == 1 { 0.63_f32 } else { 0.43 };
            1.0 / (random.next_float() * 0.5 + 1.8) + part
        }
    }
}

impl Playing {
    /// `CrossbowItem.use`: a loaded one shoots, which the game carries out; else it is drawn if
    /// there is something to load. True if a use has started.
    pub(super) fn use_crossbow(&mut self, offhand: bool, stack: &Stack) -> bool {
        if !loaded(stack).is_empty() {
            self.shoots = Some(offhand);
            return false;
        }
        let ready = self.ammunition(true).is_some();
        if ready {
            self.begin_use(offhand, stack, HELD_UP);
        }
        ready
    }
}

impl Game {
    /// `onUseTick`: the sounds of the draw, and the arrow goes in once it is over. `held` counts
    /// the ticks before this one.
    pub(super) fn crossbow_tick(&mut self, id: i32, offhand: bool, stack: &Stack, held: i32) {
        let Some(playing) = self.players.get(&id) else {
            return;
        };
        let at = playing.player.position;
        for sound in draw_sounds(stack, held) {
            let sound = i32::from(sound.id());
            self.play_sound(None, at, sound, PLAYERS_SOURCE, 0.5, 1.0);
        }
        if ready_to_load(stack, held) && self.load_crossbow(id, offhand, stack) {
            let pitch = 1.0 / (self.entities.random.next_float() * 0.5 + 1.0) + 0.2;
            let sound = i32::from(SoundEvent::ITEM_CROSSBOW_LOADING_END.id());
            self.play_sound(None, at, sound, PLAYERS_SOURCE, 1.0, pitch);
        }
    }

    /// `tryLoadProjectiles`: one arrow moves into the crossbow, none is spent in creative.
    fn load_crossbow(&mut self, id: i32, offhand: bool, crossbow: &Stack) -> bool {
        let Some(playing) = self.players.get_mut(&id) else {
            return false;
        };
        let Some((slot, ammunition)) = playing.ammunition(true) else {
            return false;
        };
        let endless = tool::enchantment(Some(crossbow), "minecraft:infinity") > 0
            && ammunition.kind.item == Item::ARROW;
        let spent = slot.filter(|_| !playing.player.abilities.instabuild && !endless);
        let ammunition = match spent {
            Some(slot) => {
                if !playing.player.inventory_mut().take_one(slot) {
                    playing.body.equipment.refresh();
                    return false;
                }
                playing.send_slots(&[slot]);
                ammunition
            }
            None => ammunition.with_component(INTANGIBLE, Some(Tag::Compound(Compound::new()))),
        };
        let list = charge(crossbow, &ammunition);
        let into = playing.hand_slot(offhand);
        let filled = crossbow.with_component(CHARGED, Some(list));
        playing.player.inventory_mut().slots[into] = Slot::Stack(filled);
        playing.body.equipment.touch();
        playing.send_slots(&[into]);
        true
    }

    /// `performShooting`, for the crossbow `id` has just used.
    pub(super) fn shoot_crossbow(&mut self, id: i32) {
        let Some(playing) = self.players.get_mut(&id) else {
            return;
        };
        let Some(offhand) = playing.shoots.take() else {
            return;
        };
        let slot = playing.hand_slot(offhand);
        let Some(crossbow) = playing.held(offhand) else {
            return;
        };
        let (shots, emptied) = unload(&crossbow);
        if shots.is_empty() {
            return;
        }
        playing.player.inventory_mut().slots[slot] = Slot::Stack(emptied.clone());
        playing.body.equipment.touch();
        playing.send_slots(&[slot]);
        // The arrows remember the crossbow without what is in it.
        let weapon = crossbow.with_component(CHARGED, None);
        let angles: Vec<f32> = fan(&weapon, shots.len()).collect();
        let power = match shots.iter().any(is_rocket) {
            true => ROCKET_POWER,
            false => POWER,
        };
        for (index, (ammunition, angle)) in shots.into_iter().zip(angles).enumerate() {
            let wear = if is_rocket(&ammunition) {
                ROCKET_WEAR
            } else {
                1
            };
            self.fire(id, &weapon, &ammunition, (index, angle), power);
            self.damage_item(id, slot, wear);
            let holds = self
                .players
                .get_mut(&id)
                .and_then(|them| them.held(offhand));
            if holds.is_none_or(|held| held.kind.item != Item::CROSSBOW) {
                break;
            }
        }
    }

    /// One arrow or rocket of a shot: along the look, without the movement of the shooter; an
    /// arrow is always critical.
    fn fire(
        &mut self,
        id: i32,
        crossbow: &Stack,
        ammunition: &Stack,
        (index, angle): (usize, f32),
        power: f32,
    ) {
        let Some(playing) = self.players.get(&id) else {
            return;
        };
        let player = &playing.player;
        let [x, y, z] = player.position;
        let eyes = y + f64::from(playing.size().eye);
        let aim = turned(
            view(player.yaw, player.pitch),
            view(player.yaw, player.pitch - 90.0),
            angle,
        );
        let (owner, at) = (playing.uuid, player.position);
        let tangible = !ammunition.has_component(INTANGIBLE);
        let loose = ammunition.with_component(INTANGIBLE, None).with_count(1);
        let uuid = self.random_uuid();
        self.last_entity_id += 1;
        let entity = self.last_entity_id;
        let shot = if is_rocket(ammunition) {
            let from = [x, eyes - f64::from(0.15_f32), z];
            let random = &mut self.entities.random;
            let mut rocket = Rocket::new(entity, uuid, from, loose, random);
            rocket.shoot(spread(aim, power, 1.0, random));
            (rocket.owner, rocket.owner_id) = (Some(owner), id);
            Entity::from(rocket)
        } else {
            let from = [x, eyes - f64::from(0.1_f32), z];
            let mut arrow = Arrow::new(entity, uuid, from, loose);
            arrow.shoot_along(aim, power, 1.0, &mut self.entities.random);
            (arrow.critical, arrow.dirty, arrow.crossbow) = (true, true, true);
            arrow.pickup = match tangible {
                true => Pickup::Allowed,
                false => Pickup::CreativeOnly,
            };
            arrow.fired_from(crossbow.clone());
            let pierce = counted(crossbow, "minecraft:projectile_piercing", 0.0);
            arrow.pierce = pierce.clamp(0.0, f32::from(i8::MAX)) as u8;
            (arrow.owner, arrow.owner_id) = (Some(owner), id);
            Entity::from(arrow)
        };
        let pitch = shot_pitch(index, &mut self.entities.random);
        let sound = i32::from(SoundEvent::ITEM_CROSSBOW_SHOOT.id());
        self.play_sound(None, at, sound, PLAYERS_SOURCE, 1.0, pitch);
        self.add_entity(shot);
    }
}

pub(super) fn is_rocket(stack: &Stack) -> bool {
    stack.kind.item == Item::FIREWORK_ROCKET
}

/// `look` turned by `degrees` around `up`, which is at right angles to it.
pub(super) fn turned(look: [f64; 3], up: [f64; 3], degrees: f32) -> [f64; 3] {
    if degrees == 0.0 {
        return look;
    }
    let (sine, cosine) = degrees.to_radians().sin_cos();
    let [v, k] = [look, up].map(|of| of.map(|c| c as f32));
    let across = [
        k[1] * v[2] - k[2] * v[1],
        k[2] * v[0] - k[0] * v[2],
        k[0] * v[1] - k[1] * v[0],
    ];
    std::array::from_fn(|a| f64::from(v[a] * cosine + across[a] * sine))
}

#[cfg(test)]
mod tests;
