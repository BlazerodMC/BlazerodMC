//! An explosion (`ServerExplosion`, `ServerLevel.explode`): what it does to the blocks, and what
//! the clients are told. It does not yet touch the entities (#952).

use std::collections::HashSet;

use blazerod_data::{Block, BlockState, ParticleType};
use blazerod_nbt::Compound;
use blazerod_protocol::{BlockPos, List, VarInt};
use blazerod_text::Text;

use blazerod_protocol::play::clientbound::{BlockParticle, Explode, SoundHolder};
use blazerod_protocol::play::particle::Particle;
use blazerod_protocol::play::{Clientbound, Vec3};
use blazerod_worldgen::random::{LegacyRandom, RandomSource};

use super::{Game, encoded};
use crate::collision::BlockView;
use crate::fluid::Liquid;
use crate::inventory::Stack;
use crate::loaded_chunks::LoadedChunks;
use crate::loot::{Broken, Cause};
use crate::mob::tagged as block_tagged;
use crate::world_change::UPDATE_ALL;

/// `Level.ExplosionInteraction`: what goes off, which says which game rules it follows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Interaction {
    /// No block is touched.
    None,
    /// A block, as a bed does.
    Block,
    /// A creature.
    Mob,
    Tnt,
}

/// Who an explosion comes from.
#[derive(Default)]
pub(super) struct Source {
    /// The entity which blows up and its name: a TNT or a creature.
    pub(super) direct: Option<(i32, Text)>,
    /// The player who lit it.
    pub(super) owner: Option<i32>,
    /// `direct` is a creature.
    pub(super) creature: bool,
    /// The burst of a wind charge: it throws and does no harm.
    pub(super) wind: bool,
    /// A damage type of its own (`badRespawnPointExplosion`).
    pub(super) kind: Option<&'static str>,
    /// It leaves fire behind.
    pub(super) fire: bool,
    /// It goes off in water: the cell it starts in lets no ray out.
    pub(super) drowned: bool,
    /// That wind charge is a breeze's: its push is no stronger than that of any blast.
    pub(super) breeze: bool,
    /// The creature behind what blows up, as a wither behind its skull.
    pub(super) by: Option<(i32, Text)>,
    /// Nothing a wither can break takes more than 0.8 from its rays (a blue skull).
    pub(super) softens: bool,
}

/// The rays go from the middle to the points on the sides of a cube of this many a side.
const RAYS: i32 = 16;
/// How far a player is told of it, squared.
const HEARD: f64 = 4096.0;
/// The most of one item which the drops of an explosion are joined into.
const JOINED: i32 = 16;

impl Game {
    /// An explosion of `power` around `center`.
    pub fn explode(&mut self, center: [f64; 3], power: f32, interaction: Interaction) {
        self.explode_from(center, power, interaction, &Source::default());
    }

    /// [`Self::explode`] of an entity, or one which a player is behind.
    pub(super) fn explode_from(
        &mut self,
        center: [f64; 3],
        power: f32,
        interaction: Interaction,
        source: &Source,
    ) {
        let rules = &self.game_rules.values;
        // Whether the drops decay, `None` if the blocks are left alone.
        let decay = match interaction {
            Interaction::None => None,
            Interaction::Block => Some(rules.block_explosion_drop_decay),
            Interaction::Mob => rules.mob_griefing.then_some(rules.mob_explosion_drop_decay),
            Interaction::Tnt => Some(rules.tnt_explosion_drop_decay),
        };
        // The rays are cast, and draw, even when no block is to go.
        let random = &mut self.loot.level;
        let mut cells = blown(
            &self.chunks,
            center,
            power,
            random,
            if source.softens { softened } else { resistance },
        );
        // Before the blocks go: what stands behind them is still sheltered.
        self.hurt_entities(center, power, decay.is_some(), source);
        if source.drowned {
            cells.clear();
        }
        if let Some(decay) = decay {
            self.blow_up(&mut cells, decay.then_some(power), source.owner);
            if source.fire {
                self.leave_fire(&cells);
            }
        }
        self.tell_explosion(center, power, cells.len(), decay.is_none());
    }

    /// The blocks of `cells` go, in an order drawn; their drops are let fall once all are gone.
    fn blow_up(&mut self, cells: &mut [[i32; 3]], radius: Option<f32>, owner: Option<i32>) {
        shuffle(cells, &mut self.loot.level);
        let mut drops: Vec<(BlockPos, Stack)> = Vec::new();
        for &cell in cells.iter() {
            let [x, y, z] = cell;
            let Some(state) = self.chunks.block_state(x, y, z) else {
                continue;
            };
            if state.air() {
                continue;
            }
            // `MovingPistonBlock.getDrops`: those of the block it carries.
            let carried = (state.block() == Block::MOVING_PISTON)
                .then(|| self.chunks.moving(cell).map(|moving| moving.carried))
                .flatten();
            let cause = Cause::Explosion {
                radius,
                entity: true,
                by_player: owner.is_some(),
                creative: false,
                carried: carried.is_some(),
            };
            let broken = Broken {
                state: carried.unwrap_or(state),
                cause,
                correct_tool: false,
                above: self.chunks.block_state(x, y + 1, z),
                below: self.chunks.block_state(x, y - 1, z),
            };
            let held: Option<Compound> = match carried {
                Some(_) => None,
                None => self.chunks.synced_block_entity(cell).cloned(),
            };
            let pos = BlockPos { x, y, z };
            for stack in self.rolled_stacks(pos, &broken, held.as_ref()) {
                join(&mut drops, pos, stack);
            }
            let air = Block::AIR.default_state();
            self.chunks.change_block(cell, air, UPDATE_ALL);
            self.spill_removed();
            if state.block() == Block::TNT && !self.chunks.tnt_inert {
                let owner = owner.and_then(|id| self.players.get(&id).map(|one| one.uuid));
                self.set_off_tnt(cell, owner);
            }
        }
        if self.loot.block_drops {
            for (pos, stack) in drops {
                self.pop_resource(pos, stack);
            }
        }
        // Those which the blocks going have powered.
        self.prime_lit_tnt();
    }

    /// `createFire`: a third of the cells left empty over a full block, in the order the
    /// blocks went.
    fn leave_fire(&mut self, cells: &[[i32; 3]]) {
        for &[x, y, z] in cells {
            let drawn = self.loot.level.next_int_bounded(3) == 0;
            let air = |at| {
                self.chunks
                    .block_state(x, at, z)
                    .is_some_and(BlockState::air)
            };
            let floor = self.chunks.block_state(x, y - 1, z);
            if drawn && air(y) && floor.is_some_and(BlockState::solid_render) {
                self.lay_fire([x, y, z]);
            }
        }
    }

    /// The cells which the rays of a wind burst reach: only what is immune to it stops them.
    pub(super) fn wind_reaches(&mut self, center: [f64; 3], power: f32) -> Vec<[i32; 3]> {
        let takes = |state: BlockState| {
            let immune = block_tagged(state.block(), "minecraft:blocks_wind_charge_explosions");
            immune.then_some(3_600_000.0)
        };
        blown(&self.chunks, center, power, &mut self.loot.level, takes)
    }

    fn tell_explosion(&mut self, center: [f64; 3], power: f32, count: usize, kept: bool) {
        // `isSmall`.
        let particle = if power < 2.0 || kept {
            ParticleType::EXPLOSION
        } else {
            ParticleType::EXPLOSION_EMITTER
        };
        let Some(sound) = super::eating::sound_id("minecraft:entity.generic.explode") else {
            return;
        };
        let debris = |kind, scaling| BlockParticle {
            particle: Particle::of(kind, None),
            scaling,
            speed: 1.0,
            weight: VarInt(1),
        };
        let [x, y, z] = center;
        let packet = Clientbound::Explode(Explode {
            center: Vec3 { x, y, z },
            radius: power,
            block_count: i32::try_from(count).unwrap_or(i32::MAX),
            particle: Some(Particle::of(particle, None)),
            sound: Some(SoundHolder::Registered(sound)),
            block_particles: List(vec![
                debris(ParticleType::POOF, 0.5),
                debris(ParticleType::SMOKE, 1.0),
            ]),
        });
        self.tell_near(center, &packet);
    }

    /// Sends `packet`, of what goes off at `center`, to the players near enough.
    pub(super) fn tell_near(&mut self, center: [f64; 3], packet: &Clientbound) {
        let Ok(out) = encoded(packet) else {
            return;
        };
        for playing in self.players.values_mut() {
            let away = playing.player.position.iter().zip(center);
            if away.map(|(&at, c)| (at - c).powi(2)).sum::<f64>() < HEARD {
                playing.out.push(out.clone());
            }
        }
    }
}

/// `Util.shuffle`, with the random of the level.
pub(super) fn shuffle(cells: &mut [[i32; 3]], random: &mut LegacyRandom) {
    for left in (2..=cells.len()).rev() {
        let to = random.next_int_bounded(left as i32);
        cells.swap(left - 1, to as usize);
    }
}

/// What a block, with its fluid, takes from a ray. `None` for air.
fn resistance(state: BlockState) -> Option<f32> {
    // Water and lava.
    let fluid = Liquid::of(state).map(|_| 100.0_f32);
    if state.air() && fluid.is_none() {
        return None;
    }
    let block = state.block().explosion_resistance();
    Some(fluid.map_or(block, |fluid| block.max(fluid)))
}

/// [`resistance`] for a blue skull (`WitherSkull.getBlockExplosionResistance`).
fn softened(state: BlockState) -> Option<f32> {
    let taken = resistance(state)?;
    let stays = state.air() || crate::mob::tagged(state.block(), "minecraft:wither_immune");
    Some(if stays { taken } else { taken.min(0.8) })
}

/// What the rays of one explosion have found in a cell, which no block change can alter.
#[derive(Clone, Copy)]
enum Cell {
    Unread,
    /// Beyond the loaded world, where a ray ends.
    Beyond,
    /// What a ray loses there, and whether the cell is already among those which go.
    Takes {
        loss: f32,
        taken: bool,
    },
}

/// The resistance which a block opposes to a ray, `None` if it lets it through.
type Takes = fn(BlockState) -> Option<f32>;

/// The farthest, along an axis, that a cell is kept: the rays of a power of up to 9.
const KEPT: i32 = 16;

fn read(chunks: &LoadedChunks, cell: [i32; 3], takes: Takes) -> Cell {
    let [x, y, z] = cell;
    let inside = chunks.heights(cell).is_some_and(|h| h.contains(&y));
    let Some(state) = chunks.block_state(x, y, z).filter(|_| inside) else {
        return Cell::Beyond;
    };
    let loss = takes(state).map_or(0.0, |resistance| (resistance + 0.3) * 0.3);
    Cell::Takes { loss, taken: false }
}

/// The cells which the rays reach with strength left (`calculateExplodedPositions`), in the
/// order in which vanilla goes through them.
fn blown(
    chunks: &LoadedChunks,
    center: [f64; 3],
    power: f32,
    random: &mut LegacyRandom,
    takes: Takes,
) -> Vec<[i32; 3]> {
    // No ray goes farther: 1.3 times the power at most, 0.225 of it for each step of 0.3.
    let reach = ((power * 1.3 / 0.225 * 0.3).ceil() as i32)
        .saturating_add(1)
        .clamp(1, KEPT);
    let side = 2 * reach + 1;
    let middle = center.map(|c| c.floor() as i32);
    // Where `cell` is kept, for those within `reach`.
    let index = |cell: [i32; 3]| {
        let [x, y, z] = [0, 1, 2].map(|a| cell[a].saturating_sub(middle[a]).saturating_add(reach));
        let within = [x, y, z].iter().all(|i| (0..side).contains(i));
        within.then(|| ((x * side + y) * side + z) as usize)
    };
    // Most cells are crossed by many rays: each is read once.
    let mut kept = vec![Cell::Unread; (side * side * side) as usize];
    let mut farther = HashSet::new();
    let mut cells = Vec::new();
    let on_side = |i| i == 0 || i == RAYS - 1;
    for x in 0..RAYS {
        for y in 0..RAYS {
            for z in 0..RAYS {
                if !(on_side(x) || on_side(y) || on_side(z)) {
                    continue;
                }
                // Computed as `float`, then widened.
                let way = [x, y, z].map(|i| f64::from(i as f32 / 15.0 * 2.0 - 1.0));
                let length = way.iter().map(|c| c * c).sum::<f64>().sqrt();
                let step = way.map(|c| c / length * f64::from(0.3_f32));
                let mut left = power * (0.7 + random.next_float() * 0.6);
                let mut at = center;
                while left > 0.0 {
                    let cell = at.map(|c| c.floor() as i32);
                    let slot = index(cell);
                    let mut unkept = Cell::Unread;
                    let found = slot.map_or(&mut unkept, |slot| &mut kept[slot]);
                    if matches!(found, Cell::Unread) {
                        *found = read(chunks, cell, takes);
                    }
                    let Cell::Takes { loss, taken } = found else {
                        break;
                    };
                    left -= *loss;
                    if left > 0.0 && !*taken {
                        *taken = true;
                        if slot.is_some() || farther.insert(cell) {
                            cells.push(cell);
                        }
                    }
                    at = [0, 1, 2].map(|a| at[a] + step[a]);
                    left -= 0.225_000_01;
                }
            }
        }
    }
    as_java_set(cells)
}

/// The order of a Java `HashSet<BlockPos>` to which `cells` were added in this one: by the slot
/// of each in the table, then by arrival.
fn as_java_set(mut cells: Vec<[i32; 3]>) -> Vec<[i32; 3]> {
    let mut slots = 16;
    while cells.len() * 4 > slots * 3 {
        slots *= 2;
    }
    cells.sort_by_key(|&[x, y, z]| {
        // `Vec3i.hashCode`, then the spreading of `HashMap`.
        let hash = y.wrapping_add(z.wrapping_mul(31));
        let hash = hash.wrapping_mul(31).wrapping_add(x) as u32;
        (hash ^ (hash >> 16)) as usize & (slots - 1)
    });
    cells
}

/// `StackCollector`: what drops is joined to what is alike, up to 16.
fn join(drops: &mut Vec<(BlockPos, Stack)>, pos: BlockPos, mut stack: Stack) {
    for (_, held) in drops.iter_mut() {
        if held.kind == stack.kind && held.count + stack.count <= stack.kind.max {
            let room = stack.kind.max.min(JOINED) - held.count;
            let moved = room.clamp(0, stack.count);
            held.count += moved;
            stack.count -= moved;
        }
        if stack.count <= 0 {
            return;
        }
    }
    drops.push((pos, stack));
}

mod entities;
pub(super) use entities::contents;
#[cfg(test)]
mod entity_tests;
#[cfg(test)]
mod tests;
