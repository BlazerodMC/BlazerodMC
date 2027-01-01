//! Water and lava: how they flow (`FlowingFluid`, `WaterFluid`, `LavaFluid`) and what asks them
//! to (`LiquidBlock`, the waterlogged blocks).
//!
//! The order is what players see: vanilla's order of the directions is kept everywhere, as it
//! decides which tick is scheduled first. Bubble columns are in [`crate::block::bubble`].
//! Not done: currents on anything but a fishing bobber, lava setting fire.

pub(crate) mod bucket;
mod current;
mod shape;
mod sponge;
#[cfg(test)]
pub(crate) mod tests;

use std::sync::LazyLock;

use blazerod_data::synced::TAGS;
use blazerod_data::{Block, BlockState, Fluid, SoundEvent, properties};
use blazerod_worldgen::random::RandomSource;

use crate::block::{Direction, bubble};
use crate::loaded_chunks::LoadedChunks;
use crate::world_change::{UPDATE_ALL, UPDATE_CLIENTS, UPDATE_NEIGHBORS};
use blazerod_world::ticks::NORMAL_PRIORITY;
pub(crate) use current::{current, push, wets};
pub(crate) use shape::passes;

/// `Direction.Plane.HORIZONTAL`.
const HORIZONTAL: [Direction; 4] = [
    Direction::North,
    Direction::East,
    Direction::South,
    Direction::West,
];
/// The amount of a source and of a falling column.
const FULL: u8 = 8;
/// What the slope search gives when it finds no hole.
const NO_HOLE: u8 = u8::MAX;
/// `Block.UPDATE_ALL_IMMEDIATE`, as `AbstractCandleBlock.setLit` writes.
pub(crate) const ALL_IMMEDIATE: u16 = UPDATE_NEIGHBORS | UPDATE_CLIENTS | 8;

/// The game rules and the attribute of the dimension fluids depend on.
#[derive(Debug, Clone, Copy)]
pub(crate) struct FluidRules {
    /// `water_source_conversion`.
    pub water_sources: bool,
    /// `lava_source_conversion`.
    pub lava_sources: bool,
    /// `minecraft:gameplay/fast_lava`, which only the nether has: it is not served yet.
    pub fast_lava: bool,
    /// `minecraft:gameplay/water_evaporates`, the nether's too.
    pub water_evaporates: bool,
}

impl Default for FluidRules {
    fn default() -> Self {
        Self {
            water_sources: true,
            lava_sources: false,
            fast_lava: false,
            water_evaporates: false,
        }
    }
}

impl FluidRules {
    /// `getTickDelay`.
    pub(crate) fn tick_delay(self, fluid: Fluid) -> i32 {
        match fluid {
            Fluid::WATER => 5,
            _ if self.fast_lava => 10,
            _ => 30,
        }
    }

    /// `getDropOff`: what a block of distance takes from the amount.
    fn drop_off(self, fluid: Fluid) -> u8 {
        if fluid == Fluid::WATER || self.fast_lava {
            1
        } else {
            2
        }
    }

    /// `getSlopeFindDistance`.
    fn slope_distance(self, fluid: Fluid) -> u8 {
        if fluid == Fluid::WATER || self.fast_lava {
            4
        } else {
            2
        }
    }

    fn makes_sources(self, fluid: Fluid) -> bool {
        match fluid {
            Fluid::WATER => self.water_sources,
            _ => self.lava_sources,
        }
    }
}

/// What a fluid does that is seen or heard, apart from the blocks it changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FluidEffect {
    Sound(SoundEvent),
    /// `levelEvent` 1501: lava hisses.
    Fizz,
    /// A wet sponge dried where water evaporates.
    Dried,
}

/// A `FluidState` of water or lava.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Liquid {
    pub fluid: Fluid,
    /// From 1 to 8.
    pub amount: u8,
    pub falling: bool,
}

impl Liquid {
    /// The fluid of a block: a liquid block, a waterlogged one or a water plant.
    pub(crate) fn of(state: BlockState) -> Option<Self> {
        let fluid = state.fluid();
        (fluid != Fluid::EMPTY).then(|| Self {
            fluid,
            amount: state.fluid_amount(),
            falling: state.fluid_falling(),
        })
    }

    /// A source of `fluid`.
    fn source_of(fluid: Fluid) -> Self {
        Self {
            fluid,
            amount: FULL,
            falling: false,
        }
    }

    fn source(self) -> bool {
        self.amount == FULL && !self.falling
    }

    /// `createLegacyBlock`.
    pub(crate) fn block(self) -> BlockState {
        let block = match self.fluid {
            Fluid::WATER => Block::WATER,
            _ => Block::LAVA,
        };
        let falling = if self.falling { FULL } else { 0 };
        let level = FULL.saturating_sub(self.amount) + falling;
        let state = block.default_state();
        state.set(properties::LEVEL, level).unwrap_or(state)
    }
}

/// The block of the fluid `state` holds, air without one: what is left where it is removed.
pub(crate) fn left_by(state: BlockState) -> BlockState {
    Liquid::of(state).map_or_else(air, Liquid::block)
}

fn air() -> BlockState {
    Block::AIR.default_state()
}

fn is_liquid_block(state: BlockState) -> bool {
    matches!(state.block(), Block::WATER | Block::LAVA)
}

/// Whether `updateShape` of `state` asks for a tick of its fluid, its neighbour towards `towards`
/// having become `next`.
pub(crate) fn asked_by_shape(
    state: BlockState,
    towards: Direction,
    next: BlockState,
) -> Option<Fluid> {
    let liquid = Liquid::of(state)?;
    let kelp = matches!(next.block(), Block::KELP | Block::KELP_PLANT);
    let up = towards == Direction::Up;
    let asks = match state.block() {
        Block::WATER | Block::LAVA => {
            liquid.source() || Liquid::of(next).is_some_and(Liquid::source)
        }
        // Says nothing.
        Block::TALL_SEAGRASS => false,
        // Turns into the other kelp instead, or back.
        Block::KELP => !(up && kelp),
        Block::KELP_PLANT => !up || kelp,
        _ => true,
    };
    asks.then_some(liquid.fluid)
}

/// Blocks a fluid flows into although it is not a container (`washed_away_by_fluids`).
static WASHED_AWAY: LazyLock<Vec<u16>> = LazyLock::new(|| {
    let mut tags = TAGS
        .iter()
        .filter(|registry| registry.registry == Block::REGISTRY.name)
        .flat_map(|registry| registry.tags);
    let tag = tags.find(|(name, _)| *name == "minecraft:washed_away_by_fluids");
    let mut ids = tag.map_or_else(Vec::new, |(_, ids)| ids.to_vec());
    ids.sort_unstable();
    ids
});

fn water_plant(block: Block) -> bool {
    matches!(
        block,
        Block::KELP | Block::KELP_PLANT | Block::SEAGRASS | Block::TALL_SEAGRASS
    )
}

fn double_slab(state: BlockState) -> bool {
    state.get(properties::TYPE) == Some(properties::Type::Double)
}

/// `LiquidBlockContainer`: the blocks which hold water themselves.
const CONTAINER: u8 = 1;
/// `canHoldAnyFluid`.
const HOLDS_ANY: u8 = 2;

/// Both, of each state, computed once: the slope search asks for hundreds of states at a time.
static KINDS: LazyLock<Vec<u8>> = LazyLock::new(|| {
    let kind = |state: BlockState| {
        let container = state.get(properties::WATERLOGGED).is_some() || water_plant(state.block());
        let washed = WASHED_AWAY.binary_search(&state.block().id()).is_ok();
        u8::from(container) * CONTAINER + u8::from(container || washed) * HOLDS_ANY
    };
    (0..=u16::MAX)
        .map_while(BlockState::from_id)
        .map(kind)
        .collect()
});

fn container(state: BlockState) -> bool {
    KINDS[usize::from(state.id())] & CONTAINER != 0
}

fn holds_any(state: BlockState) -> bool {
    KINDS[usize::from(state.id())] & HOLDS_ANY != 0
}

/// `canHoldSpecificFluid`, for a fluid nobody places by hand.
fn holds(state: BlockState, liquid: Option<Liquid>) -> bool {
    let water = liquid.is_some_and(|l| l.fluid == Fluid::WATER && l.source());
    let takes = water_plant(state.block()) || double_slab(state) || state.block() == Block::BARRIER;
    !container(state) || water && !takes
}

/// The world as fluids read it: a chunk which is not there stops them, and there is air above and
/// below the world.
fn at(chunks: &LoadedChunks, [x, y, z]: [i32; 3]) -> BlockState {
    use crate::collision::BlockView;
    let state = chunks.block_state(x, y, z);
    state.unwrap_or_else(|| Block::BEDROCK.default_state())
}

/// `canPassThroughWall` from the block at `pos` to its neighbour.
fn open(pos: [i32; 3], state: BlockState, direction: Direction, next: BlockState) -> bool {
    passes(pos, state, direction, direction.from(pos), next)
}

/// `canMaybePassThrough`.
fn may_pass(
    fluid: Fluid,
    pos: [i32; 3],
    state: BlockState,
    direction: Direction,
    next: BlockState,
) -> bool {
    let full = Liquid::of(next).is_some_and(|l| l.fluid == fluid && l.source());
    !full && holds_any(next) && open(pos, state, direction, next)
}

/// `FluidState.canBeReplacedWith`: whether `new`, coming from `direction`, takes the place of the
/// fluid of the block at `pos`.
fn replaceable(
    chunks: &LoadedChunks,
    pos: [i32; 3],
    old: Option<Liquid>,
    new: Option<Liquid>,
    direction: Direction,
) -> bool {
    let water = new.is_some_and(|l| l.fluid == Fluid::WATER);
    match old {
        None => true,
        Some(old) if old.fluid == Fluid::WATER => direction == Direction::Down && !water,
        // Lava gives way to water once it is deep enough (`getHeight`, 4/9).
        Some(old) => {
            let above = Liquid::of(at(chunks, Direction::Up.from(pos)));
            let deep = old.amount >= 4 || above.is_some_and(|l| l.fluid == old.fluid);
            water && deep
        }
    }
}

/// `getNewLiquid`: what the block at `pos` should hold of `fluid`, from its neighbours.
fn new_liquid(
    chunks: &LoadedChunks,
    fluid: Fluid,
    pos: [i32; 3],
    state: BlockState,
) -> Option<Liquid> {
    let rules = chunks.fluid_rules;
    let mut highest = 0;
    let mut sources = 0;
    for direction in HORIZONTAL {
        let next = at(chunks, direction.from(pos));
        let liquid = Liquid::of(next).filter(|l| l.fluid == fluid);
        if let Some(liquid) = liquid
            && open(pos, state, direction, next)
        {
            sources += u8::from(liquid.source());
            highest = highest.max(liquid.amount);
        }
    }
    let full = |amount, falling| {
        Some(Liquid {
            fluid,
            amount,
            falling,
        })
    };
    if sources >= 2 && rules.makes_sources(fluid) {
        let below = at(chunks, Direction::Down.from(pos));
        let source = Liquid::of(below).is_some_and(|l| l.fluid == fluid && l.source());
        if below.legacy_solid() || source {
            return full(FULL, false);
        }
    }
    let above = at(chunks, Direction::Up.from(pos));
    if Liquid::of(above).is_some_and(|l| l.fluid == fluid) && open(pos, state, Direction::Up, above)
    {
        return full(FULL, true);
    }
    let amount = highest.saturating_sub(rules.drop_off(fluid));
    (amount > 0).then_some(Liquid {
        fluid,
        amount,
        falling: false,
    })
}

/// The search for the nearest hole around one block (`SpreadContext`).
struct Slope<'a> {
    chunks: &'a LoadedChunks,
    fluid: Fluid,
    origin: [i32; 3],
    /// Whether each cell around is a hole, once asked: 5 away at most.
    holes: [Option<bool>; 121],
}

impl Slope<'_> {
    /// `isWaterHole`: whether the fluid could go down from `pos`.
    fn hole_under(&self, pos: [i32; 3], state: BlockState) -> bool {
        let below = at(self.chunks, Direction::Down.from(pos));
        let flowing = Some(Liquid {
            fluid: self.fluid,
            amount: FULL,
            falling: true,
        });
        open(pos, state, Direction::Down, below)
            && (Liquid::of(below).is_some_and(|l| l.fluid == self.fluid)
                || holds_any(below) && holds(below, flowing))
    }

    fn is_hole(&mut self, pos: [i32; 3], state: BlockState) -> bool {
        let cell = (pos[0] - self.origin[0] + 5) * 11 + (pos[2] - self.origin[2] + 5);
        let cell = cell as usize;
        if let Some(Some(hole)) = self.holes.get(cell) {
            return *hole;
        }
        let hole = self.hole_under(pos, state);
        if let Some(slot) = self.holes.get_mut(cell) {
            *slot = Some(hole);
        }
        hole
    }

    /// `getSlopeDistance`: how many steps from `pos`, `pass` steps from the origin, to a hole.
    fn distance(&mut self, pos: [i32; 3], state: BlockState, pass: u8, from: Direction) -> u8 {
        let mut lowest = NO_HOLE;
        for direction in HORIZONTAL {
            if direction == from {
                continue;
            }
            let to = direction.from(pos);
            let next = at(self.chunks, to);
            let flowing = Some(Liquid {
                fluid: self.fluid,
                amount: FULL,
                falling: true,
            });
            if may_pass(self.fluid, pos, state, direction, next) && holds(next, flowing) {
                if self.is_hole(to, next) {
                    return pass;
                }
                if pass < self.chunks.fluid_rules.slope_distance(self.fluid) {
                    let found = self.distance(to, next, pass + 1, direction.opposite());
                    lowest = lowest.min(found);
                }
            }
        }
        lowest
    }
}

/// One side a fluid could spread to.
#[derive(Clone, Copy)]
struct Way {
    /// The steps from that side to the nearest hole, [`NO_HOLE`] if none is near.
    distance: u8,
    /// What it would receive, if the fluid it holds gives way.
    receives: Option<Liquid>,
}

impl Slope<'_> {
    /// The way out of the origin, of state `state`, towards `direction`: `None` if the fluid
    /// cannot go there.
    fn way(&mut self, state: BlockState, direction: Direction) -> Option<Way> {
        let side = direction.from(self.origin);
        let next = at(self.chunks, side);
        if !may_pass(self.fluid, self.origin, state, direction, next) {
            return None;
        }
        let new = new_liquid(self.chunks, self.fluid, side, next);
        if !holds(next, new) {
            return None;
        }
        let distance = if self.is_hole(side, next) {
            0
        } else {
            self.distance(side, next, 1, direction.opposite())
        };
        let gives_way = replaceable(self.chunks, side, Liquid::of(next), new, direction);
        Some(Way {
            distance,
            receives: new.filter(|_| gives_way),
        })
    }
}

/// `getSpread`: what each side receives, given north, south, west then east, the order they are
/// filled in. Only the sides nearest a hole receive anything.
fn spread_to_which(
    chunks: &LoadedChunks,
    fluid: Fluid,
    pos: [i32; 3],
    state: BlockState,
) -> [Option<Liquid>; 4] {
    let mut slope = Slope {
        chunks,
        fluid,
        origin: pos,
        holes: [None; 121],
    };
    let [north, east, south, west] = HORIZONTAL.map(|direction| slope.way(state, direction));
    let ways = [north, south, west, east];
    // A side whose fluid stays counts too: it keeps the farther ones dry.
    let nearest = ways.iter().flatten().map(|way| way.distance).min();
    ways.map(|way| {
        way.filter(|way| Some(way.distance) == nearest)
            .and_then(|way| way.receives)
    })
}

impl LoadedChunks {
    /// `ServerLevel.tickFluid`, for a due tick: nothing if the fluid at `pos` is no longer it.
    pub(crate) fn tick_fluid(
        &mut self,
        pos: [i32; 3],
        fluid: Fluid,
        random: &mut impl RandomSource,
    ) {
        let mut state = at(self, pos);
        let Some(mut liquid) = Liquid::of(state).filter(|l| l.fluid == fluid) else {
            return;
        };
        if !liquid.source() {
            let new = new_liquid(self, fluid, pos, state);
            let delay = self.spread_delay(pos, liquid, new, random);
            let Some(new) = new else {
                self.change_block(pos, air(), UPDATE_ALL);
                return;
            };
            if new != liquid {
                liquid = new;
                state = new.block();
                self.change_block(pos, state, UPDATE_ALL);
                // Writing the block has already asked for this tick, with the plain delay: as in
                // vanilla, this one then changes nothing.
                self.schedule_fluid_tick(pos, fluid, delay);
            }
        }
        self.spread(pos, state, liquid);
    }

    /// `getSpreadDelay`: rising lava is four times slower, three times out of four.
    fn spread_delay(
        &self,
        pos: [i32; 3],
        old: Liquid,
        new: Option<Liquid>,
        random: &mut impl RandomSource,
    ) -> i32 {
        let delay = self.fluid_rules.tick_delay(old.fluid);
        let rising = new.is_some_and(|new| {
            let above = Liquid::of(at(self, Direction::Up.from(pos)));
            let covered = above.is_some_and(|l| l.fluid == old.fluid);
            !covered && !old.falling && !new.falling && new.amount > old.amount
        });
        if old.fluid == Fluid::LAVA && rising && random.next_int_bounded(4) != 0 {
            delay * 4
        } else {
            delay
        }
    }

    /// `spread`: down if it can, to the sides otherwise, or with three sources around.
    fn spread(&mut self, pos: [i32; 3], state: BlockState, liquid: Liquid) {
        let fluid = liquid.fluid;
        let down = Direction::Down.from(pos);
        let below = at(self, down);
        if may_pass(fluid, pos, state, Direction::Down, below) {
            let new = new_liquid(self, fluid, down, below);
            if replaceable(self, down, Liquid::of(below), new, Direction::Down) && holds(below, new)
            {
                // `LavaFluid.spreadTo`: onto water, lava turns it to stone and goes no further.
                if fluid == Fluid::LAVA && below.fluid() == Fluid::WATER {
                    if is_liquid_block(below) {
                        self.change_block(down, Block::STONE.default_state(), UPDATE_ALL);
                    }
                    self.fluid_effects.push((down, FluidEffect::Fizz));
                } else {
                    self.spread_to(down, below, new);
                }
                let source = |&side: &Direction| {
                    let liquid = Liquid::of(at(self, side.from(pos)));
                    liquid.is_some_and(|l| l.fluid == fluid && l.source())
                };
                if HORIZONTAL.iter().filter(|side| source(side)).count() >= 3 {
                    self.spread_to_sides(pos, state, liquid);
                }
                return;
            }
        }
        let slope = Slope {
            chunks: self,
            fluid,
            origin: pos,
            holes: [None; 121],
        };
        if liquid.source() || !slope.hole_under(pos, state) {
            self.spread_to_sides(pos, state, liquid);
        }
    }

    fn spread_to_sides(&mut self, pos: [i32; 3], state: BlockState, liquid: Liquid) {
        let amount = if liquid.falling {
            7
        } else {
            let drop = self.fluid_rules.drop_off(liquid.fluid);
            liquid.amount.saturating_sub(drop)
        };
        if amount == 0 {
            return;
        }
        let to = spread_to_which(self, liquid.fluid, pos, state);
        let sides = [
            Direction::North,
            Direction::South,
            Direction::West,
            Direction::East,
        ];
        for (side, new) in sides.into_iter().zip(to) {
            if let Some(new) = new {
                let side = side.from(pos);
                self.spread_to(side, at(self, side), Some(new));
            }
        }
    }

    /// `spreadTo`: a container takes the water, anything else is washed away.
    fn spread_to(&mut self, pos: [i32; 3], state: BlockState, liquid: Option<Liquid>) {
        if container(state) {
            if let Some(liquid) = liquid {
                self.place_liquid(pos, state, liquid);
            }
            return;
        }
        if !state.air() {
            // `beforeDestroyingBlock`.
            if liquid.is_some_and(|l| l.fluid == Fluid::LAVA) {
                self.fluid_effects.push((pos, FluidEffect::Fizz));
            }
            self.destroy(pos, state);
            self.change_block(pos, left_by(state), UPDATE_ALL);
        }
        self.change_block(pos, liquid.map_or_else(air, Liquid::block), UPDATE_ALL);
    }

    /// The drops of `destroyBlock`, for which the block entity is kept.
    pub(crate) fn destroy(&mut self, pos: [i32; 3], state: BlockState) {
        self.keep_for_drops(pos, state);
        self.destroyed.push((pos, state));
    }

    /// What the block entity of `state`, about to be destroyed, gives to its drops.
    pub(crate) fn keep_for_drops(&mut self, pos: [i32; 3], state: BlockState) {
        if state.block_entity()
            && let Some(entity) = self.synced_block_entity(pos).cloned()
        {
            self.washed_entities.push((pos, entity));
        }
    }

    /// `placeLiquid` of the blocks which can be waterlogged. False if the block takes no water.
    pub(crate) fn place_liquid(
        &mut self,
        pos: [i32; 3],
        state: BlockState,
        liquid: Liquid,
    ) -> bool {
        let dry = state.get(properties::WATERLOGGED) == Some(false) && !double_slab(state);
        if !dry || liquid.fluid != Fluid::WATER || !liquid.source() {
            return false;
        }
        let mut wet = state.set(properties::WATERLOGGED, true).unwrap_or(state);
        let mut flags = UPDATE_ALL;
        // Water puts candles and campfires out.
        let mut sound = None;
        if state.get(properties::LIT) == Some(true) {
            let class = state.block().class();
            let out = match class {
                "CandleBlock" => Some(SoundEvent::BLOCK_CANDLE_EXTINGUISH),
                "CampfireBlock" => Some(SoundEvent::ENTITY_GENERIC_EXTINGUISH_FIRE),
                _ => None,
            };
            if let Some(out) = out {
                wet = wet.set(properties::LIT, false).unwrap_or(wet);
                sound = Some(out);
                if class == "CandleBlock" {
                    flags = ALL_IMMEDIATE;
                }
            }
        }
        if state.block().class() == "DriedGhastBlock" {
            sound = Some(SoundEvent::BLOCK_DRIED_GHAST_PLACE_IN_WATER);
        }
        self.change_block(pos, wet, flags);
        self.schedule_fluid_tick(pos, liquid.fluid, self.fluid_rules.tick_delay(liquid.fluid));
        if let Some(sound) = sound {
            self.fluid_effects.push((pos, FluidEffect::Sound(sound)));
        }
        true
    }

    /// `onPlace` and `neighborChanged` of `LiquidBlock`: the block it turns into on touching its
    /// contrary, or else a tick of its fluid is asked for.
    pub(crate) fn liquid_changed(
        &mut self,
        pos: [i32; 3],
        state: BlockState,
    ) -> Option<BlockState> {
        if !is_liquid_block(state) {
            return None;
        }
        let turned = self.contact(pos, state);
        if turned.is_none() {
            let delay = self.fluid_rules.tick_delay(state.fluid());
            self.schedule_fluid_tick(pos, state.fluid(), delay);
            self.ask_bubble_column(pos, state);
        } else if state.fluid() == Fluid::LAVA {
            self.fluid_effects.push((pos, FluidEffect::Fizz));
        }
        turned
    }

    /// `tryScheduleBubbleBlockColumn`: water placed, or told of a neighbour, over a block
    /// which makes a column.
    fn ask_bubble_column(&mut self, pos: [i32; 3], state: BlockState) {
        let below = at(self, Direction::Down.from(pos)).block();
        if bubble::is_source(state) && bubble::starts_column(below) {
            self.schedule_tick(pos, Block::WATER, bubble::RISE_DELAY, NORMAL_PRIORITY);
        }
    }

    /// `shouldSpreadLiquid`: water and lava against each other, and both against blue ice.
    fn contact(&self, pos: [i32; 3], state: BlockState) -> Option<BlockState> {
        let beside = |direction: Direction| at(self, direction.from(pos));
        let ice = |direction| beside(direction).block() == Block::BLUE_ICE;
        if state.fluid() == Fluid::WATER {
            let frozen = HORIZONTAL.into_iter().any(ice);
            return frozen.then(|| Block::BRITTLE_ICE.default_state());
        }
        let soul = beside(Direction::Down).block() == Block::SOUL_SOIL;
        // Where the lava may flow from this block, `Down` seen from above.
        for direction in [
            Direction::Up,
            Direction::North,
            Direction::South,
            Direction::West,
            Direction::East,
        ] {
            if beside(direction).fluid() == Fluid::WATER {
                let source = Liquid::of(state).is_some_and(Liquid::source);
                let block = if source {
                    Block::OBSIDIAN
                } else {
                    Block::COBBLESTONE
                };
                return Some(block.default_state());
            }
            if soul && ice(direction) {
                return Some(Block::BASALT.default_state());
            }
        }
        None
    }
}
