//! What a strider does of its own (`Strider`): it stands on lava and goes to it, shivers out of
//! it, and water hurts it.

use blazerod_data::{Block, BlockState, EntityType, SoundEvent, properties};
use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::Identifier;
use blazerod_worldgen::random::{LegacyRandom, RandomSource};

use super::goals::{Goal, Seen, squared};
use super::harm::Harm;
use super::swim::nearest_block;
use super::{Mob, tagged};
use crate::body::{cell, state_at};
use crate::collision::{BlockView, Collider};

const WARM: &str = "minecraft:strider_warm_blocks";
/// `SUFFOCATING_MODIFIER`, a proportion of the base speed.
const SHIVERS: f64 = -0.34_f32 as f64;

#[derive(Debug, Clone, Default)]
pub(crate) struct Strider {
    /// `DATA_SUFFOCATING`: out of all that is warm.
    pub(crate) cold: bool,
    /// The lava it goes to, the askings before it looks again, and the ticks on the way.
    lava: [i32; 3],
    next_look: i32,
    tries: i32,
    /// Whether the player on it steers it: their client moves it.
    pub(crate) steered: bool,
    /// Where it was at the last tick, for one which is steered.
    pub(crate) tick_start: [f64; 3],
    /// `verticalCollisionBelow` of the last move its client asked for.
    pub(crate) rests: bool,
    /// `ItemBasedSteering`: the ticks a boost has run and those it lasts, 0 for none.
    boost_time: i32,
    pub(crate) boost_total: i32,
    boosting: bool,
}

impl Strider {
    /// `boost`: 7 to 35 seconds, if none is under way.
    pub(crate) fn boost(&mut self, random: &mut LegacyRandom) -> bool {
        if self.boosting {
            return false;
        }
        (self.boosting, self.boost_time) = (true, 0);
        self.boost_total = 140 + random.next_int_bounded(700 - 140 + 1);
        true
    }

    /// `tickBoost`.
    fn tick_boost(&mut self) {
        if !self.boosting {
            return;
        }
        let time = self.boost_time;
        self.boost_time = time.saturating_add(1);
        if time > self.boost_total {
            (self.boosting, self.boost_total) = (false, 0);
        }
    }

    /// `item_based_steering`, as it is saved.
    pub(super) fn steering(&self) -> Compound {
        let mut data = Compound::new();
        data.insert("boosting", Tag::Byte(self.boosting.into()));
        data.insert("boost_time", Tag::Int(self.boost_time));
        data.insert("boost_time_total", Tag::Int(self.boost_total));
        data
    }

    /// A file may hold anything.
    pub(super) fn read_steering(&mut self, saved: Option<&Tag>) {
        let Some(Tag::Compound(data)) = saved else {
            return;
        };
        let int = |key| data.get(key).and_then(Tag::as_int).unwrap_or(0);
        self.boosting = int("boosting") != 0;
        self.boost_time = int("boost_time");
        self.boost_total = if self.boosting {
            int("boost_time_total")
        } else {
            0
        };
    }
}

fn lava(world: &impl BlockView, at: [i32; 3]) -> bool {
    state_at(world, at).fluid().name().ends_with("lava")
}

/// The world as a strider collides with it: the lower half of a source of lava is solid for one
/// whose feet are above it (`LiquidBlock.getCollisionShape`).
pub(super) struct LavaFloor<'a, V> {
    pub(super) world: &'a V,
    pub(super) feet: f64,
}

impl<V: BlockView> BlockView for LavaFloor<'_, V> {
    fn block_state(&self, x: i32, y: i32, z: i32) -> Option<BlockState> {
        let state = self.world.block_state(x, y, z)?;
        let stands = state.block() == Block::LAVA
            && state.get(properties::LEVEL) == Some(0)
            && self.feet > f64::from(y) + 0.5 - 1.0e-5
            && !lava(self.world, [x, y + 1, z]);
        // A bottom slab has just that shape.
        Some(if stands {
            Block::SMOOTH_STONE_SLAB.default_state()
        } else {
            state
        })
    }

    fn border(&self) -> Option<[f64; 4]> {
        self.world.border()
    }
}

impl Mob {
    pub(crate) fn is_strider(&self) -> bool {
        self.species.kind == EntityType::STRIDER
    }

    /// `boost` of the strider, with its own draws.
    pub(crate) fn boost(&mut self) -> bool {
        self.strider.boost(&mut self.ai.random)
    }

    /// `tickRidden`, for one which is steered.
    pub(super) fn tick_steering(&mut self) {
        if self.strider.steered {
            self.strider.tick_boost();
        }
    }

    /// `setSuffocating`, before it moves.
    pub(super) fn feel_cold(&mut self, world: &impl BlockView, lava_height: f64) {
        let warm = |at| tagged(state_at(world, at).block(), WARM);
        let cold = !self.warmed
            && lava_height <= 0.0
            && !warm(cell(self.position))
            && !warm(self.body.on_pos(world, 0.2));
        if cold != self.strider.cold {
            self.strider.cold = cold;
            self.harms.push(Harm::Attributes);
        }
    }

    /// The modifier of its speed while it shivers.
    pub(crate) fn cold_speed(&self) -> Option<(Identifier, usize, f64)> {
        let cold = self.strider.cold;
        cold.then(|| Identifier::parse("suffocating").ok())?
            .map(|id| (id, 1, SHIVERS))
    }

    /// `floatStrider`, after it has moved: it stands on top of the lava, and bobs up out of it.
    pub(super) fn float_on_lava(&mut self, world: &impl BlockView) {
        let at = cell(self.position);
        let above = [at[0], at[1] + 1, at[2]];
        if self.position[1] > f64::from(at[1]) + 0.5 - 1.0e-5 && !lava(world, above) {
            self.body.on_ground = true;
        } else {
            let [x, y, z] = self.body.velocity;
            self.body.velocity = [x * 0.5, y * 0.5 + 0.05, z * 0.5];
        }
    }

    fn running(&self, wanted: impl Fn(Goal) -> bool) -> bool {
        let goals = self.species.goals.iter().enumerate();
        goals
            .into_iter()
            .any(|(at, &(_, goal))| wanted(goal) && self.runs(at))
    }

    /// Whether its idle voice is held back, as it follows or flees.
    pub(super) fn is_busy(&self) -> bool {
        self.is_strider() && self.running(|goal| matches!(goal, Goal::Tempt(_) | Goal::Panic(_)))
    }

    /// What is heard of it as it follows food or flees (`Strider.tick`).
    pub(super) fn warble(&mut self) {
        let found = if self.running(|goal| matches!(goal, Goal::Tempt(_))) {
            Some((140, SoundEvent::ENTITY_STRIDER_HAPPY))
        } else if self.running(|goal| matches!(goal, Goal::Panic(_))) {
            Some((60, SoundEvent::ENTITY_STRIDER_RETREAT))
        } else {
            None
        };
        if let Some((one_in, sound)) = found
            && self.ai.random.next_int_bounded(one_in) == 0
        {
            let pitch = self.voice_pitch();
            self.noise(sound, self.volume(), pitch);
        }
    }

    /// `StriderGoToLavaGoal.isValidTarget`.
    fn good_lava(world: &impl BlockView, [x, y, z]: [i32; 3]) -> bool {
        state_at(world, [x, y, z]).block() == Block::LAVA
            && state_at(world, [x, y + 1, z]).pathfindable_land()
    }

    /// `MoveToBlockGoal.canUse`: now and then, when out of the lava.
    pub(super) fn looks_for_lava<V: BlockView>(&mut self, seen: &Seen<V>) -> bool {
        if seen.fluids.1 > 0.0 {
            return false;
        }
        if self.strider.next_look > 0 {
            self.strider.next_look -= 1;
            return false;
        }
        // Counted in askings, one every other tick.
        self.strider.next_look = (200 + self.ai.random.next_int_bounded(200) + 1) / 2;
        let found = nearest_block(self.position, |at| Self::good_lava(seen.world, at));
        self.strider.lava = found.unwrap_or(self.strider.lava);
        found.is_some()
    }

    pub(super) fn goes_on_to_lava<V: BlockView>(&self, seen: &Seen<V>) -> bool {
        seen.fluids.1 <= 0.0 && Self::good_lava(seen.world, self.strider.lava)
    }

    fn lava_spot(&self) -> [f64; 3] {
        let [x, y, z] = self.strider.lava.map(f64::from);
        [x + 0.5, y, z + 0.5]
    }

    pub(super) fn start_to_lava<V: BlockView>(
        &mut self,
        seen: &Seen<V>,
        collider: &mut Collider,
        modifier: f64,
    ) {
        self.strider.tries = 0;
        self.walk_to(seen, collider, self.lava_spot(), modifier);
    }

    pub(super) fn go_on_to_lava<V: BlockView>(
        &mut self,
        seen: &Seen<V>,
        collider: &mut Collider,
        modifier: f64,
    ) {
        let at = self.lava_spot();
        if squared([at[0], at[1] + 0.5, at[2]], self.position) < 1.0 {
            return;
        }
        self.strider.tries += 1;
        if self.strider.tries % 20 == 0 {
            self.walk_to(seen, collider, at, modifier);
        }
    }
}

#[cfg(test)]
mod tests;
