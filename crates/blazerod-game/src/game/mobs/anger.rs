//! The anger of the neutral creatures (`NeutralMob.updatePersistentAnger`,
//! `ZombifiedPiglin.customServerAiStep`): who it is at, how long it lasts, the cry and the call
//! to the others.

use blazerod_data::SoundEvent;
use blazerod_world::save::GameType;
use blazerod_worldgen::random::RandomSource;

use super::super::Game;
use crate::game::Difficulty;
use crate::mob::Mob;
use crate::raycast::clip_colliders;

/// The ticks it stays angry once it has no target, both ends drawn (20 to 39 seconds).
const LASTS: (i32, i32) = (400, 780);
/// The most ticks before its first cry.
const CRY: i32 = 20;
/// The ticks between two calls to the others (4 to 6 seconds).
const CALLS: (i32, i32) = (80, 120);

impl Game {
    pub(in crate::game) fn temper_mobs(&mut self) {
        let cross: Vec<i32> = self
            .mobs()
            .iter()
            .filter(|mob| mob.neutral() && (mob.hunt.target.is_some() || mob.anger.end > 0))
            .map(|mob| mob.id)
            .collect();
        for id in cross {
            self.temper(id);
        }
    }

    /// `tellNeutralMobsThatIDied`: those within 32 blocks, 10 up and down, of the player who
    /// dies stop being angry at them.
    pub(in crate::game) fn forgive(&mut self, player: i32) {
        let Some(playing) = self.players.get(&player) else {
            return;
        };
        let (died, uuid) = (playing.player.position, playing.uuid);
        let sore: Vec<i32> = self
            .mobs()
            .iter()
            .filter(|mob| mob.anger.at == Some(uuid) && near(died, mob))
            .map(|mob| mob.id)
            .collect();
        for id in sore {
            if let Some(mob) = self.entities.store.get_mut::<Mob>(id) {
                calm(mob);
            }
        }
    }

    fn temper(&mut self, id: i32) {
        let now = self.time;
        let peaceful = self.rules.difficulty == Difficulty::Peaceful;
        let Some(mob) = self.entities.store.get_mut::<Mob>(id) else {
            return;
        };
        if mob.dead() {
            return;
        }
        let target = mob.hunt.target;
        // An enderman's endermite is no matter of anger.
        if mob.is_enderman() && target.is_some_and(|id| !self.players.contains_key(&id)) {
            return;
        }
        let hunted = target.and_then(|by| Some((by, self.players.get(&by)?.uuid)));
        if let Some((by, uuid)) = hunted {
            // Restarted for as long as it has a target.
            (mob.anger.at, mob.anger.id) = (Some(uuid), Some(by));
            let random = &mut mob.ai.random;
            let lasts = LASTS.0 + random.next_int_bounded(LASTS.1 - LASTS.0 + 1);
            mob.anger.end = now + i64::from(lasts);
            if !mob.anger.targeted {
                mob.anger.cry_in = random.next_int_bounded(CRY + 1) as u8;
                mob.anger.call_in = between(random.next_int_bounded(CALLS.1 - CALLS.0 + 1));
            }
        } else if let Some(at) = mob.anger.at {
            let here = self.players.iter().find(|(_, one)| one.uuid == at);
            mob.anger.id = here.map(|(&by, _)| by);
        }
        mob.anger.targeted = hunted.is_some();
        // Those who cannot be hurt are left alone.
        let them = mob.anger.id.and_then(|by| self.players.get(&by));
        let spared = them.is_some_and(|one| {
            let mode = one.player.game_mode;
            matches!(mode, GameType::Creative | GameType::Spectator)
        });
        mob.anger.angry = mob.anger.end > now;
        if spared || peaceful || (!mob.anger.angry && hunted.is_none()) {
            calm(mob);
            return;
        }
        // The cry and the call for help are a zombified piglin's alone.
        if mob.is_enderman() {
            return;
        }
        if mob.anger.cry_in > 0 {
            mob.anger.cry_in -= 1;
            if mob.anger.cry_in == 0 {
                let pitch = mob.voice_pitch() * 1.8;
                let (at, loud) = (mob.position, mob.volume() * 2.0);
                let source = mob.species.category.sound_source();
                let sound = i32::from(SoundEvent::ENTITY_ZOMBIFIED_PIGLIN_ANGRY.id());
                self.creature_sound(id, at, sound, source, (loud, pitch));
            }
        }
        if let Some((by, _)) = hunted {
            self.call_now_and_then(id, by);
        }
    }

    /// `maybeAlertOthers`: every few seconds, while it sees its target.
    fn call_now_and_then(&mut self, id: i32, by: i32) {
        let Some(mob) = self.entities.store.get_mut::<Mob>(id) else {
            return;
        };
        if mob.anger.call_in > 0 {
            mob.anger.call_in -= 1;
            return;
        }
        mob.anger.call_in = between(mob.ai.random.next_int_bounded(CALLS.1 - CALLS.0 + 1));
        let Some(them) = self.players.get(&by) else {
            return;
        };
        let [x, y, z] = mob.position;
        let eyes = [x, y + mob.eye_height(), z];
        let [x, y, z] = them.player.position;
        let theirs = [x, y + f64::from(them.size().eye), z];
        if clip_colliders(&self.chunks, eyes, theirs).is_none() {
            self.call_for_help(id, by);
        }
    }
}

/// `stopBeingAngry`.
fn calm(mob: &mut Mob) {
    mob.anger = crate::mob::Anger::default();
    mob.anger.end = -1;
    mob.forget_target();
}

/// Whether the box of `mob` reaches that about the cell of `died`.
fn near(died: [f64; 3], mob: &Mob) -> bool {
    let bounds = mob.body.bounds();
    let reach = [32.0, 10.0, 32.0];
    (0..3).all(|a| {
        let cell = died[a].floor();
        bounds.min[a] < cell + 1.0 + reach[a] && bounds.max[a] > cell - reach[a]
    })
}

fn between(drawn: i32) -> u8 {
    u8::try_from(CALLS.0 + drawn).unwrap_or(u8::MAX)
}

#[cfg(test)]
mod tests;
