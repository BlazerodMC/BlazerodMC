//! Template pools (`StructureTemplatePool`), the processor lists their elements name, and
//! what the processors of an element make of its template (`SinglePoolElement`,
//! `LegacySinglePoolElement`, `StructureTemplate.processBlockInfos`): what jigsaw
//! structures are made of.
//!
//! Only the elements of vanilla's villages are written, and the processors `rule`,
//! `protected_blocks`, `block_rot` and `capped`: anything else is refused.

use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

use blazerod_data::{Block, BlockState, Template};
use serde_json::Value;

use super::{
    BoundingBox, qualified,
    template::{self, Rotation},
};
use crate::{
    density::{LoadError, Registries},
    feature::{self, Heightmap, Level},
    random::{LegacyRandom, RandomSource, position_seed},
    region::Loot,
};

/// The tables a rule may give a block to brush.
const ARCHAEOLOGY: [&str; 2] = [
    "minecraft:archaeology/trail_ruins_common",
    "minecraft:archaeology/trail_ruins_rare",
];

/// The most a pool may weigh, all its elements together: vanilla keeps each as many
/// times as its weight.
const MAX_WEIGHT: usize = 4096;
/// The most rules of a processor list, all its processors together: each is asked of
/// each block.
const MAX_RULES: usize = 256;
/// The most processors of a list.
const MAX_PROCESSORS: usize = 16;
/// The most templates a `list_pool_element` may hold.
const MAX_LISTED: usize = 16;
/// Templates which a pool of vanilla names and vanilla does not have: it loads an empty one,
/// which joins nothing, but its turns are drawn like those of any other.
const ABSENT: [&str; 1] = ["minecraft:ancient_city/walls/intact_horizontal_wall_stairs_5"];
static EMPTY: Template = Template {
    size: [0; 3],
    palettes: &[],
    blocks: &[],
    held: &[],
    data: &[],
    jigsaws: &[],
    entities: &[],
};
/// The most pools which one start may lead to.
const MAX_POOLS: usize = 1024;

/// A state under each rotation.
type Turns = [u16; 4];

/// The pools which some start pools lead to.
#[derive(Debug)]
pub struct Pools {
    pools: Vec<Pool>,
    names: HashMap<String, usize>,
}

#[derive(Debug)]
pub struct Pool {
    pub name: String,
    /// The pool drawn from after this one.
    pub fallback: usize,
    pub elements: Vec<Element>,
    /// The elements, each as many times as its weight and in the order of the pool:
    /// what vanilla draws from and shuffles.
    pub weighted: Vec<u16>,
    /// The height of its highest element, 0 without any (`getMaxSize`).
    pub max_height: i32,
}

#[derive(Debug)]
pub enum Element {
    Empty,
    Template(Box<Piece>),
    /// `list_pool_element`: templates placed one over another at the same corner, all
    /// projected as the list is. The first gives the jigsaws. Never empty.
    List(Box<[Piece]>),
    /// A placed feature.
    Feature {
        feature: String,
        projection: Projection,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Projection {
    Rigid,
    /// Each column of blocks follows the ground.
    TerrainMatching,
}

/// An element made of a template.
#[derive(Clone, Debug)]
pub struct Piece {
    pub name: String,
    pub template: &'static Template,
    pub projection: Projection,
    /// Air of the template leaves the world as it is (`legacy_single_pool_element`).
    pub legacy: bool,
    /// The name of its processor list, none for one written out in the pool.
    pub processors: Option<String>,
    /// Those of its list, in order.
    processing: Arc<[Processor]>,
}

/// A processor of a list.
#[derive(Debug)]
enum Processor {
    /// `rule`: the first of its rules which holds changes the block.
    Rules(Box<[Rule]>),
    /// `protected_blocks`: nothing is written over these.
    Protected(&'static [u16]),
    /// `block_rot`: a block, of these alone if given, stays with this chance.
    Rot {
        rottable: Option<Box<[u16]>>,
        integrity: f32,
    },
    /// `capped`: once every block of the piece is processed, up to `limit` of them, taken
    /// in an order drawn from the seed of the world and the place of the piece, are
    /// changed by the rules.
    Capped { limit: usize, rules: Box<[Rule]> },
}

#[derive(Debug)]
struct Rule {
    input: Test,
    location: Test,
    output: Turns,
    /// The table of the loot it gives the block (`append_loot`).
    loot: Option<&'static str>,
    /// What it asks of the place, besides the blocks.
    position: Option<Along>,
}

/// `axis_aligned_linear_pos`: a chance which goes from one to another with the distance
/// from the pivot of the structure along one axis.
#[derive(Debug, Clone, Copy)]
struct Along {
    chances: [f32; 2],
    distances: [i32; 2],
    axis: usize,
}

impl Along {
    fn holds(&self, pos: [i32; 3], pivot: [i32; 3], random: &mut LegacyRandom) -> bool {
        let distance = pos[self.axis].wrapping_sub(pivot[self.axis]).unsigned_abs() as f32;
        let [near, far] = self.distances.map(|at| at as f32);
        let part = (distance - near) / (far - near);
        let [low, high] = self.chances;
        let drawn = random.next_float();
        // `Mth.clampedLerp`.
        drawn
            <= if part < 0.0 {
                low
            } else if part > 1.0 {
                high
            } else {
                low + part * (high - low)
            }
    }
}

/// `RuleTest`.
#[derive(Debug)]
enum Test {
    Always,
    Block(Block),
    State(BlockState),
    Tag(&'static [u16]),
    RandomBlock(Block, f32),
}

impl Test {
    /// Draws only for a block which matches, as vanilla does.
    fn holds(&self, state: BlockState, random: &mut LegacyRandom) -> bool {
        match *self {
            Self::Always => true,
            Self::Block(block) => state.block() == block,
            Self::State(wanted) => state == wanted,
            Self::Tag(tag) => tag.contains(&state.block().id()),
            Self::RandomBlock(block, chance) => {
                state.block() == block && random.next_float() < chance
            }
        }
    }
}

/// The first rule which holds of a block of `state` bound for `pos`: the state it gives,
/// with the loot drawn from the same source, which is seeded by the place.
fn ruled(
    rules: &[Rule],
    state: BlockState,
    pos: [i32; 3],
    pivot: [i32; 3],
    level: &impl Level,
) -> Option<(Turns, Option<Loot>)> {
    let [x, y, z] = pos;
    let mut random = LegacyRandom::new(position_seed(x, y, z));
    let rule = rules.iter().find(|rule| {
        rule.input.holds(state, &mut random)
            // The world is not read where nothing is asked of it.
            && (matches!(rule.location, Test::Always)
                || rule.location.holds(level.block(pos), &mut random))
            && rule
                .position
                .is_none_or(|along| along.holds(pos, pivot, &mut random))
    })?;
    let loot = rule.loot.map(|table| Loot {
        table,
        seed: random.next_long(),
    });
    Some((rule.output, loot))
}

impl Processor {
    fn does_nothing(&self) -> bool {
        matches!(self, Self::Rules(rules) if rules.is_empty())
    }

    /// The state it leaves for a block of `state` bound for `pos`, none if the block is
    /// left out. It draws from a source of its own, seeded by the place.
    fn process(
        &self,
        state: Turns,
        loot: &mut Option<Loot>,
        pos: [i32; 3],
        pivot: [i32; 3],
        level: &impl Level,
    ) -> Option<Turns> {
        let [x, y, z] = pos;
        let random = || LegacyRandom::new(position_seed(x, y, z));
        let block = BlockState::from_id(state[0])?;
        match self {
            Self::Rules(rules) => {
                let Some((output, given)) = ruled(rules, block, pos, pivot, level) else {
                    return Some(state);
                };
                *loot = given.or(*loot);
                Some(output)
            }
            // Asked of the whole piece, once.
            Self::Capped { .. } => Some(state),
            Self::Protected(tag) => {
                let there = level.block(pos).block().id();
                (!tag.contains(&there)).then_some(state)
            }
            Self::Rot {
                rottable,
                integrity,
            } => {
                let rots = rottable
                    .as_ref()
                    .is_none_or(|blocks| blocks.contains(&block.block().id()));
                (!rots || random().next_float() <= *integrity).then_some(state)
            }
        }
    }
}

/// A block of a piece as it is to be written.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placed {
    /// Its place in the template.
    pub at: [u8; 3],
    pub pos: [i32; 3],
    pub state: BlockState,
    /// What its block entity holds, if it has one: the loot table of a container.
    pub held: Option<&'static str>,
    /// The loot a processor gave it.
    pub loot: Option<Loot>,
}

impl Element {
    /// The templates it is made of, in the order in which they are placed.
    #[must_use]
    pub fn templates(&self) -> &[Piece] {
        match self {
            Self::Template(piece) => std::slice::from_ref(&**piece),
            Self::List(pieces) => pieces,
            Self::Empty | Self::Feature { .. } => &[],
        }
    }

    /// The blocks it covers along `y`: 1 for a feature, none for what is empty.
    fn height(&self) -> i32 {
        let tallest = self.templates().iter().map(|piece| piece.template.size[1]);
        match self {
            Self::Feature { .. } => 1,
            _ => tallest.max().map_or(0, i32::from),
        }
    }
}

/// A place of a template turned around its corner (`Rotation`, with no pivot).
#[must_use]
pub(super) fn turned_place([x, y, z]: [i32; 3], rotation: Rotation) -> [i32; 3] {
    let [x, z] = match rotation {
        Rotation::None => [x, z],
        Rotation::Quarter => [-z, x],
        Rotation::Half => [-x, -z],
        Rotation::ThreeQuarters => [z, -x],
    };
    [x, y, z]
}

impl Piece {
    /// The blocks of the piece with its corner at `position`, turned, as the processors
    /// leave them and in their order. `level` is the world before any is written.
    #[must_use]
    pub fn blocks(
        &self,
        position: [i32; 3],
        rotation: Rotation,
        level: &impl Level,
    ) -> Vec<Placed> {
        self.blocks_within(position, rotation, level, None, position)
    }

    /// What is to be written of the piece within `bounds`, in a world of `seed`:
    /// `processBlockInfos`, what is asked of the whole piece included.
    pub(super) fn written_blocks(
        &self,
        position: [i32; 3],
        rotation: Rotation,
        level: &impl Level,
        bounds: BoundingBox,
        seed: i64,
        pivot: [i32; 3],
    ) -> Vec<Placed> {
        let whole = |processor: &Processor| matches!(processor, Processor::Capped { .. });
        if !self.processing.iter().any(whole) {
            return self.blocks_within(position, rotation, level, Some(bounds), pivot);
        }
        let mut blocks = self.blocks_within(position, rotation, level, None, pivot);
        self.capped(&mut blocks, [position, pivot], rotation, level, seed);
        blocks.retain(|block| {
            [0, 2]
                .iter()
                .all(|&a| (bounds.min[a]..=bounds.max[a]).contains(&block.pos[a]))
        });
        blocks
    }

    /// `CappedProcessor.finalizeProcessing` of each `capped` of the list, in order.
    fn capped(
        &self,
        blocks: &mut [Placed],
        [position, pivot]: [[i32; 3]; 2],
        rotation: Rotation,
        level: &impl Level,
        seed: i64,
    ) {
        let [x, y, z] = position;
        for processor in &*self.processing {
            let Processor::Capped { limit, rules } = processor else {
                continue;
            };
            let fork = LegacyRandom::new(seed).next_long();
            let mut random = LegacyRandom::new(position_seed(x, y, z) ^ fork);
            // `Util.toShuffledList`.
            let mut order: Vec<usize> = (0..blocks.len()).collect();
            for size in (2..=order.len()).rev() {
                let with = random.next_int_bounded(i32::try_from(size).unwrap_or(i32::MAX));
                order.swap(size - 1, with as usize);
            }
            let mut left = *limit;
            for i in order {
                if left == 0 {
                    break;
                }
                let block = &mut blocks[i];
                let Some((output, loot)) = ruled(rules, block.state, block.pos, pivot, level)
                else {
                    continue;
                };
                let Some(state) = BlockState::from_id(output[rotation as usize]) else {
                    continue;
                };
                let loot = loot.or(block.loot);
                if (state, loot) != (block.state, block.loot) {
                    (block.state, block.loot) = (state, loot);
                    left -= 1;
                }
            }
        }
    }

    /// [`Self::blocks`] of the columns of `bounds` alone, if given: each block is
    /// processed by itself, so the others change nothing for these.
    pub(super) fn blocks_within(
        &self,
        position: [i32; 3],
        rotation: Rotation,
        level: &impl Level,
        bounds: Option<BoundingBox>,
        pivot: [i32; 3],
    ) -> Vec<Placed> {
        let template = self.template;
        let [x, y, z] = position;
        let drawn = match template.palettes.len() {
            0 | 1 => 0,
            count => {
                let mut random = LegacyRandom::new(position_seed(x, y, z));
                random.next_int_bounded(i32::try_from(count).unwrap_or(i32::MAX)) as usize
            }
        };
        let Some(palette) = template.palettes.get(drawn) else {
            return Vec::new();
        };
        // In the order of the blocks, so one is looked at at a time.
        let mut jigsaws = template.jigsaws.iter().peekable();
        let block = |&(at, index, held): &([u8; 3], u8, u8)| {
            let jigsaw = jigsaws.next_if(|jigsaw| jigsaw.at == at);
            let turns = palette.get(usize::from(index))?;
            let mut turns: Turns = [turns[0], turns[1], turns[2], turns[3]];
            let mut state = BlockState::from_id(turns[0])?;
            if !self.legacy && state.block() == Block::STRUCTURE_BLOCK {
                return None;
            }
            if let Some(jigsaw) = jigsaw {
                let becomes = jigsaw.becomes?;
                turns = [becomes[0], becomes[1], becomes[2], becomes[3]];
                state = BlockState::from_id(turns[0])?;
            }
            let [x, y, z] = turned_place(at.map(i32::from), rotation);
            let mut pos = [position[0] + x, position[1] + y, position[2] + z];
            let outside = |bounds: BoundingBox| {
                [0, 2]
                    .iter()
                    .any(|&a| pos[a] < bounds.min[a] || pos[a] > bounds.max[a])
            };
            if bounds.is_some_and(outside) {
                return None;
            }
            let mut loot = None;
            for processor in &*self.processing {
                turns = processor.process(turns, &mut loot, pos, pivot, level)?;
                state = BlockState::from_id(turns[0])?;
            }
            if self.projection == Projection::TerrainMatching {
                let ground = level.height(Heightmap::WorldSurfaceWg, pos[0], pos[2]);
                pos[1] = ground - 1 + i32::from(at[1]);
            }
            let left_out = [Block::AIR, Block::STRUCTURE_BLOCK];
            if self.legacy && left_out.contains(&state.block()) {
                return None;
            }
            let state = BlockState::from_id(turns[rotation as usize])?;
            // What a jigsaw held is gone with it.
            let held = usize::from(held).checked_sub(1);
            let held = held.filter(|_| jigsaw.is_none());
            Some(Placed {
                at,
                pos,
                state,
                held: held.and_then(|held| template.held.get(held)).copied(),
                loot,
            })
        };
        template.blocks.iter().filter_map(block).collect()
    }
}

impl Pools {
    /// Whether the file of a chunk can name what every element does: a processor list
    /// by its name, or one written out which does nothing.
    pub(super) fn can_be_saved(&self) -> bool {
        let elements = self.pools.iter().flat_map(|pool| &pool.elements);
        let mut pieces = elements.flat_map(Element::templates);
        pieces.all(|piece| {
            piece.processors.is_some() || piece.processing.iter().all(Processor::does_nothing)
        })
    }

    /// The element of a piece read back or laid out: that of this template which is
    /// processed and projected so.
    pub(super) fn element(
        &self,
        location: &str,
        processors: Option<&str>,
        projection: Projection,
        legacy: bool,
    ) -> Option<&Piece> {
        let elements = self.pools.iter().flat_map(|pool| &pool.elements);
        let mut pieces = elements.flat_map(Element::templates);
        pieces.find(|piece| {
            piece.name == location
                && piece.processors.as_deref() == processors
                && piece.projection == projection
                && piece.legacy == legacy
        })
    }

    #[must_use]
    /// The placed features the elements name.
    pub fn features(&self) -> Vec<&str> {
        let elements = self.pools.iter().flat_map(|pool| &pool.elements);
        let named = elements.filter_map(|element| match element {
            Element::Feature { feature, .. } => Some(feature.as_str()),
            Element::Empty | Element::Template(_) | Element::List(_) => None,
        });
        named.collect()
    }

    pub fn get(&self, name: &str) -> Option<(usize, &Pool)> {
        let index = *self.names.get(name)?;
        Some((index, &self.pools[index]))
    }

    #[must_use]
    pub fn pool(&self, index: usize) -> &Pool {
        &self.pools[index]
    }

    /// The pools `starts`, their fallbacks and those their jigsaws name, and so on: each
    /// once, so pools may name themselves. A jigsaw may name a pool which there is not,
    /// as in vanilla; a start or a fallback may not.
    pub fn load(registries: &Registries, starts: &[&str]) -> Result<Self, LoadError> {
        let mut names = HashMap::new();
        let mut wanted: Vec<String> = Vec::new();
        for &start in starts {
            want(&qualified(start), &mut names, &mut wanted)?;
        }
        let mut lists = HashMap::new();
        let mut asked = HashSet::new();
        let mut pools = Vec::new();
        while let Some(name) = wanted.get(pools.len()).cloned() {
            let Some(json) = registries.template_pool(&name) else {
                return invalid(format!("unknown template pool {name}"));
            };
            let in_pool = |error: LoadError| LoadError(format!("{name}: {error}"));
            let (elements, weighted) = elements(json, registries, &mut lists).map_err(in_pool)?;
            let Some(fallback) = json["fallback"].as_str() else {
                return invalid(format!("{name}: no fallback"));
            };
            let fallback = want(&qualified(fallback), &mut names, &mut wanted)?;
            // Only the first template of a list joins anything.
            for element in &elements {
                let Some(piece) = element.templates().first() else {
                    continue;
                };
                for jigsaw in piece.template.jigsaws {
                    // Looked up once, however many jigsaws name it.
                    if asked.insert(jigsaw.pool) && registries.template_pool(jigsaw.pool).is_some()
                    {
                        want(jigsaw.pool, &mut names, &mut wanted)?;
                    }
                }
            }
            let max_height = elements.iter().map(Element::height).max().unwrap_or(0);
            pools.push(Pool {
                max_height,
                name,
                fallback,
                elements,
                weighted,
            });
        }
        Ok(Self { pools, names })
    }
}

/// The index of the pool `name`, which is read in its turn.
fn want(
    name: &str,
    names: &mut HashMap<String, usize>,
    wanted: &mut Vec<String>,
) -> Result<usize, LoadError> {
    if let Some(&index) = names.get(name) {
        return Ok(index);
    }
    if wanted.len() == MAX_POOLS {
        return invalid(format!("more than {MAX_POOLS} template pools"));
    }
    names.insert(name.to_owned(), wanted.len());
    wanted.push(name.to_owned());
    Ok(wanted.len() - 1)
}

/// The elements of a pool, and each as many times as it weighs.
fn elements(
    json: &Value,
    registries: &Registries,
    lists: &mut HashMap<String, Arc<[Processor]>>,
) -> Result<(Vec<Element>, Vec<u16>), LoadError> {
    let Some(list) = json["elements"].as_array() else {
        return invalid("no elements");
    };
    let mut elements = Vec::new();
    let mut weighted = Vec::new();
    for entry in list {
        let weight = entry["weight"].as_u64().filter(|w| (1..=150).contains(w));
        let Some(weight) = weight else {
            return invalid(format!("{} is not a weight from 1 to 150", entry["weight"]));
        };
        let weight = weight as usize;
        if weighted.len() + weight > MAX_WEIGHT {
            return invalid(format!("the elements weigh more than {MAX_WEIGHT}"));
        }
        let index = u16::try_from(elements.len()).map_err(|_| LoadError("too long".into()))?;
        weighted.extend(std::iter::repeat_n(index, weight));
        elements.push(element(&entry["element"], registries, lists)?);
    }
    Ok((elements, weighted))
}

fn element(
    json: &Value,
    registries: &Registries,
    lists: &mut HashMap<String, Arc<[Processor]>>,
) -> Result<Element, LoadError> {
    let kind = json["element_type"].as_str().map(qualified);
    let legacy = match kind.as_deref() {
        Some("minecraft:empty_pool_element") => return Ok(Element::Empty),
        Some("minecraft:legacy_single_pool_element") => true,
        Some("minecraft:single_pool_element") => false,
        Some("minecraft:feature_pool_element") => false,
        Some("minecraft:list_pool_element") => return list_element(json, registries, lists),
        _ => return invalid(format!("unknown element {}", json["element_type"])),
    };
    for unwritten in ["override_liquid_settings", "corner_constraint"] {
        if json.get(unwritten).is_some() {
            return invalid(format!("{unwritten} is not supported"));
        }
    }
    let projection = projection_of(json)?;
    if kind.as_deref() == Some("minecraft:feature_pool_element") {
        let feature = json["feature"].as_str().map(qualified);
        let known = |name: &String| registries.placed_feature(name).is_some();
        let Some(feature) = feature.filter(known) else {
            return invalid(format!("unknown placed feature {}", json["feature"]));
        };
        return Ok(Element::Feature {
            feature,
            projection,
        });
    }
    let name = json["location"].as_str().map(qualified);
    let found = name.and_then(|name| {
        let absent = || ABSENT.contains(&name.as_str()).then_some(&EMPTY);
        Some((template::by_name(&name).or_else(absent)?, name))
    });
    let Some((template, name)) = found else {
        return invalid(format!("unknown template {}", json["location"]));
    };
    let processing = match &json["processors"] {
        Value::String(list) => {
            let list = qualified(list);
            match lists.get(&list) {
                Some(processing) => processing.clone(),
                None => {
                    let Some(written) = registries.processor_list(&list) else {
                        return invalid(format!("unknown processor list {list}"));
                    };
                    let read =
                        processors(written).map_err(|e| LoadError(format!("{list}: {e}")))?;
                    lists.insert(list, read.clone());
                    read
                }
            }
        }
        written => processors(written)?,
    };
    Ok(Element::Template(Box::new(Piece {
        name,
        template,
        projection,
        legacy,
        processors: json["processors"].as_str().map(qualified),
        processing,
    })))
}

/// A `list_pool_element`. Templates alone, as vanilla's lists hold.
fn list_element(
    json: &Value,
    registries: &Registries,
    lists: &mut HashMap<String, Arc<[Processor]>>,
) -> Result<Element, LoadError> {
    for unwritten in ["override_liquid_settings", "corner_constraint"] {
        if json.get(unwritten).is_some() {
            return invalid(format!("{unwritten} is not supported"));
        }
    }
    let projection = projection_of(json)?;
    let held = json["elements"].as_array().filter(|held| !held.is_empty());
    let Some(held) = held.filter(|held| held.len() <= MAX_LISTED) else {
        return invalid(format!("a list holds 1 to {MAX_LISTED} elements"));
    };
    let piece = |json: &Value| {
        // Refused before it is read, so that a list in a list goes no deeper.
        let kind = json["element_type"].as_str().map(qualified);
        let single = matches!(
            kind.as_deref(),
            Some("minecraft:single_pool_element" | "minecraft:legacy_single_pool_element")
        );
        match single.then(|| element(json, registries, lists)) {
            Some(Ok(Element::Template(mut piece))) => {
                piece.projection = projection;
                Ok(*piece)
            }
            Some(Err(error)) => Err(error),
            _ => invalid("a list of anything but templates is not supported"),
        }
    };
    let pieces = held.iter().map(piece).collect::<Result<_, _>>()?;
    Ok(Element::List(pieces))
}

fn projection_of(json: &Value) -> Result<Projection, LoadError> {
    match json["projection"].as_str() {
        Some("rigid") => Ok(Projection::Rigid),
        Some("terrain_matching") => Ok(Projection::TerrainMatching),
        _ => invalid(format!("unknown projection {}", json["projection"])),
    }
}

/// The processors of a list, or of one written out in a pool.
fn processors(json: &Value) -> Result<Arc<[Processor]>, LoadError> {
    let list = json.get("processors").unwrap_or(json);
    let Some(list) = list.as_array() else {
        return invalid("no processors");
    };
    if list.len() > MAX_PROCESSORS {
        return invalid(format!("more than {MAX_PROCESSORS} processors"));
    }
    let mut rules = 0;
    list.iter()
        .map(|json| processor(json, &mut rules))
        .collect()
}

/// One of them, `read` being the rules of the list so far.
fn processor(json: &Value, read: &mut usize) -> Result<Processor, LoadError> {
    let kind = json["processor_type"].as_str().map(qualified);
    Ok(match kind.as_deref() {
        Some("minecraft:rule") => {
            let Some(rules) = json["rules"].as_array() else {
                return invalid("no rules");
            };
            *read += rules.len();
            if *read > MAX_RULES {
                return invalid(format!("more than {MAX_RULES} rules"));
            }
            Processor::Rules(rules.iter().map(rule).collect::<Result<_, _>>()?)
        }
        Some("minecraft:capped") => {
            let limit = json["limit"].as_u64().and_then(|n| usize::try_from(n).ok());
            let Some(limit) = limit.filter(|&limit| limit > 0) else {
                return invalid("a limit which is not a positive number is not supported");
            };
            // A delegate of its own, which may not be another `capped`.
            let delegate = &json["delegate"];
            let kind = delegate["processor_type"].as_str().map(qualified);
            if kind.as_deref() != Some("minecraft:rule") {
                return invalid("a capped processor of anything but rules is not supported");
            }
            let Processor::Rules(rules) = processor(delegate, read)? else {
                return invalid("no rules");
            };
            // Asked of a state already turned, which no rule may name.
            if rules
                .iter()
                .any(|rule| matches!(rule.input, Test::State(_)))
            {
                return invalid("a capped rule for a state is not supported");
            }
            Processor::Capped { limit, rules }
        }
        Some("minecraft:protected_blocks") => {
            let tag = json["value"].as_str().and_then(|v| v.strip_prefix('#'));
            let found = tag.and_then(|t| feature::tag("minecraft:block", &qualified(t)).ok());
            let Some(found) = found else {
                return invalid(format!("unknown tag {}", json["value"]));
            };
            Processor::Protected(found)
        }
        Some("minecraft:block_rot") => {
            let integrity = json["integrity"].as_f64().map(|value| value as f32);
            let Some(integrity) = integrity.filter(|i| (0.0..=1.0).contains(i)) else {
                return invalid("no integrity from 0 to 1");
            };
            let rottable = json.get("rottable_blocks").map(blocks).transpose()?;
            Processor::Rot {
                rottable,
                integrity,
            }
        }
        _ => {
            return invalid(format!(
                "the processor {} is not supported",
                json["processor_type"]
            ));
        }
    })
}

/// A set of blocks as a file writes it: a tag, a name or a list of names.
fn blocks(json: &Value) -> Result<Box<[u16]>, LoadError> {
    let unknown = || LoadError(format!("unknown blocks {json}"));
    if let Some(tag) = json.as_str().and_then(|v| v.strip_prefix('#')) {
        let found = feature::tag("minecraft:block", &qualified(tag)).map_err(|_| unknown())?;
        return Ok(found.into());
    }
    let names = json
        .as_array()
        .map_or_else(|| std::slice::from_ref(json), Vec::as_slice);
    let id = |name: &Value| {
        let block = Block::from_name(&qualified(name.as_str()?));
        block.map(Block::id)
    };
    names
        .iter()
        .map(|name| id(name).ok_or_else(unknown))
        .collect()
}

fn rule(json: &Value) -> Result<Rule, LoadError> {
    let always = |key: &str, name: &str| {
        json.get(key).is_none_or(|value| {
            value["predicate_type"].as_str().map(qualified).as_deref() == Some(name)
        })
    };
    let position = match json.get("position_predicate") {
        Some(test) if !always("position_predicate", "minecraft:always_true") => Some(along(test)?),
        _ => None,
    };
    let loot = match json.get("block_entity_modifier") {
        Some(modifier) => appended(modifier)?,
        None => None,
    };
    let output = turns(state(&json["output_state"])?);
    Ok(Rule {
        input: test(&json["input_predicate"])?,
        location: test(&json["location_predicate"])?,
        output,
        loot,
        position,
    })
}

fn along(json: &Value) -> Result<Along, LoadError> {
    let kind = json["predicate_type"].as_str().map(qualified);
    if kind.as_deref() != Some("minecraft:axis_aligned_linear_pos") {
        return invalid(format!("unknown position {}", json["predicate_type"]));
    }
    let chance = |key: &str| json[key].as_f64().unwrap_or(0.0) as f32;
    let distance = |key: &str| {
        let value = json[key].as_i64().unwrap_or(0);
        i32::try_from(value).map_err(|_| LoadError(format!("{key} is not a distance")))
    };
    let distances = [distance("min_dist")?, distance("max_dist")?];
    if distances[0] >= distances[1] {
        return invalid("the distances of a position are not a range");
    }
    let axis = match json["axis"].as_str() {
        Some("x") => 0,
        None | Some("y") => 1,
        Some("z") => 2,
        _ => return invalid(format!("unknown axis {}", json["axis"])),
    };
    Ok(Along {
        chances: [chance("min_chance"), chance("max_chance")],
        distances,
        axis,
    })
}

/// The table a `block_entity_modifier` appends, none for `passthrough`.
fn appended(json: &Value) -> Result<Option<&'static str>, LoadError> {
    let kind = json["type"].as_str().map(qualified);
    match kind.as_deref() {
        Some("minecraft:passthrough") => Ok(None),
        Some("minecraft:append_loot") => {
            let table = json["loot_table"].as_str().map(qualified);
            let known = ARCHAEOLOGY.iter().find(|&&t| table.as_deref() == Some(t));
            let unknown = || LoadError(format!("unknown loot {}", json["loot_table"]));
            known.map(|&table| Some(table)).ok_or_else(unknown)
        }
        _ => invalid(format!("unknown block entity modifier {}", json["type"])),
    }
}

fn test(json: &Value) -> Result<Test, LoadError> {
    let block = || {
        let name = json["block"].as_str().map(qualified);
        let block = name.and_then(|name| Block::from_name(&name));
        block.map_or_else(|| invalid(format!("unknown block {}", json["block"])), Ok)
    };
    let kind = json["predicate_type"].as_str().map(qualified);
    Ok(match kind.as_deref() {
        Some("minecraft:always_true") => Test::Always,
        Some("minecraft:block_match") => Test::Block(block()?),
        Some("minecraft:blockstate_match") => Test::State(state(&json["block_state"])?),
        Some("minecraft:tag_match") => {
            let tag = json["tag"].as_str().map(qualified);
            let tag = tag.and_then(|tag| feature::tag("minecraft:block", &tag).ok());
            let Some(tag) = tag else {
                return invalid(format!("unknown tag {}", json["tag"]));
            };
            Test::Tag(tag)
        }
        Some("minecraft:random_block_match") => {
            let Some(chance) = json["probability"].as_f64() else {
                return invalid("no probability");
            };
            Test::RandomBlock(block()?, chance as f32)
        }
        _ => return invalid(format!("unknown predicate {}", json["predicate_type"])),
    })
}

fn state(json: &Value) -> Result<BlockState, LoadError> {
    let state = crate::terrain::block_state(json);
    state.map_or_else(|| invalid(format!("unknown block state {json}")), Ok)
}

/// A state under each rotation.
fn turns(state: BlockState) -> Turns {
    let quarter = state.turned();
    let half = quarter.turned();
    [state, quarter, half, half.turned()].map(BlockState::id)
}

fn invalid<T>(what: impl Into<String>) -> Result<T, LoadError> {
    Err(LoadError(what.into()))
}

#[cfg(test)]
mod tests;
