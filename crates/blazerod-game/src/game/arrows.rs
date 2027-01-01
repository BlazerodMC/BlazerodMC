//! The bow and the arrows of the world (`BowItem`, `ProjectileWeaponItem`): the shot, what players
//! are told of an arrow, and its pickup. Its flight is in [`crate::arrow`].

use std::cell::Cell;
use std::collections::BTreeMap;

use blazerod_data::synced::DAMAGE_TYPE;
use blazerod_data::{EntityType, Item, MobEffect, SoundEvent};
use blazerod_protocol::VarInt;
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::clientbound::{EntityEvent, GameEvent, GameEventKind};
use blazerod_protocol::play::entity::{EntityValue, TakeItemEntity};
use blazerod_text::Text;
use blazerod_world::save::GameType;
use blazerod_worldgen::random::RandomSource;

use super::combat::enchanted::{DAMAGE, KNOCKBACK, enchanted};
use super::commands::kill::mob_name;
use super::damage::{Placed, Through};
use super::eating::{HELD_UP, PLAYERS_SOURCE};
use super::movement::View;
use super::potions::{self, NO_COLOR};
use super::{Game, Playing, encoded, wear};
use crate::arrow::{Arrow, Pickup, Target, Targets, power};
use crate::block::redstone::ARROW_ON_TARGET;
use crate::collision::Bounds;
use crate::entities::flying::{Flying, any_flying, by_flight};
use crate::entities::{Entity, Of, section};
use crate::entity_data::ARROW_COUNT;
use crate::fireball::Fireball;
use crate::inventory::{Slot, Stack};
use crate::mob::Mob;
use crate::mob::dragon::PARTS;
use crate::tool;

/// `AbstractArrow.ID_FLAGS`, the first field after the eight of `Entity`, and its bit.
const DATA_FLAGS: u8 = 8;
/// The flags of every entity, of which an arrow has the one of fire.
const DATA_SHARED: u8 = 0;
const NO_PHYSICS: i8 = 2;
const CRITICAL: i8 = 1;
/// `AbstractArrow.IN_GROUND`, after the pierce level.
const DATA_IN_GROUND: u8 = 10;
/// `PIERCE_LEVEL`.
const DATA_PIERCE: u8 = 9;
/// Someone an arrow meets, and where.
type Hit = (i32, [f64; 3]);
/// `Arrow.ID_EFFECT_COLOR`.
const DATA_COLOR: u8 = 11;
/// The ticks after which a tipped arrow in the ground is a plain one, and the entity event then.
const WASHED_OUT: i32 = 600;
const POTION_PUFF: i8 = 0;
/// `ThrownTrident.ID_LOYALTY` and `ID_FOIL`: its level of Loyalty, with which the client flies it
/// back by itself, and whether it glints.
const DATA_LOYALTY: u8 = 11;
const DATA_FOIL: u8 = 12;
/// `SoundSource.NEUTRAL`.
pub(super) const NEUTRAL_SOURCE: i32 = 6;
/// The `Inventory` slots of the player.
const SLOTS: usize = 41;

/// What players are told of `arrow`, of what differs from the default.
pub(super) fn data(arrow: &Arrow) -> Vec<(u8, EntityValue<'static>)> {
    let flags = Some(flags(arrow)).filter(|&flags| flags != 0);
    let flags = flags.map(|flags| (DATA_FLAGS, EntityValue::Byte(flags)));
    let stuck = arrow
        .in_ground
        .then_some((DATA_IN_GROUND, EntityValue::Boolean(true)));
    let color = Some(color(arrow)).filter(|&color| color != NO_COLOR);
    let color = color.map(|color| (DATA_COLOR, EntityValue::Int(color)));
    let foil = trident::glints(arrow).then_some((DATA_FOIL, EntityValue::Boolean(true)));
    let loyalty = Some(arrow.loyalty()).filter(|&level| level > 0);
    let loyalty = loyalty.map(|level| (DATA_LOYALTY, EntityValue::Byte(level)));
    let burns = (arrow.fire > 0).then_some((DATA_SHARED, EntityValue::Byte(1)));
    let pierces = (arrow.pierce > 0).then_some(arrow.pierce as i8);
    let pierces = pierces.map(|level| (DATA_PIERCE, EntityValue::Byte(level)));
    flags
        .into_iter()
        .chain(pierces)
        .chain(burns)
        .chain(stuck)
        .chain(color)
        .chain(foil)
        .chain(loyalty)
        .collect()
}

/// `ID_FLAGS`: critical, and without physics.
fn flags(arrow: &Arrow) -> i8 {
    (i8::from(arrow.critical) * CRITICAL) | (i8::from(arrow.returning) * NO_PHYSICS)
}

/// Only the plain arrow tells a colour.
fn color(arrow: &Arrow) -> i32 {
    match arrow.kind == EntityType::ARROW {
        true => arrow.color,
        false => NO_COLOR,
    }
}

/// What has changed since `sent`: a value back to its default is said too.
pub(super) fn changes(
    arrow: &Arrow,
    sent: &[(u8, EntityValue<'static>)],
) -> Vec<(u8, EntityValue<'static>)> {
    let flags = flags(arrow);
    let all = [
        (
            DATA_SHARED,
            EntityValue::Byte(i8::from(arrow.fire > 0)),
            EntityValue::Byte(0),
        ),
        (DATA_FLAGS, EntityValue::Byte(flags), EntityValue::Byte(0)),
        (
            DATA_IN_GROUND,
            EntityValue::Boolean(arrow.in_ground),
            EntityValue::Boolean(false),
        ),
        (
            DATA_COLOR,
            EntityValue::Int(color(arrow)),
            EntityValue::Int(NO_COLOR),
        ),
    ];
    let changed = all.into_iter().filter(|(index, value, default)| {
        let before = sent.iter().find(|one| one.0 == *index);
        value != before.map_or(default, |one| &one.1)
    });
    changed.map(|(index, value, _)| (index, value)).collect()
}

pub(super) fn meets(a: Bounds, b: Bounds) -> bool {
    (0..3).all(|i| a.min[i] < b.max[i] && a.max[i] > b.min[i])
}

pub(super) fn is_arrow(stack: &Stack) -> bool {
    wear::item_in("#minecraft:arrows", stack.kind.item)
}

impl Playing {
    /// The stack to shoot (`Player.getProjectile`) and its slot: an arrow in the other hand, else
    /// the first of the inventory, else one out of nowhere for who has no end of materials.
    pub(super) fn ammunition(&mut self, rockets: bool) -> Option<(Option<usize>, Stack)> {
        let selected = usize::from(self.player.selected_slot);
        let infinite = self.player.abilities.instabuild;
        let slots = &self.player.inventory_mut().slots;
        let held = [super::eating::OFF_HAND_SLOT, selected];
        let usual = held.into_iter().map(|slot| (slot, rockets));
        let others = (0..SLOTS).map(|slot| (slot, false));
        let found = usual.chain(others).find_map(|(slot, rockets)| {
            let Some(Slot::Stack(stack)) = slots.get(slot) else {
                return None;
            };
            let fits = is_arrow(stack) || rockets && stack.kind.item == Item::FIREWORK_ROCKET;
            fits.then(|| (Some(slot), stack.clone()))
        });
        found.or_else(|| infinite.then(|| (None, Stack::plain(Item::ARROW, 1))))
    }

    /// What those who see the player are told of the arrows in them.
    pub(super) fn show_stuck_arrows(&mut self) {
        let stuck = EntityValue::Int(self.damage.arrows);
        self.body.data.set(ARROW_COUNT, stuck);
    }

    /// `releaseUsingItem`: a bow which is let go shoots, and a crossbow has one more tick of its
    /// draw (`useOnRelease`): the game carries out both.
    pub(super) fn release_using(&mut self) {
        if let Some((offhand, Item::BOW | Item::CROSSBOW | Item::TRIDENT, left)) = self.used() {
            self.looses = Some((offhand, HELD_UP - left));
        }
        self.stop_using();
    }
}

impl Game {
    /// The arrows, in ID order.
    #[must_use]
    pub fn arrows(&self) -> Of<'_, Arrow> {
        self.entities.store.of()
    }

    /// `BowItem.releaseUsing`, for the bow `id` has just let go.
    pub(super) fn loose_arrow(&mut self, id: i32) {
        let Some(playing) = self.players.get_mut(&id) else {
            return;
        };
        let Some((offhand, ticks)) = playing.looses.take() else {
            return;
        };
        let bow_slot = playing.hand_slot(offhand);
        let Some(Slot::Stack(bow)) = playing.player.inventory_mut().slots.get(bow_slot) else {
            return;
        };
        let bow = bow.clone();
        if bow.kind.item == Item::TRIDENT {
            self.throw_trident(id, offhand, ticks);
            return;
        }
        if bow.kind.item == Item::CROSSBOW {
            self.crossbow_tick(id, offhand, &bow, ticks);
            return;
        }
        let pow = power(ticks);
        if bow.kind.item != Item::BOW || f64::from(pow) < 0.1 {
            return;
        }
        let Some((slot, ammunition)) = playing.ammunition(false) else {
            return;
        };
        // `useAmmo`: none is spent in creative, nor a plain arrow with infinity.
        let endless = tool::enchantment(Some(&bow), "minecraft:infinity") > 0
            && ammunition.kind.item == Item::ARROW;
        let spent = slot.filter(|_| !playing.player.abilities.instabuild && !endless);
        if let Some(slot) = spent {
            if !playing.player.inventory_mut().take_one(slot) {
                playing.body.equipment.refresh();
                return;
            }
            playing.send_slots(&[slot]);
        }
        let player = &playing.player;
        let [x, y, z] = player.position;
        let eyes = y + f64::from(playing.size().eye);
        let position = [x, eyes - f64::from(0.1_f32), z];
        let looks = [player.yaw, player.pitch];
        let moving = (playing.known_movement, player.on_ground);
        let (owner, at) = (playing.uuid, player.position);
        let uuid = self.random_uuid();
        self.last_entity_id += 1;
        let mut arrow = Arrow::new(
            self.last_entity_id,
            uuid,
            position,
            ammunition.with_count(1),
        );
        let random = &mut self.entities.random;
        arrow.shoot(looks, pow * 3.0, 1.0, moving, random);
        arrow.critical = pow == 1.0;
        arrow.dirty = arrow.critical;
        arrow.pickup = match spent {
            Some(_) => Pickup::Allowed,
            None => Pickup::CreativeOnly,
        };
        arrow.fired_from(bow);
        (arrow.owner, arrow.owner_id) = (Some(owner), id);
        self.add_entity(arrow);
        self.damage_item(id, bow_slot, 1);
        let random = &mut self.entities.random;
        let pitch = 1.0 / (random.next_float() * 0.4 + 1.2) + pow * 0.5;
        let sound = i32::from(SoundEvent::ENTITY_ARROW_SHOOT.id());
        self.play_sound(None, at, sound, PLAYERS_SOURCE, 1.0, pitch);
    }

    /// Those the arrows may strike: the players alive who are not spectators.
    pub(super) fn targets(&self) -> Targets {
        if !any_flying(&self.entities.store) {
            return Targets::default();
        }
        // By `by_flight!`, so that no kind in flight can be left out and hit nobody.
        let mut walked = 0;
        let all = self.entities.store.live().inspect(|_| walked += 1);
        let flying = all.filter_map(|entry| {
            by_flight!(&entry.entity, one => {
                one.aim().map(|movement| (one.id(), one.bounds(), movement))
            }, {
                _ => None,
            })
        });
        let flying: Vec<_> = flying.collect();
        let spared = !self.game_rules.values.pvp;
        let players = self.players.iter().map(|(&id, playing)| {
            let position = playing.player.position;
            Target {
                id,
                uuid: playing.uuid,
                position,
                bounds: playing.size().bounds(position),
                hittable: playing.player.game_mode != GameType::Spectator
                    && playing.player.health > 0.0,
                player: true,
                spared,
            }
        });
        let players: Vec<Target> = players.collect();
        let store = &self.entities.store;
        let dragons = self
            .mobs()
            .iter()
            .filter(|mob| mob.is_dragon() && !mob.dead());
        let dragons: Vec<&Mob> = dragons.collect();
        let mut near = BTreeMap::new();
        let mut found = Vec::new();
        let looked = Cell::new(0);
        for (id, bounds, velocity) in flying {
            // `findHitEntities`: the box of the projectile, stretched along its movement and 1
            // wider.
            let area = Bounds {
                min: std::array::from_fn(|a| bounds.min[a] + velocity[a].min(0.0) - 1.0),
                max: std::array::from_fn(|a| bounds.max[a] + velocity[a].max(0.0) + 1.0),
            };
            // A creature is filed where its feet are: as far again as vanilla looks.
            let [x, y, z] = area.min;
            let [a, b, c] = area.max;
            found.clear();
            store.find(
                section([x - 2.0, y - 4.0, z - 2.0]),
                section([a + 2.0, b + 2.0, c + 2.0]),
                None,
                |_, entity| match entity {
                    Entity::Mob(mob) => {
                        looked.set(looked.get() + 1);
                        !mob.dead() && !mob.is_dragon() && meets(mob.bounds(), area)
                    }
                    // What a projectile sends back.
                    Entity::Fireball(ball) => {
                        ball.kind == EntityType::FIREBALL
                            && ball.id != id
                            && meets(ball.bounds(), area)
                    }
                    _ => false,
                },
                &mut found,
            );
            // The parts of the dragons, which reach far from where each is filed.
            let mut parts = Vec::new();
            for mob in &dragons {
                for part in 0..PARTS.len() {
                    if meets(mob.part_bounds(part), area) {
                        parts.push(Target {
                            id: mob.id + 1 + part as i32,
                            uuid: mob.uuid,
                            position: mob.dragon.parts[part],
                            bounds: mob.part_bounds(part),
                            hittable: true,
                            player: false,
                            spared: false,
                        });
                    }
                }
            }
            if found.is_empty() && parts.is_empty() {
                continue;
            }
            let creatures = found
                .iter()
                .filter_map(|&at| match &store.entry(at).entity {
                    Entity::Mob(mob) => Some(Target {
                        id: mob.id,
                        uuid: mob.uuid,
                        position: mob.position,
                        bounds: mob.bounds(),
                        hittable: true,
                        player: false,
                        spared: false,
                    }),
                    Entity::Fireball(ball) => Some(Target {
                        id: ball.id,
                        uuid: ball.uuid,
                        position: ball.position,
                        bounds: ball.bounds(),
                        hittable: true,
                        player: false,
                        spared: false,
                    }),
                    _ => None,
                });
            let around = players.iter().copied().chain(creatures).chain(parts);
            let around = around.collect();
            near.insert(id, around);
        }
        Targets {
            players,
            near,
            looked: looked.get(),
            walked,
        }
    }

    /// What the arrows have struck which a hit changes.
    pub(super) fn tell_arrow_hits(&mut self) {
        if self.arrows().is_empty() {
            return;
        }
        let hits: Vec<_> = self
            .entities
            .store
            .live_mut()
            .filter_map(|entry| match &mut entry.entity {
                Entity::Arrow(arrow) => {
                    let hit = arrow.hit.take()?;
                    let trident = arrow.kind == EntityType::TRIDENT;
                    let trident = trident.then(|| arrow.stack.clone());
                    let fire = arrow.burning().then_some(arrow.owner);
                    Some((hit, trident, fire, arrow.owner))
                }
                _ => None,
            })
            .collect();
        for ((cell, at, face), trident, fire, owner) in hits {
            // `TntBlock.onProjectileHit`, then that of campfires and candles.
            if let Some(owner) = fire {
                self.light_by_projectile(cell, owner);
            }
            if let Some(trident) = trident {
                self.channel_into_block(&trident, cell, at);
            }
            self.chunks.hit_target(cell, at, face, ARROW_ON_TARGET);
            self.chunks.projectile_hit_bell(cell, at, face);
            self.chunks.projectile_hit_leaf(cell);
            self.shatter_pot(cell, owner);
        }
    }

    /// `AbstractArrow.onHitEntity`, for the arrows which met someone in this tick.
    pub(super) fn strike_with_arrows(&mut self) {
        if self.arrows().is_empty() {
            return;
        }
        let met: Vec<(i32, Vec<Hit>)> = self
            .entities
            .store
            .live_mut()
            .filter_map(|entry| match &mut entry.entity {
                Entity::Arrow(arrow) if !arrow.met.is_empty() => {
                    Some((arrow.id, std::mem::take(&mut arrow.met)))
                }
                _ => None,
            })
            .collect();
        for (arrow, hits) in met {
            self.strike_in_turn(arrow, &hits);
        }
    }

    /// The hits of one tick of an arrow (`stepMoveAndHit`): one which pierces goes on to the
    /// next, and past them all to the end of its way.
    fn strike_in_turn(&mut self, arrow_id: i32, hits: &[Hit]) {
        let Some(from) = self
            .entities
            .store
            .get::<Arrow>(arrow_id)
            .map(|a| a.position)
        else {
            return;
        };
        for &(target, at) in hits {
            // Sent back before it counts as gone through anybody.
            if self.deflects(target) {
                let random = &mut self.entities.random;
                if let Some(arrow) = self.entities.store.get_mut::<Arrow>(arrow_id) {
                    arrow.position = at;
                    arrow.turn_back([1.0; 3], random);
                }
                return;
            }
            // The arrow falls off a large fireball, which it could not hurt.
            let arrow = self.entities.store.get::<Arrow>(arrow_id);
            if let Some(pickup) = arrow.map(|arrow| arrow.pickup)
                && self.entities.store.get::<Fireball>(target).is_some()
            {
                return self.bounce(arrow_id, at, pickup);
            }
            let Some(arrow) = self.entities.store.get_mut::<Arrow>(arrow_id) else {
                return;
            };
            if arrow.pierce > 0 {
                if arrow.pierced.len() > usize::from(arrow.pierce) {
                    return self.remove_entities(&[arrow_id]);
                }
                arrow.pierced.push(target);
            }
            arrow.position = at;
            if !self.strike(arrow_id, target) {
                return;
            }
        }
        let min_y = self.min_y();
        let view = View::new(&self.chunks);
        let random = &mut self.entities.random;
        if let Some(arrow) = self.entities.store.get_mut::<Arrow>(arrow_id) {
            arrow.position = from;
            let movement = arrow.velocity;
            arrow.go_on(&view, movement, min_y, random);
        }
    }

    /// One hit; whether the arrow goes on through who it met.
    fn strike(&mut self, arrow_id: i32, target: i32) -> bool {
        let Some(arrow) = self.entities.store.get::<Arrow>(arrow_id) else {
            return false;
        };
        if arrow.kind == EntityType::TRIDENT {
            self.strike_with_trident(arrow_id, target);
            return false;
        }
        let pierces = arrow.pierce > 0;
        let (at, velocity) = (arrow.position, arrow.velocity);
        let (owner, pickup, arrow_id_owner) = (arrow.owner, arrow.pickup, arrow.owner_id);
        let hit = arrow.hit_sound();
        let (kind_of_arrow, stack, glow) = (arrow.kind, arrow.stack.clone(), arrow.glow);
        let name = arrow.kind.name().replace("minecraft:", "entity.minecraft.");
        let burns = arrow.fire > 0;
        let (struck, weapon) = (self.kind_of(target), arrow.weapon.as_ref());
        let punch = enchanted(weapon, KNOCKBACK, struck, kind_of_arrow, 0.0);
        // Through a `float` as soon as there is a weapon.
        let base = match &arrow.weapon {
            Some(weapon) => {
                let base = arrow.base_damage as f32;
                f64::from(enchanted(Some(weapon), DAMAGE, struck, kind_of_arrow, base))
            }
            None => arrow.base_damage,
        };
        let Some(arrow) = self.entities.store.get::<Arrow>(arrow_id) else {
            return false;
        };
        let damage = arrow.damage(base, &mut self.entities.random);
        let mut owners = self.players.iter();
        let shooter = owners
            .find(|(_, playing)| Some(playing.uuid) == owner)
            .map(|(&id, _)| id);
        // A creature which shot it is who the player is told of.
        let cause = self
            .mobs()
            .get(arrow_id_owner)
            .filter(|mob| Some(mob.uuid) == owner);
        let cause = cause.map(|mob| (mob.id, mob_name(mob)));
        let kind = DAMAGE_TYPE.registry.id("minecraft:arrow");
        // A burning arrow sets alight before it hurts, and takes it back if it does not.
        let before = burns.then(|| self.set_ablaze(target)).flatten();
        let hurt = kind.is_some_and(|kind| {
            if !self.players.contains_key(&target) {
                let direct = Some((arrow_id, velocity));
                // A creature which shot it is what the loot of the one killed asks for.
                let placed = Placed {
                    cause: cause.clone(),
                    ..Placed::default()
                };
                return self.hurt_mob_from(target, kind, damage as f32, shooter, direct, &placed);
            }
            let direct = Some(Through {
                id: arrow_id,
                position: at,
                velocity,
                name: Text::translatable(name),
                knocks: false,
                pierces,
            });
            let placed = Placed {
                creature: cause.is_some(),
                cause,
                ..Placed::default()
            };
            self.damaged_from(target, kind, damage as f32, shooter, direct, placed)
        });
        if !hurt {
            if let Some(fire) = before {
                self.restore_fire(target, fire);
            }
            self.bounce(arrow_id, at, pickup);
            return false;
        }
        let struck = self.players.get_mut(&target);
        let player_struck = struck.is_some();
        if let Some(playing) = struck.filter(|_| !pierces) {
            playing.damage.arrows = playing.damage.arrows.saturating_add(1);
        }
        if punch > 0.0 {
            self.punch_back(target, velocity, punch);
        }
        for (effect, instance) in potions::on_arrow(kind_of_arrow, &stack, glow) {
            if player_struck {
                self.add_effect(target, effect, instance);
            } else if !effect.data().instantaneous {
                self.add_mob_effect(target, effect, instance);
            } else if instance.lasts() {
                self.instant_on_creature(target, effect, instance.amplifier);
            }
        }
        // The ding its shooter hears for a player struck.
        if let Some(playing) = shooter
            .filter(|&id| player_struck && id != target)
            .and_then(|id| self.players.get_mut(&id))
        {
            playing.send(&Clientbound::GameEvent(GameEvent {
                event: GameEventKind::PlayArrowHitSound,
                param: 0.0,
            }));
        }
        let pitch = 1.2 / (self.entities.random.next_float() * 0.2 + 0.9);
        let sound = i32::from(hit.id());
        self.play_sound(None, at, sound, NEUTRAL_SOURCE, 1.0, pitch);
        if !pierces {
            self.remove_entities(&[arrow_id]);
        }
        pierces
    }

    /// An instant effect acts at once, on the living.
    fn instant_on_creature(&mut self, id: i32, effect: MobEffect, amplifier: u8) {
        // Java's shift takes the amplifier modulo 32.
        let doubled = |base: i32| base.wrapping_shl(amplifier.into()).max(0) as f32;
        let mob = self.mobs().get(id);
        let effect = mob.map_or(effect, |mob| mob.as_felt(effect));
        if effect == MobEffect::INSTANT_HEALTH {
            if let Some(mob) = self.entities.store.get_mut::<Mob>(id) {
                mob.heal(doubled(4));
            }
        } else if effect == MobEffect::INSTANT_DAMAGE
            && let Some(kind) = DAMAGE_TYPE.registry.id("minecraft:magic")
        {
            self.hurt_mob_by(id, kind, doubled(6), None, None);
        }
    }

    /// `Arrow.tick`: a tipped arrow which has stuck long enough is a plain one.
    pub(super) fn wash_out_arrows(&mut self) {
        let long = |arrow: &&Arrow| arrow.ground_time >= WASHED_OUT;
        let tipped = |arrow: &&Arrow| color(arrow) != NO_COLOR;
        let washed = self.arrows().iter().filter(long).filter(tipped);
        let washed: Vec<i32> = washed.map(|arrow| arrow.id).collect();
        for id in washed {
            let event = Clientbound::EntityEvent(EntityEvent {
                entity_id: id,
                event: POTION_PUFF,
            });
            self.send_to_viewers(id, &event);
            if let Some(arrow) = self.entities.store.get_mut::<Arrow>(id) {
                arrow.stack = Stack::plain(Item::ARROW, 1);
                arrow.color = NO_COLOR;
                arrow.dirty = true;
            }
        }
    }

    /// An arrow which did not hurt goes back, and is an item again once it has no speed left.
    fn bounce(&mut self, arrow_id: i32, [x, y, z]: [f64; 3], pickup: Pickup) {
        let min_y = self.min_y();
        let random = &mut self.entities.random;
        let Some(arrow) = self.entities.store.get_mut::<Arrow>(arrow_id) else {
            return;
        };
        arrow.bounce_off(random);
        let speed: f64 = arrow.velocity.iter().map(|v| v * v).sum();
        if speed >= 1.0e-7 {
            arrow.coast(&View::new(&self.chunks), min_y);
            return;
        }
        let left = (pickup == Pickup::Allowed).then(|| arrow.stack.clone());
        self.remove_entities(&[arrow_id]);
        if let Some(stack) = left {
            let mut item = self.new_item([x, y + f64::from(0.1_f32), z], stack);
            item.pickup_delay = 10;
            self.add_item(item);
        }
    }

    /// The sounds of the arrows which struck a block in this tick.
    pub(super) fn sound_arrows(&mut self) {
        if self.arrows().is_empty() {
            return;
        }
        let struck: Vec<([f64; 3], f32, SoundEvent)> = self
            .entities
            .store
            .live_mut()
            .filter_map(|entry| match &mut entry.entity {
                Entity::Arrow(arrow) => {
                    let (pitch, sound) = arrow.thud.take()?;
                    Some((arrow.position, pitch, sound))
                }
                _ => None,
            })
            .collect();
        for (at, pitch, sound) in struck {
            let sound = i32::from(sound.id());
            self.play_sound(None, at, sound, NEUTRAL_SOURCE, 1.0, pitch);
        }
    }

    /// The part of `Player.aiStep` about arrows (`AbstractArrow.playerTouch`).
    pub(super) fn pick_up_arrows(&mut self) {
        if self.arrows().is_empty() {
            return;
        }
        let ids: Vec<i32> = self.players.keys().copied().collect();
        let mut found = Vec::new();
        for id in ids {
            let Some(playing) = self.players.get(&id) else {
                continue;
            };
            let player = &playing.player;
            if player.health <= 0.0 || player.game_mode == GameType::Spectator {
                continue;
            }
            let [x, y, z] = player.position;
            let size = playing.size();
            let (half, height) = (f64::from(size.width / 2.0), f64::from(size.height));
            // The box, widened by 1 block on the sides and half a block up and down.
            let area = Bounds {
                min: [x - half - 1.0, y - 0.5, z - half - 1.0],
                max: [x + half + 1.0, y + height + 0.5, z + half + 1.0],
            };
            let store = &self.entities.store;
            found.clear();
            store.find(
                section(area.min.map(|c| c - 1.0)),
                section(area.max.map(|c| c + 1.0)),
                None,
                |_, entity| {
                    matches!(entity, Entity::Arrow(arrow)
                        if (arrow.in_ground || arrow.returning)
                            && arrow.shake <= 0
                            && meets(arrow.bounds(), area))
                },
                &mut found,
            );
            let touched: Vec<i32> = found
                .iter()
                .map(|&at| store.entry(at).entity.id())
                .collect();
            for arrow in touched {
                self.pick_up_arrow(id, arrow);
            }
        }
    }

    /// `tryPickup`.
    fn pick_up_arrow(&mut self, id: i32, arrow_id: i32) {
        let Some(arrow) = self.entities.store.get::<Arrow>(arrow_id) else {
            return;
        };
        let (pickup, mut stack) = (arrow.pickup, arrow.stack.clone());
        // Its thrower alone passes over who may pick it up.
        let thrower = arrow.owner.filter(|_| arrow.returning);
        // A trident is its thrower's for as long as they are there.
        let owner = arrow.owner.filter(|_| arrow.kind == EntityType::TRIDENT);
        let others = owner.is_some_and(|owner| {
            let there = self.players.values().any(|playing| playing.uuid == owner);
            there
                && self
                    .players
                    .get(&id)
                    .is_none_or(|playing| playing.uuid != owner)
        });
        if others {
            return;
        }
        let Some(playing) = self.players.get_mut(&id) else {
            return;
        };
        let infinite = playing.player.abilities.instabuild;
        let back = thrower == Some(playing.uuid);
        let selected = playing.player.selected_slot.into();
        let changed = match pickup {
            Pickup::CreativeOnly if infinite => Vec::new(),
            // What flies back goes to its thrower, whoever may pick it up (`tryPickup`).
            _ if pickup == Pickup::Allowed || back => {
                let inventory = playing.player.inventory_mut();
                inventory.adopt(&mut stack);
                match inventory.add(&mut stack, selected, infinite) {
                    Some(changed) => changed,
                    None => return,
                }
            }
            _ => return,
        };
        playing.send_slots(&changed);
        let take = encoded(&Clientbound::TakeItemEntity(TakeItemEntity {
            item_id: VarInt(arrow_id),
            player_id: VarInt(id),
            amount: VarInt(1),
        }));
        let viewers = self.entities.store.index(arrow_id);
        let viewers = viewers.map(|at| &self.entities.store.entry(at).tracked.viewers);
        if let (Ok(take), Some(viewers)) = (take, viewers) {
            for viewer in viewers {
                if let Some(viewer) = self.players.get_mut(viewer) {
                    viewer.out.push(take.clone());
                }
            }
        }
        self.remove_entities(&[arrow_id]);
    }
}

mod enchanted;
mod loyalty;
mod riptide;
mod trident;

pub(super) use riptide::{SPIN_DAMAGE, Spin};

#[cfg(test)]
mod tests;
