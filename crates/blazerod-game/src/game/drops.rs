//! What a broken block gives and costs: the second half of `ServerPlayerGameMode.destroyBlock`,
//! and the drops of the blocks that fell with it.

use std::collections::{HashMap, VecDeque};
use std::sync::LazyLock;

use blazerod_data::{Block, BlockState, Item, SoundEvent, StatType};
use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::BlockPos;
use blazerod_worldgen::random::{LegacyRandom, RandomSource};

mod entity;
mod unpack;

use super::Game;
use super::breaking::DESTROY_PARTICLES;
use super::drop::POPPED_DELAY;
use super::place::BLOCKS_SOURCE;
use crate::block::{Direction, has_tag};
use crate::collision::BlockView;
use crate::inventory::{Slot, Stack};
use crate::item_entity::{HALF_WIDTH, HEIGHT};
use crate::loot::{BlockDrops, Broken, Cause, Context, Drop, LootTables, RandomSequences, Tool};
use crate::tool::{self, Against};
use crate::world_change::{UPDATE_ALL, UPDATE_CLIENTS};
pub(super) use entity::{kept_back, shattered};

/// `setDefaultPickUpDelay`.
pub(super) const DEFAULT_PICKUP_DELAY: i32 = 10;

pub(super) static TABLES: LazyLock<LootTables> = LazyLock::new(LootTables::vanilla);

/// The generators the drops draw from.
#[derive(Debug)]
pub(super) struct Loot {
    /// `random_sequences.dat`.
    pub(super) sequences: RandomSequences,
    pub(super) world_seed: i64,
    /// The generator of the dimension.
    pub(super) level: LegacyRandom,
    /// The game rule `block_drops`.
    pub(super) block_drops: bool,
    #[cfg(test)]
    pub(super) spawned: Vec<BlockDrops>,
}

impl Default for Loot {
    fn default() -> Self {
        Self {
            sequences: RandomSequences::default(),
            world_seed: 0,
            level: LegacyRandom::new(0),
            block_drops: true,
            #[cfg(test)]
            spawned: Vec::new(),
        }
    }
}

impl Loot {
    /// Exchanges the generator of the dimension ([`Game::swap_level`]).
    pub(super) fn swap_level(&mut self, random: &mut LegacyRandom) {
        let Self {
            level,
            sequences: _,
            world_seed: _,
            block_drops: _,
            #[cfg(test)]
                spawned: _,
        } = self;
        std::mem::swap(level, random);
    }
}

impl Game {
    /// The seed of the world, a seed for the generator of the dimension, and the sequences saved
    /// in the world. Also reads the loot tables.
    pub(super) fn world_seed(&self) -> i64 {
        self.loot.world_seed
    }

    pub fn set_loot(&mut self, world_seed: i64, level_seed: i64, sequences: RandomSequences) {
        LazyLock::force(&TABLES);
        crate::loot::read_trades();
        self.loot.world_seed = world_seed;
        // Any value will do: vanilla draws one for the positions of random ticks.
        self.random_ticks = super::random_ticks::RandomTicks::new(level_seed as i32)
            .with_speed(self.random_tick_speed());
        self.loot.level = LegacyRandom::new(level_seed);
        self.chunks.shape_random = Some(LegacyRandom::new(level_seed));
        self.loot.sequences = sequences;
    }

    /// The overworld is noise terrain with this sea level, not a flat one: the players are
    /// told so from then on.
    pub fn set_noise_terrain(&mut self, sea_level: i32) {
        self.noise_sea_level = Some(sea_level);
    }

    /// The game rule `block_drops`: without it, breaking a block gives nothing. The tables are
    /// still rolled, as vanilla does.
    pub fn set_block_drops(&mut self, block_drops: bool) {
        self.loot.block_drops = block_drops;
    }

    pub fn block_drops(&self) -> bool {
        self.loot.block_drops
    }

    /// The `data` tag of `random_sequences.dat`, if it changed since it was last taken.
    pub fn take_random_sequences(&mut self) -> Option<Tag> {
        self.loot
            .sequences
            .dirty()
            .then(|| self.loot.sequences.save())
    }

    /// The stacks of the loot table `name` of an entity which died at `at`
    /// (`LivingEntity.dropFromLootTable`, `spawnAtLocation`).
    pub(super) fn drop_entity_loot(&mut self, name: &str, context: &Context, at: [f64; 3]) {
        for stack in self.roll_entity_loot(name, None, context) {
            let mut item = self.new_item(at, stack);
            item.pickup_delay = DEFAULT_PICKUP_DELAY;
            self.add_item(item);
        }
    }

    /// The stacks the table `name` of an entity gives, drawn from `sequence` rather than from
    /// its own when it is rolled for another table which names it.
    pub(super) fn roll_entity_loot(
        &mut self,
        name: &str,
        sequence: Option<&str>,
        context: &Context,
    ) -> Vec<Stack> {
        let Ok(table) = TABLES.get(name) else {
            log::warn!("What the loot table {name} gives is lost");
            return Vec::new();
        };
        let loot = &mut self.loot;
        let drops = match sequence.or(table.sequence()) {
            Some(sequence) => table.roll(context, loot.sequences.get(sequence, loot.world_seed)),
            None => table.roll(context, &mut loot.level),
        };
        let made = drops.into_iter().map(|drop| {
            let components = drop.components().map(Tag::Compound);
            crate::crafting::stack(drop.item, drop.count, components.as_ref())
        });
        made.collect()
    }

    /// Rolls what `broken` gives, at `pos`. `entity` is what its block entity held.
    pub(super) fn drop_block(&mut self, pos: BlockPos, broken: &Broken, entity: Option<&Compound>) {
        self.infestation(pos, broken);
        let loot = &mut self.loot;
        let rolled = TABLES.block_drops(
            broken,
            &mut loot.sequences,
            loot.world_seed,
            &mut loot.level,
        );
        match rolled {
            Ok(drops) => {
                let state = broken.state;
                let cracked = state.block().name() == "minecraft:decorated_pot"
                    && state.properties().any(|p| p == ("cracked", "true"));
                if let Some(entity) = entity.filter(|_| cracked && self.loot.block_drops) {
                    self.pop_sherds(pos, entity);
                }
                self.spawn_drops(pos, drops, entity.map(|entity| (entity, state)));
            }
            Err(refusal) => log::warn!(
                "What {} at {pos:?} gives is lost: {refusal:?}",
                broken.state.block().name()
            ),
        }
    }

    /// The stacks appear in the block (`Block.popResource`), no larger than their maximum
    /// (`LootTable.createStackSplitter`), and the experience at its center
    /// (`Block.popExperience`).
    fn spawn_drops(
        &mut self,
        pos: BlockPos,
        drops: BlockDrops,
        held: Option<(&Compound, BlockState)>,
    ) {
        if !self.loot.block_drops || (drops.stacks.is_empty() && drops.experience == 0) {
            return;
        }
        #[cfg(test)]
        self.loot.spawned.push(drops.clone());
        for drop in drops.stacks {
            for stack in split(drop, held) {
                self.pop_resource(pos, stack);
            }
        }
        let center = [pos.x, pos.y, pos.z].map(|c| f64::from(c) + 0.5);
        self.award_experience(center, [0.0; 3], drops.experience);
    }

    /// The stacks which the block gives, for the caller to let fall.
    pub(super) fn rolled_stacks(
        &mut self,
        pos: BlockPos,
        broken: &Broken,
        entity: Option<&Compound>,
    ) -> Vec<Stack> {
        self.infestation(pos, broken);
        let loot = &mut self.loot;
        let rolled = TABLES.block_drops(
            broken,
            &mut loot.sequences,
            loot.world_seed,
            &mut loot.level,
        );
        match rolled {
            Ok(drops) => {
                let held = entity.map(|entity| (entity, broken.state));
                let stacks = drops.stacks.into_iter();
                stacks.flat_map(|drop| split(drop, held)).collect()
            }
            Err(refusal) => {
                let name = broken.state.block().name();
                log::warn!("What {name} at {pos:?} gives is lost: {refusal:?}");
                Vec::new()
            }
        }
    }

    /// What leaves give as they decay (`Block.dropResources`, with no tool).
    pub(super) fn drop_decayed(&mut self, [x, y, z]: [i32; 3], state: BlockState) {
        let broken = Broken {
            state,
            cause: Cause::World,
            correct_tool: false,
            above: self.chunks.block_state(x, y + 1, z),
            below: self.chunks.block_state(x, y - 1, z),
        };
        self.drop_block(BlockPos { x, y, z }, &broken, None);
    }

    /// The drops of the blocks that lost their support, with the states they had.
    pub(super) fn drop_destroyed(&mut self, destroyed: &[([i32; 3], BlockState)]) {
        // Put back once done: the blocks under pistons come in a second call.
        let entities = std::mem::take(&mut self.chunks.washed_entities);
        // Looked up by position: a flood destroys thousands of blocks in one tick.
        let mut waiting: HashMap<[i32; 3], VecDeque<BlockState>> = HashMap::new();
        for &(at, state) in destroyed {
            waiting.entry(at).or_default().push_back(state);
        }
        let mut held = HashMap::new();
        for (at, entity) in &entities {
            held.entry(*at).or_insert(entity);
        }
        for &([x, y, z], state) in destroyed {
            // Only what comes after this one is left to look up.
            if let Some(states) = waiting.get_mut(&[x, y, z]) {
                states.pop_front();
            }
            // `destroyBlock` rolls a block before removing it: what falls later is still there,
            // what fell earlier is gone. Of the two halves of a plant, only the first one sees
            // the other.
            let beside = |y| {
                let later = waiting.get(&[x, y, z]).and_then(VecDeque::front);
                later.copied().or_else(|| self.chunks.block_state(x, y, z))
            };
            let broken = Broken {
                state,
                cause: Cause::World,
                correct_tool: false,
                above: beside(y + 1),
                below: beside(y - 1),
            };
            let entity = held.get(&[x, y, z]).copied();
            self.drop_block(BlockPos { x, y, z }, &broken, entity);
        }
        self.chunks.washed_entities = entities;
    }

    /// Wears the tool and rolls the drops of the block `id` has just mined, which was `state`.
    /// `before` are the blocks above and below it before it was removed.
    pub(super) fn harvest(
        &mut self,
        id: i32,
        pos: BlockPos,
        state: BlockState,
        before: [Option<BlockState>; 2],
        entity: Option<&Compound>,
    ) {
        let Some(playing) = self.players.get(&id) else {
            return;
        };
        let selected = usize::from(playing.player.selected_slot);
        let inventory = playing.player.inventory();
        let stack = match &inventory.slots[selected] {
            Slot::Stack(stack) => Some(stack),
            _ => None,
        };
        let item = stack.map_or(Item::AIR, |stack| stack.kind.item);
        let against = tool::against(stack, item, state.block());
        let correct_tool = !state.requires_tool() || against.correct;
        // `Block.playerDestroy`, which only what can be harvested reaches.
        if correct_tool && let Some(playing) = self.players.get_mut(&id) {
            playing.count_entry(StatType::MINED, state.block().id(), 1);
            playing.player.exhaust(0.005);
        }
        // The tool as it was before the block wore it out.
        let enchantments = tool::enchantments(stack);
        // A two block plant is rolled by `playerWillDestroy`, whatever the tool, then as air.
        let plant = double_plant(state.block());
        let [above, below] = match plant {
            true => before,
            false => [1, -1].map(|dy| self.chunks.block_state(pos.x, pos.y + dy, pos.z)),
        };
        self.wear(id, state, against);
        // The two block plants ask for no tool.
        if correct_tool {
            let tool = Tool {
                item,
                enchantments: &enchantments,
            };
            let broken = Broken {
                state,
                cause: Cause::Player(tool),
                correct_tool: true,
                above,
                below,
            };
            self.drop_block(pos, &broken, entity);
            if state.block() == Block::TURTLE_EGG {
                self.decrease_eggs(pos, state);
            }
            // `#prevents_ice_melting`.
            let silk = enchantments.iter().any(|e| e.0 == "minecraft:silk_touch");
            if matches!(state.block().class(), "IceBlock" | "FrostedIceBlock") && !silk {
                self.melt_broken(pos);
            }
        }
    }

    /// `IceBlock.playerDestroy`: water is left where something lies below, but not where it
    /// evaporates.
    fn melt_broken(&mut self, pos: BlockPos) {
        let BlockPos { x, y, z } = pos;
        if self.chunks.fluid_rules.water_evaporates {
            return;
        }
        let holds = self.chunks.block_state(x, y - 1, z).is_some_and(|below| {
            let block = below.block();
            has_tag(block, "minecraft:ice_melts_when_destroyed_above")
                || matches!(block, Block::WATER | Block::LAVA | Block::BUBBLE_COLUMN)
        });
        if holds {
            let water = Block::WATER.default_state();
            self.chunks.change_block([x, y, z], water, UPDATE_ALL);
        }
    }

    /// `TurtleEggBlock.decreaseEggs`, from its `playerDestroy`: `state` is the block which has
    /// just been broken, put back with one egg less.
    fn decrease_eggs(&mut self, pos: BlockPos, state: BlockState) {
        let at = [pos.x, pos.y, pos.z].map(|c| f64::from(c) + 0.5);
        let sound = i32::from(SoundEvent::ENTITY_TURTLE_EGG_BREAK.id());
        let pitch = 0.9 + self.entities.random.next_float() * 0.2;
        self.play_sound(None, at, sound, BLOCKS_SOURCE, 0.7, pitch);
        let eggs = state.properties().find(|(name, _)| *name == "eggs");
        let left = eggs.and_then(|(_, eggs)| eggs.parse::<u8>().ok()?.checked_sub(1));
        let fewer = left.and_then(|left| state.with_property("eggs", &left.to_string()));
        // None for a single egg, which the break has taken.
        if let Some(fewer) = fewer {
            self.chunks
                .change_block([pos.x, pos.y, pos.z], fewer, UPDATE_CLIENTS);
            self.event_around(DESTROY_PARTICLES, pos, state.id().into(), None);
        }
    }

    /// `Item.mineBlock` and `ItemStack.hurtAndBreak`, outside creative mode.
    fn wear(&mut self, id: i32, state: BlockState, against: Against) {
        if !against.is_tool {
            return;
        }
        let Some(playing) = self.players.get_mut(&id) else {
            return;
        };
        let selected = usize::from(playing.player.selected_slot);
        let Slot::Stack(stack) = &playing.player.inventory_mut().slots[selected] else {
            return;
        };
        let held = stack.kind.item;
        // `Item.mineBlock` answers for a tool whatever it wears.
        playing.count_entry(StatType::USED, held.id(), 1);
        if against.damage_per_block <= 0 {
            return;
        }
        let Slot::Stack(stack) = &playing.player.inventory_mut().slots[selected] else {
            return;
        };
        // `ShearsItem.mineBlock` wears on whatever is not on fire, `Item.mineBlock` on whatever
        // takes time.
        let spared = match stack.kind.item == Item::SHEARS {
            true => tool::contains("#minecraft:fire", state.block()),
            false => state.destroy_speed() == 0.0,
        };
        if spared {
            return;
        }
        self.damage_item(id, selected, against.damage_per_block);
    }

    /// Drops `stack` against the side `face` of a block (`Block.popResourceFromFace`), pushed
    /// away from it.
    pub(super) fn pop_from_face(&mut self, block: BlockPos, face: Direction, stack: Stack) {
        if !self.loot.block_drops || stack.count <= 0 {
            return;
        }
        let steps = face.from([0; 3]).map(f64::from);
        let random = &mut self.entities.random;
        let mut position = [block.x, block.y, block.z].map(|at| f64::from(at) + 0.5);
        for ((at, step), half) in
            position
                .iter_mut()
                .zip(steps)
                .zip([HALF_WIDTH, HEIGHT / 2.0, HALF_WIDTH])
        {
            *at += match step {
                0.0 => random.next_double() * 0.5 - 0.25,
                _ => step * (0.5 + half),
            };
        }
        position[1] -= HEIGHT / 2.0;
        let mut velocity = steps.map(|step| step * 0.1);
        for (axis, speed) in velocity.iter_mut().enumerate() {
            match (steps[axis], axis) {
                (0.0, 1) => *speed = random.next_double() * 0.1,
                (0.0, _) => *speed = random.next_double() * 0.2 - 0.1,
                (_, 1) => *speed += 0.1,
                _ => {}
            }
        }
        let mut item = self.new_item(position, stack);
        item.velocity = velocity;
        item.pickup_delay = POPPED_DELAY;
        self.add_item(item);
    }
}

/// The classes of `DoublePlantBlock`.
pub(super) fn double_plant(block: Block) -> bool {
    [
        "DoublePlantBlock",
        "PitcherCropBlock",
        "SmallDripleafBlock",
        "TallFlowerBlock",
        "TallSeagrassBlock",
    ]
    .contains(&block.class())
}

/// The stacks of `drop`, none larger than its maximum (`LootTable.createStackSplitter`), with the
/// components which the block entity `held` gives.
fn split(drop: Drop, held: Option<(&Compound, BlockState)>) -> Vec<Stack> {
    let copied = held.map(|(held, state)| entity::components(held, drop.copied, state));
    let mut components = drop.components();
    if let Some(copied) = copied {
        let all = components.get_or_insert_with(Compound::new);
        for (key, value) in copied.iter() {
            all.insert(key.clone(), value.clone());
        }
    }
    let components = components.map(Tag::Compound);
    let stack = crate::crafting::stack(drop.item, drop.count, components.as_ref());
    let mut stacks = Vec::new();
    let mut left = drop.count;
    while left > 0 {
        let count = left.min(stack.kind.max);
        stacks.push(stack.with_count(count));
        left -= count;
    }
    stacks
}

#[cfg(test)]
mod tests;
