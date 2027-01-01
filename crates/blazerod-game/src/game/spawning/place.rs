//! Where the creatures of a chunk appear and which (`NaturalSpawner.spawnCategoryForChunk`).
//!
//! The work for a chunk and a category: one column is drawn, then at most 3 packs of 4
//! places are looked at, each with a distance to every player.

use blazerod_data::{Block, BlockState, EntityType, Fluid};
use blazerod_world::ChunkPos;
use blazerod_world::heightmap::HeightmapType;
use blazerod_world::save::{Difficulty, GameType};
use blazerod_worldgen::random::RandomSource;

use super::lists::{self, Listed};
use super::{Game, Round, chunk_of, within};
use crate::block::has_tag;
use crate::collision::{BlockView, Bounds, Collider, Mover};
use crate::entities::Entity;
use crate::game::LEVELS;
use crate::game::mobs::biome_tagged;
use crate::game::weather::sees_sky;
use crate::mob::{Category, Pack, SPECIES, SpawnRule, Species};

/// How near to a player and to the world spawn nothing appears.
const CLEAR: f64 = 24.0;
/// The packs of a column, and the most one pack draws before its species is known.
const PACKS: usize = 3;
/// `getMaxSpawnClusterSize`: no more from one column.
const CLUSTER: u32 = 4;
/// The most light of an animal's place which is too little.
const DIM: u8 = 8;
const FULL_CUBE: [f64; 6] = [0.0, 0.0, 0.0, 1.0, 1.0, 1.0];

/// The square of the distance between two points.
fn squared(from: [f64; 3], to: [f64; 3]) -> f64 {
    (0..3).map(|i| (from[i] - to[i]).powi(2)).sum()
}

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
        // The categories the server has a species of.
        let made = |category: &Category| {
            let mut species = SPECIES.iter();
            species.any(|one| one.category == *category && one.spawn_rule.is_some())
        };
        // No round, and no draw, while nothing could be made.
        if !self.tried_categories().iter().any(made) {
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
            let mut pack = Pack::default();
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
                    let Some(list) = self.mobs_at(category, at) else {
                        continue;
                    };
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
                if !self.spawns_at(species, entry, at) {
                    continue;
                }
                let Some(charge) = self.afforded(species, at, round) else {
                    continue;
                };
                if !self.make_spawned(species, at, (others, &mut pack), round) {
                    continue;
                }
                round.charged(at, charge);
                others += 1;
                made += 1;
                // `getMaxSpawnClusterSize`: a ghast comes alone.
                if made >= CLUSTER || species.kind == blazerod_data::EntityType::GHAST {
                    return;
                }
            }
        }
    }

    /// `isRightDistanceToPlayerAndSpawnPoint`: a player who is not a spectator, but none
    /// within 24 blocks, the world spawn neither, in a chunk which may be spawned in.
    fn far_enough(&self, [x, y, z]: [i32; 3], chunk: ChunkPos) -> bool {
        let at = [f64::from(x) + 0.5, f64::from(y), f64::from(z) + 0.5];
        let nearest = self.nearest_player_squared(at);
        if nearest.is_none_or(|distance| distance <= CLEAR * CLEAR) {
            return false;
        }
        let spawn = &self.rules.spawn;
        let middle = spawn.pos.map(|c| f64::from(c) + 0.5);
        if spawn.dimension == "minecraft:overworld" && squared(at, middle) < CLEAR * CLEAR {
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

    /// The square of the distance from `at` to the nearest player who is not a spectator.
    fn nearest_player_squared(&self, at: [f64; 3]) -> Option<f64> {
        let players = self.players.values();
        players
            .filter(|p| p.player.game_mode != GameType::Spectator)
            .map(|p| squared(at, p.player.position))
            .min_by(f64::total_cmp)
    }

    /// `isValidSpawnPostitionForType`: listed where it is, not too far for one which may not
    /// appear far, on ground its rule takes, with room for it.
    fn spawns_at(&mut self, species: &Species, entry: &Listed, [x, y, z]: [i32; 3]) -> bool {
        let here = self.mobs_at(species.category, [x, y, z]);
        if !here.is_some_and(|list| list.contains(entry)) {
            return false;
        }
        // `canSpawnFarFromPlayer`: the creatures only.
        let at = [f64::from(x) + 0.5, f64::from(y), f64::from(z) + 0.5];
        let farthest = species.category.despawn_distance();
        let far = self
            .nearest_player_squared(at)
            .is_some_and(|distance| distance > farthest * farthest);
        if far && species.category != Category::Creature {
            return false;
        }
        if !self.on_ground(species, [x, y, z]) {
            return false;
        }
        !self.hemmed(species, at)
    }

    /// Whether the blocks leave no room for one to appear at `position`.
    pub(in crate::game) fn hemmed(&self, species: &Species, position: [f64; 3]) -> bool {
        let room = room_bounds(species, position);
        Collider::default().touches(&self.chunks, Mover::default(), room)
    }

    /// `ON_GROUND`, then the rule of the species: a block which takes a spawn, with two empty
    /// blocks on it.
    pub(in crate::game) fn on_ground(&mut self, species: &Species, [x, y, z]: [i32; 3]) -> bool {
        let state = |dy: i32| self.chunks.block_state(x, y + dy, z);
        if species.spawn_rule == Some(SpawnRule::Drowned) {
            // `IN_WATER`: water, with no block above it which would smother.
            let wet = state(0).is_some_and(|state| state.fluid().name().ends_with("water"));
            let open = state(1).is_some_and(|above| !above.redstone_conductor());
            return wet && open && self.rule_holds(species, [x, y, z]);
        }
        if species.spawn_rule == Some(SpawnRule::Strider) {
            // `IN_LAVA`.
            let molten = state(0).is_some_and(|state| state.fluid().name().ends_with("lava"));
            return molten && self.rule_holds(species, [x, y, z]);
        }
        // A magma block takes what fire leaves alone (`Blocks.MAGMA_BLOCK`'s `isValidSpawn`);
        // `valid_spawn` is what a zombie gets.
        let valid = state(-1).is_some_and(|ground| {
            ground.valid_spawn() || (ground.block() == Block::MAGMA_BLOCK && species.fire_immune())
        });
        valid
            && [0, 1].into_iter().all(|dy| state(dy).is_some_and(empty))
            && self.rule_holds(species, [x, y, z])
    }

    /// `checkSpawnRules` of the species: what it wants of the ground and of the light.
    pub(in crate::game) fn rule_holds(&mut self, species: &Species, [x, y, z]: [i32; 3]) -> bool {
        let below = self.chunks.block_state(x, y - 1, z);
        match species.spawn_rule {
            Some(SpawnRule::Animal) => {
                below.is_some_and(|below| has_tag(below.block(), "minecraft:animals_spawnable_on"))
                    && self.chunks.brightness(x, y, z) > DIM
            }
            // The darkness draws come before the ground, as `checkMonsterSpawnRules`.
            Some(SpawnRule::Monster) => {
                self.dark_enough([x, y, z]) && below.is_some_and(BlockState::valid_spawn)
            }
            Some(SpawnRule::SurfaceMonster) => {
                let chunk = ChunkPos {
                    x: x >> 4,
                    z: z >> 4,
                };
                self.dark_enough([x, y, z])
                    && below.is_some_and(BlockState::valid_spawn)
                    && self
                        .chunks
                        .get(chunk)
                        .is_some_and(|c| sees_sky(&self.chunks, c, [x, y, z]))
            }
            Some(SpawnRule::Slime) => self.slime_rule([x, y, z]),
            Some(SpawnRule::AnyLight) => self.rules.difficulty != Difficulty::Peaceful,
            Some(SpawnRule::Ghast) => {
                self.rules.difficulty != Difficulty::Peaceful
                    && self.entities.random.next_int_bounded(20) == 0
            }
            // The ground is `ON_GROUND`'s to ask, which a spawner does not.
            Some(SpawnRule::Piglin) => {
                below.is_none_or(|below| below.block() != Block::NETHER_WART_BLOCK)
            }
            Some(SpawnRule::ZombifiedPiglin) => {
                self.rules.difficulty != Difficulty::Peaceful
                    && below.is_none_or(|below| below.block() != Block::NETHER_WART_BLOCK)
            }
            Some(SpawnRule::MagmaCube) => true,
            Some(SpawnRule::ColdMonster) => {
                self.dark_enough([x, y, z])
                    && below.is_some_and(BlockState::valid_spawn)
                    && (cold_underground(self.biome_at([x, y, z]))
                        || self.sky_above_snow([x, y, z]))
            }
            Some(SpawnRule::Drowned) => self.drowned_rule([x, y, z]),
            Some(SpawnRule::Strider) => self.lava_under_air([x, y, z]),
            None => false,
        }
    }

    /// `checkStriderSpawnRules`: what is on the lava above is air.
    fn lava_under_air(&self, [x, mut y, z]: [i32; 3]) -> bool {
        loop {
            y += 1;
            let Some(state) = self.chunks.block_state(x, y, z) else {
                return false;
            };
            if !state.fluid().name().ends_with("lava") {
                return state.air();
            }
        }
    }

    /// `checkDrownedSpawnRules`: in the dark, over water, now and then: more often in rivers,
    /// elsewhere only well below the sea.
    fn drowned_rule(&mut self, [x, y, z]: [i32; 3]) -> bool {
        let wet = |y| {
            let state = self.chunks.block_state(x, y, z);
            state.is_some_and(|state| state.fluid().name().ends_with("water"))
        };
        let (over_water, in_water) = (wet(y - 1), wet(y));
        if !over_water {
            return false;
        }
        let dark = self.dark_enough([x, y, z]) && in_water;
        let river = self
            .biome_at([x, y, z])
            .is_some_and(|biome| biome_tagged(biome, "minecraft:more_frequent_drowned_spawns"));
        if river {
            self.entities.random.next_int_bounded(15) == 0 && dark
        } else {
            self.entities.random.next_int_bounded(40) == 0 && y < self.sea_level() - 5 && dark
        }
    }

    /// Whether the sky is seen from `pos`, or from the top of the powder snow it is under.
    fn sky_above_snow(&self, [x, y, z]: [i32; 3]) -> bool {
        let snow = |y| {
            let state = self.chunks.block_state(x, y, z);
            state.is_some_and(|state| state.block() == Block::POWDER_SNOW)
        };
        // Ends at the top of the world at the latest, where no block is.
        let top = (y + 1..).find(|&above| !snow(above)).unwrap_or(y + 1);
        let chunk = ChunkPos {
            x: x >> 4,
            z: z >> 4,
        };
        let chunk = self.chunks.get(chunk);
        chunk.is_some_and(|chunk| sees_sky(&self.chunks, chunk, [x, top - 1, z]))
    }

    /// `Monster.isDarkEnoughToSpawn`. The overworld's dimension type lets no light of blocks
    /// in (`monster_spawn_block_light_limit`) and draws the most light allowed among 0 to 7
    /// (`monster_spawn_light_level`); the Nether's lets block light be 7.
    pub(in crate::game) fn dark_enough(&mut self, [x, y, z]: [i32; 3]) -> bool {
        let sky = i32::from(self.chunks.sky_light(x, y, z));
        if sky > self.entities.random.next_int_bounded(32) {
            return false;
        }
        if LEVELS[self.dimension] == "minecraft:the_nether" {
            return self.chunks.block_light(x, y, z) <= 7;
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

    /// `Mob.checkSpawnObstruction`: no liquid in the box but for a drowned, and no player but the spectators
    /// nor creature (`Level.isUnobstructed`).
    pub(in crate::game) fn unobstructed(&self, species: &Species, bounds: Bounds) -> bool {
        let met = |other: Bounds| {
            (0..3).all(|a| other.min[a] < bounds.max[a] && other.max[a] > bounds.min[a])
        };
        let players = self.players.values();
        let player = players
            .filter(|p| p.player.game_mode != GameType::Spectator && !p.death.buried)
            .any(|p| met(p.size().bounds(p.player.position)));
        let span =
            |a: usize| ((bounds.min[a] - 2.0) as i32 >> 4)..=((bounds.max[a] + 2.0) as i32 >> 4);
        let store = &self.entities.store;
        // `Level.containsAnyLiquid`.
        let cells = |a: usize| bounds.min[a].floor() as i32..bounds.max[a].ceil() as i32;
        let wet = |x, y, z| {
            let state = self.chunks.block_state(x, y, z);
            state.is_some_and(|state| state.fluid() != Fluid::EMPTY)
        };
        let liquid = cells(0).any(|x| cells(1).any(|y| cells(2).any(|z| wet(x, y, z))));
        !player
            && (!liquid || species.kind == EntityType::DROWNED)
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
        pack: (u32, &mut Pack),
        round: &mut Round,
    ) -> bool {
        let yaw = self.entities.random.next_float() * 360.0;
        let [x, y, z] = at;
        let position = [f64::from(x) + 0.5, f64::from(y), f64::from(z) + 0.5];
        if !self.unobstructed(species, spawn_bounds(species, position)) {
            return false;
        }
        self.add_new(species, position, yaw, pack);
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
        (others, pack): (u32, &mut Pack),
    ) {
        let mut mob = self.new_mob_of_pack(species, position, others, pack);
        (mob.yaw, mob.head_yaw) = (yaw, yaw);
        self.add_entity(Entity::from(mob));
    }
}

/// `getSpawnAABB` of an adult standing at `position`.
pub(in crate::game) fn spawn_bounds(species: &Species, position: [f64; 3]) -> Bounds {
    grown_bounds(species, position, 1.0)
}

/// `getSpawnAABB`: the room among the blocks which one asks for where it appears.
fn room_bounds(species: &Species, position: [f64; 3]) -> Bounds {
    // A slime or magma cube appears only where four times the smallest one would fit
    // (`spawnDimensionsScale`).
    let cube = matches!(
        species.kind,
        blazerod_data::EntityType::SLIME | blazerod_data::EntityType::MAGMA_CUBE
    );
    grown_bounds(species, position, if cube { 4.0 } else { 1.0 })
}

/// The box of one of `species` standing at `position`, `times` over.
fn grown_bounds(species: &Species, [cx, y, cz]: [f64; 3], times: f32) -> Bounds {
    let [width, height, _] = species.size[0];
    let half = f64::from(times * width / 2.0);
    Bounds {
        min: [cx - half, y, cz - half],
        max: [cx + half, y + f64::from(times * height), cz + half],
    }
}

#[cfg(test)]
mod tests;

/// The biomes where the sky is not asked for (`spawns_cold_variants_underground`).
pub(in crate::game) fn cold_underground(biome: Option<u16>) -> bool {
    let tag = "minecraft:spawns_cold_variants_underground";
    biome.is_some_and(|biome| biome_tagged(biome, tag))
}
