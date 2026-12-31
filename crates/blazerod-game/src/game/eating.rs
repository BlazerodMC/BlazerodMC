//! Eating and drinking (`Consumable`, `FoodProperties`, `LivingEntity.updatingUsingItem`): the
//! server's tick alone ends it. Each client draws the particles from the flags and the equipment.
//!
//! Of the `on_consume_effects`, the random teleport is not done. What the other components give is
//! in `potions.rs`.

use std::collections::HashMap;

use blazerod_data::{AppliedEffect, ConsumeEffect, FoodDefaults, Item, MobEffect, REGISTRIES};
use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::clientbound::{Cooldown, EntityEvent};
use blazerod_protocol::{Identifier, VarInt};
use blazerod_world::save::GameType;
use blazerod_worldgen::random::RandomSource;

use super::combat::kinetic::Kinetic;
use super::combat::shield::Shield;
use super::equipping::equippable;
use super::potions::spend;
use super::{Game, Playing};
use crate::effect::{self, Instance};
use crate::entity_data::LIVING_FLAGS;
use crate::inventory::{Slot, Stack};
use crate::player::{codec_int, identifier, number};

/// `LivingEntity.LIVING_ENTITY_FLAG_IS_USING` and `..._OFF_HAND`.
const USING: u8 = 1;
const OFF_HAND: u8 = 2;
pub(super) const OFF_HAND_SLOT: usize = 40;
/// `EntityEvent.USE_ITEM_COMPLETE`: the client finishes the use on its side.
const USE_COMPLETE: i8 = 9;
/// `SoundSource.PLAYERS`.
pub(super) const PLAYERS_SOURCE: i32 = 7;
const BURP: &str = "minecraft:entity.player.burp";
/// `getUseDuration` of an item which is held up rather than consumed.
pub(super) const HELD_UP: i32 = 72_000;

/// The item in use.
#[derive(Debug, Clone, Copy)]
pub(super) struct Using {
    offhand: bool,
    item: Item,
    /// The charge of a spear, read when it was raised rather than at each tick.
    charge: Option<Kinetic>,
    /// `getUseDuration` of the stack when the use began.
    ticks: i32,
    /// `useItemRemaining`.
    remaining: i32,
}

/// `ItemCooldowns`: the ticks left to each group.
pub(super) type Cooldowns = HashMap<String, u32>;

pub(super) struct Consumable {
    ticks: i32,
    drinks: bool,
    sound: Option<String>,
}

pub(super) fn compound(tag: Option<&Tag>) -> Option<&Compound> {
    match tag {
        Some(Tag::Compound(compound)) => Some(compound),
        _ => None,
    }
}

pub(super) fn name_of(tag: Option<&Tag>) -> Option<String> {
    Some(tag.and_then(identifier)?.as_str().to_owned())
}

pub(super) fn consumable(stack: &Stack) -> Option<Consumable> {
    let ticks = |seconds: f32| (seconds * 20.0) as i32;
    match stack.patch("consumable") {
        None => stack.kind.item.defaults().consumable.map(|one| Consumable {
            ticks: ticks(one.seconds),
            drinks: one.drinks,
            sound: one.sound.map(str::to_owned),
        }),
        Some(set) => compound(set).map(|one| {
            let seconds = one.get("consume_seconds").and_then(number);
            Consumable {
                ticks: ticks(seconds.map_or(1.6, |s| s as f32)),
                drinks: matches!(one.get("animation"), Some(Tag::String(a))
                    if a.to_string_lossy() == "drink"),
                // A sound given inline has no name here, and is not played.
                sound: name_of(one.get("sound")),
            }
        }),
    }
}

/// A step of `on_consume_effects`, read once the item is consumed.
enum After {
    Apply(Vec<(MobEffect, Instance)>, f32),
    Remove(Vec<MobEffect>),
    Clear,
    Sound(String),
}

/// What one item may give or take: far above the 40 effects there are, and it bounds what the
/// components of a stack can cost.
pub(super) const MOST: usize = 64;

/// The effects one consumption may give or take, all its components together: an effect given
/// or removed costs one, a clear what it takes away. No item of the game needs more than 4.
const BUDGET: usize = 128;

pub(super) fn applied(one: &AppliedEffect) -> (MobEffect, Instance) {
    let instance = Instance {
        ambient: one.ambient,
        visible: one.visible,
        show_icon: one.show_icon,
        ..Instance::new(one.duration, one.amplifier)
    };
    (one.effect, instance)
}

fn after_consuming(stack: &Stack) -> Vec<After> {
    let Some(set) = stack.patch("consumable") else {
        let defaults = stack.kind.item.defaults().consumable;
        let of = |effect: &ConsumeEffect| match *effect {
            ConsumeEffect::Apply {
                effects,
                probability,
            } => After::Apply(effects.iter().map(applied).collect(), probability),
            ConsumeEffect::Remove(effects) => After::Remove(effects.to_vec()),
            ConsumeEffect::ClearAll => After::Clear,
            ConsumeEffect::Sound(sound) => After::Sound(sound.to_owned()),
        };
        return defaults.map_or_else(Vec::new, |one| one.effects.iter().map(of).collect());
    };
    let Some(Tag::List(list)) = compound(set).and_then(|one| one.get("on_consume_effects")) else {
        return Vec::new();
    };
    let one = |tag: &Tag| {
        let one = compound(Some(tag))?;
        Some(match name_of(one.get("type"))?.as_str() {
            "minecraft:apply_effects" => {
                let Some(Tag::List(effects)) = one.get("effects") else {
                    return None;
                };
                let effects = effects.iter().take(MOST).filter_map(effect::entry);
                let probability = one.get("probability").and_then(number);
                After::Apply(effects.collect(), probability.map_or(1.0, |p| p as f32))
            }
            "minecraft:remove_effects" => {
                let named = |tag: &Tag| MobEffect::from_name(&name_of(Some(tag))?);
                After::Remove(match one.get("effects")? {
                    Tag::List(effects) => effects.iter().take(MOST).filter_map(named).collect(),
                    single => named(single).into_iter().collect(),
                })
            }
            "minecraft:clear_all_effects" => After::Clear,
            // A sound given inline has no name here, and is not played.
            "minecraft:play_sound" => After::Sound(name_of(one.get("sound"))?),
            _ => return None,
        })
    };
    list.iter().take(MOST).filter_map(one).collect()
}

fn food(stack: &Stack) -> Option<FoodDefaults> {
    match stack.patch("food") {
        None => stack.kind.item.defaults().food,
        Some(set) => compound(set).and_then(|one| {
            Some(FoodDefaults {
                nutrition: one.get("nutrition").and_then(codec_int)?,
                saturation: one.get("saturation").and_then(number)? as f32,
                always: one
                    .get("can_always_eat")
                    .and_then(number)
                    .is_some_and(|always| always != 0.0),
            })
        }),
    }
}

/// The stack `use_remainder` turns into.
pub(super) fn remainder(stack: &Stack) -> Option<Stack> {
    let template = match stack.patch("use_remainder") {
        None => {
            let name = stack.kind.item.defaults().use_remainder?;
            let mut template = Compound::new();
            template.insert("id", Tag::String(name.into()));
            template
        }
        Some(set) => compound(set)?.clone(),
    };
    let item = Item::from_name(&name_of(template.get("id"))?)?;
    let count = template.get("count").and_then(codec_int).unwrap_or(1);
    let mut raw = Compound::new();
    for (key, value) in template.iter() {
        if key.as_bytes() != b"count" {
            raw.insert(key.clone(), value.clone());
        }
    }
    (1..=99)
        .contains(&count)
        .then(|| Stack::new(item, count, raw))
}

/// `getCooldownGroup`, and the ticks if the stack has `use_cooldown`.
fn cooldown(stack: &Stack) -> (String, Option<u32>) {
    let item = || stack.kind.item.name().to_owned();
    let ticks = |seconds: f32| (seconds * 20.0) as u32;
    match stack.patch("use_cooldown") {
        None => (item(), stack.kind.item.defaults().use_cooldown.map(ticks)),
        Some(set) => match compound(set) {
            Some(one) => (
                name_of(one.get("cooldown_group")).unwrap_or_else(item),
                one.get("seconds").and_then(number).map(|s| ticks(s as f32)),
            ),
            None => (item(), None),
        },
    }
}

pub(super) fn sound_id(name: &str) -> Option<i32> {
    let sounds = REGISTRIES
        .iter()
        .find(|registry| registry.name == "minecraft:sound_event")?;
    sounds.id(name).map(i32::from)
}

/// `ItemStack.nextDamageWillBreak`.
pub(super) fn about_to_break(stack: &Stack) -> bool {
    stack
        .durability()
        .is_some_and(|(damage, max)| damage >= max - 1)
}

impl Playing {
    pub(super) fn hand_slot(&self, offhand: bool) -> usize {
        match offhand {
            true => OFF_HAND_SLOT,
            false => self.player.selected_slot.into(),
        }
    }

    pub(super) fn held(&mut self, offhand: bool) -> Option<Stack> {
        let slot = self.hand_slot(offhand);
        match &self.player.inventory_mut().slots[slot] {
            Slot::Stack(stack) => Some(stack.clone()),
            _ => None,
        }
    }

    pub(super) fn cooling_down(&self, stack: &Stack) -> bool {
        let (group, _) = cooldown(stack);
        self.cooldowns.get(&group).is_some_and(|&left| left > 0)
    }

    pub(super) fn send_slots(&mut self, slots: &[usize]) {
        for &slot in slots {
            let now = self.player.inventory_mut().slots[slot].clone();
            let mut out = std::mem::take(&mut self.out);
            self.body.equipment.send_changed(slot, &now, &mut out);
            self.out = out;
        }
    }

    /// `ServerPlayerGameMode.useItem` with `Consumable.startConsuming`. True if a use which lasts
    /// has started or goes on; one which takes no time is left to [`Game::eat_at_once`].
    pub(super) fn start_using(&mut self, offhand: bool) -> bool {
        if self.player.game_mode == GameType::Spectator {
            return false;
        }
        let Some(stack) = self.held(offhand) else {
            return false;
        };
        if self.cooling_down(&stack) {
            return false;
        }
        if stack.kind.item == Item::BOW {
            // `BowItem.use`: nothing to shoot, nothing to draw.
            let loaded = self.ammunition(false).is_some();
            if loaded {
                self.begin_use(offhand, &stack, HELD_UP);
            }
            return loaded;
        }
        if stack.kind.item == Item::TRIDENT {
            // `TridentItem.use`: not about to break, and with Riptide only when wet.
            let riptide = crate::tool::enchantment(Some(&stack), "minecraft:riptide") > 0;
            let held = (!riptide || self.drenched) && !about_to_break(&stack);
            if held {
                self.begin_use(offhand, &stack, HELD_UP);
            }
            return held;
        }
        if stack.kind.item == Item::MAP {
            self.unfolds = Some(offhand);
            return false;
        }
        let boosts = stack.kind.item == Item::FIREWORK_ROCKET && self.gliding();
        let thrown = crate::thrown::kind_of(stack.kind.item).is_some();
        let charge = stack.kind.item == Item::WIND_CHARGE;
        if stack.kind.item == Item::FISHING_ROD || thrown || boosts || charge {
            self.throws = Some(offhand);
            return false;
        }
        if stack.kind.item == Item::CROSSBOW {
            return self.use_crossbow(offhand, &stack);
        }
        let Some(consumable) = consumable(&stack) else {
            // `Item.use`: what blocks is held up, unless a use of it swaps it on.
            let worn = equippable(&stack).is_some_and(|one| one.swappable);
            let charge = Kinetic::of(&stack);
            if worn || Shield::of(&stack).is_none() && charge.is_none() {
                return false;
            }
            if Shield::of(&stack).is_none() {
                // `KineticWeapon.makeSound`.
                self.raised = charge.and_then(|charge| charge.sound);
            }
            self.begin_use(offhand, &stack, HELD_UP);
            return true;
        };
        let full = food(&stack).is_some_and(|food| {
            // `Player.canEat`.
            !(self.player.abilities.invulnerable || food.always || self.player.food < 20)
        });
        if full {
            return false;
        }
        if consumable.ticks <= 0 {
            self.eats_at_once = Some(offhand);
            return false;
        }
        self.begin_use(offhand, &stack, consumable.ticks);
        true
    }

    /// `startUsingItem`: a use which goes on is not started over.
    pub(super) fn begin_use(&mut self, offhand: bool, stack: &Stack, ticks: i32) {
        if self.using.is_none() {
            self.stabbed.clear();
            self.using = Some(Using {
                charge: Kinetic::of(stack),
                offhand,
                item: stack.kind.item,
                ticks,
                remaining: ticks,
            });
            let flags = if offhand { USING | OFF_HAND } else { USING };
            self.body
                .data
                .set_byte(LIVING_FLAGS, flags | self.spinning());
        }
    }

    /// The hand, the item and the ticks left of the use under way.
    pub(super) fn used(&self) -> Option<(bool, Item, i32)> {
        let using = self.using?;
        Some((using.offhand, using.item, using.remaining))
    }

    /// Whether an item is in use.
    #[cfg(test)]
    pub(super) fn is_using(&self) -> bool {
        self.using.is_some()
    }

    /// Whether what is in use is in the main hand.
    pub(super) fn uses_main_hand(&self) -> bool {
        self.using.is_some_and(|using| !using.offhand)
    }

    /// Whether what is in use is in the off hand.
    pub(super) fn uses_off_hand(&self) -> bool {
        self.using.is_some_and(|using| using.offhand)
    }

    /// The stack which blocks and its hand, once it has been up for its delay
    /// (`getItemBlockingWith`).
    pub(super) fn blocking_with(&mut self) -> Option<(Stack, bool, Shield)> {
        let using = self.using?;
        let stack = self.held(using.offhand)?;
        let shield = Shield::of(&stack).filter(|_| stack.kind.item == using.item)?;
        let up = using.ticks - using.remaining;
        (up >= shield.delay_ticks()).then_some((stack, using.offhand, shield))
    }

    /// Puts the group of `stack` in cooldown for `ticks` (`ItemCooldowns.addCooldown`).
    pub(super) fn add_cooldown(&mut self, stack: &Stack, ticks: u32) {
        let (group, _) = cooldown(stack);
        self.send_cooldown(&group, i32::try_from(ticks).unwrap_or(i32::MAX));
        self.cooldowns.insert(group, ticks);
    }

    /// The cooldown a use of `stack` starts, if it has `use_cooldown`.
    pub(super) fn start_cooldown(&mut self, stack: &Stack) {
        if let (_, Some(ticks)) = cooldown(stack) {
            self.add_cooldown(stack, ticks);
        }
    }

    /// `stopUsingItem`; the hand stays in the flags, as vanilla leaves it.
    pub(super) fn stop_using(&mut self) {
        if let Some(using) = self.using.take() {
            let flags = if using.offhand { OFF_HAND } else { 0 };
            self.body
                .data
                .set_byte(LIVING_FLAGS, flags | self.spinning());
        }
    }

    /// `handleSetCarriedItem`: another slot ends the use of the main hand.
    pub(super) fn change_slot(&mut self, slot: u8) {
        if slot != self.player.selected_slot && self.using.is_some_and(|using| !using.offhand) {
            self.stop_using();
        }
    }

    /// `ItemCooldowns.tick`.
    fn tick_cooldowns(&mut self) {
        let over = |_: &String, left: &mut u32| {
            *left = left.saturating_sub(1);
            *left == 0
        };
        let ended: Vec<String> = self
            .cooldowns
            .extract_if(over)
            .map(|(group, _)| group)
            .collect();
        for group in ended {
            self.send_cooldown(&group, 0);
        }
    }

    fn send_cooldown(&mut self, group: &str, duration: i32) {
        let Ok(group) = Identifier::parse(group) else {
            return;
        };
        let duration = VarInt(duration);
        self.send(&Clientbound::Cooldown(Cooldown { group, duration }));
    }
}

impl Game {
    /// Each player's item in use, then their cooldowns (`Player.tick`), before their food
    /// (`ServerPlayer.doTick`).
    pub(super) fn tick_eating(&mut self) {
        for id in self.ids() {
            let Some(playing) = self.players.get_mut(&id) else {
                continue;
            };
            if playing.waits_for_terrain(&self.chunks) {
                continue;
            }
            self.tick_use(id);
            self.tick_riptide(id);
            if let Some(playing) = self.players.get_mut(&id) {
                playing.tick_cooldowns();
            }
        }
    }

    /// `LivingEntity.updatingUsingItem`, and `completeUsingItem` once it is over.
    fn tick_use(&mut self, id: i32) {
        let Some(playing) = self.players.get_mut(&id) else {
            return;
        };
        let Some(mut using) = playing.using else {
            return;
        };
        let held = playing.held(using.offhand);
        let Some(stack) = held.filter(|stack| stack.kind.item == using.item) else {
            return playing.stop_using();
        };
        let remaining = using.remaining;
        using.remaining -= 1;
        playing.using = Some(using);
        if let Some(charge) = using.charge {
            // `onUseTick`.
            self.charge_tick(id, using.offhand, &charge, using.ticks - remaining);
        }
        if using.item == Item::BRUSH {
            self.brush_tick(id, using.offhand, using.ticks - remaining + 1);
            // It may have stopped there, and a brush ends without a word.
            if let Some(playing) = self.players.get_mut(&id)
                && using.remaining <= 0
            {
                playing.stop_using();
            }
            return;
        }
        if using.item == Item::CROSSBOW {
            let held_for = using.ticks - remaining;
            self.crossbow_tick(id, using.offhand, &stack, held_for);
        }
        if let Some(consumable) = consumable(&stack) {
            let used = consumable.ticks.saturating_sub(remaining);
            // `shouldEmitParticlesAndSounds`.
            if used > (consumable.ticks as f32 * 0.218_75) as i32 && remaining % 4 == 0 {
                self.consuming_sound(id, &consumable);
            }
        }
        if using.remaining > 0 {
            return;
        }
        if let Some(playing) = self.players.get_mut(&id) {
            playing.send(&Clientbound::EntityEvent(EntityEvent {
                entity_id: id,
                event: USE_COMPLETE,
            }));
            playing.stop_using();
        }
        self.consume(id, using.offhand, &stack);
    }

    /// The end of `ItemStack.use` for a use which takes no time: a use of the other hand goes on.
    pub(super) fn eat_at_once(&mut self, id: i32) {
        let Some(playing) = self.players.get_mut(&id) else {
            return;
        };
        let raised = playing
            .raised
            .take()
            .map(|sound| (sound, playing.player.position));
        let eats = playing.eats_at_once.take();
        if let Some((sound, at)) = raised {
            self.play_sound(Some(id), at, sound.id().into(), PLAYERS_SOURCE, 1.0, 1.0);
        }
        let Some(playing) = self.players.get_mut(&id) else {
            return;
        };
        let Some(offhand) = eats else {
            return;
        };
        let built = playing.built();
        if let Some(stack) = playing.held(offhand) {
            self.consume(id, offhand, &stack);
        }
        if let Some(playing) = self.players.get_mut(&id) {
            playing.charge_builds(built, &mut self.load);
        }
    }

    /// `Consumable.onConsume` and `applyAfterUseComponentSideEffects`.
    fn consume(&mut self, id: i32, offhand: bool, stack: &Stack) {
        let Some(playing) = self.players.get_mut(&id) else {
            return;
        };
        let Some(consumable) = consumable(stack) else {
            return;
        };
        let creative = playing.player.game_mode == GameType::Creative;
        let slot = playing.hand_slot(offhand);
        // A slot which may not change gives nothing, or it would feed forever.
        if !creative && !playing.player.inventory_mut().take_one(slot) {
            playing.body.equipment.refresh();
            return;
        }
        self.consuming_sound(id, &consumable);
        if let Some(food) = food(stack) {
            if let Some(sound) = &consumable.sound {
                let pitch = self.triangle(1.0, 0.4);
                self.voice(id, sound, 1.0, pitch);
            }
            if let Some(playing) = self.players.get_mut(&id) {
                playing.player.eat(food.nutrition, food.saturation);
            }
            let pitch = self.entities.random.next_float() * 0.1 + 0.9;
            self.voice(id, BURP, 0.5, pitch);
        }
        let mut budget = BUDGET;
        self.apply_listeners(id, stack, &mut budget);
        self.apply_after(id, after_consuming(stack), budget);
        let Some(playing) = self.players.get_mut(&id) else {
            return;
        };
        let (group, ticks) = cooldown(stack);
        if let Some(ticks) = ticks {
            playing.cooldowns.insert(group.clone(), ticks);
            playing.send_cooldown(&group, i32::try_from(ticks).unwrap_or(i32::MAX));
        }
        if creative {
            return;
        }
        let selected = playing.player.selected_slot.into();
        let mut changed = vec![slot];
        if let Some(mut left) = remainder(stack) {
            let inventory = playing.player.inventory_mut();
            // Copied from the components of the stack: it costs what a crafted result does.
            inventory.built += left.kind.weight;
            if inventory.slots[slot] == Slot::Empty {
                inventory.fill(slot, left);
            } else {
                changed.extend(
                    inventory
                        .add(&mut left, selected, false)
                        .unwrap_or_default(),
                );
                if left.count > 0 {
                    playing.drop_item(left, false);
                }
            }
        }
        playing.send_slots(&changed);
        self.spawn_tosses(id);
    }

    /// `ConsumeEffect.apply`, one after the other, until the budget is spent.
    fn apply_after(&mut self, id: i32, steps: Vec<After>, mut budget: usize) {
        for step in steps {
            match step {
                After::Apply(effects, probability) => {
                    if self.entities.random.next_float() >= probability {
                        continue;
                    }
                    for (effect, instance) in effects {
                        if !spend(&mut budget, 1) {
                            return;
                        }
                        self.add_effect(id, effect, instance);
                    }
                }
                After::Remove(effects) => {
                    for effect in effects {
                        if !spend(&mut budget, 1) {
                            return;
                        }
                        self.remove_effect(id, effect);
                    }
                }
                After::Clear => {
                    let held = self.players.get(&id);
                    let held = held.map_or(0, |p| p.player.effects.iter().count());
                    if !spend(&mut budget, held) {
                        return;
                    }
                    self.clear_effects(id);
                }
                After::Sound(sound) => self.heard(id, &sound),
            }
        }
    }

    /// `Level.playSound` at the block of the player, who hears it too.
    fn heard(&mut self, id: i32, sound: &str) {
        let at = self.players.get(&id).map(|playing| playing.player.position);
        if let (Some(at), Some(event)) = (at, sound_id(sound)) {
            let centre = at.map(|v| v.floor() + 0.5);
            self.play_sound(None, centre, event, PLAYERS_SOURCE, 1.0, 1.0);
        }
    }

    /// `Consumable.emitParticlesAndSounds`, of which the server only plays the sound.
    fn consuming_sound(&mut self, id: i32, consumable: &Consumable) {
        let Some(sound) = &consumable.sound else {
            return;
        };
        let (volume, pitch) = if consumable.drinks {
            (0.5, self.entities.random.next_float() * 0.1 + 0.9)
        } else {
            let volume = if self.entities.random.next_bool() {
                0.5
            } else {
                1.0
            };
            (volume, self.triangle(1.0, 0.2))
        };
        self.voice(id, sound, volume, pitch);
    }

    pub(super) fn triangle(&mut self, mode: f32, deviation: f32) -> f32 {
        let random = &mut self.entities.random;
        mode + deviation * (random.next_float() - random.next_float())
    }

    /// `Player.playSound`: the others hear it, their own client plays it for itself.
    fn voice(&mut self, id: i32, sound: &str, volume: f32, pitch: f32) {
        let at = self.players.get(&id).map(|playing| playing.player.position);
        if let (Some(at), Some(event)) = (at, sound_id(sound)) {
            self.play_sound(Some(id), at, event, PLAYERS_SOURCE, volume, pitch);
        }
    }
}

#[cfg(test)]
mod tests;
