//! A witch: the potions it drinks (`Witch.aiStep`) and the way it comes close enough to throw
//! one (`RangedAttackGoal`). A tick only notes what is to be shown and thrown, [`crate::game`]
//! does it. The raiders it heals are not there: there is no raid.

use blazerod_data::{EntityType, MobEffect};
use blazerod_nbt::{Compound, Tag};
use blazerod_worldgen::random::RandomSource;

use super::Mob;
use super::goals::{Seen, squared};
use crate::collision::{BlockView, Collider};
use crate::effect::Instance;
use crate::experience_orb::Follower;

/// `attackRadius`, squared, and the ticks between two potions.
const RANGE: f64 = 10.0 * 10.0;
const INTERVAL: i32 = 60;
/// The ticks of seeing the target before it stands.
const SETTLE: i32 = 5;
/// The ticks a potion takes to drink (`getUseDuration`).
const SWALLOW: i32 = 32;
/// `SPEED_MODIFIER_DRINKING`.
pub(super) const SLOWED: f64 = 0.25;
/// The ticks the last harm is remembered (`getLastDamageSource`).
const MEMORY: u32 = 40;
/// What one drinks against fire, water, wounds and distance, with how long it lasts.
const FIRE_PROOF: (&str, MobEffect, i32) = ("fire_resistance", MobEffect::FIRE_RESISTANCE, 3600);
const GILLS: (&str, MobEffect, i32) = ("water_breathing", MobEffect::WATER_BREATHING, 3600);
const HEALING: (&str, MobEffect, i32) = ("healing", MobEffect::INSTANT_HEALTH, 1);
const HASTE: (&str, MobEffect, i32) = ("swiftness", MobEffect::SPEED, 3600);

/// What a tick has to be shown or done by the game, in order.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum News {
    /// A potion is in its hand, with the pitch of the sound of drinking, if it makes one.
    Raises(Option<f32>),
    Swallowed,
    /// The purple sparks over its hat.
    Sparkles,
    /// A potion for this player.
    Throws(i32),
}

#[derive(Debug, Clone)]
pub(crate) struct Witch {
    /// The potion being drunk and the ticks it still takes.
    drinking: Option<(MobEffect, i32, i32)>,
    seen_for: i32,
    /// Ticks before the next throw, -1 before the first.
    wait: i32,
    /// Its age at the last harm, if that was fire's.
    pub(crate) scorched: Option<u32>,
    /// The harm about to be done is of its own potion.
    pub(crate) own_hit: bool,
    pub(crate) news: Vec<News>,
}

impl Default for Witch {
    fn default() -> Self {
        Self {
            drinking: None,
            seen_for: 0,
            wait: -1,
            scorched: None,
            own_hit: false,
            news: Vec::new(),
        }
    }
}

/// The components of the stack of the potion named `potion`.
pub(crate) fn potion_components(potion: &str) -> Compound {
    let mut contents = Compound::new();
    let name = format!("minecraft:{potion}");
    contents.insert("potion", Tag::String(name.as_str().into()));
    let mut components = Compound::new();
    components.insert("minecraft:potion_contents", Tag::Compound(contents));
    components
}

impl Mob {
    /// Whether it has a potion to its lips.
    pub(crate) fn drinks(&self) -> bool {
        self.witch.drinking.is_some()
    }

    /// The share of the damage of a hit which is left (`getDamageAfterMagicAbsorb`): nothing
    /// of its own potion, and little of `magic`.
    pub(crate) fn magic_share(&mut self, magic: bool) -> f32 {
        let own = std::mem::take(&mut self.witch.own_hit);
        match self.species.kind {
            EntityType::WITCH if own => 0.0,
            EntityType::WITCH if magic => 0.15,
            _ => 1.0,
        }
    }

    /// `Witch.aiStep`, before the goals.
    pub(super) fn sip<V: BlockView>(&mut self, world: &V, players: &[Follower]) {
        if let Some((effect, lasts, left)) = self.witch.drinking {
            self.witch.drinking = Some((effect, lasts, left - 1));
            if left <= 0 {
                self.witch.drinking = None;
                self.hold(None);
                self.add_effect(effect, Instance::new(lasts, 0));
                self.witch.news.push(News::Swallowed);
            }
        } else if let Some((name, effect, lasts)) = self.thirst(world, players) {
            self.hold(Some(name));
            self.witch.drinking = Some((effect, lasts, SWALLOW));
            let pitch = (!self.silent()).then(|| 0.8 + self.ai.random.next_float() * 0.4);
            self.witch.news.push(News::Raises(pitch));
        }
        if self.ai.random.next_float() < 7.5e-4 {
            self.witch.news.push(News::Sparkles);
        }
    }

    /// The potion it wants now: a draw for each in turn, until one is taken.
    fn thirst<V: BlockView>(
        &mut self,
        world: &V,
        players: &[Follower],
    ) -> Option<(&'static str, MobEffect, i32)> {
        let lacks = |mob: &Self, effect| mob.effects.get(effect).is_none();
        if self.ai.random.next_float() < 0.15
            && self.eyes_in_water(world)
            && lacks(self, MobEffect::WATER_BREATHING)
        {
            return Some(GILLS);
        }
        let recently = |at: u32| self.ticks.wrapping_sub(at) <= MEMORY;
        let burnt = self.fire > 0 || self.witch.scorched.is_some_and(recently);
        if self.ai.random.next_float() < 0.15 && burnt && lacks(self, MobEffect::FIRE_RESISTANCE) {
            return Some(FIRE_PROOF);
        }
        if self.ai.random.next_float() < 0.05 && self.health < self.max_health() {
            return Some(HEALING);
        }
        let target = self.hunt.target;
        let far = players.iter().any(|player| {
            Some(player.id) == target && squared(self.position, player.position) > 121.0
        });
        (self.ai.random.next_float() < 0.5 && far && lacks(self, MobEffect::SPEED)).then_some(HASTE)
    }

    /// Puts the potion named `potion` in its main hand, or empties it.
    fn hold(&mut self, potion: Option<&str>) {
        let mut equipment = match self.tag("equipment") {
            Some(Tag::Compound(equipment)) => equipment.clone(),
            _ => Compound::new(),
        };
        if let Some(potion) = potion {
            let components = potion_components(potion);
            let mut stack = Compound::new();
            stack.insert("id", Tag::String("minecraft:potion".into()));
            stack.insert("count", Tag::Int(1));
            stack.insert("components", Tag::Compound(components));
            equipment.insert("mainhand", Tag::Compound(stack));
        } else {
            // A compound has no way to drop a key: all but the hand again.
            let mut rest = Compound::new();
            for (name, tag) in equipment.iter() {
                if name.to_string_lossy() != "mainhand" {
                    rest.insert(name.clone(), tag.clone());
                }
            }
            equipment = rest;
        }
        self.set_tag("equipment", Tag::Compound(equipment));
    }

    pub(super) fn lower_potion(&mut self) {
        (self.witch.seen_for, self.witch.wait) = (0, -1);
    }

    /// `RangedAttackGoal.tick`.
    pub(super) fn throw_at_target<V: BlockView>(
        &mut self,
        seen: &Seen<V>,
        collider: &mut Collider,
        modifier: f64,
    ) {
        let Some(player) = self.target_of(seen) else {
            return;
        };
        let far = squared(self.position, player.position);
        let sees = self.sees(&player, seen);
        self.witch.seen_for = if sees { self.witch.seen_for + 1 } else { 0 };
        if far <= RANGE && self.witch.seen_for >= SETTLE {
            self.walk.stop();
        } else {
            self.walk_to(seen, collider, player.position, modifier);
        }
        let [x, y, z] = player.position;
        self.control.look_at_by([x, y + player.eye_height, z], 30.0);
        self.witch.wait -= 1;
        if self.witch.wait == 0 {
            if !sees {
                return;
            }
            self.witch.news.push(News::Throws(player.id));
            self.witch.wait = INTERVAL;
        } else if self.witch.wait < 0 {
            self.witch.wait = INTERVAL;
        }
    }
}
