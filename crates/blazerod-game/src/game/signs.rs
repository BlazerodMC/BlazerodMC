//! Signs (`SignBlock` and `SignBlockEntity`): a click with a dye, an ink sac or a comb, the
//! editor and what comes back from it, and the commands of a waxed sign.

use blazerod_data::{BlockState, Item, SoundEvent, properties};
use blazerod_nbt::Tag;
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::clientbound::{
    BlockEntityData, BlockUpdate, OpenSignEditor, SignSide,
};
use blazerod_protocol::play::serverbound::Direction as Face;
use blazerod_protocol::{BlockPos, VarInt};
use blazerod_text::{Color, Text};
use blazerod_world::save::GameType;

use super::place::{BLOCKS_SOURCE, Click};
use super::{Game, Out, SHIFT, encoded, system_overlay};
use crate::inventory::{OFFHAND, Slot};
use crate::sign::{self, LINES, Sign, SignText};

/// `LevelEvent.PARTICLES_AND_SOUND_WAX_ON`.
const WAXED_PARTICLES: i32 = 3003;
/// How far beyond their reach somebody may still be writing.
const EDITOR_BUFFER: f64 = 4.0;
/// The letters of a dye's name which are not its colour.
const DYE: &str = "_dye";

/// Whether the face is one of the two the sign's text is on.
fn along(facing: properties::Facing, face: Face) -> bool {
    use properties::Facing;
    matches!(
        (facing, face),
        (Facing::North | Facing::South, Face::North | Face::South)
            | (Facing::West | Facing::East, Face::West | Face::East)
    )
}

/// The angle of `degrees` between -180 and 180 (`Mth.wrapDegrees`).
fn wrapped(degrees: f32) -> f32 {
    let turned = degrees % 360.0;
    if turned >= 180.0 {
        turned - 360.0
    } else if turned < -180.0 {
        turned + 360.0
    } else {
        turned
    }
}

/// Whether somebody at `position` reads the front of the sign `state` at `pos`
/// (`getSlotPlayerIsFacing`): within a quarter turn of where it faces, seen from the
/// middle of its board.
fn faces_front(state: BlockState, pos: BlockPos, position: [f64; 3]) -> bool {
    use properties::Facing;
    let facing = state.get(properties::FACING);
    let yaw = match (facing, state.get(properties::ROTATION)) {
        (Some(Facing::West), _) => 90.0,
        (Some(Facing::North), _) => 180.0,
        (Some(Facing::East), _) => 270.0,
        (Some(_), _) => 0.0,
        (None, turn) => f32::from(turn.unwrap_or(0)) * 22.5,
    };
    // The board of a wall sign is against the wall, the others in the middle.
    let wall =
        sign::kind(state.block()).is_some_and(|_| state.block().placement() == "WallSignBlock");
    let near = 1.0 / 16.0;
    let [x, z] = match facing.filter(|_| wall) {
        Some(Facing::North) => [0.5, 1.0 - near],
        Some(Facing::South) => [0.5, near],
        Some(Facing::West) => [1.0 - near, 0.5],
        Some(Facing::East) => [near, 0.5],
        _ => [0.5, 0.5],
    };
    let dx = position[0] - (f64::from(pos.x) + x);
    let dz = position[2] - (f64::from(pos.z) + z);
    #[allow(clippy::cast_possible_truncation)]
    let towards = (dz.atan2(dx) * f64::from(180.0_f32) / std::f64::consts::PI) as f32 - 90.0;
    wrapped(towards - yaw).abs() <= 90.0
}

/// `tryApplyToSign`: what the item does to a side, with the sound of it. `None` if it does
/// nothing, which opens the editor instead.
fn applied(item: Item, dye: Option<&str>, held: &mut Sign, front: bool) -> Option<SoundEvent> {
    // A comb waxes any sign, even an empty one.
    if item == Item::HONEYCOMB {
        held.waxed = true;
        return Some(SoundEvent::ITEM_HONEYCOMB_WAX_ON);
    }
    let side = held.side(front);
    if !side.has_message() {
        return None;
    }
    if item == Item::GLOW_INK_SAC || item == Item::INK_SAC {
        let glowing = item == Item::GLOW_INK_SAC;
        if side.glowing == glowing {
            return None;
        }
        side.glowing = glowing;
        return Some(if glowing {
            SoundEvent::ITEM_GLOW_INK_SAC_USE
        } else {
            SoundEvent::ITEM_INK_SAC_USE
        });
    }
    let color = SignText::color_named(dye?)?;
    if side.color == color {
        return None;
    }
    side.color = color;
    Some(SoundEvent::ITEM_DYE_USE)
}

/// What a click on a sign comes to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Clicked {
    /// The sign answered.
    Taken,
    /// The item is used as on any block.
    Passed,
}

impl Game {
    /// `useItemOn` then `useWithoutItem` of a sign. A player who sneaks with something in
    /// either hand, and a spectator, get nothing from it.
    pub(super) fn click_sign(&mut self, id: i32, click: Click) -> Clicked {
        let pos = click.pos;
        let at = [pos.x, pos.y, pos.z];
        let Some(playing) = self.players.get(&id) else {
            return Clicked::Passed;
        };
        let Some(state) = self.chunks.block_state(pos.x, pos.y, pos.z) else {
            return Clicked::Passed;
        };
        let inventory = playing.player.inventory();
        let selected = usize::from(playing.player.selected_slot);
        let holds = [selected, OFFHAND]
            .iter()
            .any(|&slot| inventory.slots[slot] != Slot::Empty);
        let sneaks = playing.body.data.flag(SHIFT) && holds;
        if sign::kind(state.block()).is_none()
            || playing.player.game_mode == GameType::Spectator
            || sneaks
        {
            return Clicked::Passed;
        }
        let slot = if click.offhand { OFFHAND } else { selected };
        let stack = match &inventory.slots[slot] {
            Slot::Stack(stack) => Some(stack),
            _ => None,
        };
        let item = stack.map(|stack| stack.kind.item);
        // Its colour is the component of the stack, by default that of its name.
        let dye = stack
            .filter(|s| s.kind.item.name().ends_with(DYE))
            .and_then(|stack| match stack.patch("dye") {
                Some(Some(Tag::String(color))) => Some(color.to_string_lossy().into_owned()),
                Some(_) => None,
                None => {
                    let name = stack.kind.item.name().strip_suffix(DYE)?;
                    Some(name.trim_start_matches("minecraft:").to_owned())
                }
            });
        let may_build = playing.player.abilities.may_build;
        let consumes = !playing.player.abilities.instabuild;
        let entry = self.chunks.block_entity(at);
        let mut held = entry.map(Sign::read).unwrap_or_default();
        let front = faces_front(state, pos, playing.player.position);
        let others = self
            .chunks
            .sign_editors
            .get(&at)
            .is_some_and(|&by| by != id);

        // Another hanging sign goes under this one, or beside its plank.
        let hanging = item.is_some_and(|item| {
            item.block_item()
                .is_some_and(|b| b.class == "HangingSignItem")
        });
        let chains = match state.block().placement() {
            "CeilingHangingSignBlock" => click.face == Face::Down,
            "WallHangingSignBlock" => !state
                .get(properties::FACING)
                .is_some_and(|facing| along(facing, click.face)),
            _ => false,
        };
        let commands = held.waxed && !held.side(front).clicks().1.is_empty();
        if hanging && chains && !commands {
            return Clicked::Passed;
        }

        let applicator = item.filter(|&item| {
            dye.is_some() || [Item::HONEYCOMB, Item::INK_SAC, Item::GLOW_INK_SAC].contains(&item)
        });
        if let Some(item) = applicator
            && may_build
            && !held.waxed
            && !others
            && let Some(sound) = applied(item, dye.as_deref(), &mut held, front)
        {
            self.chunks.write_sign(at, &held);
            if item == Item::HONEYCOMB {
                self.level_event(WAXED_PARTICLES, at, 0);
            }
            self.sign_sound(at, sound);
            self.sign_clicked(id, pos, &mut held, front);
            if consumes && let Some(playing) = self.players.get_mut(&id) {
                playing.player.inventory_mut().take_one(slot);
                playing.body.equipment.touch();
            }
            self.swing_arm(id, click.offhand);
            return Clicked::Taken;
        }
        if click.offhand {
            return Clicked::Passed;
        }
        let ran = self.sign_clicked(id, pos, &mut held, front);
        if held.waxed {
            self.sign_sound(at, SoundEvent::BLOCK_SIGN_WAXED_INTERACT_FAIL);
        } else if !ran {
            if others || !may_build || !held.side(front).editable() {
                return Clicked::Passed;
            }
            self.open_sign(id, at, front);
        }
        self.swing_arm_of_all(id, false);
        Clicked::Taken
    }

    fn sign_sound(&mut self, at: [i32; 3], sound: SoundEvent) {
        let middle = at.map(|c| f64::from(c) + 0.5);
        let sound = i32::from(sound.id());
        self.play_sound(None, middle, sound, BLOCKS_SOURCE, 1.0, 1.0);
    }

    /// `executeClickCommandsIfPresent`: whether the side has a click at all. The commands run
    /// only with `allow_op_features`, at the level of a game master, in the name of the
    /// player and from the sign, and say nothing.
    fn sign_clicked(&mut self, id: i32, pos: BlockPos, held: &mut Sign, front: bool) -> bool {
        let (any, commands) = held.side(front).clicks();
        if held.op {
            for command in commands {
                let middle = [pos.x, pos.y, pos.z].map(|c| f64::from(c) + 0.5);
                self.sign_command(id, middle, &command);
            }
        } else if any {
            let message = Text::translatable("sign.click_actions_disabled").color(Color::RED);
            if let Some(playing) = self.players.get_mut(&id)
                && let Ok(out) = system_overlay(&message)
            {
                playing.out.push(out);
            }
        }
        any
    }

    /// `openTextEdit`: the sign is the player's to write on, and the editor opens on the
    /// block as it is.
    pub(super) fn open_sign(&mut self, id: i32, at @ [x, y, z]: [i32; 3], front: bool) {
        let Some(state) = self.chunks.block_state(x, y, z) else {
            return;
        };
        let position = BlockPos { x, y, z };
        self.chunks.sign_editors.insert(at, id);
        let side = if front {
            SignSide::Front
        } else {
            SignSide::Back
        };
        let Some(playing) = self.players.get_mut(&id) else {
            return;
        };
        playing.send(&Clientbound::BlockUpdate(BlockUpdate {
            position,
            state: VarInt(state.id().into()),
        }));
        playing.send(&Clientbound::OpenSignEditor(OpenSignEditor {
            position,
            side,
        }));
    }

    /// `setPlacedBy` of a sign: a new one opens its front.
    pub(super) fn sign_placed(&mut self, id: i32, at: [i32; 3]) {
        let Some(held) = self.chunks.block_entity(at).map(Sign::read) else {
            return;
        };
        let [x, y, z] = at;
        let sign = self
            .chunks
            .block_state(x, y, z)
            .is_some_and(|state| sign::kind(state.block()).is_some());
        if sign && !held.waxed && held.front.editable() {
            self.open_sign(id, at, true);
        }
    }

    /// `handleSignUpdate`: the text of a side, from whoever was given the editor. Chat
    /// filtering is not done: the text is what was typed, without formatting codes.
    pub(super) fn sign_update(
        &mut self,
        id: i32,
        position: BlockPos,
        lines: &[String; LINES],
        front: bool,
    ) {
        let Some(playing) = self.players.get_mut(&id) else {
            return;
        };
        playing.acted();
        let at = [position.x, position.y, position.z];
        let [x, y, z] = at;
        let sign = self
            .chunks
            .block_state(x, y, z)
            .is_some_and(|state| sign::kind(state.block()).is_some());
        if !sign {
            return;
        }
        let entry = self.chunks.block_entity(at);
        let mut held = entry.map(Sign::read).unwrap_or_default();
        if held.waxed || self.chunks.sign_editors.get(&at) != Some(&id) {
            // Not a warning: a client could fill the log with it.
            log::debug!("A player tried to change a sign which was not theirs to write on");
            return;
        }
        let side = held.side(front);
        *side = side.typed(lines);
        self.chunks.sign_editors.remove(&at);
        self.chunks.write_sign(at, &held);
    }

    /// `clearInvalidPlayerWhoMayEdit`: who has left, or gone too far, writes no more.
    pub(super) fn tick_sign_editors(&mut self) {
        let players = &self.players;
        self.chunks.sign_editors.retain(|&[x, y, z], id| {
            let pos = BlockPos { x, y, z };
            players
                .get(id)
                .is_some_and(|playing| playing.in_range(pos, EDITOR_BUFFER))
        });
    }

    /// `block_entity_data` of the sign at `at`, if there is one.
    pub(super) fn sign_data(&self, at @ [x, y, z]: [i32; 3]) -> Option<Out> {
        let state = self.chunks.block_state(x, y, z)?;
        let kind = sign::kind(state.block())?;
        let tag = Some(sign::update_tag(self.chunks.block_entity(at)?));
        let position = BlockPos { x, y, z };
        let data = BlockEntityData {
            position,
            kind,
            tag,
        };
        encoded(&Clientbound::BlockEntityData(data)).ok()
    }
}

#[cfg(test)]
mod tests;
