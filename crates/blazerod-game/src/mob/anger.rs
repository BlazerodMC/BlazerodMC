//! What a neutral creature remembers of whom it is cross with (`NeutralMob`). The tick only
//! reads it: [`crate::game`] keeps it.

use blazerod_data::EntityType;
use blazerod_protocol::Identifier;

use super::Mob;

/// How much faster an angry zombified piglin is, but a young one.
const ANGRY_SPEED: f64 = 0.05;

#[derive(Debug, Clone, Default)]
pub(crate) struct Anger {
    /// Whom it is angry at, as saved (`angry_at`), and the id of that player while here.
    pub(crate) at: Option<u128>,
    pub(crate) id: Option<i32>,
    /// The game time at which it ends (`anger_end_time`), 0 or less for none.
    pub(crate) end: i64,
    /// Whether that time is still to come, as of the last tick.
    pub(crate) angry: bool,
    /// Whether it had a target at the last tick, the ticks before its first cry and before it
    /// calls the others again.
    pub(crate) targeted: bool,
    pub(crate) cry_in: u8,
    pub(crate) call_in: u8,
}

impl Mob {
    /// Whether it leaves players alone until it is made angry.
    pub(crate) fn neutral(&self) -> bool {
        matches!(
            self.species.kind,
            EntityType::ZOMBIFIED_PIGLIN | EntityType::ENDERMAN
        )
    }

    /// `SPEED_MODIFIER_ATTACKING`, an amount added while it is angry and grown.
    pub(crate) fn anger_boost(&self) -> Option<(Identifier, usize, f64)> {
        // An enderman's goes with its target, not with its anger, and is the larger.
        let (angry, speed) = match self.is_enderman() {
            true => (self.hunt.target.is_some(), f64::from(0.15_f32)),
            false => (self.anger.angry && !self.baby(), ANGRY_SPEED),
        };
        let id = angry.then(|| Identifier::parse("attacking").ok());
        id.flatten().map(|id| (id, 0, speed))
    }
}
