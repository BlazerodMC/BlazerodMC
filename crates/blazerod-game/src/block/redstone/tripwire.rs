//! Tripwire and its hooks (`TripWireBlock`, `TripWireHookBlock`): two hooks facing each other
//! with string between them give a signal while something is in the string.

use blazerod_data::{Block, BlockState, Property, SoundEvent, properties};
use blazerod_world::ticks::NORMAL_PRIORITY;
use blazerod_worldgen::random::{LegacyRandom, RandomSource};

use super::Direction;
use crate::collision::BlockView;
use crate::loaded_chunks::LoadedChunks;
use crate::world_change::{UPDATE_ALL, UPDATE_INVISIBLE, UPDATE_SKIP_BLOCK_ENTITY_SIDEEFFECTS};

/// `WIRE_DIST_MAX`: a hook looks this many blocks less one ahead for the other.
const REACH: usize = 42;
/// The game ticks between two looks of a hook at its wire.
const RECHECK: i32 = 10;

fn is(state: BlockState, property: Property<bool>) -> bool {
    state.get(property) == Some(true)
}

fn facing(state: BlockState) -> Option<Direction> {
    state.get(properties::FACING).map(Direction::of)
}

fn step(pos: [i32; 3], towards: Direction, steps: usize) -> [i32; 3] {
    (0..steps).fold(pos, |pos, _| towards.from(pos))
}

/// `TripWireBlock.shouldConnectTo`: more wire, or a hook which faces back.
pub(crate) fn connects(next: BlockState, towards: Direction) -> bool {
    match next.block() {
        Block::TRIPWIRE_HOOK => facing(next) == Some(towards.opposite()),
        block => block == Block::TRIPWIRE,
    }
}

impl LoadedChunks {
    fn at(&self, [x, y, z]: [i32; 3]) -> Option<BlockState> {
        self.block_state(x, y, z)
    }

    /// `updateSource`: the hooks at the ends of the wire of `state` at `pos` look at it again,
    /// which is found to the south and to the west of them.
    pub(crate) fn string_changes(&mut self, pos: [i32; 3], state: BlockState) {
        for towards in [Direction::South, Direction::West] {
            let mut at = pos;
            for distance in 1..REACH {
                at = towards.from(at);
                let Some(next) = self.at(at) else {
                    break;
                };
                if next.block() == Block::TRIPWIRE_HOOK {
                    if facing(next) == Some(towards.opposite()) {
                        self.check_hooks(at, next, false, true, Some((distance, state)));
                    }
                    break;
                }
                if next.block() != Block::TRIPWIRE {
                    break;
                }
            }
        }
    }

    /// `calculateState` of the hook of `state` at `pos`: whether it and the hook it faces are
    /// joined by string (`attached`) with something in it (`powered`), written to both and to
    /// the string. `source` is the wire which asked, as far ahead as it is, in the state it has.
    pub(crate) fn check_hooks(
        &mut self,
        pos: [i32; 3],
        state: BlockState,
        destroyed: bool,
        notify: bool,
        source: Option<(usize, BlockState)>,
    ) {
        let Some(ahead) = facing(state) else {
            return;
        };
        let was = [properties::ATTACHED, properties::POWERED].map(|p| is(state, p));
        let [mut attached, mut powered] = [!destroyed, false];
        let mut receiver = 0;
        let mut wires = [None; REACH];
        for (distance, kept) in wires.iter_mut().enumerate().skip(1) {
            let Some(mut wire) = self.at(step(pos, ahead, distance)) else {
                // Not loaded, where vanilla would load it: nothing is known of the line, which
                // is left as it is and looked at again.
                if !destroyed {
                    self.schedule_tick(pos, state.block(), RECHECK, NORMAL_PRIORITY);
                    return;
                }
                break;
            };
            if wire.block() == Block::TRIPWIRE_HOOK {
                if facing(wire) == Some(ahead.opposite()) {
                    receiver = distance;
                }
                break;
            }
            let asked = source.filter(|source| source.0 == distance);
            if wire.block() != Block::TRIPWIRE && asked.is_none() {
                attached = false;
                continue;
            }
            if let Some((_, state)) = asked {
                wire = state;
            }
            let armed = !is(wire, properties::DISARMED);
            powered |= armed && is(wire, properties::POWERED);
            *kept = Some(wire);
            if asked.is_some() {
                self.schedule_tick(pos, state.block(), RECHECK, NORMAL_PRIORITY);
                attached &= armed;
            }
        }
        attached &= receiver > 1;
        powered &= attached;
        let now = [attached, powered];
        let hook = state.block().default_state();
        let hook = hook.set(properties::ATTACHED, attached).unwrap_or(hook);
        let hook = hook.set(properties::POWERED, powered).unwrap_or(hook);
        let turned = |towards: Direction| {
            let new = hook.set(properties::FACING, towards.facing());
            new.unwrap_or(hook)
        };
        if receiver > 0 {
            let other = step(pos, ahead, receiver);
            let back = ahead.opposite();
            self.change_block(other, turned(back), UPDATE_ALL);
            self.hook_notifies(other, state.block(), back);
            // What the other hook powers may have broken this one.
            if self.at(pos).map(BlockState::block) != Some(Block::TRIPWIRE_HOOK) {
                self.hook_removed(pos, hook);
                return;
            }
            self.hook_heard(other, was, now);
        }
        self.hook_heard(pos, was, now);
        if !destroyed {
            self.change_block(pos, turned(ahead), UPDATE_ALL);
            if notify {
                self.hook_notifies(pos, state.block(), ahead);
            }
        }
        if was[0] == attached {
            return;
        }
        for (distance, wire) in wires.iter().enumerate().take(receiver) {
            let at = step(pos, ahead, distance);
            let there = self.at(at).map(BlockState::block);
            let kept = matches!(there, Some(Block::TRIPWIRE | Block::TRIPWIRE_HOOK));
            if let Some(wire) = wire.filter(|_| kept) {
                let new = wire.set(properties::ATTACHED, attached).unwrap_or(wire);
                self.change_block(at, new, UPDATE_ALL);
            }
        }
    }

    /// `notifyNeighbors`: around the hook, and around what it hangs on.
    fn hook_notifies(&mut self, pos: [i32; 3], hook: Block, ahead: Direction) {
        self.update_neighbors(pos, hook);
        self.update_neighbors(ahead.opposite().from(pos), hook);
    }

    /// `emitState`: a click as the signal goes on or off, or as the string is strung or lost.
    fn hook_heard(&mut self, pos: [i32; 3], was: [bool; 2], now: [bool; 2]) {
        let ([was_attached, was_powered], [attached, powered]) = (was, now);
        let (sound, pitch) = if powered && !was_powered {
            (SoundEvent::BLOCK_TRIPWIRE_CLICK_ON, 0.6)
        } else if !powered && was_powered {
            (SoundEvent::BLOCK_TRIPWIRE_CLICK_OFF, 0.5)
        } else if attached && !was_attached {
            (SoundEvent::BLOCK_TRIPWIRE_ATTACH, 0.7)
        } else if !attached && was_attached {
            let random = self
                .shape_random
                .get_or_insert_with(|| LegacyRandom::new(0));
            let pitch = 1.2 / (random.next_float() * 0.2 + 0.9);
            (SoundEvent::BLOCK_TRIPWIRE_DETACH, pitch)
        } else {
            return;
        };
        self.hook_sounds.push((pos, sound.id().into(), pitch));
    }

    /// `onRemoved` of a hook which was strung: the other one lets go.
    pub(crate) fn hook_removed(&mut self, pos: [i32; 3], old: BlockState) {
        let powered = is(old, properties::POWERED);
        if is(old, properties::ATTACHED) || powered {
            self.check_hooks(pos, old, true, false, None);
        }
        if powered && let Some(ahead) = facing(old) {
            self.hook_notifies(pos, old.block(), ahead);
        }
    }

    /// The scheduled tick of a hook.
    pub(crate) fn hook_tick(&mut self, pos: [i32; 3], state: BlockState) {
        self.check_hooks(pos, state, false, true, None);
    }

    /// `playerWillDestroy` with shears: the string is disarmed before it breaks, and the hooks
    /// feel nothing.
    pub(crate) fn disarm_string(&mut self, pos: [i32; 3], state: BlockState) {
        if let Some(disarmed) = state.set(properties::DISARMED, true) {
            // Flags 260 of vanilla.
            let flags = UPDATE_INVISIBLE | UPDATE_SKIP_BLOCK_ENTITY_SIDEEFFECTS;
            self.change_block(pos, disarmed, flags);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wire_joins_a_hook_only_when_it_faces_back() {
        for towards in [
            Direction::North,
            Direction::South,
            Direction::West,
            Direction::East,
        ] {
            for (faces, joins) in [(towards.opposite(), true), (towards, false)] {
                let hook = Block::TRIPWIRE_HOOK.default_state();
                let hook = hook.set(properties::FACING, faces.facing()).expect("hook");
                assert_eq!(connects(hook, towards), joins, "{towards:?} {faces:?}");
            }
        }
    }
}
