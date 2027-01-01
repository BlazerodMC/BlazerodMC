//! The structures of the type `jigsaw`: what their file asks, where one starts, and the
//! `minecraft:jigsaw` piece in the file of a chunk (`PoolElementStructurePiece`).

use blazerod_nbt::{Compound, Tag};
use serde_json::Value;

use super::{
    BoundingBox, Piece, TerrainAdjustment, alias, entities, integer, invalid, layout,
    layout::{Junction, Layout},
    piece::{Placing, shipwreck::PLACER},
    pool::{self, Element, Pools, Projection, turned_place},
    qualified,
    template::{self, Rotation},
};
use crate::{density::LoadError, random::RandomSource};

/// The most junctions of a piece read: a template has far fewer jigsaws.
const MAX_JUNCTIONS: usize = 256;
/// No block of a world is further from its middle, horizontally and vertically.
const MAX_HORIZONTAL: u32 = 30_100_000;
const MAX_VERTICAL: u32 = 4096;

/// `start_height`: the two heights of `HeightProvider` which the data of vanilla use.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StartHeight {
    At(i32),
    /// Drawn from the first to the second, both included.
    Uniform(i32, i32),
}

impl StartHeight {
    /// `HeightProvider.sample`: nothing is drawn for a height written, nor for a range
    /// which holds none.
    pub fn sample(self, random: &mut impl RandomSource) -> i32 {
        match self {
            Self::At(height) => height,
            Self::Uniform(min, max) if min > max => min,
            Self::Uniform(min, max) => random.next_int_bounded(max - min + 1) + min,
        }
    }

    /// `None` for another provider or anchor.
    fn from_json(json: &Value) -> Option<Self> {
        let absolute = |json: &Value| {
            let height = i32::try_from(json["absolute"].as_i64()?).ok()?;
            (height.unsigned_abs() <= MAX_VERTICAL).then_some(height)
        };
        match json["type"].as_str().map(qualified).as_deref() {
            None => absolute(json).map(Self::At),
            Some("minecraft:uniform") => Some(Self::Uniform(
                absolute(&json["min_inclusive"])?,
                absolute(&json["max_inclusive"])?,
            )),
            Some(_) => None,
        }
    }
}

/// What the file of a jigsaw structure asks, when all of it is written here.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Config {
    /// The name of its pool.
    pub start_pool: String,
    pub start_jigsaw: Option<String>,
    /// The `y` its start is put at, above the ground.
    pub start_height: StartHeight,
    pub depth: u32,
    pub expansion_hack: bool,
    pub on_ground: bool,
    pub horizontal: i32,
    pub vertical: i32,
    pub padding: [i32; 2],
    pub aliases: Vec<alias::Binding>,
    /// Whether water already there fills what is placed in it (`liquid_settings`).
    pub waterlogging: bool,
}

impl Config {
    /// `JigsawStructure.CODEC`: none for a structure which asks for what is not written
    /// (another height provider, another heightmap).
    pub(super) fn from_json(
        json: &Value,
        adaptation: TerrainAdjustment,
    ) -> Result<Option<Self>, LoadError> {
        let Some(start_pool) = json["start_pool"].as_str().map(qualified) else {
            return invalid("no start_pool");
        };
        let distance = &json["max_distance_from_center"];
        let (horizontal, vertical) = if distance.is_object() {
            let vertical = match distance.get("vertical") {
                Some(value) => integer(value, 1, 4064)?,
                None => 4064,
            };
            (integer(&distance["horizontal"], 1, 128)?, vertical)
        } else {
            let both = integer(distance, 1, 128)?;
            (both, both)
        };
        // `verifyRange`: the ground around is shaped 12 blocks further.
        let room = if adaptation == TerrainAdjustment::None {
            0
        } else {
            12
        };
        if horizontal + room > 128 {
            return invalid("max_distance_from_center is too large for its adaptation");
        }
        let Some(expansion_hack) = json["use_expansion_hack"].as_bool() else {
            return invalid("no use_expansion_hack");
        };
        let padding = match json.get("dimension_padding") {
            None => [0, 0],
            Some(value) if value.is_object() => {
                let side = |key: &str| match value.get(key) {
                    Some(value) => integer(value, 0, i32::MAX),
                    None => Ok(0),
                };
                [side("bottom")?, side("top")?]
            }
            Some(value) => [integer(value, 0, i32::MAX)?; 2],
        };
        let depth = integer(&json["size"], 0, 20)? as u32;
        let height = StartHeight::from_json(&json["start_height"]);
        let on_ground = match json.get("project_start_to_heightmap") {
            None => Some(false),
            Some(value) => (value == "WORLD_SURFACE_WG").then_some(true),
        };
        let waterlogging = match json.get("liquid_settings").map(Value::as_str) {
            None | Some(Some("apply_waterlogging")) => true,
            Some(Some("ignore_waterlogging")) => false,
            _ => return invalid("unknown liquid_settings"),
        };
        let aliases = alias::read(json.get("pool_aliases"))?;
        let (Some(start_height), Some(on_ground)) = (height, on_ground) else {
            return Ok(None);
        };
        Ok(Some(Self {
            start_pool,
            start_jigsaw: json["start_jigsaw_name"].as_str().map(qualified),
            start_height,
            depth,
            expansion_hack,
            on_ground,
            horizontal,
            vertical,
            padding,
            aliases,
            waterlogging,
        }))
    }

    /// The pools to read for it: that of its start and those its aliases stand for.
    pub(super) fn pools(&self) -> Vec<&str> {
        let mut pools = vec![self.start_pool.as_str()];
        alias::targets(&self.aliases, &mut pools);
        pools
    }

    /// What the layout takes of it for a start at `position` in a world of `seed`,
    /// `None` if its pool was not read.
    pub(super) fn layout(
        &self,
        pools: &Pools,
        seed: i64,
        position: [i32; 3],
    ) -> Option<layout::Config> {
        let aliases = alias::resolve(&self.aliases, seed, position);
        let start = layout::aliased(&aliases, &self.start_pool);
        Some(layout::Config {
            start_pool: pools.get(start)?.0,
            start_jigsaw: self.start_jigsaw.clone(),
            depth: self.depth,
            expansion_hack: self.expansion_hack,
            on_ground: self.on_ground,
            horizontal: self.horizontal,
            vertical: self.vertical,
            padding: self.padding,
            aliases,
        })
    }
}

/// An element of a pool as the file of a chunk names it (`pool_element`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Named {
    Template {
        location: String,
        /// The name of its processor list, none for an empty one written out in its
        /// pool.
        processors: Option<String>,
        legacy: bool,
    },
    Feature(String),
    /// Templates alone, placed in this order.
    List(Vec<Named>),
}

impl Named {
    fn template(piece: &pool::Piece) -> Self {
        Self::Template {
            location: piece.name.clone(),
            processors: piece.processors.clone(),
            legacy: piece.legacy,
        }
    }
}

/// What a `minecraft:jigsaw` piece is, besides its box.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Part {
    pub element: Named,
    pub projection: Projection,
    /// The corner of its template.
    pub position: [i32; 3],
    pub rotation: Rotation,
    pub ground_delta: i32,
    pub junctions: Vec<Junction>,
    pub waterlogging: bool,
}

/// The pieces of a start, from its layout.
pub(super) fn pieces(pools: &Pools, layout: &Layout, waterlogging: bool) -> Vec<Piece> {
    let piece = |placed: &layout::Placed| {
        let element = &pools.pool(placed.pool).elements[usize::from(placed.element)];
        let (element, projection) = match element {
            // No piece is made of an empty element.
            Element::Empty => return None,
            Element::Template(piece) => (Named::template(piece), piece.projection),
            Element::List(held) => (
                Named::List(held.iter().map(Named::template).collect()),
                held.first()?.projection,
            ),
            Element::Feature {
                feature,
                projection,
            } => (Named::Feature(feature.clone()), *projection),
        };
        Some(Piece::jigsaw(
            Part {
                element,
                projection,
                position: placed.position,
                rotation: placed.rotation,
                ground_delta: placed.ground_delta,
                junctions: placed.junctions.clone(),
                waterlogging,
            },
            placed.bounds,
        ))
    };
    layout.pieces.iter().filter_map(piece).collect()
}

/// `PoolElementStructurePiece.postProcess`: what of the piece is in the chunk.
pub(super) fn place(part: &Part, placing: &mut Placing) {
    let Some((pools, features)) = placing.pools else {
        return;
    };
    let templates = match &part.element {
        Named::Template { .. } => std::slice::from_ref(&part.element),
        Named::List(held) => held,
        // At the place of the piece, its whole box.
        Named::Feature(name) => {
            if let Some(feature) = features.named(name) {
                features.place(
                    feature,
                    placing.region,
                    placing.random,
                    part.position,
                    |region, random, kind, pos| kind.place(region, random, pos),
                );
            }
            return;
        }
    };
    for named in templates {
        place_template(part, named, pools, placing);
    }
}

/// One template of a piece: its blocks, then its entities.
fn place_template(part: &Part, named: &Named, pools: &Pools, placing: &mut Placing) {
    let Named::Template {
        location,
        processors,
        legacy,
    } = named
    else {
        return;
    };
    let processors = processors.as_deref();
    let Some(piece) = pools.element(location, processors, part.projection, *legacy) else {
        return;
    };
    let bounds = placing.chunk_box;
    let region = &*placing.region;
    let (at, turn) = (part.position, part.rotation);
    let blocks = piece.written_blocks(at, turn, region, bounds, placing.seed, placing.pivot);
    let region = &mut *placing.region;
    let water = part.waterlogging;
    PLACER.place_processed(
        region,
        piece.template,
        blocks,
        bounds,
        water,
        placing.random,
    );
    let (template, seed) = (piece.template, placing.seed);
    let factory = placing.terrain.region_random();
    entities::place(region, template, at, turn, bounds, seed, &factory);
}

const PROJECTIONS: [(Projection, &str); 2] = [
    (Projection::Rigid, "rigid"),
    (Projection::TerrainMatching, "terrain_matching"),
];

const ROTATIONS: [(Rotation, &str); 4] = [
    (Rotation::None, "NONE"),
    (Rotation::Quarter, "CLOCKWISE_90"),
    (Rotation::Half, "CLOCKWISE_180"),
    (Rotation::ThreeQuarters, "COUNTERCLOCKWISE_90"),
];

const IGNORE_WATER: &str = "ignore_waterlogging";
const LEGACY: &str = "minecraft:legacy_single_pool_element";
const SINGLE: &str = "minecraft:single_pool_element";
const FEATURE: &str = "minecraft:feature_pool_element";
const LIST: &str = "minecraft:list_pool_element";
/// The most templates of a list which is read back.
const MAX_LISTED: usize = 16;

fn projection_name(projection: Projection) -> Tag {
    let found = PROJECTIONS.iter().find(|known| known.0 == projection);
    Tag::String(found.map_or("rigid", |known| known.1).into())
}

/// An element as vanilla's codec writes it, projected as its piece is.
fn element_tag(named: &Named, projection: Projection) -> Compound {
    let mut element = Compound::new();
    let mut put = |key: &str, value: &str| {
        element.insert(key, Tag::String(value.into()));
    };
    match named {
        Named::Template {
            location,
            processors,
            legacy,
        } => {
            put("element_type", if *legacy { LEGACY } else { SINGLE });
            put("location", location);
            match processors {
                Some(name) => put("processors", name),
                None => {
                    let mut written = Compound::new();
                    written.insert("processors", Tag::List(Vec::new()));
                    element.insert("processors", Tag::Compound(written));
                }
            }
        }
        Named::Feature(feature) => {
            put("element_type", FEATURE);
            put("feature", feature);
        }
        Named::List(held) => {
            put("element_type", LIST);
            let held = held.iter().map(|one| element_tag(one, projection));
            let held = held.map(Tag::Compound).collect();
            element.insert("elements", Tag::List(held));
        }
    }
    element.insert("projection", projection_name(projection));
    element
}

/// `addAdditionalSaveData`.
pub(super) fn write(tag: &mut Compound, part: &Part) {
    for (key, value) in ["PosX", "PosY", "PosZ"].into_iter().zip(part.position) {
        tag.insert(key, Tag::Int(value));
    }
    tag.insert("ground_level_delta", Tag::Int(part.ground_delta));
    let element = element_tag(&part.element, part.projection);
    tag.insert("pool_element", Tag::Compound(element));
    let rotation = ROTATIONS.iter().find(|known| known.0 == part.rotation);
    let rotation = rotation.map_or("NONE", |known| known.1);
    tag.insert("rotation", Tag::String(rotation.into()));
    let junction = |junction: &Junction| {
        let mut held = Compound::new();
        let [x, y, z] = junction.source;
        for (key, value) in [
            ("source_x", x),
            ("source_ground_y", y),
            ("source_z", z),
            ("delta_y", junction.delta_y),
        ] {
            held.insert(key, Tag::Int(value));
        }
        held.insert("dest_proj", projection_name(junction.projection));
        Tag::Compound(held)
    };
    let junctions = part.junctions.iter().map(junction).collect();
    tag.insert("junctions", Tag::List(junctions));
    // Written when it is not the default.
    if !part.waterlogging {
        tag.insert("liquid_settings", Tag::String(IGNORE_WATER.into()));
    }
}

fn number(tag: &Compound, key: &str) -> Option<i32> {
    match *tag.get(key)? {
        Tag::Int(value) => Some(value),
        _ => None,
    }
}

fn text(tag: &Compound, key: &str) -> Option<String> {
    match tag.get(key)? {
        Tag::String(value) => Some(value.to_string_lossy().to_owned()),
        _ => None,
    }
}

/// The processor list of an element: a name, or an empty list written out.
fn processors(element: &Compound) -> Option<Option<String>> {
    match element.get("processors")? {
        Tag::String(name) => Some(Some(name.to_string_lossy().to_owned())),
        Tag::Compound(written) => {
            let list = written.get("processors");
            matches!(list, Some(Tag::List(list)) if list.is_empty()).then_some(None)
        }
        _ => None,
    }
}

fn projection(tag: &Compound, key: &str) -> Option<Projection> {
    let name = text(tag, key)?;
    let found = PROJECTIONS.iter().find(|known| known.1 == name);
    found.map(|known| known.0)
}

fn in_world([x, y, z]: [i32; 3]) -> bool {
    x.unsigned_abs() <= MAX_HORIZONTAL
        && z.unsigned_abs() <= MAX_HORIZONTAL
        && y.unsigned_abs() <= MAX_VERTICAL
}

fn junction(tag: &Tag) -> Option<Junction> {
    let Tag::Compound(tag) = tag else {
        return None;
    };
    let source = [
        number(tag, "source_x")?,
        number(tag, "source_ground_y")?,
        number(tag, "source_z")?,
    ];
    let delta_y = number(tag, "delta_y")?;
    (in_world(source) && delta_y.unsigned_abs() <= MAX_VERTICAL).then_some(Junction {
        source,
        delta_y,
        projection: projection(tag, "dest_proj")?,
    })
}

/// The element a `pool_element` of a file holds.
fn named(held: &Compound) -> Option<Named> {
    let kind = text(held, "element_type")?;
    Some(match kind.as_str() {
        LEGACY | SINGLE => Named::Template {
            location: text(held, "location")?,
            processors: processors(held)?,
            legacy: kind == LEGACY,
        },
        FEATURE => Named::Feature(text(held, "feature")?),
        LIST => {
            let Some(Tag::List(list)) = held.get("elements") else {
                return None;
            };
            if list.is_empty() || list.len() > MAX_LISTED {
                return None;
            }
            // Templates alone: a list in a list is not followed.
            let template = |tag: &Tag| match tag {
                Tag::Compound(one)
                    if matches!(text(one, "element_type")?.as_str(), LEGACY | SINGLE) =>
                {
                    named(one)
                }
                _ => None,
            };
            Named::List(list.iter().map(template).collect::<Option<_>>()?)
        }
        _ => return None,
    })
}

/// The sides of the box of an element, `None` with a template which is not known.
fn size(element: &Named) -> Option<[i32; 3]> {
    Some(match element {
        Named::Template { location, .. } => template::by_name(location)?.size.map(i32::from),
        Named::Feature(_) => [1; 3],
        Named::List(held) => {
            let mut most = [1; 3];
            for one in held {
                let one = size(one)?;
                most = std::array::from_fn(|a| most[a].max(one[a]));
            }
            most
        }
    })
}

/// The piece read, `None` for one which cannot be built here: an element of an unknown
/// kind or template, a place out of the world. Its box is that of its element, as vanilla
/// makes it again: the file's is not read.
pub(super) fn read(tag: &Compound) -> Option<Piece> {
    let Some(Tag::Compound(held)) = tag.get("pool_element") else {
        return None;
    };
    let element = named(held)?;
    let rotation = text(tag, "rotation")?;
    let rotation = ROTATIONS.iter().find(|known| known.1 == rotation)?.0;
    let position = [
        number(tag, "PosX")?,
        number(tag, "PosY")?,
        number(tag, "PosZ")?,
    ];
    // From the bottom of the box to its ground: no more than a world is high.
    let ground_delta = number(tag, "ground_level_delta")?;
    if !in_world(position) || ground_delta.unsigned_abs() > MAX_VERTICAL {
        return None;
    }
    let size = size(&element)?;
    let last = turned_place(size.map(|size| size - 1), rotation);
    let bounds = BoundingBox {
        min: std::array::from_fn(|a| position[a] + last[a].min(0)),
        max: std::array::from_fn(|a| position[a] + last[a].max(0)),
    };
    let junctions = match tag.get("junctions") {
        None => Vec::new(),
        Some(Tag::List(list)) if list.len() <= MAX_JUNCTIONS => {
            list.iter().map(junction).collect::<Option<_>>()?
        }
        Some(_) => return None,
    };
    let waterlogging = match text(tag, "liquid_settings").as_deref() {
        None | Some("apply_waterlogging") => true,
        Some(IGNORE_WATER) => false,
        Some(_) => return None,
    };
    let part = Part {
        element,
        projection: projection(held, "projection")?,
        position,
        rotation,
        ground_delta,
        junctions,
        waterlogging,
    };
    Some(Piece::jigsaw(part, bounds))
}

/// The pieces of a start, no more of them than a layout can have.
pub(super) fn read_pieces(children: &[Tag]) -> Option<Vec<Piece>> {
    if children.is_empty() || children.len() > layout::MAX_PIECES {
        return None;
    }
    let piece = |child: &Tag| {
        let Tag::Compound(child) = child else {
            return None;
        };
        read(child)
    };
    children.iter().map(piece).collect()
}

#[cfg(test)]
mod tests;
