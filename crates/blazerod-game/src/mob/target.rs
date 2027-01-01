//! Whom a monster wants, and the blows it lands: `HurtByTargetGoal`, `NearestAttackableTargetGoal`
//! for players, and the state of `MeleeAttackGoal`. A tick only notes a blow and a call for
//! help, [`crate::game`] does them.

use blazerod_data::EntityType;
use blazerod_worldgen::random::RandomSource;

use super::Mob;
use super::goals::{Goal, Seen};
use crate::body::{cell, state_at};
use crate::collision::BlockView;
use crate::experience_orb::Follower;
use crate::raycast::clip_colliders;

/// The unseen target is kept this many askings, one every other tick (`unseenMemoryTicks` 60
/// and 300).
const MEMORY: u16 = 30;
const HURT_MEMORY: u16 = 150;
/// A breeze's: 100 ticks (`wasEntityAttackableLastNTicks`), however it came to its target.
const BREEZE_MEMORY: u16 = 50;
/// How long the one who hurt it is remembered (`getLastHurtByMob`).
const GRUDGE: u32 = 100;
/// Invisible or not, nobody is missed this close.
const NEVER_UNSEEN: f64 = 2.0;
/// `DEFAULT_ATTACK_REACH`: how far around its box a creature strikes.
const REACH: f64 = 0.828_285_694_122_314_5;

/// What a creature remembers of whom it is after.
#[derive(Debug, Clone, Default)]
pub(crate) struct Hunt {
    pub(crate) target: Option<i32>,
    /// The target is kept by `HurtByTargetGoal`, which others do not take from it.
    pub(super) avenging: bool,
    /// The target was given by a call: no goal of its own holds it, so neither the distance
    /// nor the sight drops it.
    called: bool,
    unseen: u16,
    /// Who hurt it last, when, and the hit which was answered already.
    attacker: Option<(i32, u32)>,
    answered: Option<u32>,
    /// A call to the others of its kind, for the game to pass on.
    pub(crate) alarm: Option<i32>,
    /// A blow for the game to land on this player.
    pub(crate) blow: Option<i32>,
    /// `MeleeAttackGoal`: when it last asked to start, the ticks before the next way and the
    /// next blow, where the way goes, and the ticks it has been at it.
    pub(super) asked: Option<u32>,
    pub(super) recalc: i32,
    pub(super) cooldown: i32,
    /// The tick from which a zoglin or a hoglin may strike again.
    rested_at: u32,
    pub(crate) pathed: Option<[f64; 3]>,
    pub(super) raising: u32,
    /// Its arms are raised (`Mob.isAggressive`).
    pub(crate) aggressive: bool,
}

fn squared(a: [f64; 3], b: [f64; 3]) -> f64 {
    (0..3).map(|i| (a[i] - b[i]).powi(2)).sum()
}

#[cfg(test)]
impl Hunt {
    pub(crate) fn called(&self) -> bool {
        self.called
    }
}

impl Mob {
    /// Whether this species goes after players at all.
    pub(crate) fn hunts(&self) -> bool {
        let goals = self.species.goals.iter();
        self.is_breeze()
            || goals.into_iter().any(|(_, goal)| {
                matches!(
                    goal,
                    Goal::Attack(_)
                        | Goal::Bite(_)
                        | Goal::Bow(_)
                        | Goal::Throw(_)
                        | Goal::CubeAttack
                        | Goal::Blaze
                        | Goal::Fireball
                        | Goal::WitherShoot
                )
            })
    }

    /// `setLastHurtByMob`.
    pub(crate) fn hurt_by(&mut self, attacker: i32) {
        self.hunt.attacker = Some((attacker, self.ticks));
    }

    pub(super) fn sees<V: BlockView>(&self, player: &Follower, seen: &Seen<V>) -> bool {
        let [x, y, z] = self.position;
        let eyes = [x, y + self.eye_height(), z];
        let [x, y, z] = player.position;
        clip_colliders(seen.world, eyes, [x, y + player.eye_height, z]).is_none()
    }

    /// `Drowned.okTarget`: by day, only who is in water. The others are not so particular.
    pub(super) fn dares<V: BlockView>(&self, target: &Follower, seen: &Seen<V>) -> bool {
        // `isBrightOutside`: the sky is darkened by less than four.
        if self.species.kind != EntityType::DROWNED || self.darken >= 4 {
            return true;
        }
        let [x, y, z] = target.position;
        let feet = cell([x, y, z]);
        let body = cell([x, y + target.height / 2.0, z]);
        [feet, body]
            .into_iter()
            .any(|at| state_at(seen.world, at).fluid().name().ends_with("water"))
    }

    /// Who hurt it last.
    pub(crate) fn attacker(&self) -> Option<i32> {
        self.hunt.attacker.map(|(id, _)| id)
    }

    /// `FOLLOW_RANGE` of its attributes.
    pub(crate) fn follow_range(&self) -> f64 {
        self.value(
            "minecraft:follow_range",
            self.species.follow_range,
            [0.0, 2048.0],
        )
    }

    pub(super) fn target_of<V: BlockView>(&self, seen: &Seen<V>) -> Option<Follower> {
        let id = self.hunt.target?;
        let mut players = seen.players.iter().chain(seen.others).copied();
        players.find(|player| player.id == id && player.attackable)
    }

    /// `stopBeingAngry`: no target, and the hit which made it angry is answered.
    pub(crate) fn forget_target(&mut self) {
        self.forget();
        self.hunt.attacker = None;
    }

    pub(super) fn forget(&mut self) {
        self.hunt.target = None;
        self.hunt.avenging = false;
        self.hunt.called = false;
    }

    /// `alertOthers`: the target of a creature which was not looking for one.
    pub(crate) fn call(&mut self, attacker: i32) {
        self.hunt.target = Some(attacker);
        self.hunt.called = true;
    }

    /// It turns on the player, as on one its goals chose.
    pub(crate) fn turn_on(&mut self, target: Option<i32>) {
        if self.hunt.target != target {
            (self.hunt.target, self.hunt.called, self.hunt.unseen) = (target, false, 0);
        }
    }

    /// The target goals, asked every other tick.
    pub(super) fn choose_target<V: BlockView>(&mut self, seen: &Seen<V>) {
        if self.is_wither() {
            return self.choose_for_wither(seen);
        }
        // A hoglin which something repels wants nobody.
        if self.pacified > 0 {
            return;
        }
        // `TargetGoal.canContinueToUse`: gone, too far, or unseen for too long.
        if self.hunt.called {
            if self.target_of(seen).is_none() {
                self.forget();
            }
        } else if self.hunt.target.is_some() {
            let range = self.follow_range();
            // A breeze counts one out of its range as one it does not see.
            let near = |player: &Follower| squared(self.position, player.position) <= range * range;
            let breeze = self.is_breeze();
            // An enderman keeps it whatever the way and the walls.
            let endless = breeze || self.is_enderman();
            let kept = self
                .target_of(seen)
                .filter(|player| endless || near(player));
            match kept {
                None => self.forget(),
                // A villager is not lost for being out of sight (`mustSee` false).
                Some(player)
                    if self.species.is_zombie()
                        && seen.others.iter().any(|one| one.id == player.id) => {}
                // An enderman keeps a player whatever is between; an endermite it must see.
                Some(player)
                    if self.is_enderman() && !seen.others.iter().any(|one| one.id == player.id) => {
                }
                Some(player) if self.sees(&player, seen) && (!breeze || near(&player)) => {
                    self.hunt.unseen = 0;
                }
                // A slide is no time of the fight, in which the memory runs.
                Some(_) if self.sliding() => {}
                Some(_) => {
                    self.hunt.unseen += 1;
                    let memory = match (breeze, self.hunt.avenging) {
                        (true, _) => BREEZE_MEMORY,
                        (false, true) => HURT_MEMORY,
                        (false, false) => MEMORY,
                    };
                    if self.hunt.unseen > memory {
                        self.forget();
                    }
                }
            }
        }
        // The one who hurt it comes before the nearest, seen or not.
        let ticks = self.ticks;
        let attacker = self
            .hunt
            .attacker
            .filter(|&(_, at)| ticks.wrapping_sub(at) <= GRUDGE);
        if let Some((id, at)) = attacker
            && !self.hunt.avenging
            // A slime has no `HurtByTargetGoal`.
            && self.cube_size().is_none()
            // Nor a ghast.
            && !self.is_ghast()
            && self.hunt.answered != Some(at)
            && seen.players.iter().any(|p| p.id == id && p.attackable)
        {
            self.hunt.target = Some(id);
            self.hunt.avenging = true;
            self.hunt.called = false;
            self.hunt.answered = Some(at);
            self.hunt.unseen = 0;
            // Zombies and silverfish call the others (`setAlertOthers`).
            if self.species.is_zombie()
                || self.neutral() && !self.is_enderman()
                || self.is_blaze()
                || matches!(
                    self.species.kind,
                    EntityType::SILVERFISH | EntityType::ENDERMITE
                )
            {
                self.hunt.alarm = Some(id);
            }
        }
        // One who was called still looks, and what it sees takes over.
        // A player comes before the villager it is after.
        let target = self.hunt.target;
        let other = seen.others.iter().any(|one| Some(one.id) == target);
        if target.is_some() && !self.hunt.called && !other {
            return;
        }
        // A spider looks for nobody in the light (`SpiderTargetGoal`).
        let shy = |&(_, goal): &(u8, Goal)| matches!(goal, Goal::Bite(_));
        if self.species.goals.iter().any(shy) && self.in_light(seen) {
            return;
        }
        // Whom an enderman turns on by itself is told by the game, which knows who looks.
        // By themselves they only go for endermites.
        if self.is_enderman() {
            let free = self.hunt.target.is_none() && !seen.others.is_empty();
            if let Some(id) = free.then(|| self.pick(seen, seen.others)).flatten() {
                (self.hunt.target, self.hunt.called, self.hunt.unseen) = (Some(id), false, 0);
            }
            return;
        }
        let dared: Vec<Follower>;
        let players = if self.neutral() {
            // Only whom it is angry at, while it is.
            let sore = self.anger.id.filter(|_| self.anger.angry);
            let at = seen.players.iter().filter(|one| Some(one.id) == sore);
            dared = at.copied().collect();
            &dared[..]
        } else if self.species.kind == EntityType::DROWNED {
            // `okTarget`: nobody who is on land while it is light.
            let dared_ones = seen.players.iter().filter(|one| self.dares(one, seen));
            dared = dared_ones.copied().collect();
            &dared[..]
        } else {
            seen.players
        };
        let found = self.pick(seen, players).or_else(|| {
            // Villagers are asked for after players, with a chance of their own.
            let free = self.hunt.target.is_none() && !seen.others.is_empty();
            free.then(|| self.pick(seen, seen.others)).flatten()
        });
        if let Some(id) = found {
            self.hunt.target = Some(id);
            self.hunt.called = false;
            self.hunt.unseen = 0;
        }
    }

    /// `HurtByTargetGoal`, then `NearestAttackableTargetGoal` of any living thing at every
    /// asking (interval 0), seen or not.
    fn choose_for_wither<V: BlockView>(&mut self, seen: &Seen<V>) {
        let range = self.follow_range();
        let near = |one: &Follower| squared(self.position, one.position) <= range * range;
        if self.target_of(seen).filter(near).is_none() {
            self.forget();
        }
        let all = || {
            seen.players
                .iter()
                .chain(seen.others)
                .filter(|one| one.attackable)
        };
        let ticks = self.ticks;
        let recent = self
            .hunt
            .attacker
            .filter(|&(_, at)| ticks.wrapping_sub(at) <= GRUDGE);
        if let Some((id, at)) = recent
            && self.hunt.answered != Some(at)
            && all().any(|one| one.id == id)
        {
            self.hunt.target = Some(id);
            self.hunt.avenging = true;
            self.hunt.answered = Some(at);
        }
        if self.hunt.target.is_none() {
            let reach = |one: &&Follower| {
                let far = (range * one.visibility).max(NEVER_UNSEEN);
                squared(self.position, one.position) <= far * far
            };
            let nearest = all().filter(reach).min_by(|a, b| {
                squared(self.position, a.position).total_cmp(&squared(self.position, b.position))
            });
            self.hunt.target = nearest.map(|one| one.id);
        }
    }

    /// `NearestAttackableTargetGoal`: one chance in five (`reducedTickDelay(10)`), then the
    /// nearest of `among` which it sees within its range.
    fn pick<V: BlockView>(&mut self, seen: &Seen<V>, among: &[Follower]) -> Option<i32> {
        if self.ai.random.next_int_bounded(5) != 0 {
            return None;
        }
        let range = self.follow_range();
        let [x, y, z] = self.position;
        let eyes = [x, y + self.eye_height(), z];
        among
            .iter()
            .filter(|one| one.attackable)
            .filter(|one| {
                let far = (range * one.visibility).max(NEVER_UNSEEN);
                squared(self.position, one.position) <= far * far
            })
            // A slime and a ghast look for nobody more than four blocks above or below them.
            .filter(|one| {
                // So does an enderman for an endermite.
                let level = self.cube_size().is_some() || self.is_ghast() || self.is_enderman();
                !level || (one.position[1] - y).abs() <= 4.0
            })
            .filter(|one| self.sees(one, seen))
            .map(|one| (squared(eyes, one.position), one.id))
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, id)| id)
    }

    /// `isWithinMeleeAttackRange`: its box, grown sideways, meets that of the player.
    pub(super) fn within_reach(&self, player: &Follower) -> bool {
        let own = self.body.bounds();
        let [x, y, z] = player.position;
        let half = player.width / 2.0;
        let theirs = [
            [x - half, y, z - half],
            [x + half, y + player.height, z + half],
        ];
        let grow = [REACH, 0.0, REACH];
        (0..3).all(|a| own.min[a] - grow[a] < theirs[1][a] && own.max[a] + grow[a] > theirs[0][a])
    }

    /// `MeleeAttackGoal.tick`: the way to the target, and the blow. `relentless`
    /// (`followingTargetEvenIfNotSeen`): the way follows a target out of sight too, and it has
    /// no arms to raise.
    pub(super) fn attack<V: BlockView>(
        &mut self,
        seen: &Seen<V>,
        collider: &mut crate::collision::Collider,
        modifier: f64,
        relentless: bool,
    ) {
        let Some(player) = self.target_of(seen) else {
            return;
        };
        let [x, y, z] = player.position;
        self.control.look_at_by([x, y + player.eye_height, z], 30.0);
        let sees = self.sees(&player, seen);
        self.hunt.recalc = (self.hunt.recalc - 1).max(0);
        let moved = self
            .hunt
            .pathed
            .is_none_or(|at| squared(at, player.position) >= 1.0);
        if (sees || relentless)
            && self.hunt.recalc <= 0
            && (moved || self.ai.random.next_float() < 0.05)
        {
            self.hunt.pathed = Some(player.position);
            self.hunt.recalc = 4 + self.ai.random.next_int_bounded(7);
            let far = squared(self.position, player.position);
            if far > 1024.0 {
                self.hunt.recalc += 10;
            } else if far > 256.0 {
                self.hunt.recalc += 5;
            }
            if !self.walk_to(seen, collider, player.position, modifier) {
                self.hunt.recalc += 15;
            }
        }
        self.hunt.cooldown = (self.hunt.cooldown - 1).max(0);
        // A zoglin's rest is a memory of its brain (`ATTACK_COOLING_DOWN`): it runs out also
        // while it is not at the attack, and no new start ends it.
        let zoglin = matches!(self.species.kind, EntityType::ZOGLIN | EntityType::HOGLIN);
        let rested = match zoglin {
            true => self.ticks >= self.hunt.rested_at,
            false => self.hunt.cooldown == 0,
        };
        if rested && self.within_reach(&player) && sees {
            self.hunt.cooldown = 20;
            // `MeleeAttack.create`: a grown one waits 40 ticks, a young one 15.
            if zoglin {
                self.hunt.rested_at = self.ticks + if self.baby() { 15 } else { 40 };
            }
            self.hunt.blow = Some(player.id);
        }
        if relentless {
            return;
        }
        // `ZombieAttackGoal`: the arms go up half way to the next blow.
        self.hunt.raising += 1;
        let zombie = self.species.is_zombie() || self.neutral() && !self.is_enderman();
        if zombie {
            self.hunt.aggressive = self.hunt.raising >= 5 && self.hunt.cooldown < 10;
        }
    }
}

#[cfg(test)]
mod tests;
