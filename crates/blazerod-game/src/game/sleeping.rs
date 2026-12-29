//! Lying in a bed and getting up (`LivingEntity.startSleeping` and `stopSleeping`,
//! `ServerPlayer.stopSleepInBed`, `Player.tick`).

use blazerod_data::{Block, BlockState, SoundEvent, properties};
use blazerod_protocol::BlockPos;
use blazerod_protocol::play::entity::{Animate, EntityValue, Pose};
use blazerod_text::Text;
use blazerod_world::save::GameType;

use super::place::BLOCKS_SOURCE;
use super::{Clientbound, Game, VarInt, system_overlay};
use crate::block::Direction;
use crate::collision::BlockView;
use crate::entity_data::{POSE, SLEEPING_POS};
use crate::respawn::stand_up;
use crate::world_change::UPDATE_ALL;

/// `ClientboundAnimatePacket.WAKE_UP`.
const WAKE_UP: u8 = 0;

/// The `sky_light_level` track of the `day` timeline, which multiplies the level of the
/// overworld: ticks of the day and factors, linear in between.
const SKY_LIGHT: [(i64, f32); 4] = [
    (133, 1.0),
    (11_867, 1.0),
    (13_670, 0.266_666_68),
    (22_330, 0.266_666_68),
];

/// `sky_light_level` at `time`, without weather.
fn sky_light(time: i64) -> f32 {
    let time = time.rem_euclid(24_000);
    // The keyframes around it, the first one coming again a day later.
    let next = SKY_LIGHT.iter().position(|&(at, _)| at > time);
    let (mut from, mut to) = match next {
        Some(0) | None => (SKY_LIGHT[3], SKY_LIGHT[0]),
        Some(next) => (SKY_LIGHT[next - 1], SKY_LIGHT[next]),
    };
    if from.0 > time {
        from.0 -= 24_000;
    }
    if to.0 <= time {
        to.0 += 24_000;
    }
    let progress = (time - from.0) as f32 / (to.0 - from.0) as f32;
    15.0 * (from.1 + progress * (to.1 - from.1))
}

/// `calculateLookAtYaw` from `position` to the bed block at `bed`.
pub(super) fn look_at([x, _, z]: [i32; 3], position: [f64; 3]) -> f32 {
    let towards = [
        f64::from(x) + 0.5 - position[0],
        f64::from(z) + 0.5 - position[2],
    ];
    let yaw = towards[1].atan2(towards[0]).to_degrees() as f32 - 90.0;
    (yaw + 540.0).rem_euclid(360.0) - 180.0
}

/// `getSleepHeight`: the top of the shape the sleeper lies on.
fn sleep_height(bed: Block) -> f64 {
    if bed == Block::STRAW_BED {
        0.25
    } else {
        0.5625
    }
}

impl Game {
    /// `Level.isDarkOutside`: a `skyDarken` of 4 or more, by night or in a storm.
    pub(super) fn is_dark(&self) -> bool {
        self.sky_darken() >= 4
    }

    /// `Level.getSkyDarken`: what the night and the weather take off the light of the sky.
    fn sky_darken(&self) -> u8 {
        let level = self.under_weather(sky_light(self.day_time()));
        (15.0 - level) as u8
    }

    /// `getMaxLocalRawBrightness`: the light at a position as it is at this hour.
    pub(super) fn brightness_now(&self, [x, y, z]: [i32; 3]) -> u8 {
        // Where a lamp is brighter than the sky, the second is the whole brightness.
        let day = self.chunks.brightness(x, y, z);
        let lamp = self.chunks.block_light(x, y, z);
        day.saturating_sub(self.sky_darken()).max(lamp)
    }

    /// The time of the day clock, apart from the game time once a night is skipped.
    #[cfg(any(test, feature = "test-support"))]
    pub fn set_day_time(&mut self, time: i64) {
        self.set_clock(super::clock::OVERWORLD_CLOCK, time);
    }

    /// `startSleeping`, in the bed whose head `state` is at `head`.
    pub(super) fn lie_down(&mut self, id: i32, head: [i32; 3], state: BlockState) {
        let [x, y, z] = head;
        if let Some(occupied) = state.set(properties::OCCUPIED, true) {
            self.chunks.change_block(head, occupied, UPDATE_ALL);
        }
        let Some(playing) = self.players.get_mut(&id) else {
            return;
        };
        let bed = BlockPos { x, y, z };
        let player = &mut playing.player;
        player.position = [
            f64::from(x) + 0.5,
            f64::from(y) + sleep_height(state.block()) + 0.125,
            f64::from(z) + 0.5,
        ];
        player.sleeping = Some(bed);
        player.sleep_timer = 0;
        let body = &mut playing.body;
        body.pose = Pose::Sleeping;
        body.data.set(POSE, EntityValue::Pose(Pose::Sleeping));
        body.data
            .set(SLEEPING_POS, EntityValue::OptionalBlockPos(Some(bed)));
        body.moved = true;
        playing.teleport();
        if !self.night.possible()
            && let Ok(message) = system_overlay(&Text::translatable("sleep.not_possible"))
        {
            playing.out.push(message);
        }
    }

    /// The bed at `bed` is left by someone looking at `yaw`: it is free again, a straw one
    /// breaks. Where they then stand and look, if there is still a bed.
    pub(super) fn leave_bed(&mut self, bed: BlockPos, yaw: f32) -> Option<([f64; 3], f32)> {
        let BlockPos { x, y, z } = bed;
        let state = self.chunks.block_state(x, y, z)?;
        let facing = Direction::of(state.get(properties::FACING)?);
        // Only beds have this property together with a facing.
        let free = state.set(properties::OCCUPIED, false)?;
        self.chunks.change_block([x, y, z], free, UPDATE_ALL);
        if state.block() == Block::STRAW_BED {
            let center = [x, y, z].map(|c| f64::from(c) + 0.5);
            let sound = SoundEvent::BLOCK_STRAW_BED_BREAK_LEAVE.id().into();
            self.play_sound(None, center, sound, BLOCKS_SOURCE, 1.0, 1.0);
            let air = Block::AIR.default_state();
            self.chunks.change_block([x, y, z], air, UPDATE_ALL);
        }
        let position =
            stand_up(&self.chunks, [x, y, z], facing, yaw, &self.border).unwrap_or_else(|| {
                // Just above the head of the bed, whatever is there.
                [f64::from(x) + 0.5, f64::from(y) + 1.1, f64::from(z) + 0.5]
            });
        Some((position, look_at([x, y, z], position)))
    }

    /// `stopSleepInBed`: `forced` if the count of ticks starts over.
    pub(super) fn wake(&mut self, id: i32, forced: bool) {
        let Some(playing) = self.players.get(&id) else {
            return;
        };
        let (Some(bed), yaw) = (playing.player.sleeping, playing.player.yaw) else {
            return;
        };
        self.show_to_viewers_and_self(
            id,
            Clientbound::Animate(Animate {
                entity_id: VarInt(id),
                action: WAKE_UP,
            }),
        );
        let up = self.leave_bed(bed, yaw);
        let Some(playing) = self.players.get_mut(&id) else {
            return;
        };
        let player = &mut playing.player;
        if let Some((position, yaw)) = up {
            (player.position, player.yaw, player.pitch) = (position, yaw, 0.0);
        }
        player.sleeping = None;
        player.sleep_timer = if forced { 0 } else { 100 };
        let body = &mut playing.body;
        body.pose = Pose::Standing;
        body.data.set(POSE, EntityValue::Pose(Pose::Standing));
        body.data
            .set(SLEEPING_POS, EntityValue::OptionalBlockPos(None));
        body.moved = true;
        playing.teleport();
    }

    /// The part of `Player.tick` and `LivingEntity.tick` about sleep.
    pub(super) fn tick_sleepers(&mut self) {
        let dark = self.is_dark();
        for id in self.ids() {
            let Some(playing) = self.players.get_mut(&id) else {
                continue;
            };
            let player = &mut playing.player;
            let Some(BlockPos { x, y, z }) = player.sleeping else {
                // Any short of a file: vanilla counts in an `int`.
                player.sleep_timer = match player.sleep_timer {
                    timer @ 1..109 => timer + 1,
                    timer @ ..=0 => timer,
                    _ => 0,
                };
                continue;
            };
            player.sleep_timer = player.sleep_timer.saturating_add(1).min(100);
            let gone = player.health <= 0.0 || player.game_mode == GameType::Spectator;
            // A bed block still there, and whole enough to lie on.
            let lost = self.chunks.block_state(x, y, z).is_some_and(|state| {
                state.block().interaction() != "AbstractBedBlock"
                    || state.block() == Block::STRAW_BED
                        && super::beds::other_half(&self.chunks, [x, y, z], state).is_none()
            });
            if !dark {
                self.wake(id, false);
            } else if gone || lost {
                self.wake(id, true);
            }
        }
    }
}

#[cfg(test)]
pub(super) mod tests;
