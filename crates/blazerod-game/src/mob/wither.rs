//! What a wither does by itself: its birth, during which nothing harms it, and its slow way
//! down when nothing holds it up.

use blazerod_data::EntityType;
use blazerod_text::Text;
use blazerod_worldgen::mth;
use blazerod_worldgen::random::RandomSource;

use super::Mob;
use super::goals::{Seen, squared};
use crate::collision::BlockView;
use crate::experience_orb::Follower;

/// `INVULNERABLE_TICKS`: how long it takes to be born.
pub(crate) const BIRTH: i32 = 220;
/// The health it gets back every ten ticks of it, and every twenty afterwards.
const BIRTH_HEAL: f32 = 10.0;
const HEAL: f32 = 1.0;
/// What is left of its way up or down after a tick, before anything else moves it.
const KEPT: f64 = 0.6;
/// Moving sideways faster than this, squared, it faces the way it goes.
const FACES: f64 = 0.05;

/// The ticks from a hit to the blocks around it going.
const BREAKS_IN: u32 = 20;
/// A side head reaches this far, and looks for others in a box grown by this much.
const HEAD_REACH: f64 = 20.0;
const HEAD_BOX: [f64; 3] = [20.0, 8.0, 20.0];
/// It shoots at nothing farther than this, squared.
const TOO_FAR: f64 = 900.0;
/// The ticks between two skulls of the centre head (`RangedAttackGoal(1.0, 40, 20.0F)`).
const BETWEEN: i32 = 40;
/// Looks of a side head with nothing to shoot, after which it shoots anywhere.
const IDLE_LOOKS: i32 = 15;
/// How often a skull of the centre head is blue.
const BLUE: f32 = 0.001;

impl Wither {
    /// Each hit counts as three looks of both side heads, and starts the count to the
    /// breaking of the blocks around it.
    pub(crate) fn hurried(&mut self) {
        if self.break_in == 0 {
            self.break_in = BREAKS_IN;
        }
        self.idle_looks = self.idle_looks.map(|looks| looks + 3);
    }
}

/// A skull the game is to let go.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Shot {
    pub(crate) from: [f64; 3],
    pub(crate) towards: [f64; 3],
    pub(crate) blue: bool,
}

/// What a wither alone keeps. Only the ticks of its birth are saved.
#[derive(Debug, Clone)]
pub(crate) struct Wither {
    /// `Invul`.
    pub(crate) birth: i32,
    /// How full its bar is.
    pub(crate) bar: f32,
    /// For the game: the bar has changed, the birth has ended.
    pub(crate) bar_moved: bool,
    pub(crate) blast: bool,
    /// The name of the bar as last told.
    pub(crate) named: Option<Text>,
    /// Whom the centre head and the two others look at, 0 for nobody: what clients are told.
    pub(crate) heads: [i32; 3],
    /// The tick from which each side head looks again, and its looks without a shot.
    next_look: [u32; 2],
    idle_looks: [i32; 2],
    /// Where the target of the centre head stood, which it flies at.
    chased: Option<[f64; 3]>,
    /// `attackTime` of the centre head.
    attack_in: i32,
    /// `destroyBlocksTick`.
    break_in: u32,
    /// For the game: the blocks around it are to go, and its skulls.
    pub(crate) breaks: bool,
    pub(crate) shots: Vec<Shot>,
}

impl Default for Wither {
    fn default() -> Self {
        Self {
            birth: 0,
            bar: 1.0,
            bar_moved: false,
            blast: false,
            named: None,
            heads: [0; 3],
            next_look: [0; 2],
            idle_looks: [0; 2],
            chased: None,
            attack_in: -1,
            break_in: 0,
            breaks: false,
            shots: Vec::new(),
        }
    }
}

impl Mob {
    pub(crate) fn is_wither(&self) -> bool {
        self.species.kind == EntityType::WITHER
    }

    /// `makeInvulnerable`: one which has just been built.
    pub(crate) fn begin_birth(&mut self) {
        self.wither.birth = BIRTH;
        self.wither.bar = 0.0;
        self.health = self.max_health() / 3.0;
    }

    fn fill_bar(&mut self, to: f32) {
        let to = to.clamp(0.0, 1.0);
        self.wither.bar_moved |= self.wither.bar != to;
        self.wither.bar = to;
    }

    /// `WitherBoss.customServerAiStep`, but for what it breaks.
    pub(super) fn wither_step<V: BlockView>(&mut self, seen: &Seen<V>) {
        if self.wither.birth > 0 {
            self.wither.birth -= 1;
            self.fill_bar(1.0 - self.wither.birth as f32 / BIRTH as f32);
            self.wither.blast |= self.wither.birth == 0;
            if self.ticks % 10 == 0 {
                self.heal(BIRTH_HEAL);
            }
        } else {
            self.side_heads(seen);
            let target = self.target_of(seen);
            self.wither.heads[0] = target.map_or(0, |target| target.id);
            self.wither.chased = target.map(|target| target.position);
            if self.wither.break_in > 0 {
                self.wither.break_in -= 1;
                self.wither.breaks |= self.wither.break_in == 0 && self.griefs;
            }
            if self.ticks % 20 == 0 {
                self.heal(HEAL);
            }
            self.fill_bar(self.health / self.max_health());
        }
    }

    /// `isPowered`: under half of its health, when arrows glance off it.
    pub(crate) fn armoured(&self) -> bool {
        self.health <= self.max_health() / 2.0
    }

    /// `getHeadX`, `getHeadY` and `getHeadZ`.
    fn head_at(&self, head: u8) -> [f64; 3] {
        let [x, y, z] = self.position;
        let scale = f64::from(self.scale);
        if head == 0 {
            return [x, y + 3.0 * scale, z];
        }
        let turn =
            (self.control.body_yaw + 180.0 * f32::from(head - 1)) * (std::f32::consts::PI / 180.0);
        [
            x + f64::from(mth::cos(turn)) * 1.3 * scale,
            y + f64::from(2.2_f32) * scale,
            z + f64::from(mth::sin(turn)) * 1.3 * scale,
        ]
    }

    fn shoot_skull(&mut self, head: u8, towards: [f64; 3], blue: bool) {
        let from = self.head_at(head);
        self.wither.shots.push(Shot {
            from,
            towards,
            blue,
        });
    }

    /// `performRangedAttack` at somebody: half way up to its eyes.
    fn shoot_at(&mut self, head: u8, target: &Follower) {
        let [x, y, z] = target.position;
        let blue = head == 0 && self.ai.random.next_float() < BLUE;
        self.shoot_skull(head, [x, y + target.eye_height * 0.5, z], blue);
    }

    /// Whether the side head may pick `one` (`TARGETING_CONDITIONS`).
    fn head_may_pick<V: BlockView>(&self, one: &Follower, seen: &Seen<V>) -> bool {
        let own = self.body.bounds();
        let half = one.width / 2.0;
        let [x, y, z] = one.position;
        let theirs = [
            [x - half, y, z - half],
            [x + half, y + one.height, z + half],
        ];
        let near = (0..3).all(|a| {
            own.min[a] - HEAD_BOX[a] < theirs[1][a] && own.max[a] + HEAD_BOX[a] > theirs[0][a]
        });
        let reach = (HEAD_REACH * one.visibility).max(2.0);
        one.attackable
            && near
            && squared(self.position, one.position) <= reach * reach
            && self.sees(one, seen)
    }

    fn side_heads<V: BlockView>(&mut self, seen: &Seen<V>) {
        for side in 0..2 {
            if self.ticks < self.wither.next_look[side] {
                continue;
            }
            self.wither.next_look[side] =
                self.ticks + 10 + self.ai.random.next_int_bounded(10) as u32;
            // Vanilla counts the side heads from 1, and shoots from the head after.
            let head = side as u8 + 2;
            let hard = self.difficulty >= 2;
            if hard {
                self.wither.idle_looks[side] += 1;
                if self.wither.idle_looks[side] > IDLE_LOOKS + 1 {
                    let [x, y, z] = self.position;
                    let random = &mut self.ai.random;
                    let mut around = |at: f64, by: f64| at - by + random.next_double() * (by * 2.0);
                    let towards = [around(x, 10.0), around(y, 5.0), around(z, 10.0)];
                    self.shoot_skull(head, towards, true);
                    self.wither.idle_looks[side] = 0;
                }
            }
            let mut all = seen.players.iter().chain(seen.others);
            let held = self.wither.heads[side + 1];
            if held > 0 {
                let current = all.find(|one| one.id == held && one.attackable).copied();
                let current = current.filter(|one| {
                    squared(self.position, one.position) <= TOO_FAR && self.sees(one, seen)
                });
                match current {
                    Some(target) => {
                        self.shoot_at(head, &target);
                        let wait = 40 + self.ai.random.next_int_bounded(20) as u32;
                        self.wither.next_look[side] = self.ticks + wait;
                        self.wither.idle_looks[side] = 0;
                    }
                    None => self.wither.heads[side + 1] = 0,
                }
            } else {
                let found: Vec<i32> = all
                    .filter(|one| self.head_may_pick(one, seen))
                    .map(|one| one.id)
                    .collect();
                if !found.is_empty() {
                    let bound = i32::try_from(found.len()).unwrap_or(i32::MAX);
                    let at = self.ai.random.next_int_bounded(bound);
                    self.wither.heads[side + 1] = found[at as usize];
                }
            }
        }
    }

    /// `RangedAttackGoal.tick`, of the centre head.
    pub(super) fn centre_head<V: BlockView>(&mut self, seen: &Seen<V>) {
        let Some(target) = self.target_of(seen) else {
            return;
        };
        let sees = self.sees(&target, seen);
        let [x, y, z] = target.position;
        self.control.look_at_by([x, y + target.eye_height, z], 30.0);
        self.wither.attack_in -= 1;
        if self.wither.attack_in == 0 {
            if !sees {
                return;
            }
            self.shoot_at(0, &target);
            self.wither.attack_in = BETWEEN;
        } else if self.wither.attack_in < 0 {
            self.wither.attack_in = BETWEEN;
        }
    }

    /// `RangedAttackGoal.stop`.
    pub(super) fn centre_head_rests(&mut self) {
        self.wither.attack_in = -1;
    }

    /// The start of `WitherBoss.aiStep`.
    pub(super) fn wither_drag(&mut self) {
        self.body.velocity[1] *= KEPT;
        if let Some([tx, ty, tz]) = self.wither.chased {
            let [x, y, z] = self.position;
            let powered = self.armoured();
            let [mut vx, mut vy, mut vz] = self.body.velocity;
            if y < ty || !powered && y < ty + 5.0 {
                vy = vy.max(0.0);
                vy += 0.3 - vy * f64::from(0.6_f32);
            }
            let [dx, dz] = [tx - x, tz - z];
            let across = dx * dx + dz * dz;
            if across > 9.0 {
                let length = across.sqrt();
                vx += dx / length * 0.3 - vx * 0.6;
                vz += dz / length * 0.3 - vz * 0.6;
            }
            self.body.velocity = [vx, vy, vz];
        }
        let [x, _, z] = self.body.velocity;
        if x * x + z * z > FACES {
            let yaw = blazerod_worldgen::mth::atan2(z, x) as f32;
            self.yaw = yaw * (180.0 / std::f32::consts::PI) - 90.0;
        }
    }
}
