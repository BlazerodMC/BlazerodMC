//! Reading the registries and building the graph, with the bounds of vanilla's codecs.
//! What is not supported is refused: never replaced by a value.

use std::{collections::HashMap, fmt, ops::RangeInclusive};

use serde_json::{Map, Value};

use super::{
    Function, Output, Router,
    eval::{Binary, Entry, Graph, Metric, Node, Rounding, Tiling, Unary, X, Y, Z},
    interval::Interval,
    spline::{Point, Spline},
};
use crate::{
    noise::{BlendedNoise, BlendedSettings, NoiseParameters, SimplexNoise},
    random::{LegacyRandom, PositionalFactory, Random, RandomSource, XoroshiroRandom},
};

/// Beyond this, recursive loading or evaluation could overflow the stack. A level of a
/// spline counts as a function. Vanilla data does not come near a third of it.
const MAX_DEPTH: u16 = 200;

/// The most work one block may cost, in node evaluations and noise octaves: shared
/// functions are evaluated at every use, so a few lines of datapack could ask for
/// billions. The costliest vanilla function needs about 450,000.
const MAX_WORK: u64 = 2_000_000;

/// The cells whose noise the end islands read for one block.
const ISLAND_CELLS: usize = 25 * 25;

/// The most boxes of values a volume computation may hold on to, one for each `cache` and
/// each function of a `spline` or of an `interval_select`: 200 MB for a chunk. The costliest
/// vanilla router needs 44.
const MAX_KEPT: usize = 512;

/// The heights a dimension can have (`DimensionType`).
const Y_SIZE: i32 = 4064;
const MAX_Y: i32 = Y_SIZE / 2 - 1;
const MIN_Y: i32 = MAX_Y - Y_SIZE + 1;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoadError(pub(crate) String);

impl fmt::Display for LoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for LoadError {}

fn error<T>(message: impl Into<String>) -> Result<T, LoadError> {
    Err(LoadError(message.into()))
}

fn qualified(name: &str) -> String {
    if name.contains(':') {
        name.to_owned()
    } else {
        format!("minecraft:{name}")
    }
}

fn sorted(registry: &HashMap<String, Value>) -> Vec<(&str, &Value)> {
    let entries = registry.iter().map(|(name, json)| (name.as_str(), json));
    let mut entries: Vec<_> = entries.collect();
    entries.sort_unstable_by_key(|entry| entry.0);
    entries
}

/// The datapack registries terrain needs, by full name.
#[derive(Debug, Default)]
pub struct Registries {
    density_functions: HashMap<String, Value>,
    noises: HashMap<String, NoiseParameters>,
    noise_settings: HashMap<String, Value>,
    material_rules: HashMap<String, Value>,
    material_conditions: HashMap<String, Value>,
    parameter_lists: HashMap<String, Value>,
    carvers: HashMap<String, Value>,
    features: HashMap<String, Value>,
    placed_features: HashMap<String, Value>,
    processor_lists: HashMap<String, Value>,
    block_state_providers: HashMap<String, Value>,
    biomes: HashMap<String, Value>,
    structures: HashMap<String, Value>,
    structure_sets: HashMap<String, Value>,
    template_pools: HashMap<String, Value>,
    /// The parameter list of each preset, as the data generator reports it: its text,
    /// parsed only when a biome source asks for it.
    biome_parameters: HashMap<String, String>,
}

impl Registries {
    /// From `datapack_entries.json`: per registry, the JSON text of each entry.
    pub fn from_entries(entries: &Value) -> Result<Self, LoadError> {
        let registry = |key: &str| -> Result<Vec<(String, &str)>, LoadError> {
            let Some(entries) = entries.get(key).and_then(Value::as_object) else {
                return error(format!("missing registry {key}"));
            };
            entries
                .iter()
                .map(|(name, json)| match json.as_str() {
                    Some(json) => Ok((qualified(name), json)),
                    None => error(format!("{name}: unreadable entry")),
                })
                .collect()
        };
        let parse = |name: &str, json: &str| {
            serde_json::from_str::<Value>(json)
                .map_err(|e| LoadError(format!("{name}: unreadable JSON, {e}")))
        };
        let mut registries = Self::default();
        for (name, json) in registry("worldgen/density_function")? {
            let value = parse(&name, json)?;
            registries.density_functions.insert(name, value);
        }
        for (name, json) in registry("worldgen/noise_settings")? {
            let value = parse(&name, json)?;
            registries.noise_settings.insert(name, value);
        }
        // Only material rules read these two: without them, a reference is unknown.
        let optional = |key: &str| match entries.get(key) {
            Some(_) => registry(key),
            None => Ok(Vec::new()),
        };
        for (name, json) in optional("worldgen/material_rule")? {
            let value = parse(&name, json)?;
            registries.material_rules.insert(name, value);
        }
        for (name, json) in optional("worldgen/material_condition")? {
            let value = parse(&name, json)?;
            registries.material_conditions.insert(name, value);
        }
        for (name, json) in optional("worldgen/multi_noise_biome_source_parameter_list")? {
            let value = parse(&name, json)?;
            registries.parameter_lists.insert(name, value);
        }
        // Only carvers read these two.
        for (name, json) in optional("worldgen/carver")? {
            let value = parse(&name, json)?;
            registries.carvers.insert(name, value);
        }
        // Only the features of biomes read these two.
        for (name, json) in optional("worldgen/feature")? {
            let value = parse(&name, json)?;
            registries.features.insert(name, value);
        }
        for (name, json) in optional("worldgen/placed_feature")? {
            let value = parse(&name, json)?;
            registries.placed_features.insert(name, value);
        }
        for (name, json) in optional("worldgen/processor_list")? {
            let value = parse(&name, json)?;
            registries.processor_lists.insert(name, value);
        }
        for (name, json) in optional("worldgen/block_state_provider")? {
            let value = parse(&name, json)?;
            registries.block_state_providers.insert(name, value);
        }
        for (name, json) in optional("worldgen/biome")? {
            let value = parse(&name, json)?;
            registries.biomes.insert(name, value);
        }
        for (name, json) in optional("worldgen/structure")? {
            let value = parse(&name, json)?;
            registries.structures.insert(name, value);
        }
        for (name, json) in optional("worldgen/structure_set")? {
            let value = parse(&name, json)?;
            registries.structure_sets.insert(name, value);
        }
        for (name, json) in optional("worldgen/template_pool")? {
            let value = parse(&name, json)?;
            registries.template_pools.insert(name, value);
        }
        for (name, json) in optional("biome_parameters")? {
            registries.biome_parameters.insert(name, json.to_owned());
        }
        for (name, json) in registry("worldgen/noise")? {
            let noise =
                NoiseParameters::from_json(json).map_err(|e| LoadError(format!("{name}: {e}")))?;
            registries.noises.insert(name, noise);
        }
        Ok(registries)
    }

    /// The report of the preset of the parameter list `name`.
    pub(crate) fn biome_parameters(&self, name: &str) -> Result<Value, LoadError> {
        let name = qualified(name);
        let Some(list) = self.parameter_lists.get(&name) else {
            return error(format!("unknown parameter list: {name}"));
        };
        let preset = list.get("preset").and_then(Value::as_str);
        let report = preset.and_then(|preset| self.biome_parameters.get(&qualified(preset)));
        let Some(report) = report else {
            return error(format!("{name}: unknown preset"));
        };
        serde_json::from_str(report)
            .map_err(|e| LoadError(format!("{name}: unreadable report, {e}")))
    }

    /// The structures, sorted by name.
    pub(crate) fn structures(&self) -> Vec<(&str, &Value)> {
        sorted(&self.structures)
    }

    /// The structure sets, sorted by name.
    pub(crate) fn structure_sets(&self) -> Vec<(&str, &Value)> {
        sorted(&self.structure_sets)
    }

    pub(crate) fn feature(&self, name: &str) -> Option<&Value> {
        self.features.get(name)
    }

    pub(crate) fn placed_feature(&self, name: &str) -> Option<&Value> {
        self.placed_features.get(name)
    }

    pub(crate) fn template_pool(&self, name: &str) -> Option<&Value> {
        self.template_pools.get(name)
    }

    pub(crate) fn processor_list(&self, name: &str) -> Option<&Value> {
        self.processor_lists.get(name)
    }

    pub(crate) fn block_state_provider(&self, name: &str) -> Option<&Value> {
        self.block_state_providers.get(name)
    }

    pub(crate) fn carver(&self, name: &str) -> Option<&Value> {
        self.carvers.get(name)
    }

    pub(crate) fn biome(&self, name: &str) -> Option<&Value> {
        self.biomes.get(name)
    }

    pub(crate) fn material_rule(&self, name: &str) -> Option<&Value> {
        self.material_rules.get(name)
    }

    pub(crate) fn material_condition(&self, name: &str) -> Option<&Value> {
        self.material_conditions.get(name)
    }

    pub(crate) fn noise(&self, name: &str) -> Option<&NoiseParameters> {
        self.noises.get(name)
    }

    pub(crate) fn settings(&self, name: &str) -> Result<&Value, LoadError> {
        let name = qualified(name);
        let settings = self.noise_settings.get(&name);
        settings.ok_or_else(|| LoadError(format!("unknown noise settings: {name}")))
    }

    /// The router of the `settings` settings for the world of seed `seed`, in a
    /// dimension as high as the settings.
    pub fn router(&self, settings: &str, seed: i64) -> Result<Router, LoadError> {
        self.router_within(settings, seed, None)
    }

    /// [`Self::router`] in the dimension whose blocks go from `.0` over `.1`, which moves
    /// the vertical anchors (`VerticalAnchor.Context.from`).
    pub(crate) fn router_within(
        &self,
        settings: &str,
        seed: i64,
        dimension: Option<(i32, u32)>,
    ) -> Result<Router, LoadError> {
        let name = qualified(settings);
        let mut builder = self.builder(&name, seed, dimension)?;
        let router = self.noise_settings[&name].get("noise_router");
        let mut outputs = [0; 8];
        for output in Output::ALL {
            let key = output.key();
            let Some(function) = router.and_then(|r| r.get(key)) else {
                return error(format!("{name}: noise_router without {key}"));
            };
            outputs[output as usize] = builder.function(function)?;
        }
        Ok(Router {
            graph: builder.graph,
            outputs,
        })
    }

    /// Any function in the context of these settings.
    pub fn function(&self, json: &Value, settings: &str, seed: i64) -> Result<Function, LoadError> {
        self.function_within(json, settings, seed, None)
    }

    pub(crate) fn function_within(
        &self,
        json: &Value,
        settings: &str,
        seed: i64,
        dimension: Option<(i32, u32)>,
    ) -> Result<Function, LoadError> {
        let mut builder = self.builder(&qualified(settings), seed, dimension)?;
        let root = builder.function(json)?;
        Ok(Function {
            graph: builder.graph,
            root,
        })
    }

    fn builder(
        &self,
        name: &str,
        seed: i64,
        dimension: Option<(i32, u32)>,
    ) -> Result<Builder<'_>, LoadError> {
        let Some(settings) = self.noise_settings.get(name) else {
            return error(format!("unknown noise settings: {name}"));
        };
        let number = |value: Option<&Value>, key: &str, bounds: RangeInclusive<i32>| {
            value
                .and_then(java_int)
                .filter(|v| bounds.contains(v))
                .ok_or_else(|| LoadError(format!("{name}: {key} missing or out of bounds")))
        };
        let noise = settings.get("noise");
        let legacy = settings
            .get("legacy_random_source")
            .and_then(Value::as_bool)
            .ok_or_else(|| LoadError(format!("{name}: legacy_random_source missing")))?;
        let mut source = if legacy {
            Random::Legacy(LegacyRandom::new(seed))
        } else {
            Random::Xoroshiro(XoroshiroRandom::new(seed))
        };
        let mut min_y = number(noise.and_then(|n| n.get("min_y")), "min_y", MIN_Y..=MAX_Y)?;
        let mut height = number(noise.and_then(|n| n.get("height")), "height", 0..=Y_SIZE)?;
        // The higher of the two bottoms, and the smaller of the two heights.
        if let Some((dimension_min, dimension_height)) = dimension {
            min_y = min_y.max(dimension_min);
            height = height.min(i32::try_from(dimension_height).unwrap_or(i32::MAX));
        }
        Ok(Builder {
            registries: self,
            seed,
            legacy,
            random: source.fork_positional(),
            min_y,
            height,
            sea_level: number(settings.get("sea_level"), "sea_level", i32::MIN..=i32::MAX)?,
            graph: Graph::default(),
            named: HashMap::new(),
            noises: HashMap::new(),
            nesting: 0,
            kept: 0,
        })
    }
}

struct Builder<'a> {
    registries: &'a Registries,
    seed: i64,
    legacy: bool,
    random: PositionalFactory,
    min_y: i32,
    height: i32,
    sea_level: i32,
    graph: Graph,
    /// `None` while the name is being built: seeing it again closes a cycle.
    named: HashMap<String, Option<usize>>,
    noises: HashMap<String, usize>,
    nesting: u16,
    /// What `MAX_KEPT` bounds, so far.
    kept: usize,
}

/// The fields of a function written as an object.
struct Fields<'v> {
    kind: String,
    map: &'v Map<String, Value>,
}

impl<'v> Fields<'v> {
    fn get(&self, key: &str) -> Result<&'v Value, LoadError> {
        match self.map.get(key) {
            Some(value) => Ok(value),
            None => error(format!("{}: missing field {key}", self.kind)),
        }
    }

    fn invalid<T>(&self, key: &str) -> Result<T, LoadError> {
        error(format!("{}: invalid field {key}", self.kind))
    }

    fn text(&self, key: &str) -> Result<&'v str, LoadError> {
        match self.get(key)?.as_str() {
            Some(text) => Ok(text),
            None => self.invalid(key),
        }
    }

    fn int(&self, key: &str, min: i32, max: i32) -> Result<i32, LoadError> {
        let value = java_int(self.get(key)?);
        match value.filter(|v| (min..=max).contains(v)) {
            Some(value) => Ok(value),
            None => self.invalid(key),
        }
    }

    fn double(&self, key: &str, min: f64, max: f64) -> Result<f64, LoadError> {
        match self.get(key)?.as_f64().filter(|v| (min..=max).contains(v)) {
            Some(value) => Ok(value),
            None => self.invalid(key),
        }
    }

    /// `NOISE_VALUE_CODEC`.
    fn value(&self, key: &str) -> Result<f32, LoadError> {
        noise_value(self.get(key)?).map_or_else(|| self.invalid(key), Ok)
    }

    fn axis(&self) -> Result<usize, LoadError> {
        match self.text("axis")? {
            "x" => Ok(0),
            "y" => Ok(1),
            "z" => Ok(2),
            _ => self.invalid("axis"),
        }
    }
}

fn spline_work(spline: &Spline, cost: &impl Fn(usize) -> u64) -> u64 {
    let Spline::Points { coordinate, points } = spline else {
        return 0;
    };
    let values = points.iter().map(|p| spline_work(&p.value, cost));
    let value = values.max().unwrap_or(0);
    // The points are walked to find the two around the coordinate.
    cost(*coordinate)
        .saturating_add(value.saturating_mul(2))
        .saturating_add(points.len() as u64)
        .saturating_add(1)
}

/// The most a surface search that starts in `start` can probe, `u64::MAX` if that is not bounded.
fn max_probes(start: Interval, lower_bound: i32, cell_height: i32) -> u64 {
    let cell = f64::from(cell_height);
    // Below `i32::MIN`, the top cell wraps to anywhere, as in Java: the search is then only
    // bounded by the integers.
    let wraps = f64::from(start.min) - cell < f64::from(i32::MIN);
    if wraps || !start.min.is_finite() || !start.max.is_finite() {
        return u64::MAX;
    }
    // A `NaN` start is 0. A search which starts above `lower_bound` probes once, however close
    // it is; one more, as the bounds of a function are only exact to a rounding.
    let span = f64::from(start.max).max(0.0) - f64::from(lower_bound);
    (span / cell).ceil().max(0.0) as u64 + 1
}

/// `Codec.INT`: any number, brought to an integer as Java's `intValue` does.
fn java_int(json: &Value) -> Option<i32> {
    match json.as_i64() {
        Some(value) => Some(value as i32),
        None => json.as_f64().map(|value| value as i64 as i32),
    }
}

fn noise_value(json: &Value) -> Option<f32> {
    let value = json.as_f64()? as f32;
    (-1.0e6..=1.0e6).contains(&value).then_some(value)
}

impl Builder<'_> {
    /// A function: a number, another's name, or a typed object.
    fn function(&mut self, json: &Value) -> Result<usize, LoadError> {
        self.nesting += 1;
        if self.nesting > MAX_DEPTH {
            return error(format!("more than {MAX_DEPTH} nested functions"));
        }
        let node = match json {
            Value::Number(_) => match noise_value(json) {
                Some(value) => self.constant(value),
                None => error(format!("constant out of bounds: {json}")),
            },
            Value::String(name) => self.reference(&qualified(name)),
            Value::Object(map) => match map.get("type").and_then(Value::as_str) {
                Some(kind) => {
                    let kind = qualified(kind);
                    self.typed(&Fields { kind, map })
                }
                None => error("function without a type"),
            },
            _ => error(format!("unreadable function: {json}")),
        };
        self.nesting -= 1;
        node
    }

    fn reference(&mut self, name: &str) -> Result<usize, LoadError> {
        match self.named.get(name) {
            Some(Some(node)) => return Ok(*node),
            Some(None) => return error(format!("reference cycle through {name}")),
            None => {}
        }
        let registries = self.registries;
        let Some(json) = registries.density_functions.get(name) else {
            return error(format!("unknown density function: {name}"));
        };
        self.named.insert(name.to_owned(), None);
        let node = self
            .function(json)
            .map_err(|e| LoadError(format!("{name}: {e}")))?;
        self.named.insert(name.to_owned(), Some(node));
        Ok(node)
    }

    /// Adds a node; its depth and what it reaches are derived from its children.
    fn push(
        &mut self,
        node: Node,
        children: &[usize],
        range: Interval,
    ) -> Result<usize, LoadError> {
        let entries = &self.graph.entries;
        // The levels of a spline are walked recursively, as nodes are.
        let own = match &node {
            Node::Spline(spline) => spline.height().max(1),
            _ => 1,
        };
        let depth = own
            + children
                .iter()
                .map(|&c| entries[c].depth)
                .max()
                .unwrap_or(0);
        if depth > MAX_DEPTH {
            return error(format!("more than {MAX_DEPTH} nested functions"));
        }
        self.kept += match &node {
            Node::Cache(_) => 1,
            Node::Spline(_) | Node::IntervalSelect { .. } => {
                let mut distinct = children.to_vec();
                distinct.sort_unstable();
                distinct.dedup();
                distinct.len()
            }
            _ => 0,
        };
        if self.kept > MAX_KEPT {
            return error(format!("more than {MAX_KEPT} values kept over a volume"));
        }
        // Every child is evaluated again each time: nothing is cached at a point.
        let cost = |node: usize| entries[node].work;
        // A noise reads one Perlin noise for each octave that its datapack asks for, and
        // the end islands one noise for each cell around.
        let samples = match node {
            Node::Noise { noise, .. } | Node::ShiftedNoise { noise, .. } | Node::ShiftB(noise) => {
                self.graph.noises[noise].octaves()
            }
            Node::Blended(noise) => self.graph.blended[noise].octaves(),
            Node::EndIslands(_) => ISLAND_CELLS,
            _ => 0,
        };
        let work = match &node {
            // One coordinate and the two values around it.
            Node::Spline(spline) => spline_work(spline, &cost),
            Node::Upscale { input, .. } => cost(*input).saturating_mul(8),
            Node::FindTopSurface {
                density,
                upper_bound,
                max_probes,
                ..
            } => cost(*upper_bound).saturating_add(cost(*density).saturating_mul(*max_probes)),
            _ => children
                .iter()
                .fold(samples as u64, |sum, &c| sum.saturating_add(cost(c))),
        }
        .saturating_add(1);
        if work > MAX_WORK {
            return error(format!(
                "more than {MAX_WORK} function evaluations for one block"
            ));
        }
        let upscales = match node {
            Node::Upscale { .. } => true,
            // The density below the surface is computed at a point, even within a volume.
            Node::FindTopSurface { upper_bound, .. } => entries[upper_bound].upscales,
            _ => children.iter().any(|&c| entries[c].upscales),
        };
        let axes = self.axes_of(&node, children);
        self.graph.entries.push(Entry {
            node,
            range,
            axes,
            depth,
            work,
            upscales,
        });
        Ok(self.graph.entries.len() - 1)
    }

    /// The axes a node's value depends on (`domainAxes`): those of its children, unless
    /// the node itself says otherwise.
    fn axes_of(&self, node: &Node, children: &[usize]) -> u8 {
        let entries = &self.graph.entries;
        let inherited = children.iter().fold(0, |axes, &c| axes | entries[c].axes);
        let scaled = |xz: f64, y: f64| {
            let horizontal = if xz != 0.0 { X | Z } else { 0 };
            horizontal | if y != 0.0 { Y } else { 0 }
        };
        match node {
            Node::Neutral(_, axes) => *axes,
            Node::Beardifier => X | Y | Z,
            Node::Noise {
                xz_scale, y_scale, ..
            } => scaled(*xz_scale, *y_scale),
            Node::ShiftedNoise {
                xz_scale, y_scale, ..
            } => inherited | scaled(*xz_scale, *y_scale),
            Node::ShiftB(_) | Node::EndIslands(_) => X | Z,
            Node::Blended(_) | Node::Distance { .. } => X | Y | Z,
            Node::Gradient { axis, .. } => 1 << axis,
            Node::Slice { axis, .. } => inherited & !(1 << axis),
            Node::FindTopSurface { .. } => inherited & !Y,
            _ => inherited,
        }
    }

    fn constant(&mut self, value: f32) -> Result<usize, LoadError> {
        self.push(Node::Constant(value), &[], Interval::exact(value))
    }

    fn range(&self, node: usize) -> Interval {
        self.graph.entries[node].range
    }

    fn constant_value(&self, node: usize) -> Option<f32> {
        match self.graph.entries[node].node {
            Node::Constant(value) => Some(value),
            _ => None,
        }
    }

    fn child(&mut self, f: &Fields, key: &str) -> Result<usize, LoadError> {
        self.function(f.get(key)?)
    }

    /// The index of the named noise, drawn from the seed as `RandomState` does.
    fn noise(&mut self, name: &str) -> Result<(usize, Interval), LoadError> {
        let name = qualified(name);
        let registries = self.registries;
        let Some(parameters) = registries.noises.get(&name) else {
            return error(format!("unknown noise: {name}"));
        };
        let range = Interval::symmetric(parameters.bound());
        if let Some(&index) = self.noises.get(&name) {
            return Ok((index, range));
        }
        // The two Nether biome noises keep their old initialisation.
        let offset = match name.as_str() {
            "minecraft:nether/temperature" => Some(0),
            "minecraft:nether/vegetation" => Some(1),
            _ => None,
        };
        let noise = match offset {
            Some(offset) => parameters
                .create_legacy_nether(&mut LegacyRandom::new(self.seed.wrapping_add(offset)))
                .map_err(|e| LoadError(format!("{name}: {e}")))?,
            None => parameters.create(&mut self.random.from_hash_of(&name)),
        };
        self.graph.noises.push(noise);
        let index = self.graph.noises.len() - 1;
        self.noises.insert(name, index);
        Ok((index, range))
    }

    fn typed(&mut self, f: &Fields) -> Result<usize, LoadError> {
        let Some(kind) = f.kind.strip_prefix("minecraft:") else {
            return error(format!("unknown density function type: {}", f.kind));
        };
        let unary = match kind {
            "abs" => Some(Unary::Abs),
            "square" => Some(Unary::Square),
            "cube" => Some(Unary::Cube),
            "half_negative" => Some(Unary::HalfNegative),
            "quarter_negative" => Some(Unary::QuarterNegative),
            "negate" => Some(Unary::Negate),
            "reciprocal" => Some(Unary::Reciprocal),
            "squeeze" => Some(Unary::Squeeze),
            "sign" => Some(Unary::Sign),
            _ => None,
        };
        if let Some(op) = unary {
            let input = self.child(f, "input")?;
            return self.unary(op, input);
        }
        let binary = match kind {
            "add" => Some(Binary::Add),
            "sub" => Some(Binary::Sub),
            "mul" => Some(Binary::Mul),
            "div" => Some(Binary::Div),
            "min" => Some(Binary::Min),
            "max" => Some(Binary::Max),
            _ => None,
        };
        if let Some(op) = binary {
            let left = self.child(f, "left")?;
            let right = self.child(f, "right")?;
            return self.binary(op, left, right);
        }
        let rounding = match kind {
            "floor" => Some(Rounding::Floor),
            "round" => Some(Rounding::Round),
            "ceil" => Some(Rounding::Ceil),
            "truncate" => Some(Rounding::Truncate),
            _ => None,
        };
        if let Some(rounding) = rounding {
            return self.round(f, rounding);
        }
        match kind {
            "constant" => {
                let value = f.value("value")?;
                self.constant(value)
            }
            "blend_alpha" => {
                let node = Node::Neutral(1.0, X | Z);
                self.push(node, &[], Interval::new(0.0, 1.0))
            }
            "blend_offset" => self.push(Node::Neutral(0.0, X | Z), &[], Interval::INFINITE),
            "beardifier" => self.push(Node::Beardifier, &[], Interval::INFINITE),
            "cache" | "blend_density" => {
                let input = self.child(f, "input")?;
                let range = self.range(input);
                let node = if kind == "cache" {
                    Node::Cache(input)
                } else {
                    Node::Same(input)
                };
                self.push(node, &[input], range)
            }
            "noise" => self.noise_function(f),
            "shift" => self.shift(f, 0.25, 0.25),
            "shift_a" => self.shift(f, 0.25, 0.0),
            "shift_b" => {
                let (noise, range) = self.noise(f.text("noise")?)?;
                let range = range.mul(Interval::exact(4.0));
                self.push(Node::ShiftB(noise), &[], range)
            }
            "old_blended_noise" => self.blended(f),
            "end_outer_islands" => {
                let mut random = LegacyRandom::new(self.seed);
                random.consume(17292);
                let noise = SimplexNoise::without_offset(&mut random);
                self.graph.islands.push(noise);
                let node = Node::EndIslands(self.graph.islands.len() - 1);
                self.push(node, &[], Interval::new(-0.84375, 0.5625))
            }
            "gradient" => self.gradient(f),
            "distance_to_point" => self.distance(f),
            "spline" => {
                let spline = self.spline(f.get("spline")?)?;
                self.push_spline(spline)
            }
            "clamp" => self.clamp(f),
            "lerp" => {
                let alpha = self.child(f, "alpha")?;
                let first = self.child(f, "first")?;
                let second = self.child(f, "second")?;
                let range =
                    Interval::lerp(self.range(alpha), self.range(first), self.range(second));
                let children = [alpha, first, second];
                let node = Node::Lerp {
                    alpha,
                    first,
                    second,
                };
                self.push(node, &children, range)
            }
            "range_choice" => {
                let input = self.child(f, "input")?;
                let (min, max) = (f.value("min_inclusive")?, f.value("max_exclusive")?);
                let inside = self.child(f, "when_in_range")?;
                let outside = self.child(f, "when_out_of_range")?;
                let range = self.range(inside).union(self.range(outside));
                let children = [input, inside, outside];
                let node = Node::RangeChoice {
                    input,
                    min,
                    max,
                    inside,
                    outside,
                };
                self.push(node, &children, range)
            }
            "interval_select" => self.interval_select(f),
            "slice" => {
                let axis = f.axis()?;
                let coordinate = f.int("coordinate", i32::MIN, i32::MAX)?;
                let input = self.child(f, "input")?;
                let range = self.range(input);
                let node = Node::Slice {
                    axis,
                    coordinate,
                    input,
                };
                self.push(node, &[input], range)
            }
            "find_top_surface" => self.find_top_surface(f),
            "upscale" => self.upscale(f),
            "pow" | "sqrt" | "log" | "domain_warp" => error(format!(
                "unsupported density function (no vanilla data uses it): {}",
                f.kind
            )),
            _ => error(format!("unknown density function type: {}", f.kind)),
        }
    }

    fn unary(&mut self, op: Unary, input: usize) -> Result<usize, LoadError> {
        let range = self.range(input);
        let range = match op {
            Unary::Abs => range.abs(),
            Unary::Square => range.square(),
            Unary::Negate => Interval::exact(0.0).sub(range),
            Unary::Reciprocal => range.reciprocal(),
            Unary::Sign => range.sign(),
            Unary::Cube | Unary::HalfNegative | Unary::QuarterNegative | Unary::Squeeze => {
                range.map(|v| op.apply(v))
            }
        };
        self.push(Node::Unary(op, input), &[input], range)
    }

    fn binary(&mut self, op: Binary, left: usize, right: usize) -> Result<usize, LoadError> {
        let (a, b) = (self.range(left), self.range(right));
        let range = match op {
            Binary::Add => a.add(b),
            Binary::Sub => a.sub(b),
            Binary::Mul => a.mul(b),
            Binary::Div => a.mul(b.reciprocal()),
            Binary::Min => a.min(b),
            Binary::Max => a.max(b),
        };
        let constants = (self.constant_value(left), self.constant_value(right));
        let with = |op, input, value| Node::WithConstant { op, input, value };
        let general = |bound| Node::Binary {
            op,
            left,
            right,
            bound,
        };
        let node = match (op, constants) {
            // Two disjoint intervals: one branch always wins, for vanilla.
            (Binary::Min, _) if a.max < b.min => Node::Same(left),
            (Binary::Min, _) if b.max < a.min => Node::Same(right),
            (Binary::Max, _) if a.min > b.max => Node::Same(left),
            (Binary::Max, _) if b.min > a.max => Node::Same(right),
            (Binary::Add | Binary::Mul | Binary::Min | Binary::Max, (Some(value), _)) => {
                with(op, right, value)
            }
            (Binary::Add | Binary::Mul | Binary::Min | Binary::Max, (_, Some(value))) => {
                with(op, left, value)
            }
            (Binary::Sub | Binary::Div, (Some(value), _)) => with(op, right, value),
            (Binary::Sub, (_, Some(value))) => with(Binary::Add, left, -value),
            (Binary::Div, (_, Some(value))) => with(Binary::Mul, left, 1.0 / value),
            (Binary::Min, _) => general(b.min),
            (Binary::Max, _) => general(b.max),
            _ => general(f32::NAN),
        };
        self.push(node, &[left, right], range)
    }

    fn round(&mut self, f: &Fields, rounding: Rounding) -> Result<usize, LoadError> {
        let input = self.child(f, "input")?;
        let multiple = match f.map.get("multiple") {
            Some(json) => self.function(json)?,
            None => self.constant(1.0)?,
        };
        let by = self.range(multiple);
        let quotient = self.range(input).mul(by.reciprocal());
        let range = quotient.map(|v| rounding.apply(v)).mul(by);
        let one = self.constant_value(multiple) == Some(1.0);
        let node = Node::Round {
            rounding,
            input,
            multiple: (!one).then_some(multiple),
        };
        self.push(node, &[input, multiple], range)
    }

    fn noise_function(&mut self, f: &Fields) -> Result<usize, LoadError> {
        let (noise, range) = self.noise(f.text("noise")?)?;
        let xz_scale = f.double("xz_scale", f64::MIN, f64::MAX)?;
        let y_scale = f.double("y_scale", f64::MIN, f64::MAX)?;
        let mut shift = [0; 3];
        let mut shifted = false;
        for (slot, key) in shift.iter_mut().zip(["shift_x", "shift_y", "shift_z"]) {
            *slot = match f.map.get(key) {
                Some(json) => self.function(json)?,
                None => self.constant(0.0)?,
            };
            shifted |= self.constant_value(*slot).map(f32::to_bits) != Some(0);
        }
        if !shifted {
            let node = Node::Noise {
                noise,
                xz_scale,
                y_scale,
            };
            return self.push(node, &[], range);
        }
        let node = Node::ShiftedNoise {
            noise,
            xz_scale,
            y_scale,
            shift,
        };
        self.push(node, &shift, range)
    }

    /// `shift` and `shift_a`: four times a noise sampled at a quarter.
    fn shift(&mut self, f: &Fields, xz_scale: f64, y_scale: f64) -> Result<usize, LoadError> {
        let (noise, range) = self.noise(f.text("noise")?)?;
        let node = Node::Noise {
            noise,
            xz_scale,
            y_scale,
        };
        let input = self.push(node, &[], range)?;
        let node = Node::WithConstant {
            op: Binary::Mul,
            input,
            value: 4.0,
        };
        self.push(node, &[input], range.mul(Interval::exact(4.0)))
    }

    fn blended(&mut self, f: &Fields) -> Result<usize, LoadError> {
        let scale = |key| f.double(key, 0.001, 1000.0);
        let settings = BlendedSettings {
            xz_scale: scale("xz_scale")?,
            y_scale: scale("y_scale")?,
            xz_factor: scale("xz_factor")?,
            y_factor: scale("y_factor")?,
            smear_scale_multiplier: f.double("smear_scale_multiplier", 1.0, 8.0)?,
        };
        let mut random = if self.legacy {
            Random::Legacy(LegacyRandom::new(self.seed))
        } else {
            self.random.from_hash_of("minecraft:terrain")
        };
        self.graph
            .blended
            .push(BlendedNoise::new(settings, &mut random));
        let node = Node::Blended(self.graph.blended.len() - 1);
        let range = Interval::symmetric(settings.bound());
        self.push(node, &[], range)
    }

    fn gradient(&mut self, f: &Fields) -> Result<usize, LoadError> {
        let axis = f.axis()?;
        let tiling = match f.map.get("tiling").map(Value::as_str) {
            None | Some(Some("clamp_to_edge")) => Tiling::Clamp,
            Some(Some("repeat")) => Tiling::Repeat,
            Some(Some("mirrored_repeat")) => Tiling::Mirror,
            _ => return f.invalid("tiling"),
        };
        let from = self.coordinate(f, "from_coordinate", axis)?;
        let mut to = self.coordinate(f, "to_coordinate", axis)?;
        if f.get("from_coordinate")? == f.get("to_coordinate")? {
            return f.invalid("to_coordinate");
        }
        if from == to {
            to = from.wrapping_add(1);
        }
        // Java wraps the span: the values then leave the bounds of the function.
        let Some(span) = to.checked_sub(from) else {
            return f.invalid("to_coordinate");
        };
        let (from_value, to_value) = (f.value("from_value")?, f.value("to_value")?);
        let node = Node::Gradient {
            axis,
            tiling,
            from,
            to,
            from_value,
            factor: (to_value - from_value) / span as f32,
        };
        let range = Interval::encapsulate(from_value, to_value);
        self.push(node, &[], range)
    }

    /// An integer, or for heights an anchor (`VerticalAnchor`).
    fn coordinate(&self, f: &Fields, key: &str, axis: usize) -> Result<i32, LoadError> {
        let json = f.get(key)?;
        if let Some(value) = java_int(json) {
            return Ok(value);
        }
        let anchor = json.as_object().filter(|a| a.len() == 1 && axis == 1);
        let Some((kind, offset)) = anchor.and_then(|a| a.iter().next()) else {
            return f.invalid(key);
        };
        let offset = java_int(offset).filter(|v| (MIN_Y..=MAX_Y).contains(v));
        let Some(offset) = offset else {
            return f.invalid(key);
        };
        match kind.as_str() {
            "absolute" => Ok(offset),
            "above_bottom" => Ok(self.min_y.saturating_add(offset)),
            "below_top" => Ok(self.min_y.saturating_add(self.height - 1 - offset)),
            "relative_to_sea_level" => Ok(self.sea_level.wrapping_add(offset)),
            _ => f.invalid(key),
        }
    }

    fn distance(&mut self, f: &Fields) -> Result<usize, LoadError> {
        let point = f.get("point")?.as_array();
        let point = point.and_then(|p| p.iter().map(java_int).collect::<Option<Vec<i32>>>());
        let Some(point) = point.and_then(|p| <[i32; 3]>::try_from(p).ok()) else {
            return f.invalid("point");
        };
        let metric = match f.text("metric")? {
            "euclidean" => Metric::Euclidean,
            "euclidean_squared" => Metric::EuclideanSquared,
            "manhattan" => Metric::Manhattan,
            "chebyshev" => Metric::Chebyshev,
            _ => return f.invalid("metric"),
        };
        let range = Interval::new(0.0, f32::INFINITY);
        self.push(Node::Distance { point, metric }, &[], range)
    }

    fn spline(&mut self, json: &Value) -> Result<Spline, LoadError> {
        if let Some(value) = json.as_f64() {
            return Ok(Spline::Constant(value as f32));
        }
        let points = json.get("points").and_then(Value::as_array);
        let (Some(coordinate), Some(points)) = (json.get("coordinate"), points) else {
            return error("spline without coordinate or points");
        };
        if points.is_empty() {
            return error("spline without points");
        }
        self.nesting += 1;
        if self.nesting > MAX_DEPTH {
            return error(format!("more than {MAX_DEPTH} nested functions"));
        }
        let coordinate = self.function(coordinate)?;
        let points = points
            .iter()
            .map(|point| {
                let number = |key| point.get(key).and_then(Value::as_f64).map(|v| v as f32);
                let (Some(location), Some(derivative), Some(value)) =
                    (number("location"), number("derivative"), point.get("value"))
                else {
                    return error("incomplete spline point");
                };
                Ok(Point {
                    location,
                    value: self.spline(value)?,
                    derivative,
                })
            })
            .collect::<Result<_, _>>()?;
        self.nesting -= 1;
        Ok(Spline::Points { coordinate, points })
    }

    fn push_spline(&mut self, spline: Spline) -> Result<usize, LoadError> {
        let mut coordinates = Vec::new();
        spline.coordinates(&mut |c| coordinates.push(c));
        let range = spline.range(&|c| self.range(c));
        self.push(Node::Spline(spline), &coordinates, range)
    }

    fn clamp(&mut self, f: &Fields) -> Result<usize, LoadError> {
        let input = self.child(f, "input")?;
        let (min, max) = (f.value("min")?, f.value("max")?);
        if max < min {
            return f.invalid("max");
        }
        let inside = self.range(input);
        let node = if min <= inside.min && max >= inside.max {
            Node::Same(input)
        } else if max >= inside.max {
            Node::WithConstant {
                op: Binary::Max,
                input,
                value: min,
            }
        } else if min <= inside.min {
            Node::WithConstant {
                op: Binary::Min,
                input,
                value: max,
            }
        } else {
            Node::Clamp { input, min, max }
        };
        self.push(node, &[input], inside.clamp(min, max))
    }

    fn interval_select(&mut self, f: &Fields) -> Result<usize, LoadError> {
        let input = self.child(f, "input")?;
        let thresholds = f.get("thresholds")?.as_array();
        let thresholds =
            thresholds.and_then(|t| t.iter().map(noise_value).collect::<Option<Vec<_>>>());
        let Some(thresholds) = thresholds.filter(|t| t.is_sorted_by(|a, b| a.total_cmp(b).is_le()))
        else {
            return f.invalid("thresholds");
        };
        let Some(list) = f.get("functions")?.as_array() else {
            return f.invalid("functions");
        };
        if list.len() < 2 || thresholds.len() != list.len() - 1 {
            return f.invalid("functions");
        }
        let functions = list
            .iter()
            .map(|json| self.function(json))
            .collect::<Result<Vec<_>, _>>()?;
        let range = functions
            .iter()
            .fold(Interval::NAI, |range, &n| range.union(self.range(n)));
        let mut children = functions.clone();
        children.push(input);
        let node = Node::IntervalSelect {
            input,
            thresholds,
            functions,
        };
        self.push(node, &children, range)
    }

    fn find_top_surface(&mut self, f: &Fields) -> Result<usize, LoadError> {
        let density = self.child(f, "density")?;
        let upper_bound = self.child(f, "upper_bound")?;
        let lower_bound = f.int("lower_bound", -4064, 4062)?;
        let cell_height = f.int("cell_height", 1, i32::MAX)?;
        let top = super::interval::java_max(lower_bound as f32, self.range(upper_bound).max);
        let range = Interval::new(lower_bound as f32, top);
        let children = [density, upper_bound];
        let node = Node::FindTopSurface {
            density,
            upper_bound,
            lower_bound,
            cell_height,
            max_probes: max_probes(self.range(upper_bound), lower_bound, cell_height),
        };
        self.push(node, &children, range)
    }

    fn upscale(&mut self, f: &Fields) -> Result<usize, LoadError> {
        let mut cell = [0; 3];
        let mut modes = ["", "", ""];
        for (i, key) in ["x", "y", "z"].into_iter().enumerate() {
            let axis = f.get(key)?;
            let size = axis.get("cell_size").and_then(Value::as_i64);
            let size = size.and_then(|v| i32::try_from(v).ok());
            let (Some(mode), Some(size)) = (
                axis.get("mode").and_then(Value::as_str),
                size.filter(|s| (1..=64).contains(s)),
            ) else {
                return f.invalid(key);
            };
            (modes[i], cell[i]) = (mode, size);
        }
        let linear = match modes {
            [
                "interpolate_linear",
                "interpolate_linear",
                "interpolate_linear",
            ] => true,
            ["nearest_neighbor", "nearest_neighbor", "nearest_neighbor"] => false,
            _ => return error(format!("upscale: unsupported interpolation, {modes:?}")),
        };
        let input = self.child(f, "input")?;
        if self.graph.entries[input].upscales {
            return error("upscale under another upscale: not supported");
        }
        let mut range = self.range(input);
        if linear {
            // The bounds of the weighted sums, axis after axis: z, x then y.
            for axis in [2, 0, 1] {
                let mut widened = Interval::NAI;
                for i in 0..cell[axis] {
                    let alpha = i as f32 / cell[axis] as f32;
                    let sum = [1.0 - alpha, alpha]
                        .into_iter()
                        .fold(Interval::exact(0.0), |sum, weight| {
                            sum.add(Interval::exact(weight).mul(range))
                        });
                    widened = widened.union(sum);
                }
                range = widened;
            }
        }
        let node = Node::Upscale {
            input,
            cell,
            linear,
        };
        self.push(node, &[input], range)
    }
}
