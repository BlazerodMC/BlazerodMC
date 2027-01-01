//! The jab of a piercing weapon (`PiercingWeapon.attack`, `Player.stabAttack`): everyone along
//! the look is hit at once. Also the swing an item gives its holder (`attack_animation`).

use blazerod_data::{DataComponentType, EntityType, SoundEvent, StatType};
use blazerod_nbt::Tag;
use blazerod_protocol::play::entity::{Hand, SwingKind};
use blazerod_world::save::GameType;
use blazerod_worldgen::mth::{cos, sin};

use super::enchanted::{DAMAGE, KNOCKBACK, enchanted};
use super::{HURT_KNOCKBACK, PLAYERS_SOURCE, has, source_of, weapon_damage};
use crate::collision::Bounds;
use crate::game::movement::View;
use crate::game::visibility::SWING_DURATION;
use crate::game::{Game, Playing};
use crate::inventory::Stack;
use crate::player::{codec_int, index_of};
use crate::raycast::{clip_box, clip_colliders};

/// One hit of a spear, jabbed or run into someone.
pub(super) struct Blow {
    pub(super) offhand: bool,
    pub(super) base: f32,
    /// Whether the hand is in use: a charge.
    pub(super) charged: bool,
    pub(super) hurts: bool,
    pub(super) knocks: bool,
}

/// What `piercing_weapon` says of a jab.
struct Piercing {
    knockback: bool,
    sound: Option<SoundEvent>,
    hit_sound: Option<SoundEvent>,
}

fn piercing(stack: &Stack) -> Option<Piercing> {
    let event = |name: &str| SoundEvent::from_name(name);
    match stack.patch("piercing_weapon") {
        None => {
            let own = stack.kind.item.defaults().piercing_weapon?;
            Some(Piercing {
                knockback: own.deals_knockback,
                sound: own.sound.and_then(event),
                hit_sound: own.hit_sound.and_then(event),
            })
        }
        Some(Some(Tag::Compound(written))) => {
            let knockback = written.get("deals_knockback").and_then(codec_int);
            let sound = |field| match written.get(field) {
                Some(Tag::String(name)) => event(&name.to_string_lossy()),
                _ => None,
            };
            Some(Piercing {
                knockback: knockback.is_none_or(|written| written != 0),
                sound: sound("sound"),
                hit_sound: sound("hit_sound"),
            })
        }
        Some(_) => None,
    }
}

/// `getAttackAnimation`: the kind and the duration of the swing of an attack with `stack`.
fn animation(stack: Option<&Stack>) -> (SwingKind, u32) {
    let plain = (SwingKind::Whack, SWING_DURATION);
    let Some(stack) = stack else {
        return plain;
    };
    let named = |name: &str| match name {
        "none" => SwingKind::None,
        "stab" => SwingKind::Stab,
        _ => SwingKind::Whack,
    };
    match stack.patch("attack_animation") {
        None => stack
            .kind
            .item
            .defaults()
            .attack_animation
            .map_or(plain, |(kind, duration)| (named(kind), duration)),
        Some(Some(Tag::Compound(written))) => {
            let kind = match written.get("type") {
                Some(Tag::String(name)) => named(&name.to_string_lossy()),
                _ => SwingKind::Whack,
            };
            let duration = written.get("duration").and_then(codec_int);
            let duration = duration.and_then(|ticks| u32::try_from(ticks).ok());
            (kind, duration.unwrap_or(SWING_DURATION))
        }
        Some(_) => plain,
    }
}

/// Where the line from `from` to `to` is at `t`.
fn along(from: [f64; 3], to: [f64; 3], t: f64) -> [f64; 3] {
    [0, 1, 2].map(|a| from[a] + (to[a] - from[a]) * t)
}

fn squared(from: [f64; 3], to: [f64; 3]) -> f64 {
    (0..3).map(|a| (to[a] - from[a]).powi(2)).sum()
}

impl Playing {
    /// The swing of the arm which attacks.
    pub(crate) fn swing_weapon(&mut self) {
        let (kind, duration) = animation(self.held_stack().as_ref());
        if self.body.swing_as(Hand::Main, kind, duration) {
            self.hold_swing();
        }
    }
}

impl Game {
    /// The `STAB` action: a jab with what the main hand holds, at whoever is there.
    pub(crate) fn stab_packet(&mut self, id: i32) {
        if self.expelled.iter().any(|&(who, _)| who == id) {
            return;
        }
        let Some(playing) = self.players.get_mut(&id) else {
            return;
        };
        playing.watch.heard = true;
        if playing.predictions.broken || !playing.client_loaded() {
            return;
        }
        playing.acted();
        let weapon = playing.held_stack();
        let Some(weapon) = weapon
            .filter(|stack| has(stack, "piercing_weapon", DataComponentType::PIERCING_WEAPON))
        else {
            return;
        };
        if playing.player.game_mode == GameType::Spectator || !playing.charged_for(Some(&weapon)) {
            return;
        }
        let Some(jab) = piercing(&weapon) else {
            return;
        };
        // Read once for the whole jab, as vanilla does.
        let base = playing
            .player
            .value(const { index_of("minecraft:attack_damage") }) as f32;
        let mut hit = false;
        let blow = Blow {
            offhand: false,
            base,
            // A jab while the same hand is raised has its full weight too.
            charged: playing.uses_main_hand(),
            hurts: true,
            knocks: jab.knockback,
        };
        for target in self.in_line(id, &weapon) {
            hit |= self.stab(id, target, &blow);
        }
        let Some(playing) = self.players.get_mut(&id) else {
            return;
        };
        playing.charge.reset();
        let at = playing.player.position;
        // The hit is heard by all, the jab by all but the player, whose client played it.
        for (sound, except) in [(jab.hit_sound.filter(|_| hit), None), (jab.sound, Some(id))] {
            if let Some(sound) = sound {
                let event = i32::from(sound.id());
                self.play_sound(except, at, event, PLAYERS_SOURCE, 1.0, 1.0);
            }
        }
        if let Some(playing) = self.players.get_mut(&id) {
            playing.swing_weapon();
        }
        self.swing_accepted(id);
    }

    /// Those the jab of `id` goes through (`ProjectileUtil.getHitEntitiesAlong`).
    pub(super) fn in_line(&self, id: i32, weapon: &Stack) -> Vec<i32> {
        let Some(playing) = self.players.get(&id) else {
            return Vec::new();
        };
        let [min, max, margin] = playing.range_of(Some(weapon)).map(f64::from);
        let turn = std::f32::consts::PI / 180.0;
        let (pitch, yaw) = (playing.player.pitch * turn, -playing.player.yaw * turn);
        let flat = cos(pitch);
        let look = [sin(yaw) * flat, -sin(pitch), cos(yaw) * flat].map(f64::from);
        // What the player runs forward lengthens the reach.
        let run: f64 = (0..3).map(|a| playing.known_movement[a] * look[a]).sum();
        let eyes = playing.eyes();
        let at = |distance: f64| [0, 1, 2].map(|a| eyes[a] + look[a] * distance);
        let (from, mut to) = (at(min), at(max + run.max(0.0)));
        let view = View::new(&self.chunks);
        if let Some(wall) = clip_colliders(&view, eyes, to) {
            to = along(eyes, to, wall);
            if squared(eyes, to) < squared(eyes, from) {
                return Vec::new();
            }
        }
        // `AABB.contains` and `AABB.clip`: a line enters a box, or nothing is met.
        let holds = |min: [f64; 3], max: [f64; 3], at: [f64; 3]| {
            (0..3).all(|a| min[a] <= at[a] && at[a] < max[a])
        };
        let enters = |min, max, start, end| {
            let met = (!holds(min, max, start)).then(|| clip_box(min, max, start, end));
            met.flatten()
        };
        // Whether the line, or its margin in plain view, meets the box.
        let meets = |bounds: Bounds| {
            let inside = holds(bounds.min, bounds.max, from);
            if inside || enters(bounds.min, bounds.max, from, to).is_some() {
                return true;
            }
            let wide = [
                bounds.min.map(|c| c - margin),
                bounds.max.map(|c| c + margin),
            ];
            let Some(near) = enters(wide[0], wide[1], from, to).filter(|_| margin > 0.0) else {
                return false;
            };
            let near = along(from, to, near);
            let mut middle = [0, 1, 2].map(|a| (bounds.min[a] + bounds.max[a]) / 2.0);
            if let Some(wall) = clip_colliders(&view, near, middle) {
                middle = along(near, middle, wall);
            }
            enters(bounds.min, bounds.max, near, middle).is_some()
        };
        let pvp = self.game_rules.values.pvp;
        let creatures = self.mobs().iter().filter(|mob| {
            // `isInvulnerableToPiercingWeapon`.
            let spared = mob.tag("Invulnerable").and_then(Tag::as_int) == Some(1);
            !mob.dead() && !spared && meets(mob.body.bounds())
        });
        let players = self
            .players
            .iter()
            .filter(|&(&other, them)| {
                other != id
                    && pvp
                    && !them.death.buried
                    && them.player.health > 0.0
                    && them.player.game_mode != GameType::Spectator
                    // `isInvulnerableToPiercingWeapon`.
                    && !them.player.invulnerable
                    && meets(them.hit_box())
            })
            .map(|(&other, _)| other);
        players.chain(creatures.map(|mob| mob.id)).collect()
    }

    /// `stabAttack` on `target`, with what the hand holds by then: a spear which broke on
    /// someone nearer hits the next as a bare hand. Whether it did anything to them.
    pub(super) fn stab(&mut self, id: i32, target: i32, blow: &Blow) -> bool {
        let weapon = self
            .players
            .get_mut(&id)
            .and_then(|them| them.held(blow.offhand));
        let Some(kind) = source_of(weapon.as_ref()) else {
            return false;
        };
        let Some(playing) = self.players.get(&id) else {
            return false;
        };
        let mob = self.mobs().get(target).is_some();
        let (before, health) = match self.players.get(&target) {
            Some(them) => (them.body.velocity, them.player.health),
            None => match self.mobs().get(target) {
                Some(mob) => ([0.0; 3], mob.health),
                None => return false,
            },
        };
        let player = &playing.player;
        // The hand in use is not weighed by the charge of the attack.
        let scale = playing.charge_scale(0.5);
        let weight = if blow.charged {
            1.0
        } else {
            0.2 + scale * scale * 0.8
        };
        let struck = self.kind_of(target);
        let by = EntityType::PLAYER;
        let added = enchanted(weapon.as_ref(), DAMAGE, struck, by, blow.base) - blow.base;
        let magic = added * if blow.charged { 1.0 } else { scale };
        let damage = blow.base * weight + magic;
        let own = player.value(const { index_of("minecraft:attack_knockback") }) as f32;
        let own = enchanted(weapon.as_ref(), KNOCKBACK, struck, by, own);
        let slot = playing.hand_slot(blow.offhand);
        let yaw = player.yaw * (std::f32::consts::PI / 180.0);
        let hurt = blow.hurts
            && if mob {
                self.hurt_mob(target, kind, damage, Some(id))
            } else {
                self.damaged(target, kind, damage, Some(id))
            };
        if blow.knocks {
            let toward = [f64::from(sin(yaw)), f64::from(-cos(yaw))];
            self.extra_knockback(id, target, HURT_KNOCKBACK as f32, toward, before);
            self.extra_knockback(id, target, own / 2.0, toward, before);
        }
        if !hurt && !blow.knocks {
            return false;
        }
        if let Some((held, amount)) = weapon.as_ref().zip(weapon.as_ref().and_then(weapon_damage)) {
            if let Some(playing) = self.players.get_mut(&id) {
                playing.count_entry(StatType::USED, held.kind.item.id(), 1);
            }
            self.damage_item(id, slot, amount);
        }
        if magic > 0.0 {
            self.animate(id, target, super::MAGIC_CRITICAL_HIT);
        }
        if hurt {
            self.after_blow(target, weapon.as_ref());
        }
        self.damage_dealt(id, target, health);
        if let Some(playing) = self.players.get_mut(&id)
            && !playing.player.abilities.invulnerable
        {
            playing.player.exhaust(0.1);
        }
        true
    }
}
