//! What an enderman keeps between ticks: who it is turning on, and how it is looked at.

use blazerod_data::EntityType;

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
}

impl Mob {
    pub(crate) fn is_enderman(&self) -> bool {
        self.species.kind == EntityType::ENDERMAN
    }

    /// How far it notices who rouses it.
    pub(crate) fn notices(&self) -> f64 {
        self.follow_range()
    }

    /// Set down elsewhere, the way it was on given up.
    pub(crate) fn set_down_at(&mut self, at: [f64; 3]) {
        (self.position, self.body.position) = (at, at);
        self.walk.stop();
    }
}
