//! Where the creatures of a chunk appear and which (`NaturalSpawner.spawnCategoryForChunk`).
//!
//! The work for a chunk and a category: one column is drawn, then at most 3 packs of 4
//! places are looked at, each with a distance to every player.

use blazerod_data::{Block, BlockState, Fluid};
use blazerod_world::ChunkPos;
use blazerod_world::heightmap::HeightmapType;
use blazerod_world::save::GameType;
use blazerod_worldgen::random::RandomSource;

use super::lists::{self, Listed};
use super::{Game, PERSISTENT_EVERY, Round, chunk_of, within};
use crate::block::has_tag;
use crate::collision::{BlockView, Bounds, Collider, Mover};
use crate::entities::Entity;
use crate::mob::{Category, SPECIES, SpawnRule, Species};

/// How near to a player and to the world spawn nothing appears.
const CLEAR: f64 = 24.0;
/// The packs of a column, and the most one pack draws before its species is known.
const PACKS: usize = 3;
/// `getMaxSpawnClusterSize`: no more from one column.
const CLUSTER: u32 = 4;
/// The most light of an animal's place which is too little.
const DIM: u8 = 8;
const FULL_CUBE: [f64; 6] = [0.0, 0.0, 0.0, 1.0, 1.0, 1.0];

/// `isValidEmptySpawnBlock`, for a creature which no burning or prickly block spares.
fn empty(state: BlockState) -> bool {
    let block = state.block();
    let burning = has_tag(block, "minecraft:fire")
        || matches!(
            block,
            Block::LAVA | Block::MAGMA_BLOCK | Block::LAVA_CAULDRON
        )
        || (has_tag(block, "minecraft:campfires")
            && state
                .properties()
                .any(|property| property == ("lit", "true")));
    let prickly = matches!(
        block,
        Block::WITHER_ROSE | Block::SWEET_BERRY_BUSH | Block::CACTUS | Block::POWDER_SNOW
    );
    state.collision_shape() != [FULL_CUBE]
        && !state.signal_source()
        && state.fluid() == Fluid::EMPTY
        && !has_tag(block, "minecraft:prevent_mob_spawning_inside")
        && !burning
        && !prickly
}

impl Game {
    /// The spawning of one tick.
    pub(in crate::game) fn spawn_naturally(&mut self) {
        let due = self.time % PERSISTENT_EVERY == 0;
        // The categories the server has a species of: no monster yet.
        let made = |category: &Category| {
            let mut species = SPECIES.iter();
            species.any(|one| one.category == *category && one.spawn_rule.is_some())
        };
        // No round, and no draw, while nothing could be made.
        let mut tried = Category::ALL.iter();
        if !tried.any(|category| made(category) && (due || !category.persistent())) {
            return;
        }
        let mut round = self.spawn_round();
        let mut categories = round.categories.clone();
        categories.retain(made);
        for chunk in std::mem::take(&mut round.chunks) {
            for &category in &categories {
                if round.allows(chunk, category) {
                    self.spawn_in(chunk, category, &mut round);
                }
            }
        }
    }

    /// `getRandomPosWithin`, then `spawnCategoryForPosition`.
    fn spawn_in(&mut self, chunk: ChunkPos, category: Category, round: &mut Round) {
        let Some(loaded) = self.chunks.get(chunk) else {
            return;
        };
        #[cfg(test)]
        {
            self.spawning.columns += 1;
        }
        let min_y = loaded.chunk.min_y();
        let random = &mut self.entities.random;
        let [dx, dz] = [(); 2].map(|()| random.next_int_bounded(16));
        let surface = loaded.chunk.heightmap(HeightmapType::WorldSurface);
        // The first free block above the highest one which is not air.
        let free = surface.get(dx as usize, dz as usize) as i32;
        let y = min_y + random.next_int_bounded(free + 1);
        let [x, z] = [(chunk.x << 4) + dx, (chunk.z << 4) + dz];
        let conductor = |state: BlockState| state.redstone_conductor();
        if y <= min_y || self.chunks.block_state(x, y, z).is_none_or(conductor) {
            return;
        }
        let mut made = 0;
        for _ in 0..PACKS {
            let [mut px, mut pz] = [x, z];
            let mut listed: Option<&Listed> = None;
            let mut size = (self.entities.random.next_float() * 4.0).ceil() as i32;
            let mut others = 0;
            let mut tried = 0;
            while tried < size {
                tried += 1;
                #[cfg(test)]
                {
                    self.spawning.places += 1;
                }
                let random = &mut self.entities.random;
                px += random.next_int_bounded(6) - random.next_int_bounded(6);
                pz += random.next_int_bounded(6) - random.next_int_bounded(6);
                let at = [px, y, pz];
                if !self.far_enough(at, chunk) {
                    continue;
                }
                if listed.is_none() {
                    let Some(biome) = self.biome_at(at) else {
                        continue;
                    };
                    let list = lists::list(biome, category);
                    let Some(found) = lists::pick(list, &mut self.entities.random) else {
                        break;
                    };
                    listed = Some(found);
                    size = found.pack(&mut self.entities.random);
                }
                let Some(entry) = listed else { continue };
                // The pack of a species the server does not have yet comes to nothing.
                let Some(species) = Species::of(&entry.kind) else {
                    break;
                };
                if !self.spawns_at(species, entry, at)
                    || !self.make_spawned(species, at, others, round)
                {
                    continue;
                }
                others += 1;
                made += 1;
                if made >= CLUSTER {
                    return;
                }
            }
        }
    }

    /// `isRightDistanceToPlayerAndSpawnPoint`: a player who is not a spectator, but none
    /// within 24 blocks, the world spawn neither, in a chunk which may be spawned in.
    fn far_enough(&self, [x, y, z]: [i32; 3], chunk: ChunkPos) -> bool {
        let at = [f64::from(x) + 0.5, f64::from(y), f64::from(z) + 0.5];
        let squared = |to: [f64; 3]| (0..3).map(|i| (at[i] - to[i]).powi(2)).sum::<f64>();
        let players = self.players.values();
        let nearest = players
            .filter(|p| p.player.game_mode != GameType::Spectator)
            .map(|p| squared(p.player.position))
            .min_by(f64::total_cmp);
        if nearest.is_none_or(|distance| distance <= CLEAR * CLEAR) {
            return false;
        }
        let spawn = &self.rules.spawn;
        let middle = spawn.pos.map(|c| f64::from(c) + 0.5);
        if spawn.dimension == "minecraft:overworld" && squared(middle) < CLEAR * CLEAR {
            return false;
        }
        let (there_x, there_z) = chunk_of(at);
        let there = ChunkPos {
            x: there_x,
            z: there_z,
        };
        there == chunk
            || (super::super::entities::listed(&self.chunks, &self.tickets, [there.x, there.z])
                && within(self.border.edges(), there))
    }

    /// `isValidSpawnPostitionForType`: listed where it is, on ground its rule takes, with
    /// room for it.
    fn spawns_at(&mut self, species: &Species, entry: &Listed, [x, y, z]: [i32; 3]) -> bool {
        let here = self.biome_at([x, y, z]);
        if !here.is_some_and(|biome| lists::list(biome, species.category).contains(entry)) {
            return false;
        }
        if !self.on_ground(species, [x, y, z]) {
            return false;
        }
        let bounds = spawn_bounds(
            species,
            [f64::from(x) + 0.5, f64::from(y), f64::from(z) + 0.5],
        );
        !Collider::default().touches(&self.chunks, Mover::default(), bounds)
    }

    /// `ON_GROUND`, then the rule of the species.
    pub(super) fn on_ground(&mut self, species: &Species, [x, y, z]: [i32; 3]) -> bool {
        let state = |dy: i32| self.chunks.block_state(x, y + dy, z);
        let Some(below) = state(-1) else {
            return false;
        };
        let free = [0, 1].into_iter().all(|dy| state(dy).is_some_and(empty));
        if !below.valid_spawn() || !free {
            return false;
        }
        match species.spawn_rule {
            Some(SpawnRule::Animal) => {
                has_tag(below.block(), "minecraft:animals_spawnable_on")
                    && self.chunks.brightness(x, y, z) > DIM
            }
            Some(SpawnRule::Monster) => self.dark_enough([x, y, z]),
            None => false,
        }
    }

    /// `Monster.isDarkEnoughToSpawn` in the overworld, whose dimension type lets no light of
    /// blocks in (`monster_spawn_block_light_limit`) and draws the most light allowed among
    /// 0 to 7 (`monster_spawn_light_level`).
    pub(super) fn dark_enough(&mut self, [x, y, z]: [i32; 3]) -> bool {
        let random = &mut self.entities.random;
        if i32::from(self.chunks.sky_light(x, y, z)) > random.next_int_bounded(32) {
            return false;
        }
        if self.chunks.block_light(x, y, z) > 0 {
            return false;
        }
        // In a thunderstorm the sky counts for 10 less, whatever the hour.
        let darken = if self.is_thundering() {
            10
        } else {
            self.sky_darken()
        };
        let light = crate::block::light_now(&self.chunks, [x, y, z], darken);
        i32::from(light) <= self.entities.random.next_int_bounded(8)
    }

    /// `Level.isUnobstructed`: no player but the spectators and no creature in the box. No
    /// liquid either: a box no wider than a block holds the cells found empty.
    pub(super) fn unobstructed(&self, bounds: Bounds) -> bool {
        let met = |other: Bounds| {
            (0..3).all(|a| other.min[a] < bounds.max[a] && other.max[a] > bounds.min[a])
        };
        let players = self.players.values();
        let player = players
            .filter(|p| p.player.game_mode != GameType::Spectator && !p.death.buried)
            .any(|p| {
                let height = super::super::posture::size(p.body.pose).0;
                met(Bounds::player(p.player.position, height))
            });
        let span =
            |a: usize| ((bounds.min[a] - 2.0) as i32 >> 4)..=((bounds.max[a] + 2.0) as i32 >> 4);
        let store = &self.entities.store;
        !player
            && !span(0).any(|cx| {
                span(2).any(|cz| {
                    store.in_chunk([cx, cz]).into_iter().any(|at| {
                        matches!(&store.entry(at).entity, Entity::Mob(mob) if met(mob.body.bounds()))
                    })
                })
            })
    }

    /// A creature of `species` in the block `at`, after `others` of its pack, unless
    /// somebody stands there.
    fn make_spawned(
        &mut self,
        species: &'static Species,
        at: [i32; 3],
        others: u32,
        round: &mut Round,
    ) -> bool {
        let yaw = self.entities.random.next_float() * 360.0;
        let [x, y, z] = at;
        let position = [f64::from(x) + 0.5, f64::from(y), f64::from(z) + 0.5];
        if !self.unobstructed(spawn_bounds(species, position)) {
            return false;
        }
        self.add_new(species, position, yaw, others);
        let (x, z) = chunk_of(position);
        round.spawned(ChunkPos { x, z }, species.category);
        true
    }

    /// The creature itself, once its place is found good.
    pub(super) fn add_new(
        &mut self,
        species: &'static Species,
        position: [f64; 3],
        yaw: f32,
        others: u32,
    ) {
        let mut mob = self.new_mob_of_pack(species, position, others);
        (mob.yaw, mob.head_yaw) = (yaw, yaw);
        self.add_entity(Entity::from(mob));
    }
}

/// `getSpawnAABB` of an adult standing at `position`.
pub(super) fn spawn_bounds(species: &Species, [cx, y, cz]: [f64; 3]) -> Bounds {
    let [width, height, _] = species.size[0];
    let half = f64::from(width / 2.0);
    Bounds {
        min: [cx - half, y, cz - half],
        max: [cx + half, y + f64::from(height), cz + half],
    }
}

#[cfg(test)]
mod tests;
