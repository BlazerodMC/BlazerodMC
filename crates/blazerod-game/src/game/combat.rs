//! A hit by a player: `ServerGamePacketListenerImpl.handleAttack`, `Player.attack` and the
//! knockback of `LivingEntity`. The sweep and the particles are in `combat/sweep.rs`, the jab of a piercing weapon in
//! `combat/stab.rs`, blocking in `combat/shield.rs`, the smash of a mace in `combat/mace.rs`, the
//! charge of a spear in `combat/kinetic.rs`. Players and creatures can be hit
//! ([`Game::attack_packet`]).

use blazerod_data::EntityType;
use blazerod_data::synced::DAMAGE_TYPE;
use blazerod_data::{AttackRange, DataComponentType, Item, MobEffect, SoundEvent, StatType};
use blazerod_nbt::Tag;
use blazerod_protocol::VarInt;
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::clientbound::HurtAnimation;
use blazerod_protocol::play::entity::SetEntityMotion;
use blazerod_protocol::play::serverbound::PlayerCommandAction;
use blazerod_text::{Color, Text};
use blazerod_world::save::GameType;
use blazerod_worldgen::mth::{cos, sin};
use blazerod_worldgen::random::RandomSource;
use enchanted::{DAMAGE, KNOCKBACK, SMASH_PER_BLOCK, enchanted};

use super::arrows;
use super::{Game, Playing};
use crate::collision::Bounds;
use crate::entity_data::SPRINT;
use crate::fireball::Fireball;
use crate::inventory::{Slot, Stack};
use crate::loaded_chunks::LoadedChunks;
use crate::mirror::lp;
use crate::mob::Mob;
use crate::player::{codec_int, identifier, index_of, number};

pub(super) mod enchanted;
pub(super) mod kinetic;
mod mace;
pub(super) mod shield;
mod stab;
mod sweep;

/// `SoundSource.PLAYERS`.
const PLAYERS_SOURCE: i32 = 7;
/// What the server allows beyond the reach of a weapon, for the lag of a client.
const REACH_LEEWAY: f64 = 3.0;
/// The ticks by which a client may be ahead on the charge (`cannotAttackWithItem`).
const CHARGE_LEEWAY: f64 = 5.0;
/// What a game mode of creative adds to the reach on entities.
const CREATIVE_REACH: f64 = 2.0;
/// The knockback of any hit which has one: a 32 bit number in vanilla.
const HURT_KNOCKBACK: f64 = 0.4_f32 as f64;
/// What a hit of a sprinting player adds to the knockback of the weapon.
const SPRINT_KNOCKBACK: f32 = 0.5;
/// `ClientboundAnimatePacket.CRITICAL_HIT`.
const CRITICAL_HIT: u8 = 1;
const MAGIC_CRITICAL_HIT: u8 = 2;
const INVALID_TARGET: &str = "multiplayer.disconnect.invalid_entity_attacked";

/// The charge of the attacks of a player, which grows with the ticks since the latest one.
#[derive(Debug, Default)]
pub(super) struct Charge {
    /// `attackStrengthTicker`.
    ticks: u32,
    /// The held slot and the item in it when last looked at (`lastItemInMainHand`).
    held: Option<(u8, Option<Item>)>,
}

impl Charge {
    /// `resetAttackStrengthTicker`: an attack, a swing, a drop or another item in hand.
    pub(super) fn reset(&mut self) {
        self.ticks = 0;
    }
}

/// The stack of a slot, if there is one.
fn stack_of(slot: Option<&Slot>) -> Option<&Stack> {
    match slot {
        Some(Slot::Stack(stack)) => Some(stack),
        _ => None,
    }
}

/// Whether the stack has the component `kind`, named `name`.
fn has(stack: &Stack, name: &str, kind: DataComponentType) -> bool {
    match stack.patch(name) {
        Some(value) => value.is_some(),
        None => stack.kind.item.defaults().components.contains(&kind),
    }
}

/// The default value of a component which is a number or a string, as written in SNBT.
fn plain(stack: &Stack, kind: DataComponentType) -> Option<&'static str> {
    let defaults = stack.kind.item.defaults().plain.iter();
    defaults.filter(|one| one.0 == kind).map(|one| one.1).next()
}

/// `minimum_attack_charge`. A player file keeps what it says: a value out of the range of
/// vanilla's codec (NaN too) leaves that of the item, as for the components below.
fn minimum_charge(stack: &Stack) -> f32 {
    let own = || {
        plain(stack, DataComponentType::MINIMUM_ATTACK_CHARGE)
            .and_then(|written| written.parse().ok())
            .unwrap_or(0.0)
    };
    match stack.patch("minimum_attack_charge") {
        None => own(),
        Some(None) => 0.0,
        Some(Some(value)) => number(value)
            .map(|value| value as f32)
            .filter(|value| (0.0..=1.0).contains(value))
            .unwrap_or_else(own),
    }
}

/// `attack_range`, `None` for the reach of the player's own.
fn attack_range(stack: &Stack) -> Option<AttackRange> {
    let own = stack.kind.item.defaults().attack_range;
    let written = match stack.patch("attack_range") {
        None => return own,
        Some(None) => return None,
        Some(Some(Tag::Compound(written))) => written,
        Some(Some(_)) => return own,
    };
    // The bounds of `AttackRange.CODEC`: the reach is the length of a line walked block by block.
    let of = |name, default, most| {
        let value = match written.get(name) {
            Some(value) => number(value)? as f32,
            None => default,
        };
        (0.0..=most).contains(&value).then_some(value)
    };
    let read = || {
        Some(AttackRange {
            min_reach: of("min_reach", 0.0, 64.0)?,
            max_reach: of("max_reach", 3.0, 64.0)?,
            min_creative_reach: of("min_creative_reach", 0.0, 64.0)?,
            max_creative_reach: of("max_creative_reach", 5.0, 64.0)?,
            hitbox_margin: of("hitbox_margin", 0.3, 1.0)?,
            mob_factor: of("mob_factor", 1.0, 2.0)?,
        })
    };
    read().or(own)
}

/// The durability a hit takes off a weapon; `None` without the `weapon` component.
fn weapon_damage(stack: &Stack) -> Option<i32> {
    let own = || stack.kind.item.defaults().weapon_damage.map(|d| d as i32);
    match stack.patch("weapon") {
        None => own(),
        Some(Some(Tag::Compound(written))) => {
            let damage = written.get("item_damage_per_attack");
            let damage = damage.map_or(Some(1), codec_int);
            damage.filter(|&damage| damage >= 0).or_else(own)
        }
        Some(_) => None,
    }
}

/// The damage type of a smash: the `damage_type` of the stack, else that of the mace, as when
/// the stack has had it removed.
fn source_of_smash(stack: Option<&Stack>) -> Option<u16> {
    match stack.filter(|stack| matches!(stack.patch("damage_type"), Some(Some(_)))) {
        Some(stack) => source_of(Some(stack)),
        None => DAMAGE_TYPE.registry.id("minecraft:mace_smash"),
    }
}

/// The damage type of a hit with `stack` (`damage_type`, else that of a player).
fn source_of(stack: Option<&Stack>) -> Option<u16> {
    let written = stack.and_then(|stack| match stack.patch("damage_type") {
        Some(value) => value.and_then(identifier).map(|id| id.as_str().to_owned()),
        None => plain(stack, DataComponentType::DAMAGE_TYPE)
            .map(|written| written.trim_matches('"').to_owned()),
    });
    written
        .and_then(|name| DAMAGE_TYPE.registry.id(&name))
        .or_else(|| DAMAGE_TYPE.registry.id("minecraft:player_attack"))
}

/// The square of the distance from `point` to the nearest point of `bounds`.
fn distance_squared(point: [f64; 3], bounds: &Bounds) -> f64 {
    let gap = |axis: usize| {
        let low = bounds.min[axis] - point[axis];
        low.max(point[axis] - bounds.max[axis]).max(0.0)
    };
    gap(0) * gap(0) + gap(1) * gap(1) + gap(2) * gap(2)
}

impl Playing {
    /// What the main hand holds, from the file if nothing changed the inventory.
    pub(super) fn held_stack(&self) -> Option<Stack> {
        let slot = usize::from(self.player.selected_slot);
        match self.player.changed_inventory() {
            Some(inventory) => stack_of(inventory.slots.get(slot)).cloned(),
            None => stack_of(self.player.inventory().slots.get(slot)).cloned(),
        }
    }

    /// The name of what is held, if it was given one, as a death message shows it
    /// (`ItemStack.getDisplayName`, without its hover).
    pub(super) fn named_weapon(&self) -> Option<Text> {
        let stack = self.held_stack()?;
        let custom = stack.patch("custom_name")??;
        let mut name = Text::from_nbt(custom).0?;
        name.style_mut().italic = Some(true);
        let inner = Text::literal("").append(name);
        let enchanted = matches!(stack.patch("enchantments"), Some(Some(Tag::Compound(all)))
            if all.iter().next().is_some());
        let rarity = match stack.patch("rarity") {
            Some(Some(Tag::String(rarity))) => rarity.to_string_lossy(),
            _ => stack.kind.item.defaults().rarity.to_owned(),
        };
        let color = match (rarity.as_str(), enchanted) {
            ("common" | "uncommon", true) | ("rare", false) => Color::AQUA,
            ("rare", true) | ("epic", _) => Color::LIGHT_PURPLE,
            ("uncommon", false) => Color::YELLOW,
            _ => Color::WHITE,
        };
        Some(
            Text::translatable("chat.square_brackets")
                .arg(inner)
                .color(color),
        )
    }

    /// The part of the player's tick which concerns the charge.
    pub(super) fn charge_tick(&mut self) {
        self.charge.ticks = self.charge.ticks.saturating_add(1);
        let slot = self.player.selected_slot;
        // Without a change of the inventory or of the held slot, the item is the same.
        if self.player.changed_inventory().is_none()
            && self.charge.held.is_some_and(|held| held.0 == slot)
        {
            return;
        }
        let item = self.held_stack().map(|stack| stack.kind.item);
        if self.charge.held.is_none_or(|held| held.1 != item) {
            self.charge.reset();
        }
        self.charge.held = Some((slot, item));
    }

    /// The ticks an attack needs to be fully charged (`getCurrentItemAttackStrengthDelay`).
    fn attack_delay(&self) -> f64 {
        let speed = self
            .player
            .value(const { index_of("minecraft:attack_speed") });
        1.0 / speed * 20.0
    }

    /// `getAttackStrengthScale`: from 0 to 1, `ahead` ticks from now.
    fn charge_scale(&self, ahead: f32) -> f32 {
        let scale = (self.charge.ticks as f32 + ahead) / self.attack_delay() as f32;
        scale.clamp(0.0, 1.0)
    }

    /// The box others can hit.
    fn hit_box(&self) -> Bounds {
        self.size().bounds(self.player.position)
    }

    /// `canCriticalAttack`: falling, free to move and not sprinting.
    fn can_critical(&self, chunks: &LoadedChunks) -> bool {
        self.player.fall_distance > 0.0
            && !self.player.on_ground
            && !self.climbing(chunks)
            && !self.body.wet.water
            && self.player.effects.get(MobEffect::BLINDNESS).is_none()
            && !self.body.data.flag(SPRINT)
    }

    /// The part of `isSweepAttack` about the attacker: slow on the ground with a sword.
    fn can_sweep(&self, weapon: Option<&Stack>) -> bool {
        let speed = self
            .player
            .value(const { index_of("minecraft:movement_speed") });
        let most = f64::from(speed as f32) * 2.5;
        let [x, _, z] = self.known_movement;
        self.player.on_ground
            && x * x + z * z < most * most
            && weapon.is_some_and(|stack| sweep::is_sword(stack.kind.item))
    }

    /// Where a hit of `weapon` starts and ends from the eyes, and its margin around a box
    /// (`getAttackRangeWith`).
    fn range_of(&self, weapon: Option<&Stack>) -> [f32; 3] {
        let creative = self.player.game_mode == GameType::Creative;
        match weapon.and_then(attack_range) {
            Some(range) if creative => [
                range.min_creative_reach,
                range.max_creative_reach,
                range.hitbox_margin,
            ],
            Some(range) => [range.min_reach, range.max_reach, range.hitbox_margin],
            None => {
                let own = self
                    .player
                    .value(const { index_of("minecraft:entity_interaction_range") });
                let added = if creative { CREATIVE_REACH } else { 0.0 };
                [0.0, (own + added) as f32, 0.0]
            }
        }
    }

    pub(super) fn eyes(&self) -> [f64; 3] {
        let [x, y, z] = self.player.position;
        [x, y + f64::from(self.size().eye), z]
    }

    /// Whether `bounds` are within reach of `weapon`, with the leeway of the server
    /// (`AttackRange.isInRange`).
    pub(super) fn reaches(&self, weapon: Option<&Stack>, bounds: &Bounds) -> bool {
        let [min, max, margin] = self.range_of(weapon).map(f64::from);
        let distance = distance_squared(self.eyes(), bounds).sqrt();
        distance >= min - margin - REACH_LEEWAY && distance <= max + margin + REACH_LEEWAY
    }

    /// `isWithinEntityInteractionRange`, `beyond` blocks farther than the reach.
    pub(super) fn reaches_to_use(&self, bounds: &Bounds, beyond: f64) -> bool {
        let [_, range, _] = self.range_of(None);
        let most = f64::from(range) + beyond;
        distance_squared(self.eyes(), bounds) < most * most
    }

    /// Whether the charge allows an attack with `weapon` (`cannotAttackWithItem`).
    fn charged_for(&self, weapon: Option<&Stack>) -> bool {
        let needed = weapon.map_or(0.0, minimum_charge);
        let ahead = (f64::from(self.charge.ticks) + CHARGE_LEEWAY) / self.attack_delay();
        needed <= 0.0 || ahead as f32 >= needed
    }
}

impl Game {
    /// `handleAttack`: `target` is what the client says, which may be anything.
    pub(super) fn attack_packet(&mut self, id: i32, target: i32) {
        // A player being put out does nothing more, as after vanilla's disconnection.
        if self.expelled.iter().any(|&(who, _)| who == id) {
            return;
        }
        let vehicle = self.boats().get(target).is_some();
        let cart = self.minecarts().get(target).is_some();
        let Some(playing) = self.players.get_mut(&id) else {
            return;
        };
        playing.watch.heard = true;
        if playing.predictions.broken
            || !playing.client_loaded()
            || playing.player.game_mode == GameType::Spectator
        {
            return;
        }
        playing.acted();
        if self.armor_stands().get(target).is_some() {
            return self.punch_armor_stand(id, target);
        }
        if self.frames().get(target).is_some() {
            return self.punch_frame(id, target);
        }
        let ball = self.entities.store.get::<Fireball>(target);
        let ball = ball.map(|ball| (ball.bounds(), ball.position));
        let is_ball = ball.is_some();
        // A dragon is hit by its parts alone.
        let part = self.dragon_part(target);
        let part = part.and_then(|(dragon, part)| {
            let mob = self.mobs().get(dragon)?;
            Some((mob.part_bounds(part), mob.position))
        });
        let (bounds, at, living) = if let Some((bounds, at)) = ball {
            (bounds, at, false)
        } else if let Some((bounds, at)) = part {
            (bounds, at, true)
        } else if let Some(them) = self.players.get(&target) {
            // Their body is gone.
            if them.death.buried {
                return;
            }
            (them.hit_box(), them.player.position, true)
        } else if let Some(item) = self.items().get(target) {
            (item.body.bounds(), item.body.position, false)
        } else if let Some(orb) = self.orbs().get(target) {
            (orb.body.bounds(), orb.body.position, false)
        } else if let Some(boat) = self.boats().get(target) {
            (boat.body.bounds(), boat.body.position, false)
        } else if let Some(cart) = self.minecarts().get(target) {
            (cart.body.bounds(), cart.body.position, false)
        } else if let Some(mob) = self.mobs().get(target) {
            (mob.body.bounds(), mob.body.position, true)
        } else {
            return;
        };
        if !self
            .border
            .holds_block(at[0].floor() as i32, at[2].floor() as i32)
        {
            return;
        }
        let Some(playing) = self.players.get_mut(&id) else {
            return;
        };
        let weapon = playing.held_stack();
        // A piercing weapon stabs through `player_action` alone.
        let pierces =
            |stack: &Stack| has(stack, "piercing_weapon", DataComponentType::PIERCING_WEAPON);
        if !playing.reaches(weapon.as_ref(), &bounds) || weapon.as_ref().is_some_and(pierces) {
            return;
        }
        if cart {
            self.hit_cart(id, target, weapon.as_ref());
            return;
        }
        if vehicle {
            self.hit_boat(id, target, weapon.as_ref());
            return;
        }
        if is_ball {
            let owner = Some(playing.uuid);
            // A small one is sent nowhere, and the blow sounds all the same.
            self.redirect_fireball(target, owner);
            self.attack_sound(id, SoundEvent::ENTITY_PLAYER_ATTACK_NODAMAGE);
            return;
        }
        if !living || target == id {
            log::warn!("Player {} tried to attack an invalid entity", playing.name);
            self.expelled.push((id, INVALID_TARGET));
            return;
        }
        if !playing.charged_for(weapon.as_ref()) {
            return;
        }
        self.attack(id, target, weapon.as_ref());
    }

    /// The damage of a blow on something which is not alive, and the charge it takes.
    pub(super) fn blow(&mut self, id: i32, target: i32, weapon: Option<&Stack>) -> Option<f32> {
        let struck = self.kind_of(target);
        let playing = self.players.get_mut(&id)?;
        if !playing.charged_for(weapon) {
            return None;
        }
        let damage = playing
            .player
            .value(const { index_of("minecraft:attack_damage") }) as f32;
        let scale = playing.charge_scale(0.5);
        playing.charge.reset();
        let by = EntityType::PLAYER;
        let magic = scale * (enchanted(weapon, DAMAGE, struck, by, damage) - damage);
        Some(damage * (0.2 + scale * scale * 0.8) + magic)
    }

    /// `Player.attack` on another player or on a creature.
    pub(super) fn attack(&mut self, id: i32, target: i32, weapon: Option<&Stack>) {
        let Some(playing) = self.players.get_mut(&id) else {
            return;
        };
        let smashes = playing.smashes(weapon);
        let kind = match smashes {
            // The component of the stack goes before what the item says.
            true => source_of_smash(weapon),
            false => source_of(weapon),
        };
        let Some(kind) = kind else {
            return;
        };
        let player = &playing.player;
        // A spin attack hits with its own strength (`autoSpinAttackDmg`).
        let damage = match playing.spin {
            Some(_) => arrows::SPIN_DAMAGE,
            None => player.value(const { index_of("minecraft:attack_damage") }) as f32,
        };
        let knockback = player.value(const { index_of("minecraft:attack_knockback") }) as f32;
        // The hit of a spin wears its trident, wherever it is held.
        let selected = usize::from(player.selected_slot);
        let slot = playing.spin.map_or(selected, |spin| spin.slot);
        // Half a tick ahead, between two ticks.
        let scale = playing.charge_scale(0.5);
        playing.charge.reset();
        // What the enchantments add is weighed by the charge itself, and no critical hit
        // multiplies it.
        let struck = self.kind_of(target);
        let by = EntityType::PLAYER;
        let magic = scale * (enchanted(weapon, DAMAGE, struck, by, damage) - damage);
        let knockback = enchanted(weapon, KNOCKBACK, struck, by, knockback);
        let mut damage = damage * (0.2 + scale * scale * 0.8);
        if damage <= 0.0 && magic <= 0.0 {
            return;
        }
        let Some(playing) = self.players.get_mut(&id) else {
            return;
        };
        let full = scale > 0.9;
        let sprint_hit = full && playing.body.data.flag(SPRINT);
        let critical = full && playing.can_critical(&self.chunks);
        // The dragon behind a part, whose health the blow is on.
        let body = self
            .dragon_part(target)
            .map_or(target, |(dragon, _)| dragon);
        let mob = self.mobs().get(body).is_some();
        let Some(playing) = self.players.get(&id) else {
            return;
        };
        let sweeps = full && !critical && !sprint_hit && playing.can_sweep(weapon);
        let yaw = playing.player.yaw * (std::f32::consts::PI / 180.0);
        let playing_fall = playing.player.fall_distance;
        if sprint_hit {
            self.attack_sound(id, SoundEvent::ENTITY_PLAYER_ATTACK_KNOCKBACK);
        }
        if smashes {
            let fallen = enchanted(weapon, SMASH_PER_BLOCK, struck, by, 0.0);
            damage += mace::smash_bonus(playing_fall) + fallen * playing_fall as f32;
        }
        if critical {
            damage *= 1.5;
        }
        let (before, health) = match self.players.get(&target) {
            Some(them) => (them.body.velocity, them.player.health),
            None if mob => {
                let health = self.mobs().get(body).map_or(0.0, |mob| mob.health);
                ([0.0; 3], health)
            }
            None => return,
        };
        let hurt = if mob {
            self.hurt_mob(target, kind, damage + magic, Some(id))
        } else {
            self.damaged(target, kind, damage + magic, Some(id))
        };
        if !hurt {
            self.attack_sound(id, SoundEvent::ENTITY_PLAYER_ATTACK_NODAMAGE);
            return;
        }
        // The knockback of the weapon, half of the attribute's (`getKnockback`).
        let sprinted = if sprint_hit { SPRINT_KNOCKBACK } else { 0.0 };
        let knockback = knockback / 2.0 + sprinted;
        let toward = [f64::from(sin(yaw)), f64::from(-cos(yaw))];
        self.extra_knockback(id, target, knockback, toward, before);
        if sweeps {
            self.sweep(id, target, weapon, kind, (damage, scale), toward);
        }
        if critical {
            self.attack_sound(id, SoundEvent::ENTITY_PLAYER_ATTACK_CRIT);
            self.animate(id, target, CRITICAL_HIT);
        } else if !sweeps {
            let strength = if full {
                SoundEvent::ENTITY_PLAYER_ATTACK_STRONG
            } else {
                SoundEvent::ENTITY_PLAYER_ATTACK_WEAK
            };
            self.attack_sound(id, strength);
        }
        if magic > 0.0 {
            self.animate(id, target, MAGIC_CRITICAL_HIT);
        }
        // `itemAttackInteraction`: the smash, then what has the `weapon` component wears out.
        if smashes {
            self.smash(id, target);
        }
        // `ItemStack.hurtEnemy`: what has the `weapon` component is used, then wears.
        if let Some((weapon, amount)) = weapon.zip(weapon.and_then(weapon_damage)) {
            if let Some(playing) = self.players.get_mut(&id) {
                playing.count_entry(StatType::USED, weapon.kind.item.id(), 1);
            }
            self.damage_item(id, slot, amount);
        }
        self.after_blow(target, weapon);
        self.damage_dealt(id, target, health);
        // `causeFoodExhaustion`.
        if let Some(playing) = self.players.get_mut(&id)
            && !playing.player.abilities.invulnerable
        {
            playing.player.exhaust(0.1);
        }
    }

    /// `causeExtraKnockback`: what the attacker adds, then the player hit is told at once and the
    /// server goes back to the velocity of `before` the hit.
    pub(in crate::game) fn extra_knockback(
        &mut self,
        id: i32,
        target: i32,
        power: f32,
        toward: [f64; 2],
        before: [f64; 3],
    ) {
        if power > 0.0 {
            if self.players.contains_key(&target) {
                self.knockback(target, power.into(), toward);
            } else {
                self.throw_mob(target, power.into(), toward);
            }
            if let Some(playing) = self.players.get_mut(&id) {
                playing.body.velocity[0] *= 0.6;
                playing.body.velocity[2] *= 0.6;
                playing.body.command(PlayerCommandAction::StopSprinting);
            } else if let Some(mob) = self.entities.store.get_mut::<Mob>(id) {
                mob.velocity[0] *= 0.6;
                mob.velocity[2] *= 0.6;
            }
        }
        if let Some(them) = self.players.get_mut(&target)
            && std::mem::take(&mut them.body.hurt_marked)
        {
            let motion = SetEntityMotion {
                entity_id: VarInt(target),
                movement: lp(them.body.velocity),
            };
            them.body.velocity = before;
            them.send(&Clientbound::SetEntityMotion(motion));
        }
    }

    /// `playServerSideSound`: everyone hears it, the attacker too.
    fn attack_sound(&mut self, id: i32, sound: SoundEvent) {
        if let Some(playing) = self.players.get(&id) {
            let at = playing.player.position;
            let event = i32::from(sound.id());
            self.play_sound(None, at, event, PLAYERS_SOURCE, 1.0, 1.0);
        }
    }

    /// `dealDefaultKnockback`, away from `from`, and the tilt of the camera of the player hurt
    /// (`indicateDamage`).
    pub(super) fn default_knockback(&mut self, id: i32, from: Option<[f64; 3]>, blocked: bool) {
        let Some(playing) = self.players.get(&id) else {
            return;
        };
        let at = playing.player.position;
        let [x, z] = from.map_or([0.0; 2], |from| [from[0] - at[0], from[2] - at[2]]);
        self.knockback(id, HURT_KNOCKBACK, [x, z]);
        // A hit which was blocked does not tilt the camera.
        if let Some(playing) = self.players.get_mut(&id).filter(|_| !blocked) {
            let yaw = (z.atan2(x) * 180.0 / f64::from(std::f32::consts::PI)
                - f64::from(playing.player.yaw)) as f32;
            playing.send(&Clientbound::HurtAnimation(HurtAnimation {
                entity_id: VarInt(id),
                yaw,
            }));
        }
    }

    /// `LivingEntity.knockback`: the player `id` is thrown away from the direction `[x, z]`.
    fn knockback(&mut self, id: i32, power: f64, [mut x, mut z]: [f64; 2]) {
        let random = &mut self.entities.random;
        let Some(playing) = self.players.get_mut(&id) else {
            return;
        };
        let resistance = const { index_of("minecraft:knockback_resistance") };
        let power = power * (1.0 - playing.player.value(resistance));
        if power <= 0.0 {
            return;
        }
        // Too short to say a direction: any will do.
        while x * x + z * z < f64::from(1.0e-5_f32) {
            x = (random.next_double() - random.next_double()) * 0.01;
            z = (random.next_double() - random.next_double()) * 0.01;
        }
        let length = (x * x + z * z).sqrt();
        let [x, z] = [x / length * power, z / length * power];
        let velocity = &mut playing.body.velocity;
        let up = if playing.player.on_ground {
            (velocity[1] / 2.0 + power).min(0.4)
        } else {
            velocity[1]
        };
        let [vx, _, vz] = *velocity;
        playing.body.push_to([vx / 2.0 - x, up, vz / 2.0 - z]);
        playing.body.pushed = true;
    }
}

#[cfg(test)]
mod tests;
