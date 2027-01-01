//! What a wither does by itself: its birth, during which nothing harms it, and its slow way
//! down when nothing holds it up.

use blazerod_data::EntityType;
use blazerod_text::Text;

use super::Mob;

/// `INVULNERABLE_TICKS`: how long it takes to be born.
pub(crate) const BIRTH: i32 = 220;
/// The health it gets back every ten ticks of it, and every twenty afterwards.
const BIRTH_HEAL: f32 = 10.0;
const HEAL: f32 = 1.0;
/// What is left of its way up or down after a tick, before anything else moves it.
const KEPT: f64 = 0.6;
/// Moving sideways faster than this, squared, it faces the way it goes.
const FACES: f64 = 0.05;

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
}

impl Default for Wither {
    fn default() -> Self {
        Self {
            birth: 0,
            bar: 1.0,
            bar_moved: false,
            blast: false,
            named: None,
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

    /// `WitherBoss.customServerAiStep`, but for its heads and what it breaks.
    pub(super) fn wither_step(&mut self) {
        if self.wither.birth > 0 {
            self.wither.birth -= 1;
            self.fill_bar(1.0 - self.wither.birth as f32 / BIRTH as f32);
            self.wither.blast |= self.wither.birth == 0;
            if self.ticks % 10 == 0 {
                self.heal(BIRTH_HEAL);
            }
        } else {
            if self.ticks % 20 == 0 {
                self.heal(HEAL);
            }
            self.fill_bar(self.health / self.max_health());
        }
    }

    /// The start of `WitherBoss.aiStep`.
    pub(super) fn wither_drag(&mut self) {
        self.body.velocity[1] *= KEPT;
        let [x, _, z] = self.body.velocity;
        if x * x + z * z > FACES {
            let yaw = blazerod_worldgen::mth::atan2(z, x) as f32;
            self.yaw = yaw * (180.0 / std::f32::consts::PI) - 90.0;
        }
    }
}
