//! What the kinds in flight say of themselves where they differ from each other and from the
//! rest. Every place which asks them goes through [`by_flight`] or [`any_flying`], made from one
//! list: a new one is a name there, an implementation here, and its arm where the compiler then
//! asks for one.

use std::ops::DerefMut;

use blazerod_data::EntityType;
use blazerod_worldgen::random::LegacyRandom;

use crate::arrow::{Arrow, Target};
use crate::bobber::Bobber;
use crate::body::Body;
use crate::collision::{BlockView, Collider};
use crate::entities::Store;
use crate::fireball::Fireball;
use crate::rocket::Rocket;
use crate::thrown::Struck;
use crate::thrown::Thrown;
use crate::wind_charge::WindCharge;

/// Makes, from the one list of the kinds in flight, what goes through all of them.
macro_rules! flying_kinds {
    ($d:tt $($kind:ident),*) => {
        /// Does `$flies` with an entity in flight, whose kind is a [`Flying`], and else the arm
        /// which is its own.
        macro_rules! by_flight {
            ($d entity:expr, $d one:ident => $d flies:expr,
             { $d($d other:pat => $d does:expr,)* }) => {
                match $d entity {
                    $($crate::entities::Entity::$kind($d one) => $d flies,)*
                    $d($d other => $d does,)*
                }
            };
        }

        /// Whether anything is in flight, from the counts by kind: nothing is walked.
        pub(crate) fn any_flying(store: &Store) -> bool {
            $(!store.of::<$kind>().is_empty())||*
        }
    };
}
flying_kinds!($ Arrow, Thrown, Rocket, Bobber, WindCharge, Fireball);
pub(crate) use by_flight;

pub(crate) trait Flying: DerefMut<Target = Body> {
    fn id(&self) -> i32;

    fn flown_type(&self) -> EntityType;

    /// The pitch and the yaw, and whether something pushed it.
    fn angles(&self) -> ([f32; 2], bool);

    /// The same, to change them: pitch, yaw, pushed.
    fn steer(&mut self) -> (&mut f32, &mut f32, &mut bool);

    /// The movement along which it looks for whom it meets; `None` when it looks for nobody.
    fn aim(&self) -> Option<[f64; 3]>;

    /// Whether a blast throws it.
    fn blown(&self) -> bool {
        true
    }

    /// Whom it has met in the tick just flown, and whose it is: what it meets may be a
    /// projectile which is sent back. `stops` is what `fly` said.
    fn met(&self, stops: bool) -> (Option<u128>, Vec<i32>);

    /// The players have been told of it.
    fn told(&mut self) {
        *self.steer().2 = false;
    }

    /// One tick. True when the game has something to do before the next entity.
    fn fly(
        &mut self,
        world: &impl BlockView,
        collider: &mut Collider,
        random: &mut LegacyRandom,
        min_y: i32,
        targets: &[Target],
    ) -> bool;
}

/// What is read from fields of the same name in every kind.
macro_rules! fields {
    () => {
        fn id(&self) -> i32 {
            self.id
        }

        fn angles(&self) -> ([f32; 2], bool) {
            ([self.pitch, self.yaw], self.needs_sync)
        }

        fn steer(&mut self) -> (&mut f32, &mut f32, &mut bool) {
            let Self {
                pitch,
                yaw,
                needs_sync,
                ..
            } = self;
            (pitch, yaw, needs_sync)
        }
    };
}

impl Flying for Arrow {
    fields!();

    fn flown_type(&self) -> EntityType {
        self.kind
    }

    // One which is stuck meets nobody and stays.
    fn aim(&self) -> Option<[f64; 3]> {
        (!self.in_ground).then_some(self.velocity)
    }

    fn blown(&self) -> bool {
        !self.in_ground
    }

    fn told(&mut self) {
        (self.needs_sync, self.dirty) = (false, false);
    }

    fn met(&self, _: bool) -> (Option<u128>, Vec<i32>) {
        (self.owner, self.met.iter().map(|&(id, _)| id).collect())
    }

    fn fly(
        &mut self,
        world: &impl BlockView,
        collider: &mut Collider,
        random: &mut LegacyRandom,
        min_y: i32,
        targets: &[Target],
    ) -> bool {
        self.tick(world, collider, random, min_y, targets);
        false
    }
}

impl Flying for Thrown {
    fields!();

    fn flown_type(&self) -> EntityType {
        self.kind
    }

    fn aim(&self) -> Option<[f64; 3]> {
        Some(self.next_movement())
    }

    fn met(&self, _: bool) -> (Option<u128>, Vec<i32>) {
        let met = match self.struck {
            Some(Struck::Entity(target)) => vec![target],
            _ => Vec::new(),
        };
        (self.owner, met)
    }

    fn fly(
        &mut self,
        world: &impl BlockView,
        _: &mut Collider,
        _: &mut LegacyRandom,
        min_y: i32,
        targets: &[Target],
    ) -> bool {
        self.tick(world, min_y, targets);
        false
    }
}

impl Flying for Rocket {
    fields!();

    fn flown_type(&self) -> EntityType {
        EntityType::FIREWORK_ROCKET
    }

    fn aim(&self) -> Option<[f64; 3]> {
        Some(self.next_movement())
    }

    fn met(&self, _: bool) -> (Option<u128>, Vec<i32>) {
        let met = match self.struck {
            Some(Struck::Entity(target)) => vec![target],
            _ => Vec::new(),
        };
        (self.owner, met)
    }

    fn fly(
        &mut self,
        world: &impl BlockView,
        collider: &mut Collider,
        _: &mut LegacyRandom,
        min_y: i32,
        targets: &[Target],
    ) -> bool {
        self.tick(world, collider, min_y, targets)
    }
}

impl Flying for WindCharge {
    fields!();

    fn flown_type(&self) -> EntityType {
        self.kind()
    }

    fn aim(&self) -> Option<[f64; 3]> {
        Some(self.velocity)
    }

    // `push` does nothing to it.
    fn blown(&self) -> bool {
        false
    }

    fn met(&self, _: bool) -> (Option<u128>, Vec<i32>) {
        let met = match self.struck {
            Some(Struck::Entity(target)) => vec![target],
            _ => Vec::new(),
        };
        (self.owner, met)
    }

    fn fly(
        &mut self,
        world: &impl BlockView,
        _: &mut Collider,
        _: &mut LegacyRandom,
        min_y: i32,
        targets: &[Target],
    ) -> bool {
        self.tick(world, min_y, targets);
        false
    }
}

impl Flying for Fireball {
    fields!();

    fn flown_type(&self) -> EntityType {
        self.kind
    }

    fn aim(&self) -> Option<[f64; 3]> {
        Some(self.velocity)
    }

    // A blast does not turn what flies by itself.
    fn blown(&self) -> bool {
        false
    }

    fn met(&self, _: bool) -> (Option<u128>, Vec<i32>) {
        let met = match self.struck {
            Some(Struck::Entity(target)) => vec![target],
            _ => Vec::new(),
        };
        (self.owner, met)
    }

    fn fly(
        &mut self,
        world: &impl BlockView,
        _: &mut Collider,
        _: &mut LegacyRandom,
        min_y: i32,
        targets: &[Target],
    ) -> bool {
        self.tick(world, min_y, targets);
        false
    }
}

impl Flying for Bobber {
    fields!();

    fn flown_type(&self) -> EntityType {
        EntityType::FISHING_BOBBER
    }

    fn aim(&self) -> Option<[f64; 3]> {
        (!self.floating && self.hooked.is_none()).then_some(self.velocity)
    }

    fn blown(&self) -> bool {
        false
    }

    fn told(&mut self) {
        (self.needs_sync, self.dirty) = (false, false);
    }

    // It stays on what it took hold of: met only in the tick it did.
    fn met(&self, stops: bool) -> (Option<u128>, Vec<i32>) {
        let hooked = self.hooked.filter(|_| stops);
        (Some(self.owner), hooked.into_iter().collect())
    }

    fn fly(
        &mut self,
        world: &impl BlockView,
        collider: &mut Collider,
        random: &mut LegacyRandom,
        min_y: i32,
        targets: &[Target],
    ) -> bool {
        let free = self.hooked.is_none();
        self.tick(world, collider, random, min_y, targets);
        // The game is asked when it takes hold of something.
        free && self.hooked.is_some()
    }
}
