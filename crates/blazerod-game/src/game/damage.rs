//! The damage a player takes (`Player.hurtServer`) and that of its falls.

use blazerod_data::synced::{DAMAGE_TYPE, TAGS};
use blazerod_data::{Block, BlockState, MobEffect, SoundEvent};
use blazerod_data::{CustomStat, EntityType};
use blazerod_nbt::{Compound, Tag, read_network};
use blazerod_protocol::VarInt;
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::Vec3;
use blazerod_protocol::play::clientbound::{DamageEvent, EntityEvent};
use blazerod_text::Text;
use blazerod_world::save::Difficulty;

use super::death::{Entry, fell_from};
use super::hunger::damage_exhaustion;
use super::movement::{View, cell};
use super::wear::ARMOR;
use super::{Game, Playing, decorated_name};
use crate::entity_data::{ABSORPTION, HEALTH};
use crate::inventory::Slot;
use crate::player::{EQUIPMENT, Player, index_of};
use crate::{enchantment, tool};
use blazerod_protocol::play::entity::EntityValue;

/// `damageCooldownTime` after a hit; during its first half only a stronger one adds damage.
const COOLDOWN: u32 = 20;
/// `SoundSource.PLAYERS`.
const PLAYERS_SOURCE: i32 = 7;
/// The entity event of the particles of a fall on honey.
const HONEY_FALL_EVENT: i8 = 54;
/// What a helmet lets through of what falls on it.
const HELMET_KEEPS: f32 = 0.75;

/// What damage leaves on a player between two packets.
#[derive(Debug, Default)]
pub(super) struct Damage {
    /// `damageCooldownTime`.
    pub(super) cooldown: u32,
    /// `lastHurt`.
    last: f32,
    /// The arrows stuck in the body, and the ticks before one drops out.
    pub(super) arrows: i32,
    arrow_timer: i32,
    /// A fall the latest movement ended, judged once the packet is handled.
    pub(super) landing: Option<Landing>,
    /// The block climbed during the current fall (`lastClimbablePos`).
    pub(super) climbed: Option<BlockState>,
    /// The fall being judged, for the combat tracker: its height and where it left from.
    falling: Option<(f32, Option<&'static str>)>,
    /// Where the previous tick left the player.
    pub(super) last_at: Option<[f64; 3]>,
    /// Ticks before the hiss of a fire put out is heard again.
    pub(super) extinguished: u32,
    /// The player who last hurt this one and the ticks they are still credited for
    /// (`lastHurtByPlayer`).
    pub(super) credit: Option<(i32, u32)>,
    /// The kind of creature which last hurt this one and the ticks it is still remembered
    /// (`lastHurtByMob`).
    pub(super) slayer: Option<(i32, EntityType, u32)>,
    /// Where a smash sent the player up from (`currentImpulseImpactPos`): a fall which ends there
    /// or above costs nothing, and one below counts from there.
    pub(super) impulse: Option<[f64; 3]>,
    /// Ticks during which landing does not forget it.
    pub(super) grace: u32,
}

/// How long the player who hurt stays credited.
const CREDIT_TICKS: u32 = 100;

impl Playing {
    /// Puts in the player what is about to be written of the rest of its entity.
    pub(super) fn settle_for_file(&mut self) {
        // Saved `Motion`: the velocity the server keeps.
        self.player.motion = self.body.velocity;
        self.player.impulse = self.damage.impulse;
        self.player.impulse_grace = self.damage.grace;
    }
}

impl Damage {
    /// One tick of the counters.
    pub(super) fn tick(&mut self) {
        self.cooldown = self.cooldown.saturating_sub(1);
        self.grace = self.grace.saturating_sub(1);
        self.credit = match self.credit {
            Some((id, ticks)) if ticks > 0 => Some((id, ticks - 1)),
            _ => None,
        };
        self.slayer = match self.slayer {
            Some((mob, kind, ticks)) if ticks > 0 => Some((mob, kind, ticks - 1)),
            _ => None,
        };
        // `LivingEntity.tick`: the more there are, the sooner one goes.
        if self.arrows > 0 {
            if self.arrow_timer <= 0 {
                self.arrow_timer = 20_i32.saturating_mul(30_i32.saturating_sub(self.arrows));
            }
            self.arrow_timer = self.arrow_timer.saturating_sub(1);
            if self.arrow_timer <= 0 {
                self.arrows -= 1;
            }
        }
    }

    /// What the file of the player keeps of it, and takes it back from.
    pub(super) fn kept(player: &Player) -> Self {
        Self {
            impulse: player.impulse,
            grace: player.impulse_grace,
            ..Self::default()
        }
    }

    /// Forgets where a smash or a burst was, whatever the grace (`resetCurrentImpulseContext`).
    pub(super) fn forget(&mut self) {
        (self.impulse, self.grace) = (None, 0);
    }

    /// Forgets where a smash started, once its grace is over (`tryResetCurrentImpulseContext`).
    pub(super) fn settle(&mut self) {
        if self.grace == 0 {
            self.impulse = None;
        }
    }

    /// The height which counts of a fall of `distance` ending at `y`
    /// (`LivingEntity.causeFallDamage`).
    pub(super) fn fallen(&mut self, distance: f64, y: f64) -> f64 {
        let Some(from) = self.impulse else {
            return distance;
        };
        let counted = distance.min(from[1] - y);
        if counted <= 0.0 {
            self.forget();
        } else {
            self.settle();
        }
        counted
    }
}

/// The end of a fall: its height and the block fallen on (`Entity.checkFallDamage`).
#[derive(Debug, Clone, Copy)]
pub(super) struct Landing {
    pub(super) distance: f64,
    pub(super) on: BlockState,
    pub(super) climbed: Option<BlockState>,
}

pub(super) fn tagged(kind: u16, tag: &str) -> bool {
    TAGS.iter()
        .filter(|registry| registry.registry == DAMAGE_TYPE.registry.name)
        .flat_map(|registry| registry.tags)
        .any(|(name, ids)| *name == tag && ids.contains(&kind))
}

/// A text field of the damage type `kind`.
pub(super) fn type_field(kind: u16, field: &str) -> Option<String> {
    match type_value(kind, field) {
        Some(Tag::String(value)) => Some(value.to_string_lossy()),
        _ => None,
    }
}

/// A field of the damage type `kind`.
pub(super) fn type_value(kind: u16, field: &str) -> Option<Tag> {
    let entry = DAMAGE_TYPE.values.get(usize::from(kind))?;
    let Ok((Some(Tag::Compound(data)), _)) = read_network(entry.nbt, u64::MAX) else {
        return None;
    };
    data.get(field).cloned()
}

/// The sound of `effects` of the damage type, else the plain one.
fn hurt_sound(kind: u16) -> SoundEvent {
    match type_field(kind, "effects").as_deref() {
        Some("burning") => SoundEvent::ENTITY_PLAYER_HURT_ON_FIRE,
        Some("poking") => SoundEvent::ENTITY_PLAYER_HURT_SWEET_BERRY_BUSH,
        Some("drowning") => SoundEvent::ENTITY_PLAYER_HURT_DROWN,
        Some("freezing") => SoundEvent::ENTITY_PLAYER_HURT_FREEZE,
        _ => SoundEvent::ENTITY_PLAYER_HURT,
    }
}

/// `scalesWithDifficulty` of a source without an entity: only the `always` types.
fn always_scales(kind: u16) -> bool {
    type_field(kind, "scaling").as_deref() == Some("always")
}

/// What the resistance effect leaves of `damage` (`getDamageAfterMagicAbsorb`).
fn resisted(player: &Player, kind: u16, damage: f32) -> f32 {
    let spared =
        tagged(kind, "minecraft:bypasses_effects") || tagged(kind, "minecraft:bypasses_resistance");
    let resistance = player.effects.get(MobEffect::RESISTANCE);
    resistance.filter(|_| !spared).map_or(damage, |resistance| {
        // A fifth less a level: nothing is left from the fifth on.
        let kept = 25 - (i32::from(resistance.amplifier) + 1) * 5;
        (damage * kept as f32 / 25.0).max(0.0)
    })
}

/// `getDamageAfterMagicAbsorb`: the resistance effect, then the enchantments.
fn magic_absorbed(player: &Player, kind: u16, mut damage: f32) -> f32 {
    if tagged(kind, "minecraft:bypasses_effects") {
        return damage;
    }
    damage = resisted(player, kind, damage);
    if damage <= 0.0 {
        return 0.0;
    }
    if tagged(kind, "minecraft:bypasses_enchantments") {
        return damage;
    }
    let inventory = player.inventory();
    let mut protection = 0.0;
    for (index, place) in EQUIPMENT.into_iter().enumerate() {
        let Some(Slot::Stack(stack)) = inventory.slots.get(player.equipment_slot(index)) else {
            continue;
        };
        for (name, level) in tool::enchantments(Some(stack)) {
            protection += damage_protection(name, level, place, kind);
        }
    }
    damage * (1.0 - protection.clamp(0.0, 20.0) / 25.0)
}

/// A `damage_source_properties` requirement on the tags of the damage type `kind`, the only shape
/// of the damage effects of vanilla.
fn source_is(requirements: &Compound, kind: u16) -> bool {
    let Some(Tag::Compound(predicate)) = requirements.get("predicate") else {
        return false;
    };
    let Some(Tag::List(wanted)) = predicate.get("tags") else {
        return false;
    };
    wanted.iter().all(|wanted| {
        let Tag::Compound(wanted) = wanted else {
            return false;
        };
        let (Some(Tag::String(id)), Some(&Tag::Byte(expected))) =
            (wanted.get("id"), wanted.get("expected"))
        else {
            return false;
        };
        tagged(kind, id.to_string_lossy().trim_start_matches('#')) == (expected != 0)
    })
}

/// `EnchantmentHelper.isImmuneToDamage`: frost walker against what burns from below.
fn immune(player: &Player, kind: u16) -> bool {
    let inventory = player.inventory();
    EQUIPMENT.into_iter().enumerate().any(|(index, place)| {
        let Some(Slot::Stack(stack)) = inventory.slots.get(player.equipment_slot(index)) else {
            return false;
        };
        tool::enchantments(Some(stack))
            .into_iter()
            .any(|(name, _)| {
                let Some(definition) = enchantment::definition(name) else {
                    return false;
                };
                enchantment::works_in(&definition, place)
                    && enchantment::effects(&definition, "minecraft:damage_immunity")
                        .iter()
                        .any(|entry| match entry {
                            Tag::Compound(entry) => match entry.get("requirements") {
                                None => true,
                                Some(Tag::Compound(requirements)) => source_is(requirements, kind),
                                Some(_) => false,
                            },
                            _ => false,
                        })
            })
    })
}

/// `Enchantment.modifyDamageProtection`: additions of a value under tags of the damage type, the
/// only shape in vanilla.
fn damage_protection(name: &str, level: i32, place: &str, kind: u16) -> f32 {
    let Some(definition) = enchantment::definition(name) else {
        return 0.0;
    };
    if !enchantment::works_in(&definition, place) {
        return 0.0;
    }
    let added = |effect: &Tag| {
        let Tag::Compound(entry) = effect else {
            return None;
        };
        let (Some(Tag::Compound(effect)), Some(Tag::Compound(requirements))) =
            (entry.get("effect"), entry.get("requirements"))
        else {
            return None;
        };
        let value = enchantment::at_level(effect.get("value")?, level)?;
        source_is(requirements, kind).then_some(value)
    };
    let effects = enchantment::effects(&definition, "minecraft:damage_protection");
    effects.iter().filter_map(added).sum()
}

/// `CombatRules.getDamageAfterAbsorb`. `weapon` is what the enchantments of the weapon of the
/// blow add to the share the armor takes: Breach takes from it.
pub(crate) fn after_armor(damage: f32, armor: f32, toughness: f32, weapon: f32) -> f32 {
    let toughness = 2.0 + toughness / 4.0;
    // The armor of an attribute is 30 at most: the bounds cannot cross.
    let kept = (armor - damage / toughness).clamp(armor * 0.2, 20.0);
    damage * (1.0 - (kept / 25.0 + weapon).clamp(0.0, 1.0))
}

/// `getDamageAfterArmorAbsorb`.
fn armor_absorbed(player: &Player, kind: u16, damage: f32, weapon: f32) -> f32 {
    if tagged(kind, "minecraft:bypasses_armor") {
        return damage;
    }
    // `getArmorValue` takes the floor.
    let armor = player.value(const { index_of("minecraft:armor") }).floor() as i32;
    let toughness = player.value(const { index_of("minecraft:armor_toughness") }) as f32;
    after_armor(damage, armor as f32, toughness, weapon)
}

/// `Block.fallOn`: what it passes to `causeFallDamage` for a fall of `distance`, if it calls it.
pub(super) fn fall_on(on: BlockState, distance: f64) -> Option<(&'static str, f64, f32)> {
    let property = |name| on.properties().find(|p| p.0 == name).map(|p| p.1);
    let fall = "minecraft:fall";
    Some(match on.block() {
        Block::POWDER_SNOW => return None,
        Block::SLIME_BLOCK => (fall, distance, 0.0),
        Block::HAY_BLOCK | Block::HONEY_BLOCK => (fall, distance, 0.2),
        // `SpeleothemBlock.fallOnDamage`.
        Block::POINTED_DRIPSTONE | Block::ICICLE
            if property("vertical_direction") == Some("up")
                && property("thickness") == Some("tip") =>
        {
            ("minecraft:stalagmite", distance + 2.5, 2.0)
        }
        block => {
            let kept = f64::from(1.0 - block.fall_distance_reduction());
            (fall, distance * kept, 1.0)
        }
    })
}

/// `LivingEntity.calculateFallDamage`.
pub(super) fn fall_amount(distance: f64, modifier: f32, safe: f64, multiplier: f64) -> i32 {
    let power = distance + 1.0e-6 - safe;
    (power * f64::from(modifier) * multiplier).floor() as i32
}

/// What `/damage` says of a source which the hits of the world do not.
#[derive(Default)]
pub(super) struct Placed {
    /// `damageSourcePosition`, the one the client is told.
    pub(super) at: Option<[f64; 3]>,
    /// A causing entity which is not a player, and its name.
    pub(super) cause: Option<(i32, Text)>,
    /// The place is that of the one who struck, for the knockback and a shield: the client is
    /// told none, as the source of a blow by hand has none.
    pub(super) untold: bool,
    /// It is a living one.
    pub(super) creature: bool,
    /// The direct entity is no projectile, for what its loot asks.
    pub(super) no_projectile: bool,
    /// What it came through is not its cause too, as a primed TNT which nobody lit.
    pub(super) uncaused: bool,
}

/// What a hit came through, as an arrow: the direct entity of the damage source.
pub(super) struct Through {
    pub(super) id: i32,
    pub(super) position: [f64; 3],
    pub(super) velocity: [f64; 3],
    pub(super) name: Text,
    /// Its weapon item knocks players back even with no damage.
    pub(super) knocks: bool,
    /// An arrow of Piercing, which no shield stops.
    pub(super) pierces: bool,
}

impl Game {
    /// `Player.hurtServer` for a source without an entity; whether it hurt. Armor, resistance and
    /// the protection of the enchantments apply.
    pub(super) fn hurt(&mut self, id: i32, name: &str, damage: f32) -> bool {
        let kind = DAMAGE_TYPE.registry.id(name);
        kind.is_some_and(|kind| self.damaged(id, kind, damage, None))
    }

    /// The same when the player is the source, as the drinker of a harming potion.
    pub(super) fn hurt_by_self(&mut self, id: i32, name: &str, damage: f32) -> bool {
        let kind = DAMAGE_TYPE.registry.id(name);
        kind.is_some_and(|kind| self.damaged(id, kind, damage, Some(id)))
    }

    /// The hit of the damage type `kind` on the player `id`, from the player `attacker`
    /// (`ServerPlayer.hurtServer` down to `actuallyHurt`, then what follows a full hit).
    pub(super) fn damaged(
        &mut self,
        id: i32,
        kind: u16,
        damage: f32,
        attacker: Option<i32>,
    ) -> bool {
        self.damaged_by(id, kind, damage, attacker, None)
    }

    /// The same for a hit which came through a projectile.
    pub(super) fn damaged_by(
        &mut self,
        id: i32,
        kind: u16,
        damage: f32,
        attacker: Option<i32>,
        direct: Option<Through>,
    ) -> bool {
        self.damaged_from(id, kind, damage, attacker, direct, Placed::default())
    }

    /// The same for a source with a place, or with a cause which is not a player.
    pub(super) fn damaged_from(
        &mut self,
        id: i32,
        kind: u16,
        damage: f32,
        attacker: Option<i32>,
        direct: Option<Through>,
        placed: Placed,
    ) -> bool {
        // `canHarmPlayer`: the `pvp` rule. There are no teams.
        if attacker.is_some() && !self.game_rules.values.pvp {
            return false;
        }
        let from = attacker.and_then(|by| {
            let them = self.players.get(&by)?;
            Some((by, decorated_name(them), them.player.position))
        });
        let difficulty = self.rules.difficulty;
        let creature = placed.cause.as_ref().filter(|_| placed.creature);
        let creature = creature.and_then(|cause| Some((cause.0, self.kind_of(cause.0)?)));
        let Some(playing) = self.players.get_mut(&id) else {
            return false;
        };
        let loaded = playing.client_loaded();
        let player = &mut playing.player;
        let spared = player.invulnerable || player.abilities.invulnerable;
        if !loaded
            || spared && !tagged(kind, "minecraft:bypasses_invulnerability")
            || player.health <= 0.0
            || tagged(kind, "minecraft:is_fire")
                && player.effects.get(MobEffect::FIRE_RESISTANCE).is_some()
            || immune(player, kind)
        {
            return false;
        }
        if self.damage_rules.spares(kind) {
            return false;
        }
        // `scalesWithDifficulty`.
        let scales = always_scales(kind)
            || placed.creature
                && type_field(kind, "scaling").as_deref()
                    == Some("when_caused_by_living_non_player");
        let damage = match difficulty {
            _ if !scales => damage,
            Difficulty::Peaceful => 0.0,
            Difficulty::Easy => (damage / 2.0 + 1.0).min(damage),
            Difficulty::Normal => damage,
            Difficulty::Hard => damage * 3.0 / 2.0,
        };
        if damage == 0.0 && !direct.as_ref().is_some_and(|through| through.knocks) {
            return false;
        }
        self.wake(id, true);
        // `applyItemBlocking`: before the helmet and the cooldown.
        let at = direct.as_ref().map(|through| through.position);
        let at = placed.at.or(at).or(from.as_ref().map(|from| from.2));
        // `blockUsingItem` is not for a projectile: it pushes and disables nothing.
        let striker = attacker.filter(|_| direct.is_none());
        let pierces = direct.as_ref().is_some_and(|through| through.pierces);
        let block = match pierces {
            true => None,
            false => self.block(id, kind, damage.max(0.0), striker, at),
        };
        let blocked = block.is_some();
        let damage = damage - block.as_ref().map_or(0.0, |block| block.stopped);
        let Some(playing) = self.players.get_mut(&id) else {
            return false;
        };
        let head = playing.player.equipment_slot(5);
        let inventory = playing.player.inventory_mut();
        let helmet = !matches!(inventory.slots.get(head), None | Some(Slot::Empty));
        let mut damage = if damage < 0.0 { 0.0 } else { damage };
        // The helmet is worn before the cooldown is judged, and blunts even if it breaks.
        if helmet && tagged(kind, "minecraft:damages_helmet") {
            self.wear_armor(id, kind, damage, &[head]);
            damage *= HELMET_KEEPS;
        }
        let Some(playing) = self.players.get_mut(&id) else {
            return false;
        };
        if !damage.is_finite() {
            damage = f32::MAX;
        }
        let state = &mut playing.damage;
        let full = state.cooldown <= COOLDOWN / 2 || tagged(kind, "minecraft:bypasses_cooldown");
        let taken = if full {
            state.cooldown = COOLDOWN;
            damage
        } else if damage <= state.last {
            return false;
        } else {
            damage - state.last
        };
        state.last = damage;
        if let Some(by) = attacker {
            state.credit = Some((by, CREDIT_TICKS));
        }
        if let Some((mob, kind)) = creature {
            state.slayer = Some((mob, kind, CREDIT_TICKS));
        }
        // `getDamageAfterArmorAbsorb`: the armor is worn before it protects.
        if !tagged(kind, "minecraft:bypasses_armor") {
            self.wear_armor(id, kind, taken, &ARMOR);
        }
        let by = direct.as_ref().map(|through| through.id).or(attacker);
        let cause = placed.cause.as_ref().map(|cause| cause.0);
        let weapon = self.armor_effectiveness(by.or(cause), EntityType::PLAYER);
        let Some(playing) = self.players.get_mut(&id) else {
            return false;
        };
        let (player, state) = (&mut playing.player, &mut playing.damage);
        let taken = armor_absorbed(player, kind, taken, weapon);
        let resisted = taken - resisted(player, kind, taken);
        let taken = magic_absorbed(player, kind, taken);
        // `Player.actuallyHurt`: the absorption goes first.
        let past = (taken - player.absorption).max(0.0);
        let soaked = taken - past;
        let held = player.absorption - (taken - past);
        player.absorption = held.clamp(0.0, player.max_absorption);
        let taken = past;
        let absorption = EntityValue::Float(player.absorption);
        playing.body.data.set(ABSORPTION, absorption);
        if taken != 0.0 {
            player.exhaust(damage_exhaustion(kind));
        }
        let (fall_distance, fallen_from) = state.falling.unwrap_or_default();
        let entry = Entry {
            kind,
            damage: taken,
            fall_distance,
            // Else where the fall under way left from (`getCurrentFallLocation`).
            fell_from: fallen_from.or_else(|| state.climbed.map(fell_from)),
            // `getLocalizedDeathMessage`: with nobody behind it, the projectile is named.
            attacker: from
                .as_ref()
                .map(|(by, name, _)| (*by, name.clone()))
                .or_else(|| placed.cause.clone())
                .or_else(|| {
                    let through = direct.as_ref()?;
                    Some((through.id, through.name.clone()))
                }),
        };
        // `Player.actuallyHurt` records nothing for a hit of 0.
        if taken != 0.0 {
            playing.death.record(playing.ticks, entry);
        }
        player.health = (player.health - taken).clamp(0.0, player.max_health);
        let dead = player.health <= 0.0;
        let health = EntityValue::Float(player.health);
        playing.body.data.set(HEALTH, health);
        let stopped = block.as_ref().map_or(0.0, |block| block.stopped);
        for (stat, amount) in [
            (CustomStat::DAMAGE_RESISTED, resisted),
            (CustomStat::DAMAGE_ABSORBED, soaked),
            (CustomStat::DAMAGE_TAKEN, taken),
            (CustomStat::DAMAGE_BLOCKED_BY_SHIELD, stopped),
        ] {
            playing.count_damage(stat, amount);
        }
        if full {
            // A hit wholly blocked pushes nothing.
            let felt = !blocked || damage > 0.0;
            playing.body.hurt_marked |= felt && !tagged(kind, "minecraft:no_impact");
            // An entity is written as its id plus one, none as 0.
            let cause = from.as_ref().map(|from| from.0);
            let cause = cause.or(placed.cause.as_ref().map(|cause| cause.0));
            let mut source = cause.map_or(0, |cause| cause + 1);
            // A projectile whose shooter is gone is its own cause.
            let struck = direct.as_ref().map_or(source, |through| through.id + 1);
            if source == 0 && !placed.uncaused {
                source = struck;
            }
            // The sound of the block stands for the damage event.
            match block.filter(|block| block.kept) {
                Some(block) => self.block_sound_of(id, block.sound),
                None => self.show_to_viewers_and_self(
                    id,
                    Clientbound::DamageEvent(DamageEvent {
                        entity_id: VarInt(id),
                        source_type: VarInt(kind.into()),
                        source_cause: VarInt(source),
                        source_direct: VarInt(struck),
                        source_position: placed
                            .at
                            .filter(|_| !placed.untold)
                            .map(|[x, y, z]| Vec3 { x, y, z }),
                    }),
                ),
            }
            if !tagged(kind, "minecraft:no_knockback") && felt {
                // `calculateHorizontalHurtKnockbackDirection`: a projectile throws the way it
                // flies.
                let along = direct
                    .as_ref()
                    .zip(self.players.get(&id))
                    .map(|(through, them)| {
                        let [x, _, z] = through.velocity;
                        let [a, b, c] = them.player.position;
                        [a - x, b, c - z]
                    });
                let from = along.or(from.map(|from| from.2)).or(placed.at);
                self.default_knockback(id, from, blocked);
            }
            let sound = if dead {
                SoundEvent::ENTITY_PLAYER_DEATH
            } else {
                hurt_sound(kind)
            };
            // `Player.getVoicePitch`.
            self.own_sound(id, sound, 1.0, 1.0);
        }
        if dead {
            self.die(id);
        }
        // A hit wholly blocked did not land: no sweep, no extra knockback.
        let landed = !blocked || damage > 0.0;
        if landed {
            self.infested_player(id);
        }
        landed
    }

    /// `Player.playSound`: the others hear it, the client of the player plays its own.
    pub(super) fn own_sound(&mut self, id: i32, sound: SoundEvent, volume: f32, pitch: f32) {
        if let Some(playing) = self.players.get(&id) {
            let at = playing.player.position;
            let event = i32::from(sound.id());
            self.play_sound(Some(id), at, event, PLAYERS_SOURCE, volume, pitch);
        }
    }

    /// The block under the feet, as `playBlockFallSound` and `HoneyBlock.fallOn` hear it.
    fn block_sound(&mut self, id: i32, state: BlockState) {
        if let Some(sound) = state.block().fall_sound() {
            let (volume, pitch) = (sound.volume * 0.5, sound.pitch * 0.75);
            if let Some(playing) = self.players.get(&id) {
                let at = playing.player.position;
                self.play_sound(Some(id), at, sound.event, PLAYERS_SOURCE, volume, pitch);
            }
        }
    }

    /// `Block.fallOn` of the block landed on. Trampling and egg breaking are not there.
    pub(super) fn land(&mut self, id: i32) {
        let Some(playing) = self.players.get_mut(&id) else {
            return;
        };
        let Some(Landing {
            distance,
            on,
            climbed,
        }) = playing.damage.landing.take()
        else {
            return;
        };
        playing.damage.falling = Some((distance as f32, climbed.map(fell_from)));
        match on.block() {
            Block::POWDER_SNOW if distance >= 4.0 => {
                let sound = if distance < 7.0 {
                    SoundEvent::ENTITY_PLAYER_SMALL_FALL
                } else {
                    SoundEvent::ENTITY_PLAYER_BIG_FALL
                };
                self.own_sound(id, sound, 1.0, 1.0);
            }
            Block::HONEY_BLOCK => {
                self.own_sound(id, SoundEvent::BLOCK_HONEY_BLOCK_SLIDE, 1.0, 1.0);
                self.show_to_viewers_and_self(
                    id,
                    Clientbound::EntityEvent(EntityEvent {
                        entity_id: id,
                        event: HONEY_FALL_EVENT,
                    }),
                );
            }
            _ => {}
        }
        if let Some((kind, distance, modifier)) = fall_on(on, distance)
            && self.fall_damage(id, kind, distance, modifier)
            && on.block() == Block::HONEY_BLOCK
        {
            self.block_sound(id, on);
        }
        if let Some(playing) = self.players.get_mut(&id) {
            playing.damage.falling = None;
        }
    }

    /// `causeFallDamage` of a player; whether the height was enough to hurt.
    fn fall_damage(&mut self, id: i32, kind: &str, distance: f64, modifier: f32) -> bool {
        let Some(playing) = self.players.get_mut(&id) else {
            return false;
        };
        let player = &playing.player;
        if player.abilities.may_fly {
            return false;
        }
        // Of the whole fall, whatever is forgiven of it.
        if distance >= 2.0 {
            playing.count_scaled(CustomStat::FALL_ONE_CM, distance, 100.0);
        }
        let player = &playing.player;
        let distance = playing.damage.fallen(distance, player.position[1]);
        let damage = fall_amount(
            distance,
            modifier,
            player.safe_fall_distance,
            player.fall_damage_multiplier,
        );
        if damage <= 0 {
            return false;
        }
        let [x, y, z] = player.position;
        playing.damage.forget();
        let under = View::new(&self.chunks).state(cell([x, y - f64::from(0.2_f32), z]));
        let sound = if damage > 4 {
            SoundEvent::ENTITY_PLAYER_BIG_FALL
        } else {
            SoundEvent::ENTITY_PLAYER_SMALL_FALL
        };
        self.own_sound(id, sound, 1.0, 1.0);
        if !matches!(
            under.block(),
            Block::AIR | Block::CAVE_AIR | Block::VOID_AIR
        ) {
            self.block_sound(id, under);
        }
        self.hurt(id, kind, damage as f32);
        true
    }
}

#[cfg(test)]
mod tests;
