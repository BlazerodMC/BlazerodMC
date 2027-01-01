//! What an enderman keeps between ticks: who it is turning on, and how it is looked at.

use blazerod_data::{BlockState, EntityType};

use super::Mob;

#[derive(Debug, Clone, Default)]
pub(crate) struct Enderman {
    /// The player it is about to turn on, and the checks left before it does.
    pub(crate) rousing: Option<(i32, u8)>,
    /// Somebody looked at it before it turned (`DATA_STARED_AT`).
    pub(crate) stared_at: bool,
    /// Its target looks at it now.
    pub(crate) watched: bool,
    /// Checks for which its target has been far off.
    pub(crate) far: u16,
    /// The target of the last check, and the tick at which it changed (`targetChangeTime`).
    pub(crate) target: Option<i32>,
    pub(crate) since: u32,
    /// The block it carries (`carriedBlockState`).
    pub(crate) carried: Option<BlockState>,
}

/// `Endermite.MAX_LIFE`, in ticks.
const LIFE: i32 = 2400;

impl Mob {
    /// An endermite which nothing keeps is gone after two minutes of ticks.
    pub(super) fn worn_out(&mut self) -> bool {
        if self.species.kind != EntityType::ENDERMITE {
            return false;
        }
        if !self.persistent() {
            self.lifetime = self.lifetime.saturating_add(1);
        }
        self.removed |= self.lifetime >= LIFE;
        self.removed
    }

    pub(crate) fn is_enderman(&self) -> bool {
        self.species.kind == EntityType::ENDERMAN
    }

    /// Set down elsewhere, the way it was on given up.
    pub(crate) fn set_down_at(&mut self, at: [f64; 3]) {
        (self.position, self.body.position) = (at, at);
        self.walk.stop();
    }
}
