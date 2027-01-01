//! A click on a respawn anchor (`RespawnAnchorBlock`): glowstone charges it; charged, it keeps
//! the respawn point in the Nether and blows up anywhere else.

use blazerod_data::{Block, BlockState, Fluid, Item, SoundEvent, properties};
use blazerod_protocol::BlockPos;
use blazerod_text::Text;
use blazerod_world::save::GameType;

use super::explosion::{Interaction, Source};
use super::place::{BLOCKS_SOURCE, Click};
use super::{Game, LEVELS, SHIFT, system_chat};
use crate::block::Direction;
use crate::collision::BlockView;
use crate::fluid::Liquid;
use crate::inventory::{OFFHAND, Slot};
use crate::respawn::RespawnPoint;
use crate::world_change::UPDATE_ALL;

const FULL: u8 = 4;
const POWER: f32 = 5.0;

impl Game {
    /// Whether the clicked block is an anchor which takes the click.
    pub(super) fn use_anchor(&mut self, id: i32, click: Click) -> bool {
        let BlockPos { x, y, z } = click.pos;
        let (Some(playing), Some(state)) =
            (self.players.get(&id), self.chunks.block_state(x, y, z))
        else {
            return false;
        };
        let Some(charges) = state.get(properties::CHARGES) else {
            return false;
        };
        let inventory = playing.player.inventory();
        let selected = usize::from(playing.player.selected_slot);
        let slot = if click.offhand { OFFHAND } else { selected };
        let full_hand = |slot: usize| inventory.slots[slot] != Slot::Empty;
        let fuel = |slot: usize| {
            matches!(&inventory.slots[slot], Slot::Stack(stack)
                if stack.kind.item == Item::GLOWSTONE)
        };
        let sneaks = playing.body.data.flag(SHIFT) && (full_hand(selected) || full_hand(OFFHAND));
        if state.block() != Block::RESPAWN_ANCHOR
            || playing.player.game_mode == GameType::Spectator
            || sneaks
        {
            return false;
        }
        if charges < FULL && fuel(slot) {
            self.charge([x, y, z], state, charges);
            self.use_up(id, slot);
            self.swing_arm(id, click.offhand);
            return true;
        }
        // The off hand charges it after the main one has passed.
        if click.offhand || charges < FULL && fuel(OFFHAND) || charges == 0 {
            return false;
        }
        self.swing_arm_of_all(id, false);
        match LEVELS[self.dimension] {
            "minecraft:the_nether" => self.keep_respawn(id, click.pos),
            _ => self.blow_up_anchor([x, y, z]),
        }
        true
    }

    fn charge(&mut self, pos: [i32; 3], state: BlockState, charges: u8) {
        if let Some(charged) = state.set(properties::CHARGES, charges + 1) {
            self.chunks.change_block(pos, charged, UPDATE_ALL);
        }
        let at = pos.map(|c| f64::from(c) + 0.5);
        let sound = i32::from(SoundEvent::BLOCK_RESPAWN_ANCHOR_CHARGE.id());
        self.play_sound(None, at, sound, BLOCKS_SOURCE, 1.0, 1.0);
    }

    /// The anchor at `position` becomes the respawn point of `id`.
    fn keep_respawn(&mut self, id: i32, position: BlockPos) {
        let Some(playing) = self.players.get_mut(&id) else {
            return;
        };
        let player = &mut playing.player;
        let known = player
            .respawn
            .as_ref()
            .is_some_and(|old| old.dimension == player.dimension && old.position == position);
        if known {
            return;
        }
        player.respawn = Some(RespawnPoint {
            dimension: player.dimension.clone(),
            position,
            yaw: 0.0,
            pitch: 0.0,
            forced: false,
        });
        if let Ok(out) = system_chat(&Text::translatable("block.minecraft.set_spawn")) {
            playing.out.push(out);
        }
        let at = [position.x, position.y, position.z].map(|c| f64::from(c) + 0.5);
        let sound = i32::from(SoundEvent::BLOCK_RESPAWN_ANCHOR_SET_SPAWN.id());
        self.play_sound(None, at, sound, BLOCKS_SOURCE, 1.0, 1.0);
    }

    /// The explosion of a bed or an anchor where it must not be used
    /// (`badRespawnPointExplosion`), `drowned` if water keeps it from taking any block.
    pub(super) fn bad_respawn_blast(&mut self, pos: [i32; 3], drowned: bool) {
        let source = Source {
            kind: Some("minecraft:bad_respawn_point"),
            fire: true,
            drowned,
            ..Source::default()
        };
        let centre = pos.map(|c| f64::from(c) + 0.5);
        self.explode_from(centre, POWER, Interaction::Block, &source);
    }

    /// `explode`: the anchor goes, then an explosion with fire, which water at its sides or over
    /// it keeps from taking any block.
    fn blow_up_anchor(&mut self, pos: [i32; 3]) {
        let [x, y, z] = pos;
        let water = |[x, y, z]: [i32; 3]| {
            let state = self.chunks.block_state(x, y, z);
            let liquid = state.and_then(Liquid::of);
            liquid.filter(|liquid| liquid.fluid == Fluid::WATER)
        };
        // `isWaterThatWouldFlow`.
        let flows = |side: Direction| {
            let at = side.from(pos);
            water(at).is_some_and(|liquid| {
                let source = liquid.amount == 8 && !liquid.falling;
                source || liquid.amount >= 2 && water(Direction::Down.from(at)).is_none()
            })
        };
        let sides = [
            Direction::North,
            Direction::East,
            Direction::South,
            Direction::West,
        ];
        let drowned = sides.into_iter().any(flows) || water([x, y + 1, z]).is_some();
        self.chunks
            .change_block(pos, Block::AIR.default_state(), UPDATE_ALL);
        self.bad_respawn_blast(pos, drowned);
    }
}

#[cfg(test)]
mod tests;
