//! Template pools (`StructureTemplatePool`), the processor lists their elements name, and
//! what the processors of an element make of its template (`SinglePoolElement`,
//! `LegacySinglePoolElement`, `StructureTemplate.processBlockInfos`): what jigsaw
//! structures are made of.
//!
//! Only what vanilla's villages use is written, and anything else is refused.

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
};

/// The most a pool may weigh, all its elements together: vanilla keeps each as many
/// times as its weight.
const MAX_WEIGHT: usize = 4096;
/// The most rules of a processor list: each is asked of each block.
const MAX_RULES: usize = 256;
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
#[derive(Debug)]
pub struct Piece {
    pub name: String,
    pub template: &'static Template,
    pub projection: Projection,
    /// Air of the template leaves the world as it is (`legacy_single_pool_element`).
    pub legacy: bool,
    /// The name of its processor list, none for one written out in the pool.
    pub processors: Option<String>,
    rules: Arc<[Rule]>,
}

#[derive(Debug)]
struct Rule {
    input: Test,
    location: Test,
    output: Turns,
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

/// A block of a piece as it is to be written.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placed {
    /// Its place in the template.
    pub at: [u8; 3],
    pub pos: [i32; 3],
    pub state: BlockState,
    /// What its block entity holds, if it has one: the loot table of a container.
    pub held: Option<&'static str>,
}

impl Element {
    /// The blocks it covers along `y`: 1 for a feature, none for what is empty.
    fn height(&self) -> i32 {
        match self {
            Self::Empty => 0,
            Self::Template(piece) => i32::from(piece.template.size[1]),
            Self::Feature { .. } => 1,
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
        self.blocks_within(position, rotation, level, None)
    }

    /// [`Self::blocks`] of the columns of `bounds` alone, if given: each block is
    /// processed by itself, so the others change nothing for these.
    pub(super) fn blocks_within(
        &self,
        position: [i32; 3],
        rotation: Rotation,
        level: &impl Level,
        bounds: Option<BoundingBox>,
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
            if !self.rules.is_empty() {
                let mut random = LegacyRandom::new(position_seed(pos[0], pos[1], pos[2]));
                let holds = |rule: &&Rule| {
                    rule.input.holds(state, &mut random)
                        && rule.location.holds(level.block(pos), &mut random)
                };
                if let Some(rule) = self.rules.iter().find(holds) {
                    turns = rule.output;
                    state = BlockState::from_id(turns[0])?;
                }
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
            })
        };
        template.blocks.iter().filter_map(block).collect()
    }
}

impl Pools {
    /// Whether the file of a chunk can name what every element does: a processor list
    /// by its name, or one written out which does nothing.
    pub(super) fn can_be_saved(&self) -> bool {
        let mut elements = self.pools.iter().flat_map(|pool| &pool.elements);
        elements.all(|element| match element {
            Element::Template(piece) => piece.processors.is_some() || piece.rules.is_empty(),
            Element::Empty | Element::Feature { .. } => true,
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
        let mut pieces = elements.filter_map(|element| match element {
            Element::Template(piece) => Some(&**piece),
            Element::Empty | Element::Feature { .. } => None,
        });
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
            Element::Empty | Element::Template(_) => None,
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
            for element in &elements {
                let Element::Template(piece) = element else {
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
    lists: &mut HashMap<String, Arc<[Rule]>>,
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
    lists: &mut HashMap<String, Arc<[Rule]>>,
) -> Result<Element, LoadError> {
    let kind = json["element_type"].as_str().map(qualified);
    let legacy = match kind.as_deref() {
        Some("minecraft:empty_pool_element") => return Ok(Element::Empty),
        Some("minecraft:legacy_single_pool_element") => true,
        Some("minecraft:single_pool_element") => false,
        Some("minecraft:feature_pool_element") => false,
        _ => return invalid(format!("unknown element {}", json["element_type"])),
    };
    for unwritten in ["override_liquid_settings", "corner_constraint"] {
        if json.get(unwritten).is_some() {
            return invalid(format!("{unwritten} is not supported"));
        }
    }
    let projection = match json["projection"].as_str() {
        Some("rigid") => Projection::Rigid,
        Some("terrain_matching") => Projection::TerrainMatching,
        _ => return invalid(format!("unknown projection {}", json["projection"])),
    };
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
    let found = name.and_then(|name| Some((template::by_name(&name)?, name)));
    let Some((template, name)) = found else {
        return invalid(format!("unknown template {}", json["location"]));
    };
    let rules = match &json["processors"] {
        Value::String(list) => {
            let list = qualified(list);
            match lists.get(&list) {
                Some(rules) => rules.clone(),
                None => {
                    let Some(written) = registries.processor_list(&list) else {
                        return invalid(format!("unknown processor list {list}"));
                    };
                    let read = rules(written).map_err(|e| LoadError(format!("{list}: {e}")))?;
                    lists.insert(list, read.clone());
                    read
                }
            }
        }
        written => rules(written)?,
    };
    Ok(Element::Template(Box::new(Piece {
        name,
        template,
        projection,
        legacy,
        processors: json["processors"].as_str().map(qualified),
        rules,
    })))
}

/// The rules of a processor list, of its `rule` processors one after another. With more
/// than one, a block is asked of each with a source of its own: refused.
fn rules(json: &Value) -> Result<Arc<[Rule]>, LoadError> {
    let list = json.get("processors").unwrap_or(json);
    let Some(list) = list.as_array() else {
        return invalid("no processors");
    };
    let processor = match list.as_slice() {
        [] => return Ok(Arc::new([])),
        [processor] => processor,
        _ => return invalid("more than one processor is not supported"),
    };
    let kind = processor["processor_type"].as_str().map(qualified);
    if kind.as_deref() != Some("minecraft:rule") {
        return invalid(format!(
            "the processor {} is not supported",
            processor["processor_type"]
        ));
    }
    let Some(rules) = processor["rules"].as_array() else {
        return invalid("no rules");
    };
    if rules.len() > MAX_RULES {
        return invalid(format!("more than {MAX_RULES} rules"));
    }
    rules.iter().map(rule).collect()
}

fn rule(json: &Value) -> Result<Rule, LoadError> {
    let always = |key: &str, name: &str| {
        json.get(key).is_none_or(|value| {
            value["predicate_type"].as_str().map(qualified).as_deref() == Some(name)
        })
    };
    let modified = json.get("block_entity_modifier").is_some_and(|value| {
        value["type"].as_str().map(qualified).as_deref() != Some("minecraft:passthrough")
    });
    if !always("position_predicate", "minecraft:always_true") || modified {
        return invalid("a rule with a position or a block entity is not supported");
    }
    let output = turns(state(&json["output_state"])?);
    Ok(Rule {
        input: test(&json["input_predicate"])?,
        location: test(&json["location_predicate"])?,
        output,
    })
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
