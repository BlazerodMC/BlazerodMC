//! What is laid on water (`PlaceOnFluidBlockItem`): lily pads and frogspawn. A click on a
//! block passes them by; the use which follows aims through the air at a source.

use blazerod_data::Item;
use blazerod_protocol::BlockPos;
use blazerod_protocol::play::serverbound::Direction as Face;
use blazerod_world::save::GameType;

use super::buckets::{CREATIVE_RANGE, RANGE, view};
use super::place::Click;
use super::{Game, Playing};
use crate::block::Direction;
use crate::collision::BlockView;
use crate::inventory::{OFFHAND, Slot};
use crate::raycast;

pub(super) fn floats(item: Item) -> bool {
    item == Item::LILY_PAD || item == Item::FROGSPAWN
}

impl Playing {
    /// The inventory slot of this hand, if it holds something which is laid on water.
    pub(super) fn floating_slot(&self, offhand: bool) -> Option<usize> {
        let slot = match offhand {
            true => OFFHAND,
            false => usize::from(self.player.selected_slot),
        };
        let held = &self.player.inventory().slots[slot];
        matches!(held, Slot::Stack(stack) if floats(stack.kind.item)).then_some(slot)
    }
}

impl Game {
    /// `PlaceOnFluidBlockItem.use`: placed as by a click on the face aimed at, one block higher.
    pub(super) fn lay_on_water(&mut self, id: i32, offhand: bool) {
        let Some(playing) = self.players.get(&id) else {
            return;
        };
        let Some(slot) = playing.floating_slot(offhand) else {
            return;
        };
        let creative = playing.player.game_mode == GameType::Creative;
        let range = RANGE + if creative { CREATIVE_RANGE } else { 0.0 };
        let [x, y, z] = playing.player.position;
        let eye = [x, y + f64::from(playing.size().eye), z];
        let towards = view(playing.player.yaw, playing.player.pitch);
        let to = std::array::from_fn(|i| eye[i] + towards[i] * range);
        let Some(hit) = raycast::clip(&self.chunks, eye, to, true) else {
            return;
        };
        let [x, y, z] = hit.pos;
        let face = match hit.face {
            Direction::Down => Face::Down,
            Direction::Up => Face::Up,
            Direction::North => Face::North,
            Direction::South => Face::South,
            Direction::West => Face::West,
            Direction::East => Face::East,
        };
        let click = Click {
            pos: BlockPos {
                x,
                y: y.saturating_add(1),
                z,
            },
            face,
            cursor: [0.5; 3],
            offhand,
        };
        let Some(chunk) = self.chunks.get(super::prediction::chunk_of(click.pos)) else {
            return;
        };
        let min = chunk.chunk.min_y();
        let max = min + chunk.chunk.sections().len() as i32 * 16 - 1;
        if click.pos.y > max {
            return self.build_limit(id, "build.tooHigh", max);
        }
        if self.border.holds_block(x, z) && self.chunks.block_state(x, y, z).is_some() {
            self.try_place(id, click, slot, min..=max);
        }
    }
}
