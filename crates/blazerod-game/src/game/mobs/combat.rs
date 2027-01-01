//! A creature which is hit and dies: `LivingEntity.hurtServer` and `die` for those which are not
//! players. What the health does is in [`crate::mob`].

use blazerod_data::synced::DAMAGE_TYPE;
use blazerod_data::{EntityType, Item, MobEffect};
use blazerod_protocol::VarInt;
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::Vec3;
use blazerod_protocol::play::clientbound::{DamageEvent, EntityEvent};
use blazerod_worldgen::random::RandomSource;

use super::super::Game;
use super::super::damage::{Placed, tagged};
use super::super::drops::DEFAULT_PICKUP_DELAY;
use crate::arrow::Arrow;
use crate::fireball::Fireball;
use crate::game::movement::View;
use crate::loot::{Context, Tool};
use crate::mob::dragon::HEAD_AND_NECK;
use crate::mob::effects::is_in;
use crate::mob::gossip::Kind;
use crate::mob::harm::Harm;
use crate::mob::{DEATH_TICKS, Mob};
use crate::tool;
use crate::wind_charge::WindCharge;

/// The knockback of any hit which has one: a 32 bit number in vanilla.
const HURT_KNOCKBACK: f64 = 0.4_f32 as f64;
/// The entity events of a death, then of the smoke of the body which goes.
const DEATH_EVENT: i8 = 3;
const POOF_EVENT: i8 = 60;

/// The entity type tag `skeletons`.
const SKELETONS: [EntityType; 6] = [
    EntityType::SKELETON,
    EntityType::STRAY,
    EntityType::WITHER_SKELETON,
    EntityType::SKELETON_HORSE,
    EntityType::BOGGED,
    EntityType::PARCHED,
];

/// `VILLAGER_HURT`: what a blow adds to the bad name of a player.
const HURT_GOSSIP: i32 = 25;

/// What a piglin brute is worth.
const BRUTE_EXPERIENCE: i32 = 20;

impl Game {
    /// The hit of the damage type `kind` on the creature `id`, from the player `attacker`;
    /// whether it hurt.
    pub(in crate::game) fn hurt_mob(
        &mut self,
        id: i32,
        kind: u16,
        damage: f32,
        attacker: Option<i32>,
    ) -> bool {
        self.hurt_mob_by(id, kind, damage, attacker, None)
    }

    /// [`Self::hurt_mob`] for a hit which came through another entity, as an arrow: `direct` is
    /// its id and its velocity, along which the creature is thrown.
    pub(in crate::game) fn hurt_mob_by(
        &mut self,
        id: i32,
        kind: u16,
        damage: f32,
        attacker: Option<i32>,
        direct: Option<(i32, [f64; 3])>,
    ) -> bool {
        self.hurt_mob_from(id, kind, damage, attacker, direct, &Placed::default())
    }

    /// [`Self::hurt_mob_by`] for a source with a place, or with a cause which is not a
    /// player.
    pub(in crate::game) fn hurt_mob_from(
        &mut self,
        id: i32,
        kind: u16,
        damage: f32,
        attacker: Option<i32>,
        direct: Option<(i32, [f64; 3])>,
        placed: &Placed,
    ) -> bool {
        // A hit on a part of a dragon is one on the dragon, which weighs where it landed.
        let part = self.dragon_part(id);
        let head = part.is_some_and(|(_, part)| part < HEAD_AND_NECK);
        let id = part.map_or(id, |(dragon, _)| dragon);
        let by = attacker.and_then(|by| {
            let them = self.players.get(&by)?;
            let creative = them.player.abilities.instabuild;
            Some((by, them.player.position, creative, them.uuid))
        });
        let struck_by = direct.map(|direct| direct.0).or(attacker);
        let weapon = match self.kind_of(id) {
            Some(target) => self.armor_effectiveness(struck_by, target),
            None => 0.0,
        };
        let cause = placed.cause.as_ref();
        let from_breeze = cause.is_some_and(|c| self.mobs().get(c.0).is_some_and(Mob::is_breeze));
        // Whether who struck is of `wither_friends`, or a wither itself.
        let striker = cause
            .map(|c| c.0)
            .or_else(|| direct.filter(|_| attacker.is_none()).map(|direct| direct.0));
        let friend = striker
            .and_then(|by| self.mobs().get(by))
            .is_some_and(|by| by.is_wither() || is_in(by.species.kind, "minecraft:wither_friends"));
        // `Ghast.isReflectedFireball`: a large one which a player sent back.
        let ball = direct.and_then(|direct| self.entities.store.get::<Fireball>(direct.0));
        let large = ball.is_some_and(|ball| ball.kind == EntityType::FIREBALL);
        let sent_back = large && by.is_some();
        let mob_striker = striker.filter(|&by| self.mobs().get(by).is_some());
        // What is among `AbstractArrow`, or a `WindCharge`: not that of a breeze.
        let glances = direct.is_some_and(|(id, _)| {
            self.entities.store.get::<Arrow>(id).is_some()
                || self
                    .entities
                    .store
                    .get::<WindCharge>(id)
                    .is_some_and(|charge| !charge.breeze)
        });
        let Some(mob) = self.entities.store.get_mut::<Mob>(id) else {
            return false;
        };
        let spared = mob.tag("Invulnerable").and_then(blazerod_nbt::Tag::as_int) == Some(1)
            && !by.is_some_and(|by| by.2)
            && !tagged(kind, "minecraft:bypasses_invulnerability");
        // Fire resistance turns all of fire away.
        // A breeze is not hurt by what a breeze sends.
        let kin = mob.is_breeze() && from_breeze;
        let resisted = mob.effects.get(MobEffect::FIRE_RESISTANCE).is_some();
        // Its own kind of fireball, sent back, gets through to a ghast.
        let reflected = sent_back && mob.is_ghast();
        let resisted = resisted || mob.species.fire_immune() && !reflected;
        // Nothing of a wither or of the undead hurts one, and nothing at all while it is born.
        let wither = mob.is_wither()
            && (friend
                || tagged(kind, "minecraft:wither_immune_to")
                || mob.armoured() && glances
                || mob.wither.birth > 0 && !tagged(kind, "minecraft:bypasses_invulnerability"));
        if spared || kin || wither {
            return false;
        }
        // What no living thing did sends an enderman off, nine times in ten, whether or not
        // it hurts (`Enderman.hurtServer`).
        let flees = mob.is_enderman()
            && attacker.is_none()
            && placed.cause.is_none()
            && mob.ai.random.next_int_bounded(10) != 0;
        if resisted && tagged(kind, "minecraft:is_fire") {
            if flees {
                self.teleport_away(id);
            }
            return false;
        }
        // `Shulker.hurtServer`: an arrow gets nowhere with a closed shell.
        let arrow =
            direct.is_some_and(|direct| self.entities.store.get::<Arrow>(direct.0).is_some());
        let Some(mob) = self.entities.store.get_mut::<Mob>(id) else {
            return false;
        };
        if mob.is_shulker() && mob.closed() && arrow {
            return false;
        }
        // `Enderman.hurtServer`: no projectile reaches it.
        if mob.is_enderman() && mob.vehicle.is_none() && tagged(kind, "minecraft:is_projectile") {
            self.dodge(id);
            return false;
        }
        // `idleHeadUpdates`: one who is hit shoots anywhere the sooner.
        if mob.is_wither() {
            mob.wither.hurried();
        }
        // `EnderDragon.hurt`: only a head or a neck takes a hit whole, and only a player or
        // what always hurts one does it harm.
        let mut damage = damage;
        if mob.is_dragon() {
            if !head {
                damage = damage / 4.0 + damage.min(1.0);
            }
            if damage < 0.01 {
                return false;
            }
            if by.is_none() && !tagged(kind, "minecraft:always_hurts_ender_dragons") {
                return true;
            }
        }
        // The silverfish listens before the cooldown is judged.
        if by.is_some()
            || placed.cause.is_some()
            || tagged(kind, "minecraft:always_triggers_silverfish")
        {
            mob.alerted();
        }
        let forced = tagged(kind, "minecraft:bypasses_cooldown");
        let pierces = tagged(kind, "minecraft:bypasses_armor");
        let share = mob.magic_share(tagged(kind, "minecraft:witch_resistant_to"));
        let Some(full) = mob.hurt(damage, forced, pierces, weapon, share) else {
            if flees {
                self.teleport_away(id);
            }
            return false;
        };
        mob.hurt_felt();
        if let Some(by) = mob_striker {
            mob.hurt_by_mob(by);
        }
        // Badly hurt, one time in four it is elsewhere.
        if mob.is_shulker()
            && mob.health < mob.max_health() * 0.5
            && mob.ai.random.next_int_bounded(4) == 0
        {
            self.teleport_shulker(id);
        }
        let Some(mob) = self.entities.store.get_mut::<Mob>(id) else {
            return false;
        };
        mob.witch.scorched = tagged(kind, "minecraft:is_fire").then_some(mob.ticks);
        // The hurt sound stands in for the next of its own.
        if full {
            mob.ambient_time = -mob.species.category.ambient_interval();
        }
        mob.remember_hit(tagged(kind, "minecraft:panic_causes"));
        if let Some((by, _, _, uuid)) = by {
            mob.hurt_by_player();
            mob.hurt_by(by);
            if mob.villager() {
                mob.remember(uuid, Kind::MINOR_NEGATIVE, HURT_GOSSIP);
            }
        }
        // `wasHurtBy`: of a living attacker alone.
        if attacker.is_some() {
            self.hurt_piglin(id, by.map(|by| by.0));
        }
        let Some(mob) = self.entities.store.get_mut::<Mob>(id) else {
            return false;
        };
        // `HoglinAi.wasHurtBy`: a living attacker ends its calm.
        if attacker.is_some() {
            mob.pacified = 0;
        }
        // A hit wakes a sleeper (`LivingEntity.hurtServer`).
        if let Some(bed) = mob.asleep {
            self.raise_mob(id, bed);
        }
        let Some(mob) = self.entities.store.get::<Mob>(id) else {
            return false;
        };
        let (at, dead, baby) = (mob.position, mob.dead(), mob.baby());
        let (volume, voice) = (mob.volume(), mob.voice());
        let source = mob.species.category.sound_source();
        if full {
            // An entity is written as its id plus one, none as 0.
            let through = direct.map(|(id, _)| id + 1);
            // With no attacker left, what came through is the cause too.
            let other = placed.cause.as_ref().map(|cause| cause.0 + 1);
            let own = through.filter(|_| !placed.uncaused);
            let cause = by.map(|by| by.0 + 1).or(other).or(own).unwrap_or(0);
            let event = DamageEvent {
                entity_id: VarInt(id),
                source_type: VarInt(kind.into()),
                source_cause: VarInt(cause),
                source_direct: VarInt(through.unwrap_or(cause)),
                source_position: placed.at.map(|[x, y, z]| Vec3 { x, y, z }),
            };
            self.send_to_viewers(id, &Clientbound::DamageEvent(event));
            if !tagged(kind, "minecraft:no_knockback") {
                let toward = match direct {
                    // `calculateHorizontalHurtKnockbackDirection` of a projectile.
                    Some((_, [x, _, z])) => [-x, -z],
                    None => by
                        .map(|(_, from, ..)| from)
                        .or(placed.at)
                        .map_or([0.0; 2], |from| [from[0] - at[0], from[2] - at[2]]),
                };
                self.throw_mob(id, HURT_KNOCKBACK, toward);
            }
            if let Some(voice) = voice {
                let sound = if dead { voice.death } else { voice.hurt };
                let random = &mut self.entities.random;
                let base = if baby { 1.5 } else { 1.0 };
                let pitch = (random.next_float() - random.next_float()) * 0.2 + base;
                let sound = i32::from(sound.id());
                self.creature_sound(id, at, sound, source, (volume, pitch));
            }
        }
        // One who strikes the villager they trade with sees its prices rise at once.
        let struck = by.map(|by| by.0).filter(|&by| {
            let them = self.players.get(&by);
            them.is_some_and(|them| them.trading() == Some(id))
        });
        if let Some(by) = struck {
            self.show_new_offers(by, id);
        }
        if dead {
            let through_projectile = direct.is_some() && !placed.no_projectile;
            let skeleton = placed.cause.as_ref().is_some_and(|cause| {
                let by = self.mobs().get(cause.0);
                by.is_some_and(|by| SKELETONS.contains(&by.species.kind))
            });
            let how = [through_projectile, skeleton, large];
            self.die_mob(id, by.map(|by| by.0), how);
        }
        self.infested_mob(id);
        if flees {
            self.teleport_away(id);
        }
        true
    }

    /// Throws the creature `id` away from the direction `toward`.
    pub(in crate::game) fn throw_mob(&mut self, id: i32, power: f64, toward: [f64; 2]) {
        let random = &mut self.entities.random;
        // `EnderDragon.knockback`: one which hovers or sits is not thrown.
        if let Some(mob) = self.entities.store.get_mut::<Mob>(id)
            && !(mob.is_dragon() && mob.sits())
        {
            mob.knockback(power, toward, random);
        }
    }

    fn teleport_shulker(&mut self, id: i32) {
        let min_y = self.min_y();
        let view = View::new(&self.chunks);
        let Some(mob) = self.entities.store.get_mut::<Mob>(id) else {
            return;
        };
        if !mob.teleport_shell(&view, &mut self.collider, min_y) {
            return;
        }
        // Told now: the harms of a tick which is being done are put back over what it adds.
        if let Some(Harm::Jumped(from)) = mob.harms.pop() {
            self.jumped(id, from);
        }
    }

    /// `LivingEntity.die`: what it drops, the experience for a player, then the fall on its side.
    /// What falls of what the creature `id` held and wore.
    fn drop_equipment(&mut self, id: i32, by_player: bool, weapon: &[(&str, i32)], at: [f64; 3]) {
        let looting = weapon
            .iter()
            .find(|(name, _)| *name == "minecraft:looting")
            .map_or(0, |(_, level)| *level);
        let Some(mob) = self.entities.store.get_mut::<Mob>(id) else {
            return;
        };
        for stack in mob.fallen_equipment(by_player, looting) {
            let mut item = self.new_item(at, stack);
            item.pickup_delay = DEFAULT_PICKUP_DELAY;
            self.add_item(item);
        }
    }

    fn die_mob(
        &mut self,
        id: i32,
        killer: Option<i32>,
        [through_projectile, by_skeleton, by_fireball]: [bool; 3],
    ) {
        self.leave_home(id);
        let Some(mob) = self.entities.store.get_mut::<Mob>(id) else {
            return;
        };
        let (at, baby, table) = (mob.position, mob.baby(), mob.species.loot);
        let (category, size) = (mob.species.category, mob.cube_size());
        let ages = mob.species.ages();
        let hoglin = mob.species.kind == EntityType::HOGLIN;
        // A piglin's child is worth no more.
        let zoglin = mob.species.kind == EntityType::ZOGLIN;
        let young = mob.species.young_flag && baby && !mob.piglin() && !zoglin;
        // `PiglinBrute.xpReward`, where the other monsters give their kind's.
        let endermite = mob.species.kind == EntityType::ENDERMITE;
        let reward = mob
            .brute()
            .then_some(BRUTE_EXPERIENCE)
            .or(endermite.then_some(3));
        let on_fire = mob.fire > 0;
        let coat = mob.species.wool && !mob.shorn();
        let wool = coat.then(|| crate::sign::COLORS[usize::from(mob.color())]);
        let players_doing = mob.player_kill();
        let (breeze, blaze) = (mob.is_breeze(), mob.is_blaze());
        let wither = mob.is_wither();
        // `createWitherRose`, by the kill credit and not by the killing blow.
        let credit = self.mobs().get(id).and_then(Mob::mob_credit);
        if credit.is_some_and(|by| self.is_wither(by)) {
            self.leave_rose(at);
        }
        if let Some(killer) = killer {
            self.count_kill(killer, false);
            if let Some(kind) = self.kind_of(id) {
                self.count_slain(killer, kind);
            }
        }
        // A baby animal drops nothing and gives no experience.
        if !(baby && ages) {
            let playing = killer.and_then(|by| self.players.get(&by));
            let held = playing.and_then(|playing| playing.held_stack());
            let enchantments = tool::enchantments(held.as_ref());
            let item = held.as_ref().map_or(Item::AIR, |stack| stack.kind.item);
            let context = Context {
                tool: killer.map(|_| Tool {
                    item,
                    enchantments: &enchantments,
                }),
                through_projectile,
                this_entity: true,
                on_fire,
                killed_by_player: players_doing,
                by_skeleton,
                by_fireball,
                baby,
                wool,
                size,
                chicken: None,
                unfound_map: false,
                ..Context::default()
            };
            let mobs_drop = self.game_rules.values.mob_drops;
            if mobs_drop {
                self.drop_entity_loot(table, &context, at);
                if wither {
                    self.drop_star(at);
                }
                self.drop_equipment(id, players_doing, &enchantments, at);
                self.drop_carried_block(id, at);
            }
            if players_doing && mobs_drop {
                // A cube is worth its size.
                let mut points = match size.map(i32::from).or(reward) {
                    Some(points) => points,
                    None => category.experience(&mut self.entities.random),
                };
                if breeze || blaze {
                    points = 10;
                }
                if wither {
                    points = 50;
                }
                if young {
                    // Two and a half times, the half cut off.
                    points = points * 5 / 2;
                }
                // Then what it wears (`Zombie` raises its own before `Mob` adds to it); a
                // piglin's worth is its own alone (`Piglin.getBaseExperienceReward`).
                if category == crate::mob::Category::Monster
                    && size.is_none()
                    && let Some(mob) = self.entities.store.get_mut::<Mob>(id)
                    && !mob.piglin()
                {
                    points += mob.worn_experience();
                }
                self.award_experience(at, [0.0; 3], points);
            }
        } else if hoglin && players_doing && self.game_rules.values.mob_drops {
            // `Hoglin.shouldDropExperience`: a young one too, which gives 3.
            self.award_experience(at, [0.0; 3], 3);
        }
        let event = EntityEvent {
            entity_id: id,
            event: DEATH_EVENT,
        };
        self.send_to_viewers(id, &Clientbound::EntityEvent(event));
    }

    /// `/kill`: the damage no creature survives. A dragon is taken out as it is.
    pub(in crate::game) fn kill_mob(&mut self, id: i32) {
        if let Some(mob) = self.entities.store.get_mut::<Mob>(id)
            && mob.is_dragon()
        {
            mob.removed = true;
            return;
        }
        if let Some(kind) = DAMAGE_TYPE.registry.id("minecraft:generic_kill") {
            self.hurt_mob(id, kind, f32::MAX, None);
        }
    }

    /// The smoke of the bodies which go this tick (`tickDeath`).
    pub(in crate::game) fn tell_the_dead(&mut self, gone: &[i32]) {
        for &id in gone {
            let mobs = self.mobs();
            if mobs
                .get(id)
                .is_some_and(|mob| mob.death_time >= DEATH_TICKS)
            {
                let event = EntityEvent {
                    entity_id: id,
                    event: POOF_EVENT,
                };
                self.send_to_viewers(id, &Clientbound::EntityEvent(event));
            }
        }
    }
}
