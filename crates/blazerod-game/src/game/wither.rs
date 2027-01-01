//! The wither in the world: how players and dispensers build one, the bar those who see it are
//! shown, and the blast which ends its birth.

use blazerod_data::{Block, BlockState, Item};
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::clientbound::{BossAction, BossEvent};
use blazerod_protocol::{RawNbt, Uuid, VarInt};
use blazerod_world::save::Difficulty;

use super::commands::kill::mob_name;
use super::commands::network_nbt;
use super::drops::DEFAULT_PICKUP_DELAY;
use super::explosion::{Interaction, Source};
use super::{Game, Out, encoded};
use crate::block;
use crate::collision::BlockView;
use crate::fluid::left_by;
use crate::inventory::Stack;
use crate::mob::{Mob, WITHER, tagged};
use crate::world_change::{UPDATE_ALL, UPDATE_CLIENTS};

#[cfg(test)]
mod fight_tests;
#[cfg(test)]
mod tests;

/// `LevelEvent.PARTICLES_DESTROY_BLOCK` and `SOUND_WITHER_BOSS_SPAWN`.
const BROKEN: i32 = 2001;
const BORN: i32 = 1023;
/// `LevelEvent.SOUND_WITHER_BOSS_SHOOT`.
const SHOOTS: i32 = 1024;
/// `LevelEvent.SOUND_WITHER_BLOCK_BREAK`.
const BREAKS: i32 = 1022;
/// The age of a nether star as it is dropped (`setExtendedLifetime`).
const STAR_AGE: i32 = -6000;
/// `explode` at the end of the birth.
const BLAST: f32 = 7.0;
/// `BossBarColor.PURPLE`, `BossBarOverlay.PROGRESS`, and the darkened screen.
const PURPLE: i32 = 5;
const SMOOTH: i32 = 0;
const DARKENS: u8 = 1;
/// The three rows of the shape from the top: `^` a skull, `#` soul sand or soil, `~` air.
const SHAPE: [&[u8; 3]; 3] = [b"^^^", b"###", b"~#~"];
/// `Direction.values()`, whose order says which shape is found first.
const AXES: [[i32; 3]; 6] = [
    [0, -1, 0],
    [0, 1, 0],
    [0, 0, -1],
    [0, 0, 1],
    [-1, 0, 0],
    [1, 0, 0],
];

/// A shape found in the world (`BlockPatternMatch`).
struct Built {
    origin: [i32; 3],
    forwards: [i32; 3],
    up: [i32; 3],
}

impl Built {
    /// `translateAndRotate`: the cell `right` along and `down` from the top left.
    fn cell(&self, right: i32, down: i32) -> [i32; 3] {
        let [a, b, c] = self.forwards;
        let [d, e, f] = self.up;
        let across = [b * f - c * e, c * d - a * f, a * e - b * d];
        std::array::from_fn(|i| self.origin[i] - self.up[i] * down + across[i] * right)
    }

    /// The nine cells, column by column.
    fn cells(&self) -> impl Iterator<Item = [i32; 3]> {
        (0..3).flat_map(move |right| (0..3).map(move |down| self.cell(right, down)))
    }
}

fn skull(state: BlockState) -> bool {
    matches!(
        state.block(),
        Block::WITHER_SKELETON_SKULL | Block::WITHER_SKELETON_WALL_SKULL
    )
}

/// The packet which takes away the bar of the wither `uuid`.
pub(super) fn bar_gone(uuid: u128) -> Option<Out> {
    let packet = Clientbound::BossEvent(BossEvent {
        id: Uuid(uuid),
        action: BossAction::Remove,
    });
    encoded(&packet).ok()
}

/// The packet which shows the bar of `mob` to one who starts to see it.
pub(super) fn bar_of(mob: &Mob) -> Option<Out> {
    let name = network_nbt(&mob_name(mob))?;
    let packet = Clientbound::BossEvent(BossEvent {
        id: Uuid(mob.uuid),
        action: BossAction::Add {
            name: RawNbt(&name),
            progress: mob.wither.bar,
            color: VarInt(PURPLE),
            overlay: VarInt(SMOOTH),
            flags: DARKENS,
        },
    });
    encoded(&packet).ok()
}

impl Game {
    /// `BlockPattern.find` from the skull at `at`. With `skulls` false their row is not looked
    /// at, but `at` is taken for one.
    fn wither_shape(&self, at: [i32; 3], skulls: bool) -> Option<Built> {
        let state = |[x, y, z]: [i32; 3]| self.chunks.block_state(x, y, z);
        let fits = |part: u8, cell| {
            state(cell).is_some_and(|there| match part {
                b'^' => !skulls || skull(there),
                b'#' => tagged(there.block(), "minecraft:wither_summon_base_blocks"),
                _ => there.air(),
            })
        };
        for (dz, dy, dx) in
            (0..3).flat_map(|z| (0..3).flat_map(move |y| (0..3).map(move |x| (z, y, x))))
        {
            let origin = [at[0] + dx, at[1] + dy, at[2] + dz];
            for forwards in AXES {
                for up in AXES {
                    if (0..3).all(|i| up[i] == 0 || forwards[i] == 0) {
                        let built = Built {
                            origin,
                            forwards,
                            up,
                        };
                        let whole = (0..3).all(|down: i32| {
                            (0..3).all(|right: i32| {
                                let part = SHAPE[down as usize][right as usize];
                                // The row of skulls is what a dispenser has yet to finish.
                                !skulls && part == b'^' || fits(part, built.cell(right, down))
                            })
                        });
                        if whole {
                            return Some(built);
                        }
                    }
                }
            }
        }
        None
    }

    /// `WitherSkullBlock.canSpawnMob`: whether a dispensed skull at `at` is worth placing.
    pub(super) fn may_build_wither(&self, at: [i32; 3]) -> bool {
        at[1] >= self.min_y() + 2
            && self.rules.difficulty != Difficulty::Peaceful
            && self.wither_shape(at, false).is_some()
    }

    /// `WitherSkullBlock.checkSpawn`, of a skull which has just been placed at `at`.
    pub(super) fn build_wither(&mut self, at: [i32; 3]) {
        let [x, y, z] = at;
        if !self.chunks.block_state(x, y, z).is_some_and(skull)
            || y < self.min_y()
            || self.rules.difficulty == Difficulty::Peaceful
        {
            return;
        }
        let Some(built) = self.wither_shape(at, true) else {
            return;
        };
        let air = Block::AIR.default_state();
        for cell in built.cells() {
            let [x, y, z] = cell;
            let was = self.chunks.block_state(x, y, z).unwrap_or(air);
            self.chunks.change_block(cell, air, UPDATE_CLIENTS);
            self.level_event(BROKEN, cell, i32::from(was.id()));
        }
        let [x, y, z] = built.cell(1, 2).map(f64::from);
        let uuid = self.random_uuid();
        self.last_entity_id += 1;
        let at = [x + 0.5, y + 0.55, z + 0.5];
        let mut wither = Mob::new(&WITHER, self.last_entity_id, uuid, at);
        let yaw = if built.forwards[0] != 0 { 0.0 } else { 90.0 };
        (wither.yaw, wither.head_yaw, wither.control.body_yaw) = (yaw, yaw, yaw);
        wither.begin_birth();
        self.add_entity(wither);
        for cell in built.cells() {
            self.chunks.update_neighbors(cell, Block::AIR);
        }
    }

    /// After the tick of a wither: its bar, and the blast when it has been born.
    pub(super) fn wither_news(&mut self, id: i32) {
        let Some(mob) = self.entities.store.get_mut::<Mob>(id) else {
            return;
        };
        let (uuid, progress) = (mob.uuid, mob.wither.bar);
        let moved = std::mem::take(&mut mob.wither.bar_moved);
        let shots = std::mem::take(&mut mob.wither.shots);
        let breaks = std::mem::take(&mut mob.wither.breaks);
        let blast = std::mem::take(&mut mob.wither.blast);
        let name = mob_name(mob);
        let renamed = mob
            .wither
            .named
            .replace(name.clone())
            .filter(|old| *old != name);
        let (eyes, feet) = (mob.position[1] + mob.eye_height(), mob.position);
        let silent = mob.silent();
        let renamed = renamed.and_then(|_| network_nbt(&name));
        let renamed = renamed
            .as_deref()
            .map(|name| BossAction::Name(RawNbt(name)));
        let moved = moved.then_some(BossAction::Progress(progress));
        for action in renamed.into_iter().chain(moved) {
            let id_of_bar = Uuid(uuid);
            let packet = BossEvent {
                id: id_of_bar,
                action,
            };
            self.send_to_viewers(id, &Clientbound::BossEvent(packet));
        }
        for shot in shots {
            if !silent {
                self.level_event(SHOOTS, feet.map(|c| c.floor() as i32), 0);
            }
            let way = std::array::from_fn(|a| shot.towards[a] - shot.from[a]);
            self.shoot_wither_skull(id, shot.from, way, shot.blue);
        }
        if breaks && self.break_around(feet) && !silent {
            self.level_event(BREAKS, feet.map(|c| c.floor() as i32), 0);
        }
        if blast {
            let source = Source {
                direct: Some((id, name)),
                creature: true,
                ..Source::default()
            };
            let centre = [feet[0], eyes, feet[2]];
            self.explode_from(centre, BLAST, Interaction::Mob, &source);
            if !silent {
                self.heard_by_all(BORN, feet.map(|c| c.floor() as i32));
            }
        }
    }

    /// The blocks in the way of a wither at `feet` go, and drop: those a column of four around it
    /// holds which a wither can break. Whether any did.
    fn break_around(&mut self, feet: [f64; 3]) -> bool {
        let [x, y, z] = feet.map(|c| c.floor() as i32);
        let mut any = false;
        for dz in -1..=1 {
            for dy in 0..=3 {
                for dx in -1..=1 {
                    let cell = [x + dx, y + dy, z + dz];
                    let [cx, cy, cz] = cell;
                    let there = self.chunks.block_state(cx, cy, cz).filter(|state| {
                        !state.air() && !tagged(state.block(), "minecraft:wither_immune")
                    });
                    // A fluid stays, and nothing is heard of it.
                    if let Some(there) = there.filter(|&there| left_by(there) != there) {
                        self.chunks.destroy(cell, there);
                        any |= self.chunks.change_block(cell, left_by(there), UPDATE_ALL);
                    }
                }
            }
        }
        any
    }

    /// `dropCustomDeathLoot`: the nether star, which stays twice as long.
    pub(super) fn drop_star(&mut self, at: [f64; 3]) {
        let mut star = self.new_item(at, Stack::plain(Item::NETHER_STAR, 1));
        (star.age, star.pickup_delay) = (STAR_AGE, DEFAULT_PICKUP_DELAY);
        self.add_item(star);
    }

    pub(super) fn is_wither(&self, id: i32) -> bool {
        self.mobs().get(id).is_some_and(Mob::is_wither)
    }

    /// `createWitherRose`, where something a wither has killed stood: the flower if it can
    /// grow there and creatures may change blocks, else its item.
    pub(super) fn leave_rose(&mut self, at: [f64; 3]) {
        let cell @ [x, y, z] = at.map(|c| c.floor() as i32);
        let rose = Block::WITHER_ROSE.default_state();
        let grows = self.game_rules.values.mob_griefing
            && self
                .chunks
                .block_state(x, y, z)
                .is_some_and(BlockState::air)
            && self
                .chunks
                .heights(cell)
                .is_some_and(|heights| block::can_survive(&self.chunks, heights, cell, rose));
        if grows {
            self.chunks.change_block(cell, rose, UPDATE_ALL);
        } else {
            let mut item = self.new_item(at, Stack::plain(Item::WITHER_ROSE, 1));
            item.pickup_delay = DEFAULT_PICKUP_DELAY;
            self.add_item(item);
        }
    }
}
