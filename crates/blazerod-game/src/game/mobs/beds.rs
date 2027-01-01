//! What creatures do with beds in the world: the claim, lying down and getting up.

use blazerod_data::properties;
use blazerod_protocol::BlockPos;
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::clientbound::EntityEvent;

use super::Mob;
use crate::collision::BlockView;
use crate::game::Game;
use crate::mob::Ask;
use crate::world_change::UPDATE_ALL;

/// The height of the top of a bed, and how far above it a sleeper is put (`setPosToBed`).
const TOP: f64 = 0.5625;
const ABOVE: f64 = 0.125;
/// The entity event of happy particles.
const CLAIMED_EVENT: i8 = 14;

impl Game {
    /// Does what the brain of the villager `id` asks.
    pub(super) fn mob_bed(&mut self, id: i32, ask: Ask) {
        match ask {
            Ask::Claim(bed) => {
                let taken = self.chunks.take_point(bed, 0, |_| true, |_, at| at == bed);
                if taken.is_some()
                    && let Some(mob) = self.entities.store.get_mut::<Mob>(id)
                {
                    (mob.brain.home, mob.brain.home_in) = (Some(bed), self.dimension);
                    self.tell_happy(id);
                }
            }
            Ask::Forsake(bed) => {
                if !self.mobs().iter().any(|mob| mob.asleep == Some(bed)) {
                    self.chunks.release_point(bed);
                }
            }
            Ask::ClaimJob(site) => {
                let taken = self
                    .chunks
                    .take_point(site, 0, |_| true, |_, at| at == site);
                if taken.is_some()
                    && let Some(mob) = self.entities.store.get_mut::<Mob>(id)
                {
                    (mob.brain.potential, mob.brain.potential_in) = (Some(site), self.dimension);
                }
            }
            Ask::Release(site) => {
                self.chunks.release_point(site);
            }
            Ask::Employed => self.tell_happy(id),
            // Not of a bed: its piglin pays itself.
            Ask::Barter => {}
            Ask::Lie(bed) => self.lay_mob(id, bed),
            Ask::Rise(bed) => self.raise_mob(id, bed),
        }
    }

    /// The green particles of a claim.
    fn tell_happy(&mut self, id: i32) {
        let event = EntityEvent {
            entity_id: id,
            event: CLAIMED_EVENT,
        };
        self.send_to_viewers(id, &Clientbound::EntityEvent(event));
    }

    /// `kickVillagerOutOfBed`: false if no villager sleeps in the bed at `bed`.
    pub(in crate::game) fn kick_sleeper(&mut self, bed: [i32; 3]) -> bool {
        let sleeper = self.mobs().iter().find(|mob| mob.asleep == Some(bed));
        let Some(id) = sleeper.map(|mob| mob.id) else {
            return false;
        };
        self.raise_mob(id, bed);
        true
    }

    /// `startSleeping`, if nobody got into the bed first.
    fn lay_mob(&mut self, id: i32, head @ [x, y, z]: [i32; 3]) {
        let Some(state) = self.chunks.block_state(x, y, z) else {
            return;
        };
        if state.get(properties::OCCUPIED) != Some(false) {
            return;
        }
        let Some(mob) = self.entities.store.get_mut::<Mob>(id) else {
            return;
        };
        mob.asleep = Some(head);
        mob.position = [
            f64::from(x) + 0.5,
            f64::from(y) + TOP + ABOVE,
            f64::from(z) + 0.5,
        ];
        mob.velocity = [0.0; 3];
        mob.halt();
        mob.refit();
        if let Some(occupied) = state.set(properties::OCCUPIED, true) {
            self.chunks.change_block(head, occupied, UPDATE_ALL);
        }
    }

    /// `stopSleeping`: the bed is free again, and it stands beside it.
    pub(super) fn raise_mob(&mut self, id: i32, head @ [x, y, z]: [i32; 3]) {
        let Some(mob) = self.entities.store.get_mut::<Mob>(id) else {
            return;
        };
        if mob.asleep != Some(head) {
            return;
        }
        let yaw = mob.yaw;
        mob.asleep = None;
        mob.woke();
        mob.refit();
        let up = self.leave_bed(BlockPos { x, y, z }, yaw);
        let Some(mob) = self.entities.store.get_mut::<Mob>(id) else {
            return;
        };
        if let Some((position, yaw)) = up {
            (mob.position, mob.yaw, mob.head_yaw, mob.pitch) = (position, yaw, yaw, 0.0);
        }
        mob.stand_as_put();
    }

    /// The name of the point of interest at `at`, without its namespace.
    fn point_name(&self, at: [i32; 3]) -> Option<&'static str> {
        let name = self.chunks.point_at(at)?.kind.name;
        name.strip_prefix("minecraft:")
    }

    /// What a dead villager held is free for others (`releaseAllPois`, `die`).
    pub(super) fn leave_home(&mut self, id: i32) {
        let Some(mob) = self.entities.store.get_mut::<Mob>(id) else {
            return;
        };
        let (bed, home) = (mob.asleep, mob.brain.home.take());
        let sites = [mob.brain.job.take(), mob.brain.potential.take()];
        let job = mob.profession();
        if let Some(bed) = bed {
            self.raise_mob(id, bed);
        }
        // `releasePoi`: only what is still of the kind it was claimed as.
        let home = home.filter(|&at| self.point_name(at) == Some("home"));
        let [held, claimed] = sites;
        let held = held.filter(|&at| self.point_name(at) == Some(job));
        let claimed = claimed.filter(|&at| {
            let kind = self.point_name(at);
            kind.is_some_and(|kind| kind != "home" && kind != "meeting")
        });
        for point in [home, held, claimed].into_iter().flatten() {
            self.chunks.release_point(point);
        }
    }
}
