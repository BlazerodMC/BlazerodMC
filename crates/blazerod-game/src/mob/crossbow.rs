//! `CrossbowAttack`: drawing the crossbow, waiting, shooting, and the way a creature which holds
//! one keeps its distance. A tick only notes what is to come of it, [`crate::game`] loads and
//! shoots.

use blazerod_data::Item;
use blazerod_nbt::Tag;
use blazerod_worldgen::random::RandomSource;

use super::Mob;
use super::brain::Aim;
use super::goals::{Seen, squared};
use crate::collision::BlockView;
use crate::inventory::{Slot, Stack, read_slot};

/// `getDefaultProjectileRange`, and how much nearer one walks than it can shoot from.
const RANGE: f64 = 8.0;
const NEARER: f64 = 1.0;
/// Nearer than this it steps back, at this strafing speed.
const TOO_CLOSE: f64 = 5.0;
const STEPS_BACK: f32 = -0.75;
/// The brain speed of the way to the target.
const SPEED: f64 = 1.0;
/// The ticks after which vanilla's behaviour ends, to start anew.
const LASTS: u32 = 1200;

/// Where the attack is (`CrossbowState`): it stays when the attack is left.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
enum State {
    #[default]
    Uncharged,
    Charging,
    /// Loaded, with these ticks to wait.
    Charged(i32),
    Ready,
}

/// What the game is to do with the crossbow.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum News {
    /// A tick of the draw, after this many others: its sounds, and what goes in at its end.
    Draws(i32),
    /// At the player.
    Shoot(i32),
}

/// What one with a crossbow remembers between two ticks.
#[derive(Debug, Clone, Default)]
pub(crate) struct Crossbow {
    state: State,
    /// The ticks the crossbow has been drawn, if it is being drawn.
    pub(crate) drawing: Option<i32>,
    /// The ticks the attack has gone on for, if it does.
    running: Option<u32>,
    pub(crate) news: Vec<News>,
}

impl Mob {
    /// Whether the main hand holds a crossbow: no more is read of it than its name.
    pub(super) fn holds_crossbow(&self) -> bool {
        let Some(Tag::Compound(worn)) = self.tag("equipment") else {
            return false;
        };
        let Some(Tag::Compound(held)) = worn.get("mainhand") else {
            return false;
        };
        matches!(held.get("id"), Some(Tag::String(id)) if id.to_string_lossy() == "minecraft:crossbow")
    }

    /// What the main hand holds, if it is a crossbow.
    pub(crate) fn crossbow_held(&self) -> Option<Stack> {
        let Some(Tag::Compound(worn)) = self.tag("equipment") else {
            return None;
        };
        match read_slot(worn.get("mainhand")?) {
            Slot::Stack(stack) if stack.kind.item == Item::CROSSBOW => Some(stack),
            _ => None,
        }
    }

    /// What it fights with, if `armed` with a crossbow.
    pub(super) fn crossbow_held_when(&self, armed: bool) -> Option<Stack> {
        armed.then(|| self.crossbow_held()).flatten()
    }

    /// The attack is over: the draw stops. What is loaded stays loaded, and the next attack
    /// goes on where this one was (`CrossbowAttack.stop`).
    pub(super) fn lower_crossbow(&mut self) {
        self.crossbow.running = None;
        self.crossbow.drawing = None;
    }

    /// One tick of the fight with a crossbow against `self.hunt.target`: `BackUpIfTooClose`,
    /// `SetWalkTargetFromAttackTargetIfTargetOutOfReach`, then `CrossbowAttack`.
    pub(super) fn fight_with_crossbow<V: BlockView>(&mut self, seen: &Seen<V>, crossbow: &Stack) {
        // `LivingEntity.updatingUsingItem`, before the brain.
        if let Some(held) = self.crossbow.drawing {
            self.crossbow.news.push(News::Draws(held));
            self.crossbow.drawing = Some(held + 1);
        }
        let Some(player) = self.target_of(seen) else {
            return self.lower_crossbow();
        };
        let [x, y, z] = player.position;
        let eyes = [x, y + player.eye_height, z];
        let far = squared(self.position, player.position);
        let sees = self.sees(&player, seen);
        if sees && far < TOO_CLOSE * TOO_CLOSE && !self.brain.walk_target.is_set() {
            self.control.look_at_by(eyes, 30.0);
            self.walk.strafe = Some([STEPS_BACK, 0.0]);
            self.face(&player);
        }
        let near = |range: f64| sees && far < range * range;
        if near(RANGE - NEARER) {
            self.brain.walk_target.erase();
        } else {
            self.brain.look_target.set(Aim::Body(player.id));
            self.walk_at(Aim::Body(player.id), SPEED, 0);
        }
        let ran = self.crossbow.running.unwrap_or(0);
        if !near(RANGE) || ran > LASTS {
            return self.lower_crossbow();
        }
        self.crossbow.running = Some(ran + 1);
        self.brain.look_target.set(Aim::Body(player.id));
        match self.crossbow.state {
            State::Uncharged => {
                self.crossbow.drawing = Some(0);
                self.crossbow.state = State::Charging;
            }
            State::Charging => match self.crossbow.drawing {
                None => self.crossbow.state = State::Uncharged,
                Some(held) if held >= crate::game::crossbow::charge_time(crossbow) => {
                    // `releaseUsingItem`, which ticks the crossbow once more: it loads.
                    self.crossbow.news.push(News::Draws(held));
                    self.crossbow.drawing = None;
                    let delay = 20 + self.ai.random.next_int_bounded(20);
                    self.crossbow.state = State::Charged(delay);
                }
                Some(_) => {}
            },
            State::Charged(delay) => {
                self.crossbow.state = match delay - 1 {
                    0 => State::Ready,
                    left => State::Charged(left),
                };
            }
            State::Ready => {
                self.crossbow.news.push(News::Shoot(player.id));
                self.crossbow.state = State::Uncharged;
                // `onCrossbowAttackPerformed`.
                self.idle = 0;
            }
        }
    }
}
