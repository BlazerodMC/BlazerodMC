//! What a player who sits on a creature does to it (`ItemSteerable`, `ItemBasedSteering`): their
//! client moves it, and the stick they hold boosts it.

use blazerod_data::{EntityType, Item, SoundEvent};
use blazerod_nbt::{Compound, Tag};
use blazerod_worldgen::random::{LegacyRandom, RandomSource};

use super::Mob;

/// What riding a creature which takes a saddle is like.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Saddled {
    /// What steers it, and what a boost wears that down by.
    pub(crate) stick: Item,
    pub(crate) wear: i32,
    /// `getSaddleEquipSound`.
    pub(crate) sound: SoundEvent,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Steering {
    /// Whether the player on it steers it.
    pub(crate) steered: bool,
    /// Where it was at the last tick, for one which is steered.
    pub(crate) tick_start: [f64; 3],
    /// `verticalCollisionBelow` of the last move its client asked for.
    pub(crate) rests: bool,
    /// The ticks a boost has run and those it lasts, 0 for none.
    boost_time: i32,
    pub(crate) boost_total: i32,
    boosting: bool,
}

impl Steering {
    /// `boost`: 7 to 35 seconds, if none is under way.
    fn boost(&mut self, random: &mut LegacyRandom) -> bool {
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
    pub(super) fn save(&self) -> Compound {
        let mut data = Compound::new();
        data.insert("boosting", Tag::Byte(self.boosting.into()));
        data.insert("boost_time", Tag::Int(self.boost_time));
        data.insert("boost_time_total", Tag::Int(self.boost_total));
        data
    }

    /// A file may hold anything.
    pub(super) fn load(&mut self, saved: Option<&Tag>) {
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

impl Mob {
    /// What riding it takes, for a kind which can be saddled.
    pub(crate) fn saddle(&self) -> Option<Saddled> {
        match self.species.kind {
            EntityType::STRIDER => Some(Saddled {
                stick: Item::WARPED_FUNGUS_ON_A_STICK,
                wear: 1,
                sound: SoundEvent::ENTITY_STRIDER_SADDLE,
            }),
            EntityType::PIG => Some(Saddled {
                stick: Item::CARROT_ON_A_STICK,
                wear: 7,
                sound: SoundEvent::ENTITY_PIG_SADDLE,
            }),
            _ => None,
        }
    }

    /// `getPassengerAttachmentPoint`: how high over its feet who sits on it is put.
    pub(crate) fn seat_height(&self) -> f64 {
        match self.species.kind {
            // `Pig.BABY_DIMENSIONS`.
            EntityType::PIG if self.baby() => 0.5,
            EntityType::PIG => f64::from(0.868_75_f32),
            // `Strider.BABY_DIMENSIONS` puts it a little lower.
            EntityType::STRIDER if self.baby() => f64::from(0.656_25_f32),
            _ => self.body.height(),
        }
    }

    /// `boost`, with its own draws.
    pub(crate) fn boost(&mut self) -> bool {
        self.steering.boost(&mut self.ai.random)
    }

    /// `tickRidden`, for one which is steered.
    pub(super) fn tick_steering(&mut self) {
        if self.steering.steered {
            self.steering.tick_boost();
        }
    }
}
