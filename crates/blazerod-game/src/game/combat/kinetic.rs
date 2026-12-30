//! The charge of a spear held up (`KineticWeapon`): each tick, those along the look are hit
//! according to how fast the holder runs at them.

use blazerod_data::{KineticWeapon, SoundEvent, SpeedCondition};
use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::clientbound::EntityEvent;
use blazerod_worldgen::mth::{cos, sin};

use super::stab::Blow;
use crate::game::Game;
use crate::inventory::Stack;
use crate::player::{codec_int, identifier, index_of, number};

/// The entity event at which each client plays the sound of a charge which hits.
const CHARGE_HIT: i8 = 2;

/// What `kinetic_weapon` says, from the item or from the stack.
#[derive(Debug, Clone, Copy)]
pub(in crate::game) struct Kinetic {
    contact_cooldown: i32,
    delay: i32,
    knockback: Option<SpeedCondition>,
    damage: Option<SpeedCondition>,
    multiplier: f32,
    pub(in crate::game) sound: Option<SoundEvent>,
}

/// A number of ticks of `written`, `default` without; `None` for what vanilla's codec refuses.
fn ticks(written: &Compound, name: &str, default: Option<i32>) -> Option<i32> {
    let value = match written.get(name) {
        Some(value) => codec_int(value)?,
        None => default?,
    };
    (value >= 0).then_some(value)
}

/// A finite number of `written`, `default` without.
fn finite(written: &Compound, name: &str, default: f32) -> Option<f32> {
    let value = match written.get(name) {
        Some(value) => number(value)? as f32,
        None => default,
    };
    value.is_finite().then_some(value)
}

/// The condition named `name`: `Some(None)` if the component has none.
fn condition(written: &Compound, name: &str) -> Option<Option<SpeedCondition>> {
    match written.get(name) {
        None => Some(None),
        Some(Tag::Compound(one)) => Some(Some(SpeedCondition {
            max_duration_ticks: ticks(one, "max_duration_ticks", None)?,
            min_speed: finite(one, "min_speed", 0.0)?,
            min_relative_speed: finite(one, "min_relative_speed", 0.0)?,
        })),
        Some(_) => None,
    }
}

impl Kinetic {
    /// The charge of `stack`. A component of a player file which vanilla's codec would refuse
    /// leaves that of the item.
    pub(in crate::game) fn of(stack: &Stack) -> Option<Self> {
        let own = || stack.kind.item.defaults().kinetic_weapon.map(Self::from);
        match stack.patch("kinetic_weapon") {
            None => own(),
            Some(Some(Tag::Compound(written))) => Self::read(written).or_else(own),
            Some(Some(_)) => own(),
            Some(None) => None,
        }
    }

    fn read(written: &Compound) -> Option<Self> {
        let sound = |name| {
            let id = written.get(name).and_then(identifier)?;
            SoundEvent::from_name(id.as_str())
        };
        Some(Self {
            contact_cooldown: ticks(written, "contact_cooldown_ticks", Some(10))?,
            delay: ticks(written, "delay_ticks", Some(0))?,
            knockback: condition(written, "knockback_conditions")?,
            damage: condition(written, "damage_conditions")?,
            multiplier: finite(written, "damage_multiplier", 1.0)?,
            sound: sound("sound"),
        })
    }
}

impl From<KineticWeapon> for Kinetic {
    fn from(own: KineticWeapon) -> Self {
        Self {
            contact_cooldown: own.contact_cooldown_ticks,
            delay: own.delay_ticks,
            knockback: own.knockback,
            damage: own.damage,
            multiplier: own.damage_multiplier,
            sound: own.sound.and_then(SoundEvent::from_name),
        }
    }
}

/// `Condition.test` of a player.
fn met(condition: Option<SpeedCondition>, used: i32, speed: f64, relative: f64) -> bool {
    condition.is_some_and(|one| {
        used <= one.max_duration_ticks
            && speed >= f64::from(one.min_speed)
            && relative >= f64::from(one.min_relative_speed)
    })
}

impl Game {
    /// How far a player or a creature goes in a tick (`getKnownSpeed`). That of a creature is its
    /// velocity, without the pull it keeps on the ground.
    fn motion_of(&self, id: i32) -> Option<[f64; 3]> {
        if let Some(them) = self.players.get(&id) {
            return Some(them.known_movement);
        }
        let mob = self.mobs().get(id)?;
        let [x, y, z] = mob.body.velocity;
        Some([x, if mob.on_ground { 0.0 } else { y }, z])
    }

    /// `damageEntities`, after `used` ticks of the charge of `id`.
    pub(in crate::game) fn charge_tick(
        &mut self,
        id: i32,
        offhand: bool,
        charge: &Kinetic,
        used: i32,
    ) {
        let used = used - charge.delay;
        if used < 0 {
            return;
        }
        let Some(playing) = self.players.get_mut(&id) else {
            return;
        };
        let Some(weapon) = playing.held(offhand) else {
            return;
        };
        let turn = std::f32::consts::PI / 180.0;
        let (pitch, yaw) = (playing.player.pitch * turn, -playing.player.yaw * turn);
        let flat = cos(pitch);
        let look = [sin(yaw) * flat, -sin(pitch), cos(yaw) * flat].map(f64::from);
        // Blocks a second along the look of the attacker (`getMotion`).
        let along = |moved: [f64; 3]| (0..3).map(|a| moved[a] * 20.0 * look[a]).sum::<f64>();
        let speed = along(playing.known_movement);
        let targets = self.in_line(id, &weapon);
        if targets.is_empty() {
            return;
        }
        // The attribute without what modifies it, read once someone is there.
        let Some(playing) = self.players.get(&id) else {
            return;
        };
        let base = playing
            .player
            .synced_attribute(const { index_of("minecraft:attack_damage") })
            .0 as f32;
        let mut hit = false;
        for target in targets {
            let Some(motion) = self.motion_of(target) else {
                continue;
            };
            let relative = (speed - along(motion)).max(0.0);
            let Some(playing) = self.players.get_mut(&id) else {
                return;
            };
            let recent = playing.stabbed.get(&target);
            if recent.is_some_and(|&at| used - at < charge.contact_cooldown) {
                continue;
            }
            playing.stabbed.insert(target, used);
            let blow = Blow {
                offhand,
                base: base + (relative * f64::from(charge.multiplier)).floor() as f32,
                charged: true,
                hurts: met(charge.damage, used, speed, relative),
                knocks: met(charge.knockback, used, speed, relative),
            };
            if blow.hurts || blow.knocks {
                hit |= self.stab(id, target, &blow);
            }
        }
        if hit {
            let packet = Clientbound::EntityEvent(EntityEvent {
                entity_id: id,
                event: CHARGE_HIT,
            });
            self.show_to_viewers_and_self(id, packet);
        }
    }
}
