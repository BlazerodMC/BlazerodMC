//! Signals (`SignalGetter`), and what the blocks of redstone do with them.
//!
//! A `towards` is the side of the reader where the block read is, as vanilla passes it: a lever
//! standing on a block is read from that block with `Up`. A chunk which is not loaded gives no
//! signal, where vanilla loads it. The sources so far: levers, buttons, blocks of redstone,
//! torches, wire, pressure plates and repeaters.

use blazerod_data::{Block, BlockState, Plate, properties};
use blazerod_world::ticks::NORMAL_PRIORITY;

use super::Direction;
use super::piston;
use super::rail;
use super::used::Used;

mod analog;
mod diode;
mod observer;
mod openable;
mod sensors;
pub(crate) use sensors::{ARROW_ON_TARGET, OTHER_ON_TARGET};
mod torch;
mod tripwire;
mod wire;
use crate::collision::BlockView;
use crate::loaded_chunks::LoadedChunks;
use crate::loaded_chunks::STOP_MUSIC;
use crate::world_change::{UPDATE_ALL, UPDATE_CLIENTS, UPDATE_KNOWN_SHAPE};
pub(crate) use analog::has_analog;
pub(crate) use diode::{holds_diode, locked};
pub(crate) use observer::{PULSE, is_observer};
pub(crate) use tripwire::connects as string_connects;
pub(crate) use wire::{holds_wire, placed as placed_wire, shape as wire_shape};

/// The strongest signal.
pub(crate) const MAX_SIGNAL: u8 = 15;
/// The game ticks a lamp stays lit once nothing powers it.
const LAMP_DELAY: i32 = 4;
/// The game ticks a struck lightning rod stays powered.
const ROD_DELAY: i32 = 8;
/// `LevelEvent.PARTICLES_ELECTRIC_SPARK`, its data being the axis of the rod.
const SPARKS: i32 = 3002;

/// Whether `state` is a lightning rod, of any copper.
pub(crate) fn is_lightning_rod(state: BlockState) -> bool {
    matches!(
        state.block().class(),
        "LightningRodBlock" | "WeatheringLightningRodBlock"
    )
}

/// A rod which was just struck.
fn is_on_rod(state: BlockState) -> bool {
    is_lightning_rod(state) && state.get(properties::POWERED) == Some(true)
}

/// Whether `state` is a lever or a button, and which side of it its support is not on
/// (`getConnectedDirection`).
fn switch_front(state: BlockState) -> Option<Direction> {
    if !matches!(state.block().interaction(), "LeverBlock" | "ButtonBlock") {
        return None;
    }
    Some(match state.get(properties::FACE)? {
        properties::Face::Floor => Direction::Up,
        properties::Face::Ceiling => Direction::Down,
        properties::Face::Wall => Direction::of(state.get(properties::FACING)?),
    })
}

fn is_on_switch(state: BlockState) -> bool {
    switch_front(state).is_some() && state.get(properties::POWERED) == Some(true)
}

/// Whether `state` is a source which may be giving a signal not known here yet: one which
/// says neither that it is not powered, nor that its power is 0, nor that it has no record.
fn unknown_source(state: BlockState) -> bool {
    let known = wire::is_wire(state)
        || torch::is_torch(state)
        || state.block().class() == "PoweredBlock"
        || switch_front(state).is_some()
        || plate_signal(state).is_some()
        || rail::signal(state).is_some()
        || diode::is_diode(state)
        || observer::is_observer(state)
        || keeps_its_power(state)
        || is_hook(state)
        || is_lightning_rod(state)
        || state.block() == Block::LECTERN
        || state.block() == Block::JUKEBOX;
    let quiet =
        state.get(properties::POWERED) == Some(false) || state.get(properties::POWER) == Some(0);
    state.signal_source() && !known && !quiet
}

/// Whether such a source is near enough to `pos` to power it.
pub(super) fn unknown_reaches(view: &impl BlockView, pos: [i32; 3]) -> bool {
    let unknown = |at| state_at(view, at).is_some_and(unknown_source);
    Direction::ALL.into_iter().any(|towards| {
        let next = towards.from(pos);
        let beyond = || {
            Direction::ALL
                .into_iter()
                .any(|side| unknown(side.from(next)))
        };
        unknown(next) || state_at(view, next).is_some_and(|s| s.redstone_conductor()) && beyond()
    })
}

/// What the pressure plate `state` gives, `None` if it is not one.
pub(crate) fn plate_signal(state: BlockState) -> Option<u8> {
    let plate = state.block().opening()?.plate?;
    match plate {
        Plate::Weighted(_) => state.get(properties::POWER),
        Plate::Everything | Plate::Mobs => {
            Some(u8::from(state.get(properties::POWERED)?) * MAX_SIGNAL)
        }
    }
}

/// A target and a daylight detector give the `power` of their state to every side.
fn keeps_its_power(state: BlockState) -> bool {
    matches!(state.block(), Block::TARGET | Block::DAYLIGHT_DETECTOR)
}

fn is_hook(state: BlockState) -> bool {
    state.block() == Block::TRIPWIRE_HOOK
}

/// A lectern whose page was just turned.
fn is_on_lectern(state: BlockState) -> bool {
    state.block() == Block::LECTERN && state.get(properties::POWERED) == Some(true)
}

/// Whether `state` is a hook with something in its string.
fn is_on_hook(state: BlockState) -> bool {
    is_hook(state) && state.get(properties::POWERED) == Some(true)
}

/// `getSignal` of a source other than wire.
fn own_signal(state: BlockState, towards: Direction) -> u8 {
    if torch::is_torch(state) {
        return torch::own_signal(state, towards);
    }
    if diode::is_repeater(state) {
        return diode::own_signal(state, towards);
    }
    if observer::is_observer(state) {
        return observer::own_signal(state, towards);
    }
    if let Some(signal) = plate_signal(state).or_else(|| rail::signal(state)) {
        return signal;
    }
    if keeps_its_power(state) {
        return state.get(properties::POWER).unwrap_or(0);
    }
    let gives = state.block().class() == "PoweredBlock"
        || is_on_switch(state)
        || is_on_hook(state)
        || is_on_lectern(state)
        || is_on_rod(state);
    if gives { MAX_SIGNAL } else { 0 }
}

/// `getDirectSignal`: what the block gives to the one it powers through (strong power).
fn direct_signal(state: BlockState, towards: Direction) -> u8 {
    if torch::is_torch(state) {
        return torch::direct_signal(state, towards);
    }
    if diode::is_repeater(state) {
        return diode::own_signal(state, towards);
    }
    if observer::is_observer(state) {
        return observer::own_signal(state, towards);
    }
    // A plate powers the block it lies on, and so does a detector rail.
    if let Some(signal) = plate_signal(state).or_else(|| rail::signal(state)) {
        return if towards == Direction::Up { signal } else { 0 };
    }
    // A hook powers what it hangs on, as a switch does.
    let hook =
        is_on_hook(state) && state.get(properties::FACING).map(Direction::of) == Some(towards);
    let gives = hook
        || is_on_switch(state) && switch_front(state) == Some(towards)
        // A lectern powers what it stands on, and a rod too.
        || is_on_lectern(state) && towards == Direction::Up
        || is_on_rod(state) && state.get(properties::FACING).map(Direction::of) == Some(towards);
    if gives { MAX_SIGNAL } else { 0 }
}

fn state_at(view: &impl BlockView, [x, y, z]: [i32; 3]) -> Option<BlockState> {
    view.block_state(x, y, z)
}

/// What a comparator at `at` gives: what it was left giving, out of its output side.
fn comparator_signal(
    view: &impl BlockView,
    at: [i32; 3],
    state: BlockState,
    towards: Direction,
) -> u8 {
    if diode::gives(state, towards) {
        view.comparator_output(at)
    } else {
        0
    }
}

/// `getDirectSignal` of the block at `at`, wire aside.
fn direct_at(view: &impl BlockView, at: [i32; 3], state: BlockState, towards: Direction) -> u8 {
    if diode::is_comparator(state) {
        comparator_signal(view, at, state, towards)
    } else {
        direct_signal(state, towards)
    }
}

/// `getDirectSignalTo`: the strong power the block at `pos` gets, from wire too if `wires`.
fn direct_signal_to(view: &impl BlockView, pos: [i32; 3], wires: bool) -> u8 {
    let given = |towards: Direction| {
        let at = towards.from(pos);
        state_at(view, at).map_or(0, |state| match wire::is_wire(state) {
            true if wires => wire::signal(view, at, state, towards),
            true => 0,
            false => direct_at(view, at, state, towards),
        })
    };
    Direction::ALL.into_iter().map(given).max().unwrap_or(0)
}

/// `getSignal`: what the block at `pos` gives, a conductor giving on the strong power it gets.
/// Without `wires`, wire gives nothing (`shouldSignal`).
pub(super) fn signal(view: &impl BlockView, pos: [i32; 3], towards: Direction, wires: bool) -> u8 {
    let Some(state) = state_at(view, pos) else {
        return 0;
    };
    let own = match wire::is_wire(state) {
        true if wires => wire::signal(view, pos, state, towards),
        true => 0,
        false if diode::is_comparator(state) => comparator_signal(view, pos, state, towards),
        // A jukebox gives only while a song plays.
        false if state.block() == Block::JUKEBOX => u8::from(view.song_playing(pos)) * MAX_SIGNAL,
        false => own_signal(state, towards),
    };
    match state.redstone_conductor() {
        true => own.max(direct_signal_to(view, pos, wires)),
        false => own,
    }
}

/// `getBestNeighborSignal`.
fn best_neighbor_signal(view: &impl BlockView, pos: [i32; 3], wires: bool) -> u8 {
    let given = |towards: Direction| signal(view, towards.from(pos), towards, wires);
    Direction::ALL.into_iter().map(given).max().unwrap_or(0)
}

/// `hasNeighborSignal`.
pub(crate) fn has_neighbor_signal(view: &impl BlockView, pos: [i32; 3]) -> bool {
    Direction::ALL
        .into_iter()
        .any(|towards| signal(view, towards.from(pos), towards, true) > 0)
}

/// `TRIGGER_DURATION` of a dispenser.
const DROP_DELAY: i32 = 4;

impl LoadedChunks {
    /// `neighborChanged` of the block `state` at `pos`, for what listens to redstone.
    pub(crate) fn signal_changed(&mut self, pos: [i32; 3], state: BlockState, source: Block) {
        match state.block().class() {
            "TntBlock" => self.light_tnt(pos),
            "RailBlock" | "PoweredRailBlock" | "DetectorRailBlock" => {
                self.rail_changed(pos, state, source);
            }
            "RedstoneLampBlock" => self.lamp_changed(pos, state),
            "SkullBlock"
            | "WallSkullBlock"
            | "PlayerHeadBlock"
            | "PlayerWallHeadBlock"
            | "PiglinWallSkullBlock"
            | "WitherSkullBlock"
            | "WitherWallSkullBlock" => self.skull_changed(pos, state),
            "NoteBlock" => self.note_changed(pos, state),
            "BellBlock" => self.bell_changed(pos, state),
            "ShelfBlock" => self.shelf_changed(pos, state),
            "BigDripleafBlock" => self.leaf_changed(pos, state),
            "HopperBlock" => self.check_hopper(pos, state),
            "DropperBlock" | "DispenserBlock" => self.check_dropper(pos, state),
            "CrafterBlock" => self.check_crafter(pos, state),
            "PistonBaseBlock" => self.check_piston(pos, state),
            "PistonHeadBlock" => self.head_changed(pos, state, source),
            "RepeaterBlock" => self.repeater_changed(pos, state),
            "ComparatorBlock" => self.comparator_changed(pos, state),
            "RedstoneWireBlock" => self.wire_changed(pos, state),
            "RedstoneTorchBlock" | "RedstoneWallTorchBlock" => self.torch_changed(pos, state),
            _ => match state.block().shape_update() {
                "DoorBlock" | "TrapDoorBlock" | "FenceGateBlock" => {
                    self.openable_changed(pos, state, source);
                }
                _ => {}
            },
        }
    }

    /// `AbstractSkullBlock.neighborChanged`: a skull says whether it has a signal, which only
    /// its client makes something of.
    fn skull_changed(&mut self, pos: [i32; 3], state: BlockState) {
        let signal = has_neighbor_signal(self, pos);
        if state.get(properties::POWERED) != Some(signal)
            && let Some(new) = state.set(properties::POWERED, signal)
        {
            self.change_block(pos, new, UPDATE_CLIENTS);
        }
    }

    /// `TntBlock.neighborChanged`: a signal lights it, and its block goes.
    fn light_tnt(&mut self, pos: [i32; 3]) {
        if !self.tnt_inert && has_neighbor_signal(self, pos) {
            self.primed.push(pos);
            self.change_block(pos, Block::AIR.default_state(), UPDATE_ALL);
        }
    }

    /// `LightningRodBlock.onLightningStrike`, nothing for another block.
    pub(crate) fn strike_rod(&mut self, pos: [i32; 3]) {
        let [x, y, z] = pos;
        let state = self.block_state(x, y, z);
        let Some(state) = state.filter(|&state| is_lightning_rod(state)) else {
            return;
        };
        if let Some(on) = state.set(properties::POWERED, true) {
            self.change_block(pos, on, UPDATE_ALL);
        }
        self.rod_notifies(pos, state);
        self.schedule_tick(pos, state.block(), ROD_DELAY, NORMAL_PRIORITY);
        let axis = match state.get(properties::FACING).map(Direction::of) {
            Some(Direction::East | Direction::West) => 0,
            Some(Direction::North | Direction::South) => 2,
            _ => 1,
        };
        self.level_events.push((pos, SPARKS, axis));
    }

    /// `LightningRodBlock.tick`.
    pub(crate) fn rod_tick(&mut self, pos: [i32; 3], state: BlockState) {
        if let Some(off) = state.set(properties::POWERED, false) {
            self.change_block(pos, off, UPDATE_ALL);
        }
        self.rod_notifies(pos, state);
    }

    /// `updateNeighbours` of a rod: around the block it stands on.
    fn rod_notifies(&mut self, pos: [i32; 3], state: BlockState) {
        if let Some(facing) = state.get(properties::FACING).map(Direction::of) {
            self.update_neighbors(facing.opposite().from(pos), state.block());
        }
    }

    /// `onPlace` of the block `state` which took the place of `old` at `pos`.
    pub(crate) fn signal_placed(&mut self, pos: [i32; 3], state: BlockState, old: BlockState) {
        // `TargetBlock.onPlace`: a signal which nothing will end is dropped.
        if state.block() == Block::TARGET && old.block() != Block::TARGET {
            let chunk = blazerod_world::ChunkPos {
                x: pos[0] >> 4,
                z: pos[2] >> 4,
            };
            if !self.ticks.waits(chunk, pos, Block::TARGET)
                && state.get(properties::POWER) != Some(0)
                && let Some(quiet) = state.set(properties::POWER, 0)
            {
                self.change_block(pos, quiet, UPDATE_CLIENTS | UPDATE_KNOWN_SHAPE);
            }
        }
        // `LightningRodBlock.onPlace`: one which is powered and waits for nothing is to go
        // quiet, as one which has just weathered.
        if is_on_rod(state) && state.block() != old.block() {
            self.schedule_tick(pos, state.block(), ROD_DELAY, NORMAL_PRIORITY);
        }
        // `ScaffoldingBlock.onPlace`: it looks at what holds it a tick later.
        if state.block() == Block::SCAFFOLDING {
            self.schedule_tick(pos, state.block(), 1, NORMAL_PRIORITY);
        }
        // `ComposterBlock.onPlace`: a full one ripens a second later.
        if state.block() == Block::COMPOSTER && state.get(properties::LEVEL) == Some(7) {
            self.schedule_tick(pos, state.block(), 20, NORMAL_PRIORITY);
        }
        // `TripWireBlock.onPlace`.
        if state.block() == Block::TRIPWIRE && old.block() != Block::TRIPWIRE {
            self.string_changes(pos, state);
        }
        // `onPlace` of the coral plants and fans, which the full blocks do not have.
        if state.block().class() != "CoralBlock" {
            self.coral_asks_tick(pos, state);
        }
        if state.block().class() == "ShelfBlock" {
            self.shelf_placed(pos, state, old);
        } else if state.block() == Block::HOPPER && old.block() != Block::HOPPER {
            self.check_hopper(pos, state);
        } else if state.block() != old.block() && wire::is_wire(state) {
            self.wire_placed(pos, state);
        } else if rail::is_rail(state) && old.block() != state.block() {
            self.rail_placed(pos, state);
        } else if torch::is_torch(state) {
            self.torch_notifies(pos, state.block());
        } else if observer::is_observer(state) && old.block() != state.block() {
            self.observer_placed(pos);
        } else if diode::is_diode(state) {
            self.diode_notifies(pos, state);
        } else if piston::is_piston(state)
            && old.block() != state.block()
            && self.moving(pos).is_none()
        {
            self.check_piston(pos, state);
        } else if state.block() == Block::TNT && old.block() != Block::TNT {
            self.light_tnt(pos);
        } else if crate::falling::falls(state.block()) {
            let delay = crate::falling::delay(state.block());
            self.schedule_tick(pos, state.block(), delay, NORMAL_PRIORITY);
        }
    }

    /// A signal stops a hopper (`HopperBlock.checkPoweredState`).
    fn check_hopper(&mut self, pos: [i32; 3], state: BlockState) {
        let enabled = !has_neighbor_signal(self, pos);
        if state.get(properties::ENABLED) == Some(!enabled)
            && let Some(new) = state.set(properties::ENABLED, enabled)
        {
            self.change_block(pos, new, UPDATE_CLIENTS);
        }
    }

    /// A dropper or a dispenser acts 4 ticks after a signal reaches it or the cell above it, once until the
    /// signal goes (`DispenserBlock.neighborChanged`).
    fn check_dropper(&mut self, pos: [i32; 3], state: BlockState) {
        let [x, y, z] = pos;
        let powered = has_neighbor_signal(self, pos) || has_neighbor_signal(self, [x, y + 1, z]);
        if state.get(properties::TRIGGERED) != Some(!powered) {
            return;
        }
        if powered {
            self.schedule_tick(pos, state.block(), DROP_DELAY, NORMAL_PRIORITY);
        }
        if let Some(new) = state.set(properties::TRIGGERED, powered) {
            self.change_block(pos, new, UPDATE_CLIENTS);
        }
    }

    /// `CrafterBlock.neighborChanged`: a signal which comes has it craft 4 ticks later, and
    /// one which goes puts it at rest.
    fn check_crafter(&mut self, pos: [i32; 3], state: BlockState) {
        let powered = has_neighbor_signal(self, pos);
        if state.get(properties::TRIGGERED) != Some(!powered) {
            return;
        }
        let mut new = state.set(properties::TRIGGERED, powered);
        if powered {
            self.schedule_tick(pos, state.block(), DROP_DELAY, NORMAL_PRIORITY);
        } else {
            new = new.and_then(|new| new.set(properties::CRAFTING, false));
        }
        if let Some(new) = new {
            self.change_block(pos, new, UPDATE_CLIENTS);
            self.crafter_signalled(pos);
        }
    }

    /// Lights at once, goes out after a while (`RedstoneLampBlock`).
    fn lamp_changed(&mut self, pos: [i32; 3], state: BlockState) {
        let Some(lit) = state.get(properties::LIT) else {
            return;
        };
        if lit == has_neighbor_signal(self, pos) {
            return;
        }
        if lit {
            self.schedule_tick(pos, state.block(), LAMP_DELAY, NORMAL_PRIORITY);
        } else if let Some(on) = state.set(properties::LIT, true) {
            self.change_block(pos, on, UPDATE_CLIENTS);
        }
    }

    /// What a lever or a button does around it once `state` is written at `pos`
    /// (`updateNeighbours`): its neighbours, then those of the block it is on.
    pub(crate) fn switch_changed(&mut self, pos: [i32; 3], state: BlockState) {
        if let Some(front) = switch_front(state) {
            self.update_neighbors(pos, state.block());
            self.update_neighbors(front.opposite().from(pos), state.block());
        }
    }

    /// The plate `state` at `pos` now gives `signal`.
    pub(crate) fn write_plate(&mut self, pos: [i32; 3], state: BlockState, signal: u8) {
        let next = match state.get(properties::POWER) {
            Some(_) => state.set(properties::POWER, signal),
            None => state.set(properties::POWERED, signal > 0),
        };
        if let Some(next) = next {
            self.change_block(pos, next, UPDATE_CLIENTS);
            self.plate_notifies(pos, state.block());
        }
    }

    /// Around a plate, then around the block it lies on (`updateNeighbours`).
    fn plate_notifies(&mut self, pos: [i32; 3], block: Block) {
        self.update_neighbors(pos, block);
        self.update_neighbors(Direction::Down.from(pos), block);
    }

    /// A hand on wire or on a repeater at `pos` (`useWithoutItem`). Whether it did anything.
    pub(crate) fn use_redstone(&mut self, pos: [i32; 3]) -> bool {
        match state_at(self, pos) {
            Some(state) if diode::is_repeater(state) => {
                self.turn_delay(pos, state);
                true
            }
            Some(state) if diode::is_comparator(state) => {
                self.turn_mode(pos, state);
                true
            }
            _ => self.toggle_wire(pos),
        }
    }

    /// What a hand which did `used` at `pos` has written, and what follows.
    pub(crate) fn write_used(&mut self, pos: [i32; 3], used: &Used) {
        self.change_block(pos, used.state, used.flags);
        self.switch_changed(pos, used.state);
        // A button asks to come back up.
        if let Some(ticks) = used.press_ticks {
            self.schedule_tick(pos, used.state.block(), ticks.into(), NORMAL_PRIORITY);
        }
    }

    /// `affectNeighborsAfterRemoval` of the block `old` which gave way to another at `pos`.
    pub(crate) fn signal_removed(&mut self, pos: [i32; 3], old: BlockState) {
        // `Containers.updateNeighboursAfterDestroy`.
        if old.block() == Block::PISTON_HEAD {
            self.head_removed(pos, old);
        }
        if old.block_entity() && has_analog(old) {
            self.output_changed(pos, old.block());
        }
        if old.block() == Block::JUKEBOX {
            self.level_events.push((pos, STOP_MUSIC, 0));
            if old.get(properties::HAS_RECORD) == Some(true) {
                self.update_neighbors(pos, old.block());
            }
        }
        if old.block() == Block::TRIPWIRE {
            let gone = old.set(properties::POWERED, true).unwrap_or(old);
            self.string_changes(pos, gone);
        } else if is_hook(old) {
            self.hook_removed(pos, old);
        } else if old.block().class() == "ShelfBlock" {
            self.shelf_left(pos, old);
        } else if is_on_rod(old) {
            self.rod_notifies(pos, old);
        } else if is_on_lectern(old) {
            self.update_neighbors([pos[0], pos[1] - 1, pos[2]], old.block());
        } else if is_on_switch(old) {
            self.switch_changed(pos, old);
        } else if wire::is_wire(old) {
            self.wire_removed(pos, old);
        } else if rail::is_rail(old) {
            self.rail_removed(pos, old);
        } else if plate_signal(old).is_some_and(|signal| signal > 0) {
            self.plate_notifies(pos, old.block());
        } else if observer::is_observer(old) {
            self.observer_removed(pos, old);
        } else if diode::is_diode(old) {
            self.diode_notifies(pos, old);
        } else if torch::is_torch(old) {
            self.torch_notifies(pos, old.block());
        }
    }
}

/// What the tick of the lamp `state` at `pos` writes, `None` if it stays as it is.
pub(super) fn lamp_tick(
    view: &impl BlockView,
    pos: [i32; 3],
    state: BlockState,
) -> Option<BlockState> {
    let off = state.set(properties::LIT, false)?;
    (state.get(properties::LIT)? && !has_neighbor_signal(view, pos)).then_some(off)
}

#[cfg(test)]
mod tests;
