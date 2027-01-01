//! A bed clicked (`AbstractBedBlock.useWithoutItem`, `ServerPlayer.startSleepInBed`), the respawn
//! point it sets and what refuses the sleep.

use blazerod_data::{Block, BlockState, SoundEvent, properties};
use blazerod_protocol::BlockPos;
use blazerod_text::Text;
use blazerod_world::ChunkPos;
use blazerod_world::save::GameType;

use super::place::{BLOCKS_SOURCE, Click};
use super::sleeping::look_at;
use super::{Game, LEVELS, MAX_CHUNK, Playing, SHIFT, chunk_of, system_chat, system_overlay};
use crate::block::Direction;
use crate::collision::BlockView;
use crate::inventory::{OFFHAND, Slot};
use crate::respawn::{RespawnPoint, stand_up, stand_up_by_anchor};
use crate::world_change::UPDATE_ALL;

/// The other half of the bed `state` at `pos`, if it is there.
pub(super) fn other_half(
    view: &impl BlockView,
    pos: [i32; 3],
    state: BlockState,
) -> Option<([i32; 3], BlockState)> {
    let facing = Direction::of(state.get(properties::FACING)?);
    let part = state.get(properties::PART)?;
    let towards = match part {
        properties::Part::Foot => facing,
        properties::Part::Head => facing.opposite(),
    };
    let at = towards.from(pos);
    let other = view.block_state(at[0], at[1], at[2])?;
    let pair = other.block() == state.block() && other.get(properties::PART) != Some(part);
    pair.then_some((at, other))
}

impl Game {
    /// Whether the clicked block is a bed which takes the click.
    pub(super) fn use_bed(&mut self, id: i32, click: Click) -> bool {
        let BlockPos { x, y, z } = click.pos;
        let (Some(playing), Some(mut state)) =
            (self.players.get(&id), self.chunks.block_state(x, y, z))
        else {
            return false;
        };
        let inventory = playing.player.inventory();
        let selected = usize::from(playing.player.selected_slot);
        let holds = [selected, OFFHAND]
            .iter()
            .any(|&slot| inventory.slots[slot] != Slot::Empty);
        if state.block().interaction() != "AbstractBedBlock"
            || playing.player.game_mode == GameType::Spectator
            || click.offhand
            || playing.body.data.flag(SHIFT) && holds
        {
            return false;
        }
        let mut pos = [x, y, z];
        let Some((other, other_state)) = other_half(&self.chunks, pos, state) else {
            return true;
        };
        if state.get(properties::PART) != Some(properties::Part::Head) {
            (pos, state) = (other, other_state);
        }
        // `bed_rule` and `straw_bed_rule` of the Nether and of the End: `destroy_on_use`.
        if LEVELS[self.dimension] != super::OVERWORLD {
            self.swing_arm_of_all(id, false);
            self.destroy_bed(pos, state);
            return true;
        }
        let dark = self.is_dark();
        // `SUCCESS_SERVER`: the client does not swing by itself.
        self.swing_arm_of_all(id, false);
        // A villager in the bed is turned out of it, and no more is done or said.
        if state.get(properties::OCCUPIED) == Some(true) && self.kick_sleeper(pos) {
            return true;
        }
        let Some(playing) = self.players.get_mut(&id) else {
            return true;
        };
        let entered = if state.get(properties::OCCUPIED) == Some(true) {
            Err(Some("block.minecraft.bed.occupied"))
        } else {
            enter_bed(&self.chunks, playing, pos, state, dark)
        };
        match entered {
            Ok(()) => self.lie_down(id, pos, state),
            Err(Some(problem)) => {
                if let Ok(out) = system_overlay(&Text::translatable(problem)) {
                    playing.out.push(out);
                }
            }
            Err(None) => {}
        }
        true
    }

    /// `destroyOnUse` of the bed with its head at `pos`: a straw bed falls apart, any other
    /// blows up.
    fn destroy_bed(&mut self, pos: [i32; 3], state: BlockState) {
        let air = Block::AIR.default_state();
        if state.block() == Block::STRAW_BED {
            let at = pos.map(|c| f64::from(c) + 0.5);
            let sound = i32::from(SoundEvent::BLOCK_STRAW_BED_BREAK_LEAVE.id());
            self.play_sound(None, at, sound, BLOCKS_SOURCE, 1.0, 1.0);
            self.chunks.change_block(pos, air, UPDATE_ALL);
            return;
        }
        let foot = other_half(&self.chunks, pos, state);
        self.chunks.change_block(pos, air, UPDATE_ALL);
        // The update of the head's place has taken the foot in most cases.
        if let Some((foot, _)) = foot {
            let [x, y, z] = foot;
            let there = self.chunks.block_state(x, y, z);
            if there.is_some_and(|there| there.block() == state.block()) {
                self.chunks.change_block(foot, air, UPDATE_ALL);
            }
        }
        self.bad_respawn_blast(pos, false);
    }

    /// The chunks a respawn of `id` looks at: those of its point, if it has one here.
    pub(super) fn respawn_chunk(&self, id: i32) -> Option<ChunkPos> {
        let point = self.players.get(&id)?.player.respawn.as_ref()?;
        let BlockPos { x, z, .. } = point.position;
        // Out of the world there is nothing to load (`Level.isInValidBounds`).
        let inside = [x, z].iter().all(|c| (c >> 4).abs() <= MAX_CHUNK);
        let served = point.dimension.as_str() == LEVELS[self.dimension];
        (served && inside).then(|| chunk_of([x.into(), 0.0, z.into()]))
    }

    /// `findRespawnAndUseSpawnBlock`: where the point of `id` brings them, with their yaw and
    /// pitch. `Err` if they have a point which gives nowhere to stand.
    pub(super) fn respawn_beside(&mut self, id: i32) -> Result<Option<([f64; 3], f32, f32)>, ()> {
        let Some(playing) = self.players.get(&id) else {
            return Ok(None);
        };
        let Some(point) = playing.player.respawn.clone() else {
            return Ok(None);
        };
        // Of a dimension which cannot be reached: the point stays for the day it is.
        let here = LEVELS[self.dimension];
        if point.dimension.as_str() != here {
            return Ok(None);
        }
        let BlockPos { x, y, z } = point.position;
        let state = self.chunks.block_state(x, y, z).ok_or(())?;
        let block = state.block();
        // `RESPAWN_ANCHOR_WORKS`: in the Nether alone, and with a charge unless forced.
        let charges = state.get(properties::CHARGES);
        if let Some(charges) = charges.filter(|&charges| point.forced || charges > 0)
            && block == blazerod_data::Block::RESPAWN_ANCHOR
            && here == "minecraft:the_nether"
        {
            let position = stand_up_by_anchor(&self.chunks, [x, y, z], &self.border).ok_or(())?;
            if !point.forced
                && let Some(spent) = state.set(properties::CHARGES, charges - 1)
            {
                self.chunks.change_block([x, y, z], spent, UPDATE_ALL);
            }
            return Ok(Some((position, look_at([x, y, z], position), 0.0)));
        }
        // The straw bed never sets the point, and beds work in the overworld alone.
        if block.shape_update() == "AbstractBedBlock"
            && block != blazerod_data::Block::STRAW_BED
            && here == super::OVERWORLD
        {
            let facing = state.get(properties::FACING).ok_or(())?;
            let facing = Direction::of(facing);
            let position =
                stand_up(&self.chunks, [x, y, z], facing, point.yaw, &self.border).ok_or(())?;
            return Ok(Some((position, look_at([x, y, z], position), 0.0)));
        }
        if !point.forced {
            return Err(());
        }
        let free = |y| {
            let state = self.chunks.block_state(x, y, z);
            state.is_some_and(BlockState::possible_to_respawn_in)
        };
        // `above`, at the top of the numbers: out of the world, hence free, as in vanilla.
        if free(y) && free(y.saturating_add(1)) {
            let position = [f64::from(x) + 0.5, f64::from(y) + 0.1, f64::from(z) + 0.5];
            return Ok(Some((position, point.yaw, point.pitch)));
        }
        Err(())
    }
}

/// What keeps a sleeper at `position` out of the bed whose head is at `pos` (`bedInRange`,
/// `bedBlocked`).
fn unreachable(
    view: &impl BlockView,
    position: [f64; 3],
    pos: [i32; 3],
    facing: Direction,
) -> Option<&'static str> {
    let foot = facing.opposite().from(pos);
    let reachable = |[x, y, z]: [i32; 3]| {
        let [px, py, pz] = position;
        (px - f64::from(x) - 0.5).abs() <= 3.0
            && (py - f64::from(y)).abs() <= 2.0
            && (pz - f64::from(z) - 0.5).abs() <= 3.0
    };
    if !reachable(pos) && !reachable(foot) {
        return Some("block.minecraft.bed.too_far_away");
    }
    let blocked = |at: [i32; 3]| {
        let [x, y, z] = Direction::Up.from(at);
        view.block_state(x, y, z)
            .is_some_and(BlockState::suffocating)
    };
    (blocked(pos) || blocked(foot)).then_some("block.minecraft.bed.obstructed")
}

/// `startSleepInBed` up to lying down, the head of the bed being at `pos`. What is told if it
/// refuses.
fn enter_bed(
    view: &impl BlockView,
    playing: &mut Playing,
    pos: [i32; 3],
    state: BlockState,
    dark: bool,
) -> Result<(), Option<&'static str>> {
    let facing = state.get(properties::FACING).ok_or(None)?;
    let facing = Direction::of(facing);
    let player = &mut playing.player;
    if player.health <= 0.0 || player.sleeping.is_some() {
        return Err(None);
    }
    if let Some(problem) = unreachable(view, player.position, pos, facing) {
        return Err(Some(problem));
    }
    // A straw bed never sets the point (`straw_bed_rule`).
    if state.block() != blazerod_data::Block::STRAW_BED {
        set_point(playing, pos);
    }
    if !dark {
        return Err(Some("block.minecraft.bed.no_sleep"));
    }
    // Monsters within 8 x 5 x 8 would refuse here, except in creative (`NOT_SAFE`,
    // `block.minecraft.bed.not_safe`): there are none.
    Ok(())
}

/// `setRespawnPosition` of a bed.
fn set_point(playing: &mut Playing, pos: [i32; 3]) {
    let player = &mut playing.player;
    let [x, y, z] = pos;
    let point = RespawnPoint {
        dimension: player.dimension.clone(),
        position: BlockPos { x, y, z },
        // `RespawnData.of`: `wrapDegrees` and the pitch within its range.
        yaw: (player.yaw % 360.0 + 540.0) % 360.0 - 180.0,
        pitch: player.pitch.clamp(-90.0, 90.0),
        forced: false,
    };
    let known = player
        .respawn
        .as_ref()
        .is_some_and(|old| old.dimension == point.dimension && old.position == point.position);
    player.respawn = Some(point);
    if !known && let Ok(out) = system_chat(&Text::translatable("block.minecraft.set_spawn")) {
        playing.out.push(out);
    }
}

#[cfg(test)]
mod tests;
