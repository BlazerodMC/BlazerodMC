//! Beacons (`BeaconBlockEntity`): the way of their beam, the pyramid under them and the effects
//! they give. The effects chosen stay in the block entity; what is measured is held here.

use blazerod_data::{Block, MobEffect, SoundEvent};
use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::Identifier;
use blazerod_world::ChunkPos;
use blazerod_world::heightmap::HeightmapType;
use blazerod_world::save::GameType;

use super::Game;
use super::place::BLOCKS_SOURCE;
use crate::block::has_tag;
use crate::collision::{BlockView, Bounds};
use crate::effect::Instance;

/// The powers, by the levels of the pyramid which each asks for.
const POWERS: [&[MobEffect]; 4] = [
    &[MobEffect::SPEED, MobEffect::HASTE],
    &[MobEffect::RESISTANCE, MobEffect::JUMP_BOOST],
    &[MobEffect::STRENGTH],
    &[MobEffect::REGENERATION],
];
/// The blocks of the beam looked at in a tick.
const SCANNED: i32 = 10;
/// The ticks from one look at the pyramid to the next.
const PERIOD: i64 = 80;

/// What a beacon has measured, lost with its chunk.
#[derive(Debug, Default, Clone, Copy)]
pub(super) struct Beacon {
    /// How high the beam has been followed; `None` before it starts again from the beacon.
    checked: Option<i32>,
    /// The way was free the last time it was followed to the top.
    beam: bool,
    pub(super) levels: i32,
}

impl Beacon {
    pub(super) fn beam(self) -> bool {
        self.beam
    }
}

/// The levels which `power` asks for: none for no power, out of reach for what is no power.
fn asks(power: Option<MobEffect>) -> usize {
    power.map_or(0, |power| {
        let level = POWERS.iter().position(|row| row.contains(&power));
        level.map_or(usize::MAX, |level| level + 1)
    })
}

/// `validateEffects`: whether a pyramid of `levels` gives this choice.
pub(super) fn valid(primary: Option<MobEffect>, secondary: Option<MobEffect>, levels: i32) -> bool {
    let levels = usize::try_from(levels).unwrap_or(0);
    let (first, second) = (asks(primary), asks(secondary));
    (secondary.is_none() || levels >= 4)
        && first <= levels
        && second <= levels
        && first < 4
        && (second == 0 || second >= 4 || primary == secondary)
}

/// `filterEffect`: what is no power of a beacon is none.
pub(crate) fn power(effect: Option<MobEffect>) -> Option<MobEffect> {
    effect.filter(|&effect| asks(Some(effect)) <= POWERS.len())
}

/// The power kept under `key` of the block entity.
pub(crate) fn kept(entry: &Compound, key: &str) -> Option<MobEffect> {
    let Some(Tag::String(name)) = entry.get(key) else {
        return None;
    };
    let name = Identifier::parse(&name.to_string_lossy()).ok()?;
    power(MobEffect::from_name(name.as_str()))
}

/// The entry `entry` with these powers.
pub(crate) fn keep(entry: &mut Compound, primary: Option<MobEffect>, secondary: Option<MobEffect>) {
    for (key, effect) in [("primary_effect", primary), ("secondary_effect", secondary)] {
        match effect {
            Some(effect) => {
                entry.insert(key, Tag::String(effect.name().into()));
            }
            None => *entry = crate::block_data::without(entry, &[key]),
        }
    }
}

impl Game {
    pub(super) fn beacon(&self, pos: [i32; 3]) -> Beacon {
        self.beacons.get(&pos).copied().unwrap_or_default()
    }

    /// Those whose block is gone are heard no more.
    pub(super) fn forget_beacons(&mut self) {
        if self.beacons.is_empty() {
            return;
        }
        let gone: Vec<[i32; 3]> = self
            .beacons
            .keys()
            .copied()
            .filter(|&pos| self.chunks.worker_time(pos).is_none())
            .collect();
        for pos in gone {
            self.beacons.remove(&pos);
            self.beacon_sound(pos, SoundEvent::BLOCK_BEACON_DEACTIVATE);
        }
    }

    pub(super) fn tick_beacon(&mut self, pos @ [x, y, z]: [i32; 3]) {
        let chunk = ChunkPos {
            x: x >> 4,
            z: z >> 4,
        };
        let Some(loaded) = self.chunks.get(chunk) else {
            return;
        };
        let surface = loaded.chunk.heightmap(HeightmapType::WorldSurface);
        // The first free block above the highest of the column.
        let free = surface.get((x & 15) as usize, (z & 15) as usize) as i32;
        let top = loaded.chunk.min_y() + free;
        let height = loaded.chunk.sections().len() as f64 * 16.0;
        let mut beacon = self.beacon(pos);
        let before = beacon.levels;
        let mut at = beacon.checked.filter(|&at| at >= y).map_or(y, |at| at + 1);
        let mut blocked = false;
        for _ in 0..SCANNED {
            if at > top {
                break;
            }
            let dark = self.chunks.block_state(x, at, z).is_some_and(|state| {
                at > y && state.light_dampening() >= 15 && state.block() != Block::BEDROCK
            });
            if dark {
                (blocked, at) = (true, top + 1);
                break;
            }
            at += 1;
        }
        beacon.checked = Some(at - 1);
        if self.time % PERIOD == 0 {
            if beacon.beam {
                beacon.levels = self.pyramid(pos);
            }
            if beacon.levels > 0 && beacon.beam {
                self.give_powers(pos, beacon.levels, height);
                self.beacon_sound(pos, SoundEvent::BLOCK_BEACON_AMBIENT);
            }
        }
        if beacon.levels != before {
            let levels = Tag::Int(beacon.levels);
            self.chunks.write_worker(pos, false, |entry| {
                entry.insert("Levels", levels);
            });
        }
        if blocked || at > top {
            beacon.checked = None;
            beacon.beam = !blocked;
            match (before > 0, beacon.levels > 0) {
                (false, true) => self.beacon_sound(pos, SoundEvent::BLOCK_BEACON_ACTIVATE),
                (true, false) => self.beacon_sound(pos, SoundEvent::BLOCK_BEACON_DEACTIVATE),
                _ => {}
            }
        }
        self.beacons.insert(pos, beacon);
    }

    /// The whole square layers of `#beacon_base_blocks` under the beacon, four at most.
    fn pyramid(&self, [x, y, z]: [i32; 3]) -> i32 {
        let base = |x, y, z| {
            let state = self.chunks.block_state(x, y, z);
            state.is_some_and(|state| has_tag(state.block(), "minecraft:beacon_base_blocks"))
        };
        let whole = |&step: &i32| {
            let side = -step..=step;
            let mut layer = side.clone();
            layer.all(|dx| side.clone().all(|dz| base(x + dx, y - step, z + dz)))
        };
        (1..=4).take_while(whole).count() as i32
    }

    /// `applyEffects`: to the players up to ten blocks a level and ten more away, and above.
    fn give_powers(&mut self, pos: [i32; 3], levels: i32, height: f64) {
        let Some(entry) = self.chunks.worker_entry(pos) else {
            return;
        };
        let (primary, secondary) = (
            kept(entry, "primary_effect"),
            kept(entry, "secondary_effect"),
        );
        let Some(primary) = primary else {
            return;
        };
        let range = f64::from(levels * 10 + 10);
        let corner = pos.map(f64::from);
        let area = Bounds {
            min: corner.map(|c| c - range),
            max: [
                corner[0] + 1.0 + range,
                corner[1] + 1.0 + range + height,
                corner[2] + 1.0 + range,
            ],
        };
        let near: Vec<i32> = self
            .players
            .iter()
            .filter(|(_, playing)| {
                let body = playing.bounds();
                playing.player.game_mode != GameType::Spectator
                    && (0..3).all(|a| body.min[a] < area.max[a] && body.max[a] > area.min[a])
            })
            .map(|(&id, _)| id)
            .collect();
        let doubled = levels >= 4 && secondary == Some(primary);
        let ticks = (9 + levels * 2) * 20;
        let other = secondary.filter(|&other| levels >= 4 && other != primary);
        let given = [(Some(primary), u8::from(doubled)), (other, 0)];
        for (effect, amplifier) in given {
            let Some(effect) = effect else {
                continue;
            };
            for &id in &near {
                let mut instance = Instance::new(ticks, amplifier);
                instance.ambient = true;
                self.add_effect(id, effect, instance);
            }
        }
    }

    pub(super) fn beacon_sound(&mut self, pos: [i32; 3], sound: SoundEvent) {
        let at = pos.map(|c| f64::from(c) + 0.5);
        self.play_sound(None, at, sound.id().into(), BLOCKS_SOURCE, 1.0, 1.0);
    }
}

#[cfg(test)]
mod tests;
