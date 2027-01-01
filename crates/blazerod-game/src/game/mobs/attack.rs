//! What the tick of the creatures noted of their fights: the blows on players
//! (`Mob.doHurtTarget`) and the calls for help (`HurtByTargetGoal.alertOthers`).

use crate::mob::Ask;
use blazerod_data::synced::DAMAGE_TYPE;
use blazerod_data::{EntityType, Item, MobEffect, SoundEvent, properties};
use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::VarInt;
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::clientbound::EntityEvent;
use blazerod_protocol::play::entity::{Hand, SetEntityMotion, SwingAnimation, SwingKind};
use blazerod_worldgen::mth::{cos, sin};
use blazerod_worldgen::random::RandomSource;

use super::super::Game;
use super::super::combat::enchanted::{DAMAGE, KNOCKBACK, enchanted, fire_seconds};
use super::super::damage::Placed;
use super::super::place::BLOCKS_SOURCE;
use crate::arrow::Arrow;
use crate::block;
use crate::collision::BlockView;
use crate::effect::Instance;
use crate::game::commands::kill::mob_name;
use crate::game::explosion::Source;
use crate::game::{Difficulty, Interaction};
use crate::inventory::{Slot, Stack, read_slot};
use crate::mirror::lp;
use crate::mob::{Mob, opened_by_mobs};

/// The level event of the shot of a blaze.
const BLAZE_SHOOTS: i32 = 1018;
/// `LevelEvent.SOUND_GHAST_WARNING` and `SOUND_GHAST_FIREBALL`.
const GHAST_WARNS: i32 = 1015;
const GHAST_SHOOTS: i32 = 1016;
/// `getCurrentSwingDuration` of an empty hand.
const SWING: i32 = 6;
/// The ticks a wither skeleton's blow withers.
const WITHERING: i32 = 200;
/// `entity_event` of an attack which tosses, and `SoundSource.HOSTILE`.
const ATTACKING: i8 = 4;
const HOSTILE_SOURCE: i32 = 5;
/// How far up and down the others are called (`ALERT_RANGE_Y`).
const ALERT_HEIGHT: f64 = 10.0;

impl Game {
    pub(in crate::game) fn mob_attacks(&mut self) {
        let found: Vec<i32> = self
            .mobs()
            .iter()
            .filter(|mob| {
                let fuse = mob.fuse.primed || mob.fuse.blown;
                mob.hunt.blow.is_some()
                    || mob.hunt.alarm.is_some()
                    || mob.bow.shot.is_some()
                    || fuse
                    || !mob.witch.news.is_empty()
                    || !mob.cube.news.is_empty()
                    || mob.breeze.shot.is_some()
                    || mob.blaze.shot.is_some()
                    || mob.ghast.warned
                    || mob.ghast.shot.is_some()
                    || mob.is_wither()
                    || mob.silverfish.news.is_some()
                    || !mob.brain.doors.is_empty()
                    || !mob.brain.asks.is_empty()
                    || !mob.crossbow.news.is_empty()
            })
            .map(|mob| mob.id)
            .collect();
        for id in found {
            let Some(mob) = self.entities.store.get_mut::<Mob>(id) else {
                continue;
            };
            let (blow, alarm) = (mob.hunt.blow.take(), mob.hunt.alarm.take());
            let doors = std::mem::take(&mut mob.brain.doors);
            let beds = std::mem::take(&mut mob.brain.asks);
            let shot = mob.bow.shot.take();
            let crossbow = std::mem::take(&mut mob.crossbow.news);
            let gust = mob.breeze.shot.take();
            let flame = mob.blaze.shot.take();
            let warned = std::mem::take(&mut mob.ghast.warned);
            let ball = mob.ghast.shot.take();
            let news = std::mem::take(&mut mob.witch.news);
            let hops = std::mem::take(&mut mob.cube.news);
            let burrows = mob.silverfish.news.take();
            let primed = std::mem::take(&mut mob.fuse.primed);
            // One which another's blast has just killed does not blow up.
            if std::mem::take(&mut mob.fuse.blown) && !mob.dead() {
                // It is gone with its blast, so it hisses no more.
                self.creeper_blast(id);
                continue;
            }
            for (door, open) in doors {
                self.mob_door(door, open);
            }
            for ask in beds {
                match ask {
                    Ask::Barter => self.barter(id),
                    ask => self.mob_bed(id, ask),
                }
            }
            if primed {
                self.hiss(id);
            }
            for news in news {
                self.witch_news(id, news);
            }
            for hop in hops {
                self.cube_news(id, hop);
            }
            self.wither_news(id);
            if let Some(news) = burrows {
                self.silverfish_news(id, news);
            }
            if let Some(player) = shot {
                self.shoot_arrow(id, player);
            }
            for news in crossbow {
                self.crossbow_news(id, news);
            }
            if let Some(direction) = flame {
                self.blaze_shot(id, direction);
            }
            if warned {
                self.ghast_cry(id, GHAST_WARNS);
            }
            if let Some((from, way)) = ball {
                self.ghast_cry(id, GHAST_SHOOTS);
                let power = self.mobs().get(id).map_or(1, |mob| mob.ghast.power);
                self.shoot_large_fireball(id, from, way, power.into());
            }
            if let Some(player) = gust {
                self.breeze_shot(id, player);
            }
            if let Some(by) = alarm {
                self.call_for_help(id, by);
            }
            if let Some(target) = blow {
                if self.players.contains_key(&target) {
                    self.strike_player(id, target);
                } else {
                    self.strike_creature(id, target);
                }
            }
        }
    }

    /// A small fireball of the blaze `id`, from over its middle.
    fn blaze_shot(&mut self, id: i32, direction: [f64; 3]) {
        let Some(mob) = self.mobs().get(id) else {
            return;
        };
        let [x, y, z] = mob.position;
        let middle = y + f64::from(mob.dimensions()[1]) * 0.5;
        if mob.tag("Silent").and_then(Tag::as_int).unwrap_or(0) == 0 {
            let block = mob.position.map(|c| c.floor() as i32);
            self.level_event(BLAZE_SHOOTS, block, 0);
        }
        self.shoot_small_fireball(id, [x, middle + 0.5, z], direction);
    }

    /// A level event where the ghast is, unless it is `Silent`.
    fn ghast_cry(&mut self, id: i32, event: i32) {
        let Some(mob) = self.mobs().get(id).filter(|mob| !mob.silent()) else {
            return;
        };
        let block = mob.position.map(|c| c.floor() as i32);
        self.level_event(event, block, 0);
    }

    fn hiss(&mut self, id: i32) {
        let Some(mob) = self.mobs().get(id) else {
            return;
        };
        let (at, source) = (mob.position, mob.species.category.sound_source());
        let sound = i32::from(SoundEvent::ENTITY_CREEPER_PRIMED.id());
        self.creature_sound(id, at, sound, source, (1.0, 0.5));
    }

    /// `explodeCreeper`: it leaves nothing of itself. The cloud of its effects is not there.
    fn creeper_blast(&mut self, id: i32) {
        let Some(mob) = self.mobs().get(id) else {
            return;
        };
        let (at, power, name) = (mob.position, mob.blast_power(), mob_name(mob));
        let source = Source {
            direct: Some((id, name)),
            owner: None,
            creature: true,
            ..Source::default()
        };
        self.explode_from(at, power, Interaction::Mob, &source);
        // Only now: those who see it are told of a blast of one they still know.
        self.remove_entities(&[id]);
    }

    /// `performRangedAttack`, at full draw: an arrow from under the eyes, lobbed over the
    /// distance, and less true the easier the game is.
    fn shoot_arrow(&mut self, id: i32, player: i32) {
        let hard = match self.rules.difficulty {
            Difficulty::Peaceful => 0,
            Difficulty::Easy => 1,
            Difficulty::Normal => 2,
            Difficulty::Hard => 3,
        };
        let Some(playing) = self.players.get(&player) else {
            return;
        };
        let target = playing.player.position;
        let third = f64::from(playing.size().height) / 3.0;
        let uuid = self.random_uuid();
        let Some(mob) = self.entities.store.get_mut::<Mob>(id) else {
            return;
        };
        if self.rules.difficulty == Difficulty::Hard {
            mob.hasten_bow();
        }
        let (at, owner, category) = (mob.position, mob.uuid, mob.species.category);
        // The bow it holds, with its enchantments.
        let bow = mainhand(mob).unwrap_or_else(|| Stack::new(Item::BOW, 1, Compound::new()));
        let from = [at[0], at[1] + mob.eye_height() - f64::from(0.1_f32), at[2]];
        let [east, south] = [target[0] - from[0], target[2] - from[2]];
        let lob = (east * east + south * south).sqrt() * 0.2;
        let aim = [east, target[1] + third - from[1] + lob, south];
        self.last_entity_id += 1;
        let ammunition = ammunition(mob.species.arrow_effect());
        let mut arrow = Arrow::new(self.last_entity_id, uuid, from, ammunition);
        let random = &mut self.entities.random;
        // `setBaseDamageFromMob`.
        let spread = random.next_double() - random.next_double();
        arrow.base_damage = 2.0 + f64::from(hard) * 0.11 + 0.57425 * spread;
        arrow.shoot_along(aim, 1.6, (14 - hard * 4) as f32, random);
        arrow.fired_from(bow);
        (arrow.owner, arrow.owner_id) = (Some(owner), id);
        let pitch = 1.0 / (random.next_float() * 0.4 + 0.8);
        self.add_entity(arrow);
        let sound = i32::from(SoundEvent::ENTITY_SKELETON_SHOOT.id());
        self.creature_sound(id, at, sound, category.sound_source(), (1.0, pitch));
    }

    /// The others of its kind around who have no target take its attacker.
    pub(super) fn call_for_help(&mut self, id: i32, attacker: i32) {
        let Some(mob) = self.mobs().get(id) else {
            return;
        };
        let (kind, [x, y, z]) = (mob.species.kind, mob.position);
        let range = mob.value(
            "minecraft:follow_range",
            mob.species.follow_range,
            [0.0, 2048.0],
        );
        let min = [x - range, y - ALERT_HEIGHT, z - range];
        let max = [x + 1.0 + range, y + 1.0 + ALERT_HEIGHT, z + 1.0 + range];
        let chunk = |at: f64| (at.floor() as i32) >> 4;
        // Only the chunks of the box are looked at, not every creature. A box may stick out of
        // its chunk.
        for cx in chunk(min[0] - 1.0)..=chunk(max[0] + 1.0) {
            for cz in chunk(min[2] - 1.0)..=chunk(max[2] + 1.0) {
                for at in self.entities.store.in_chunk([cx, cz]) {
                    let Some(other) = self.entities.store.at_mut::<Mob>(at) else {
                        continue;
                    };
                    let bounds = other.body.bounds();
                    let inside = (0..3).all(|a| bounds.min[a] < max[a] && bounds.max[a] > min[a]);
                    // Those of its class and below: a zombie calls a husk, not the other way.
                    let alike = other.species.kind == kind
                        || kind == EntityType::ZOMBIE && other.species.is_zombie();
                    let free = alike && other.id != id && !other.dead();
                    if inside && free && other.hunt.target.is_none() {
                        other.call(attacker);
                    }
                }
            }
        }
    }

    /// `CaveSpider.doHurtTarget`: none on easy, longer on hard.
    fn poison(&mut self, player: i32) {
        let seconds = match self.rules.difficulty {
            Difficulty::Normal => 7,
            Difficulty::Hard => 15,
            Difficulty::Peaceful | Difficulty::Easy => return,
        };
        self.add_effect(player, MobEffect::POISON, Instance::new(seconds * 20, 0));
    }

    /// `Husk.doHurtTarget`: the hunger which the bare hand of one gives, seven seconds for
    /// each whole point of the difficulty where it stands.
    fn hunger_of(&self, kind: EntityType, at: [f64; 3]) -> Option<Instance> {
        if kind != EntityType::HUSK {
            return None;
        }
        let ticks = 140 * self.effective_difficulty(at) as i32;
        (ticks > 0).then(|| Instance::new(ticks, 0))
    }

    /// A zombie's blow on a villager: the arm swings, the villager is hurt and remembers who
    /// did it.
    fn strike_creature(&mut self, id: i32, target: i32) {
        let Some(mob) = self.mobs().get(id) else {
            return;
        };
        let (at, damage, burning) = (mob.position, mob.attack_damage(), mob.fire > 0);
        let weapon = mainhand(mob);
        let empty_handed = weapon.is_none();
        let by = mob.species.kind;
        let young = mob.baby();
        let name = mob_name(mob);
        let struck = self.mobs().get(target).map(|them| them.species.kind);
        let damage = enchanted(weapon.as_ref(), DAMAGE, struck, by, damage);
        self.swing_at(id);
        let damage = self.tossers_damage(id, by, young, damage);
        let Some(kind) = DAMAGE_TYPE.registry.id("minecraft:mob_attack") else {
            return;
        };
        let placed = Placed {
            at: Some(at),
            untold: true,
            cause: Some((id, name)),
            creature: true,
            no_projectile: true,
            uncaused: false,
        };
        if !self.hurt_mob_from(target, kind, damage, None, None, &placed) {
            return;
        }
        if tosses(by) && !young {
            self.throw_target(id, target, [0.0; 3]);
        }
        if let Some(them) = self.entities.store.get_mut::<Mob>(target) {
            them.hurt_by(id);
        }
        self.ignite_for(target, fire_seconds(weapon.as_ref()));
        if by == EntityType::WITHER_SKELETON {
            self.add_mob_effect(target, MobEffect::WITHER, Instance::new(WITHERING, 0));
        }
        if empty_handed && let Some(hunger) = self.hunger_of(by, at) {
            self.add_mob_effect(target, MobEffect::HUNGER, hunger);
        }
        let hard = self.effective_difficulty([at[0], at[1].max(f64::from(self.min_y())), at[2]]);
        if burning
            && empty_handed
            && self.entities.random.next_float() < hard * 0.3
            && let Some(them) = self.entities.store.get_mut::<Mob>(target)
        {
            them.ignite(2 * hard as i32 * 20);
        }
    }

    /// `DoorBlock.setOpen`: a creature opens or shuts the door at `pos`, which all hear.
    fn mob_door(&mut self, pos @ [x, y, z]: [i32; 3], open: bool) {
        let state = self.chunks.block_state(x, y, z);
        // Another may have done it in this tick.
        let Some(state) = state.filter(|state| {
            opened_by_mobs(*state) && (state.get(properties::OPEN) == Some(true)) != open
        }) else {
            return;
        };
        let Some(used) = block::used(state, 0.0) else {
            return;
        };
        self.chunks.write_used(pos, &used);
        let pitch = self.entities.random.next_float() * 0.1 + 0.9;
        let at = pos.map(|c| f64::from(c) + 0.5);
        self.play_sound(None, at, used.sound, BLOCKS_SOURCE, used.volume, pitch);
    }

    /// `HoglinBase.hurtAndThrowTarget`: what a blow of a zoglin takes, drawn for a grown one
    /// as it strikes, and the sound and the sign of the attack. Others deal `damage`.
    fn tossers_damage(&mut self, id: i32, by: EntityType, young: bool, damage: f32) -> f32 {
        if !tosses(by) {
            return damage;
        }
        let event = Clientbound::EntityEvent(EntityEvent {
            entity_id: id,
            event: ATTACKING,
        });
        self.send_to_viewers(id, &event);
        if let Some(mob) = self.mobs().get(id) {
            let (at, sound) = (mob.position, attack_sound(by).id());
            self.play_entity_sound(None, id, at, i32::from(sound), HOSTILE_SOURCE, 1.0, 1.0);
        }
        if young || damage < 1.0 {
            return damage;
        }
        damage / 2.0 + self.entities.random.next_int_bounded(damage as i32) as f32
    }

    /// `HoglinBase.throwTarget`: `target` is flung up and away, whoever it is. `before` is the
    /// velocity a player had before the blow: the one motion sent carries knockback and toss,
    /// and the server then keeps what they had (`causeExtraKnockback`).
    pub(super) fn throw_target(&mut self, id: i32, target: i32, before: [f64; 3]) {
        let Some(mob) = self.mobs().get(id) else {
            return;
        };
        let from = mob.position;
        let power = mob.value("minecraft:attack_knockback", 1.0, [0.0, 5.0]);
        let (at, resistance) = if let Some(playing) = self.players.get(&target) {
            (playing.player.position, 0.0)
        } else if let Some(other) = self.mobs().get(target) {
            (other.position, other.knockback_resistance())
        } else {
            return;
        };
        let power = power - resistance;
        if power <= 0.0 {
            return;
        }
        let random = &mut self.entities.random;
        let angle = f64::from(random.next_int_bounded(21) - 10);
        let scale = power * f64::from(random.next_float() * 0.5 + 0.2);
        let up = power * f64::from(random.next_float()) * 0.5;
        let [x, z] = [at[0] - from[0], at[2] - from[2]];
        let length = x.hypot(z);
        let [x, z] = match length < 1.0e-5 {
            true => [0.0; 2],
            false => [x / length * scale, z / length * scale],
        };
        // `Vec3.yRot`, which takes the drawn degrees for radians.
        let (sin, cos) = (angle.sin(), angle.cos());
        let push = [x * cos + z * sin, up, z * cos - x * sin];
        let add = |v: &mut [f64; 3]| (0..3).for_each(|a| v[a] += push[a]);
        if let Some(playing) = self.players.get_mut(&target) {
            add(&mut playing.body.velocity);
            // Told here, so not again at the end of the tick.
            playing.body.hurt_marked = false;
            let motion = SetEntityMotion {
                entity_id: VarInt(target),
                movement: lp(playing.body.velocity),
            };
            playing.body.velocity = before;
            playing.send(&Clientbound::SetEntityMotion(motion));
        } else if let Some(other) = self.entities.store.get_mut::<Mob>(target) {
            add(&mut other.velocity);
            other.needs_sync = true;
        }
    }

    fn swing_at(&mut self, id: i32) {
        let swing = Clientbound::SwingAnimation(SwingAnimation {
            entity_id: VarInt(id),
            hand: Hand::Main,
            kind: SwingKind::Whack,
            duration: VarInt(SWING),
        });
        self.send_to_viewers(id, &swing);
    }

    /// The arm swings, the player is hurt, and may catch the fire of the one who struck.
    pub(super) fn strike_player(&mut self, id: i32, player: i32) {
        let Some(mob) = self.mobs().get(id) else {
            return;
        };
        let (at, burning) = (mob.position, mob.fire > 0);
        // `MagmaCube.getAttackDamage`: two more than its size.
        let damage = mob.attack_damage() + if mob.magma() { 2.0 } else { 0.0 };
        let venomous = mob.species.kind == EntityType::CAVE_SPIDER;
        let weapon = mainhand(mob);
        let empty_handed = weapon.is_none();
        let by = mob.species.kind;
        let struck = Some(EntityType::PLAYER);
        let damage = enchanted(weapon.as_ref(), DAMAGE, struck, by, damage);
        let knockback = mob.value("minecraft:attack_knockback", 0.0, [0.0, 5.0]) as f32;
        let knockback = enchanted(weapon.as_ref(), KNOCKBACK, struck, by, knockback) / 2.0;
        let yaw = mob.yaw * (std::f32::consts::PI / 180.0);
        let name = mob_name(mob);
        let (cube, creeper) = (mob.cube_size().is_some(), mob.creeper());
        let zombie = mob.species.is_zombie();
        let young = mob.baby();
        // A cube has no arm to swing.
        if !cube {
            self.swing_at(id);
        }
        // A creeper's blow hurts nobody: it is there to get close.
        if creeper {
            return;
        }
        let damage = self.tossers_damage(id, by, young, damage);
        let Some(kind) = DAMAGE_TYPE.registry.id("minecraft:mob_attack") else {
            return;
        };
        let placed = Placed {
            at: Some(at),
            untold: true,
            cause: Some((id, name)),
            creature: true,
            no_projectile: true,
            uncaused: false,
        };
        let Some(before) = self.players.get(&player).map(|them| them.body.velocity) else {
            return;
        };
        if !self.damaged_from(player, kind, damage, None, None, placed) {
            return;
        }
        if cube {
            self.squelch(id);
        }
        // `causeExtraKnockback`, then what the weapon does after a blow. A zoglin tosses
        // instead.
        if tosses(by) {
            if !young {
                self.throw_target(id, player, before);
            }
        } else if knockback > 0.0 {
            let toward = [f64::from(sin(yaw)), f64::from(-cos(yaw))];
            self.extra_knockback(id, player, knockback, toward, before);
        }
        self.ignite_for(player, fire_seconds(weapon.as_ref()));
        if venomous {
            self.poison(player);
        }
        // `WitherSkeleton.doHurtTarget`.
        if by == EntityType::WITHER_SKELETON {
            self.add_effect(player, MobEffect::WITHER, Instance::new(WITHERING, 0));
        }
        if empty_handed && let Some(hunger) = self.hunger_of(by, at) {
            self.add_effect(player, MobEffect::HUNGER, hunger);
        }
        // Only a zombie passes its fire on (`Zombie.doHurtTarget`, which a husk inherits).
        if !burning || !zombie {
            return;
        }
        let hard = self.effective_difficulty([at[0], at[1].max(f64::from(self.min_y())), at[2]]);
        if empty_handed && self.entities.random.next_float() < hard * 0.3 {
            let ticks = 2 * hard as i32 * 20;
            if let Some(playing) = self.players.get_mut(&player) {
                playing.ignite(ticks);
            }
        }
    }
}

/// `HoglinBase`: whose blow is drawn and tosses.
fn tosses(kind: EntityType) -> bool {
    matches!(kind, EntityType::HOGLIN | EntityType::ZOGLIN)
}

/// What is heard of such a blow.
fn attack_sound(kind: EntityType) -> SoundEvent {
    match kind {
        EntityType::HOGLIN => SoundEvent::ENTITY_HOGLIN_ATTACK,
        _ => SoundEvent::ENTITY_ZOGLIN_ATTACK,
    }
}

/// The arrow a creature shoots, with the effect of its kind.
fn ammunition(effect: Option<(MobEffect, i32)>) -> Stack {
    let mut components = Compound::new();
    if let Some((effect, duration)) = effect {
        let mut entry = Compound::new();
        entry.insert("id", Tag::String(effect.name().into()));
        entry.insert("duration", Tag::Int(duration));
        let mut contents = Compound::new();
        contents.insert("custom_effects", Tag::List(vec![Tag::Compound(entry)]));
        components.insert("minecraft:potion_contents", Tag::Compound(contents));
    }
    crate::crafting::stack(Item::ARROW, 1, Some(&Tag::Compound(components)))
}

/// What a creature holds in its main hand.
pub(in crate::game) fn mainhand(mob: &Mob) -> Option<Stack> {
    let Some(Tag::Compound(worn)) = mob.tag("equipment") else {
        return None;
    };
    match read_slot(worn.get("mainhand")?) {
        Slot::Stack(stack) => Some(stack),
        _ => None,
    }
}

#[cfg(test)]
mod tests;
