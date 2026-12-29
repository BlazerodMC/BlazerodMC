//! `material_rule` and `material_condition`: the tree which gives a solid position its
//! block, loaded from datapack JSON for one [`Terrain`].

use std::collections::HashMap;

use blazerod_data::synced::TAGS;
use serde_json::Value;

use super::{Block, BlockName, Terrain};
use crate::{
    density::{Function, LoadError, Registries},
    noise::{NoiseStack, PerlinNoise},
    random::{PositionalFactory, RandomSource},
};

/// The nesting a rule may have, through its references: rules are loaded and applied by
/// recursion, which a debug build must hold on a thread of 1 MiB. Vanilla's deepest rule,
/// that of the overworld, has 14.
const MAX_DEPTH: u16 = 64;
/// Rules and conditions one block may go through, shared references counted each time.
const MAX_WORK: u64 = 100_000;

/// A biome, as far as material rules look at it.
#[derive(Clone, Debug)]
pub struct Biome {
    pub name: String,
    pub temperature: f32,
    /// `temperature_modifier: frozen`.
    pub frozen: bool,
}

#[derive(Debug)]
pub(super) enum Rule {
    Block(Block),
    Bandlands,
    Sequence(Vec<usize>),
    Condition {
        condition: usize,
        then: usize,
    },
    OreVein {
        ore: Block,
        raw_ore: Block,
        filler: Block,
        raw_ore_chance: f32,
        /// Indices in [`Rules::densities`].
        density: usize,
        richness: usize,
        gap: usize,
        /// Whether the gap is read from a volume, as vanilla does when another rule of
        /// the same function asked for one.
        gap_over_chunk: bool,
    },
}

#[derive(Debug)]
pub(super) enum Condition {
    /// One flag for each biome.
    Biome(Vec<bool>),
    NoiseThreshold {
        noise: usize,
        min: f64,
        max: f64,
        three_d: bool,
    },
    VerticalGradient {
        random: PositionalFactory,
        true_at_and_below: i32,
        false_at_and_above: i32,
    },
    Y {
        anchor: i32,
        depth_multiplier: i32,
        add_stone_depth: bool,
    },
    Water {
        offset: i32,
        depth_multiplier: i32,
        add_stone_depth: bool,
    },
    StoneDepth {
        offset: i32,
        add_surface_depth: bool,
        secondary_range: i32,
        ceiling: bool,
    },
    Temperature,
    Steep,
    Hole,
    AbovePreliminarySurface,
    Not(usize),
}

/// The material rule of the noise settings of a [`Terrain`], for a list of biomes.
#[derive(Debug)]
pub struct Rules {
    pub(super) rules: Vec<Rule>,
    pub(super) conditions: Vec<Condition>,
    pub(super) root: usize,
    pub(super) noises: Vec<NoiseStack<PerlinNoise>>,
    pub(super) densities: Vec<Function>,
    /// Every block the terrain may hold, by [`Block`].
    pub(super) blocks: Vec<BlockName>,
    /// For each of them, whether it has a fluid.
    pub(super) fluid: Vec<bool>,
    /// Whether carvers leave it in place (`#uncarvable`).
    pub(super) uncarvable: Vec<bool>,
    /// Whether it is dirt, which takes the block of the surface once uncovered.
    pub(super) dirt: Vec<bool>,
    /// The blocks of `bandlands`, in the order of the bands of the surface.
    pub(super) bands: [Block; 7],
    /// The blocks of icebergs.
    pub(super) packed_ice: Block,
    pub(super) snow_block: Block,
    pub(super) biomes: Vec<Biome>,
    pub(super) surface: super::surface::System,
}

impl Rules {
    /// The blocks of [`super::ChunkBlocks`], by [`Block`].
    pub fn blocks(&self) -> &[BlockName] {
        &self.blocks
    }
}

struct Loader<'a> {
    registries: &'a Registries,
    terrain: &'a Terrain,
    rules: Rules,
    /// Depth and work of each rule, then of each condition.
    rule_costs: Vec<(u16, u64)>,
    condition_costs: Vec<(u16, u64)>,
    /// `None` while the name is being loaded: seeing it again closes a cycle.
    named_rules: HashMap<String, Option<usize>>,
    named_conditions: HashMap<String, Option<usize>>,
    named_noises: HashMap<String, usize>,
    /// The JSON of each density function, and whether a volume of it was asked for.
    density_sources: Vec<(Value, bool)>,
    nesting: u16,
}

impl Terrain {
    /// The material rule of the noise settings. `biomes` are all those of the world's
    /// registry: a rule naming another one is refused.
    pub fn rules(&self, registries: &Registries, biomes: &[Biome]) -> Result<Rules, LoadError> {
        let settings = registries.settings(&self.settings)?;
        let Some(json) = settings.get("material_rule") else {
            return Err(LoadError(format!("{}: no material_rule", self.settings)));
        };
        let mut loader = Loader {
            registries,
            terrain: self,
            rules: Rules {
                rules: Vec::new(),
                conditions: Vec::new(),
                root: 0,
                noises: Vec::new(),
                densities: Vec::new(),
                blocks: self.fixed_blocks(),
                fluid: Vec::new(),
                uncarvable: Vec::new(),
                dirt: Vec::new(),
                bands: [Block(0); 7],
                packed_ice: Block(0),
                snow_block: Block(0),
                biomes: biomes.to_vec(),
                surface: super::surface::System::new(registries, self)?,
            },
            rule_costs: Vec::new(),
            condition_costs: Vec::new(),
            named_rules: HashMap::new(),
            named_conditions: HashMap::new(),
            named_noises: HashMap::new(),
            density_sources: Vec::new(),
            nesting: 0,
        };
        loader.rules.root = loader.rule(json)?;
        loader.rules.packed_ice = loader.intern(BlockName::of("minecraft:packed_ice"))?;
        loader.rules.snow_block = loader.intern(BlockName::of("minecraft:snow_block"))?;
        // The gap of a vein is read at its block, unless its volume is there anyway.
        for rule in &mut loader.rules.rules {
            if let Rule::OreVein {
                gap,
                gap_over_chunk,
                ..
            } = rule
            {
                *gap_over_chunk = loader.density_sources[*gap].1;
            }
        }
        let rules = &mut loader.rules;
        rules.uncarvable = uncarvable(&rules.blocks);
        rules.dirt = rules
            .blocks
            .iter()
            .map(|b| b.id == "minecraft:dirt")
            .collect();
        rules.fluid = rules.blocks.iter().map(BlockName::holds_fluid).collect();
        Ok(loader.rules)
    }
}

/// An entry of a registry is a rule or a condition written out, never the name of
/// another one (`DIRECT_CODEC`): names therefore only nest through nodes, which
/// [`MAX_DEPTH`] counts.
fn entry(name: &str, json: &Value) -> Result<(), LoadError> {
    if !json.is_object() {
        return Err(LoadError(format!("{name}: not a JSON object")));
    }
    Ok(())
}

fn field<'v>(json: &'v Value, key: &str) -> Result<&'v Value, LoadError> {
    json.get(key)
        .ok_or_else(|| LoadError(format!("{key} missing")))
}

fn invalid<T>(what: &str) -> Result<T, LoadError> {
    Err(LoadError(format!("invalid {what}")))
}

fn text<'v>(json: &'v Value, key: &str) -> Result<&'v str, LoadError> {
    field(json, key)?.as_str().map_or_else(|| invalid(key), Ok)
}

fn boolean(json: &Value, key: &str) -> Result<bool, LoadError> {
    field(json, key)?.as_bool().map_or_else(|| invalid(key), Ok)
}

fn number(json: &Value, key: &str) -> Result<f64, LoadError> {
    field(json, key)?.as_f64().map_or_else(|| invalid(key), Ok)
}

/// For each of the blocks, whether the block tag `uncarvable` holds it.
fn uncarvable(blocks: &[BlockName]) -> Vec<bool> {
    let tags = TAGS.iter().find(|tags| tags.registry == "minecraft:block");
    let tag = tags.and_then(|tags| {
        let mut tags = tags.tags.iter();
        tags.find(|(name, _)| *name == "minecraft:uncarvable")
    });
    let held = |name: &BlockName| {
        let id = blazerod_data::Block::from_name(&name.id);
        id.zip(tag)
            .is_some_and(|(block, (_, ids))| ids.contains(&block.id()))
    };
    blocks.iter().map(held).collect()
}

fn integer(json: &Value, key: &str, min: i32, max: i32) -> Result<i32, LoadError> {
    let value = field(json, key)?
        .as_i64()
        .and_then(|v| i32::try_from(v).ok());
    value
        .filter(|v| (min..=max).contains(v))
        .map_or_else(|| invalid(key), Ok)
}

fn qualified(name: &str) -> String {
    if name.contains(':') {
        name.to_owned()
    } else {
        format!("minecraft:{name}")
    }
}

/// `type`, without its namespace if it is vanilla's.
fn kind(json: &Value) -> Result<&str, LoadError> {
    let kind = text(json, "type")?;
    Ok(kind.strip_prefix("minecraft:").unwrap_or(kind))
}

impl Loader<'_> {
    fn block(&mut self, json: &Value, key: &str) -> Result<Block, LoadError> {
        let Some(name) = BlockName::from_json(field(json, key)?) else {
            return invalid(key);
        };
        self.intern(name)
    }

    fn intern(&mut self, name: BlockName) -> Result<Block, LoadError> {
        let blocks = &mut self.rules.blocks;
        let index = blocks.iter().position(|b| *b == name).unwrap_or_else(|| {
            blocks.push(name);
            blocks.len() - 1
        });
        u16::try_from(index)
            .map(Block)
            .or_else(|_| invalid("block"))
    }

    fn enter(&mut self) -> Result<(), LoadError> {
        self.nesting += 1;
        if self.nesting > MAX_DEPTH {
            return Err(LoadError(format!("more than {MAX_DEPTH} nested rules")));
        }
        Ok(())
    }

    /// The depth and work of a node over its children, within the limits.
    fn cost(children: &[(u16, u64)]) -> Result<(u16, u64), LoadError> {
        let depth = 1 + children.iter().map(|c| c.0).max().unwrap_or(0);
        let work = children
            .iter()
            .fold(1_u64, |sum, c| sum.saturating_add(c.1));
        if depth > MAX_DEPTH || work > MAX_WORK {
            return Err(LoadError("material rule too large".into()));
        }
        Ok((depth, work))
    }

    fn rule(&mut self, json: &Value) -> Result<usize, LoadError> {
        if let Some(name) = json.as_str() {
            let name = qualified(name);
            match self.named_rules.get(&name) {
                Some(Some(node)) => return Ok(*node),
                Some(None) => return Err(LoadError(format!("reference cycle through {name}"))),
                None => {}
            }
            let Some(json) = self.registries.material_rule(&name) else {
                return Err(LoadError(format!("unknown material rule: {name}")));
            };
            entry(&name, json)?;
            self.named_rules.insert(name.clone(), None);
            let node = self
                .rule(json)
                .map_err(|e| LoadError(format!("{name}: {e}")))?;
            self.named_rules.insert(name, Some(node));
            return Ok(node);
        }
        self.enter()?;
        let mut children = Vec::new();
        let rule = match kind(json)? {
            "block" => Rule::Block(self.block(json, "result_state")?),
            "bandlands" => {
                for (band, name) in super::surface::System::band_blocks().enumerate() {
                    self.rules.bands[band] = self.intern(name)?;
                }
                Rule::Bandlands
            }
            "sequence" => {
                let list = field(json, "sequence")?.as_array();
                let Some(list) = list.filter(|l| !l.is_empty()) else {
                    return invalid("sequence");
                };
                let mut rules = Vec::with_capacity(list.len());
                for json in list {
                    let rule = self.rule(json)?;
                    children.push(self.rule_costs[rule]);
                    rules.push(rule);
                }
                Rule::Sequence(rules)
            }
            "condition" => {
                let condition = self.condition(field(json, "if_true")?)?;
                let then = self.rule(field(json, "then_run")?)?;
                children.extend([self.condition_costs[condition], self.rule_costs[then]]);
                Rule::Condition { condition, then }
            }
            "ore_vein" => {
                let chance = number(json, "raw_ore_chance")? as f32;
                if !(0.0..=1.0).contains(&chance) {
                    return invalid("raw_ore_chance");
                }
                Rule::OreVein {
                    ore: self.block(json, "ore_block")?,
                    raw_ore: self.block(json, "raw_ore_block")?,
                    filler: self.block(json, "filler_block")?,
                    raw_ore_chance: chance,
                    density: self.density(field(json, "density")?, true)?,
                    richness: self.density(field(json, "richness")?, true)?,
                    gap: self.density(field(json, "filler_gap")?, false)?,
                    gap_over_chunk: false,
                }
            }
            other => return Err(LoadError(format!("unknown material rule type: {other}"))),
        };
        self.nesting -= 1;
        self.rule_costs.push(Self::cost(&children)?);
        self.rules.rules.push(rule);
        Ok(self.rules.rules.len() - 1)
    }

    fn density(&mut self, json: &Value, over_chunk: bool) -> Result<usize, LoadError> {
        if let Some(index) = self.density_sources.iter().position(|s| s.0 == *json) {
            self.density_sources[index].1 |= over_chunk;
            return Ok(index);
        }
        let terrain = self.terrain;
        let function = self.registries.function_within(
            json,
            &terrain.settings,
            terrain.seed,
            Some(terrain.dimension),
        )?;
        self.rules.densities.push(function);
        self.density_sources.push((json.clone(), over_chunk));
        Ok(self.density_sources.len() - 1)
    }

    fn anchor(&self, json: &Value, key: &str) -> Result<i32, LoadError> {
        let anchors = self.terrain.anchors;
        match anchors.resolve(field(json, key)?) {
            Some(y) => Ok(y),
            None => invalid(key),
        }
    }

    fn noise(&mut self, name: &str) -> Result<usize, LoadError> {
        let name = qualified(name);
        if let Some(&index) = self.named_noises.get(&name) {
            return Ok(index);
        }
        let Some(parameters) = self.registries.noise(&name) else {
            return Err(LoadError(format!("unknown noise: {name}")));
        };
        let noise = parameters.create(&mut self.terrain.random.from_hash_of(&name));
        self.rules.noises.push(noise);
        self.named_noises.insert(name, self.rules.noises.len() - 1);
        Ok(self.rules.noises.len() - 1)
    }

    fn condition(&mut self, json: &Value) -> Result<usize, LoadError> {
        if let Some(name) = json.as_str() {
            let name = qualified(name);
            match self.named_conditions.get(&name) {
                Some(Some(node)) => return Ok(*node),
                Some(None) => return Err(LoadError(format!("reference cycle through {name}"))),
                None => {}
            }
            let Some(json) = self.registries.material_condition(&name) else {
                return Err(LoadError(format!("unknown material condition: {name}")));
            };
            entry(&name, json)?;
            self.named_conditions.insert(name.clone(), None);
            let node = self
                .condition(json)
                .map_err(|e| LoadError(format!("{name}: {e}")))?;
            self.named_conditions.insert(name, Some(node));
            return Ok(node);
        }
        self.enter()?;
        let mut children = Vec::new();
        let condition = match kind(json)? {
            "biome" => {
                let biomes = field(json, "biome_is")?;
                let names = match biomes {
                    Value::Array(names) => names.iter().collect(),
                    name => vec![name],
                };
                let names = names
                    .into_iter()
                    .map(|name| name.as_str().filter(|n| !n.starts_with('#')));
                let Some(names) = names.collect::<Option<Vec<_>>>() else {
                    return Err(LoadError("biome_is: biome tags are not supported".into()));
                };
                let names: Vec<String> = names.into_iter().map(qualified).collect();
                let known = |name: &&String| self.rules.biomes.iter().any(|b| b.name == **name);
                if let Some(name) = names.iter().find(|name| !known(name)) {
                    return Err(LoadError(format!("unknown biome: {name}")));
                }
                let flags = self.rules.biomes.iter().map(|b| names.contains(&b.name));
                Condition::Biome(flags.collect())
            }
            "noise_threshold" => Condition::NoiseThreshold {
                noise: self.noise(text(json, "noise")?)?,
                min: number(json, "min_threshold")?,
                max: number(json, "max_threshold")?,
                three_d: match json.get("is_3d") {
                    Some(_) => boolean(json, "is_3d")?,
                    None => false,
                },
            },
            "vertical_gradient" => Condition::VerticalGradient {
                random: self
                    .terrain
                    .random
                    .from_hash_of(&qualified(text(json, "random_name")?))
                    .fork_positional(),
                true_at_and_below: self.anchor(json, "true_at_and_below")?,
                false_at_and_above: self.anchor(json, "false_at_and_above")?,
            },
            "y_above" => Condition::Y {
                anchor: self.anchor(json, "anchor")?,
                depth_multiplier: integer(json, "surface_depth_multiplier", -20, 20)?,
                add_stone_depth: boolean(json, "add_stone_depth")?,
            },
            "water" => Condition::Water {
                offset: integer(json, "offset", i32::MIN, i32::MAX)?,
                depth_multiplier: integer(json, "surface_depth_multiplier", -20, 20)?,
                add_stone_depth: boolean(json, "add_stone_depth")?,
            },
            "stone_depth" => Condition::StoneDepth {
                offset: integer(json, "offset", i32::MIN, i32::MAX)?,
                add_surface_depth: boolean(json, "add_surface_depth")?,
                secondary_range: integer(json, "secondary_depth_range", i32::MIN, i32::MAX)?,
                ceiling: match text(json, "surface_type")? {
                    "floor" => false,
                    "ceiling" => true,
                    _ => return invalid("surface_type"),
                },
            },
            "temperature" => Condition::Temperature,
            "steep" => Condition::Steep,
            "hole" => Condition::Hole,
            "above_preliminary_surface" => Condition::AbovePreliminarySurface,
            "not" => {
                let target = self.condition(field(json, "invert")?)?;
                children.push(self.condition_costs[target]);
                Condition::Not(target)
            }
            other => {
                return Err(LoadError(format!(
                    "unknown material condition type: {other}"
                )));
            }
        };
        self.nesting -= 1;
        self.condition_costs.push(Self::cost(&children)?);
        self.rules.conditions.push(condition);
        Ok(self.rules.conditions.len() - 1)
    }
}
