//! The `structures` of a chunk's file, as `SerializableChunkData` holds them: the starts
//! of the chunk, by structure, and for each structure the chunks whose start reaches it.
//! Only what is written is touched: the other entries of the file stay as they are.

use blazerod_nbt::{Compound, Tag};

use super::{
    BoundingBox, Facing, Piece, PieceKind, Shaft, Start, StructureType,
    piece::{HUT_SIZE, PYRAMID_SIZE},
};

/// `ChunkGenerator.createReferences` looks no further, and a reference further is dropped
/// when read.
pub const REFERENCE_RADIUS: i32 = 8;

/// No block of a world is further from its middle, horizontally.
const MAX_HORIZONTAL: i32 = 30_100_000;
/// Nor vertically.
const MAX_VERTICAL: i32 = 4096;

fn number(compound: &Compound, key: &str) -> Option<i32> {
    Some(match *compound.get(key)? {
        Tag::Byte(value) => value.into(),
        Tag::Short(value) => value.into(),
        Tag::Int(value) => value,
        // `Number.intValue`; a float is floored (`Mth.floor`).
        Tag::Long(value) => value as i32,
        Tag::Float(value) => value.floor() as i32,
        Tag::Double(value) => value.floor() as i32,
        _ => return None,
    })
}

fn flag(compound: &Compound, key: &str) -> bool {
    number(compound, key).is_some_and(|value| value != 0)
}

fn child<'a>(compound: &'a Compound, key: &str) -> Option<&'a Compound> {
    match compound.get(key)? {
        Tag::Compound(found) => Some(found),
        _ => None,
    }
}

/// Changes the compound `key` of `compound`, made if it is not there.
fn with_child(compound: &mut Compound, key: &str, change: impl FnOnce(&mut Compound)) {
    let mut held = child(compound, key).cloned().unwrap_or_default();
    change(&mut held);
    compound.insert(key, Tag::Compound(held));
}

/// `ChunkPos.pack`.
fn packed([x, z]: [i32; 2]) -> i64 {
    i64::from(x as u32) | i64::from(z) << 32
}

fn unpacked(packed: i64) -> [i32; 2] {
    [packed as i32, (packed >> 32) as i32]
}

impl PieceKind {
    fn id(&self) -> &'static str {
        match self {
            Self::SwampHut { .. } => "minecraft:tesh",
            Self::DesertPyramid { .. } => "minecraft:tedp",
            Self::BuriedTreasure => "minecraft:btp",
            Self::Mineshaft { part, .. } => match part {
                Shaft::Room { .. } => "minecraft:msroom",
                Shaft::Corridor { .. } => "minecraft:mscorridor",
                Shaft::Crossing { .. } => "minecraft:mscrossing",
                Shaft::Stairs => "minecraft:msstairs",
            },
        }
    }

    /// Width, height and depth, for a piece whose type has them.
    fn size(&self) -> Option<[i32; 3]> {
        match self {
            Self::SwampHut { .. } => Some(HUT_SIZE),
            Self::DesertPyramid { .. } => Some(PYRAMID_SIZE),
            Self::BuriedTreasure => Some([1, 1, 1]),
            Self::Mineshaft { .. } => None,
        }
    }
}

/// What a part of a mineshaft holds (`addAdditionalSaveData`).
fn shaft_tags(tag: &mut Compound, mesa: bool, part: &Shaft) {
    tag.insert("MST", Tag::Int(mesa.into()));
    let flag = |value: bool| Tag::Byte(value.into());
    match part {
        Shaft::Room { entrances } => {
            let boxes = entrances.iter();
            let boxes = boxes.map(|b| Tag::IntArray([b.min, b.max].concat()));
            tag.insert("Entrances", Tag::List(boxes.collect()));
        }
        &Shaft::Corridor {
            rails,
            spiders,
            spawner,
            sections,
        } => {
            tag.insert("hr", flag(rails));
            tag.insert("sc", flag(spiders));
            tag.insert("hps", flag(spawner));
            tag.insert("Num", Tag::Int(sections));
        }
        &Shaft::Crossing { from, two_floored } => {
            tag.insert("tf", flag(two_floored));
            tag.insert("D", Tag::Byte(from.data_2d() as i8));
        }
        Shaft::Stairs => {}
    }
}

impl Piece {
    /// `StructurePiece.createTag`.
    fn tag(&self) -> Compound {
        let mut tag = Compound::new();
        tag.insert("id", Tag::String(self.kind.id().into()));
        let BoundingBox { min, max } = self.bounds;
        tag.insert("BB", Tag::IntArray([min, max].concat()));
        let orientation = self.facing.map_or(-1, Facing::data_2d);
        tag.insert("O", Tag::Int(orientation));
        tag.insert("GD", Tag::Int(self.gen_depth));
        if let PieceKind::Mineshaft { mesa, part } = &self.kind {
            shaft_tags(&mut tag, *mesa, part);
            return tag;
        }
        // The treasure is no `ScatteredFeaturePiece`: it has nothing else.
        let size = self.kind.size();
        let Some([width, height, depth]) = size.filter(|_| self.kind != PieceKind::BuriedTreasure)
        else {
            return tag;
        };
        tag.insert("Width", Tag::Int(width));
        tag.insert("Height", Tag::Int(height));
        tag.insert("Depth", Tag::Int(depth));
        tag.insert("HPos", Tag::Int(self.height_position));
        let mut flag = |key: &str, value: bool| {
            tag.insert(key, Tag::Byte(value.into()));
        };
        match self.kind {
            PieceKind::BuriedTreasure | PieceKind::Mineshaft { .. } => {}
            PieceKind::SwampHut { witch, cat } => {
                flag("Witch", witch);
                flag("Cat", cat);
            }
            PieceKind::DesertPyramid { chests } => {
                for (i, placed) in chests.into_iter().enumerate() {
                    flag(&format!("hasPlacedChest{i}"), placed);
                }
            }
        }
        tag
    }

    /// The piece of a start in `chunk`, `None` for one which is not written here or
    /// which vanilla cannot have made: its box is not of its size and where its structure
    /// puts it in the chunk, or it faces a way or none against its type. Vanilla takes
    /// any box, and would walk all of it.
    fn from_tag(tag: &Compound, chunk: [i32; 2]) -> Option<Self> {
        let Some(Tag::String(id)) = tag.get("id") else {
            return None;
        };
        let kind = match id.to_string_lossy().to_ascii_lowercase().as_str() {
            "minecraft:tesh" | "tesh" => PieceKind::SwampHut {
                witch: flag(tag, "Witch"),
                cat: flag(tag, "Cat"),
            },
            "minecraft:tedp" | "tedp" => PieceKind::DesertPyramid {
                chests: std::array::from_fn(|i| flag(tag, &format!("hasPlacedChest{i}"))),
            },
            "minecraft:btp" | "btp" => PieceKind::BuriedTreasure,
            _ => return None,
        };
        let Some(Tag::IntArray(ints)) = tag.get("BB") else {
            return None;
        };
        let &[x0, y0, z0, x1, y1, z1] = ints.as_slice() else {
            return None;
        };
        let bounds = BoundingBox {
            min: [x0, y0, z0],
            max: [x1, y1, z1],
        };
        let orientation = number(tag, "O").unwrap_or(0);
        // `Direction.from2DDataValue`, -1 being none.
        let facing = (orientation != -1).then(|| {
            [Facing::South, Facing::West, Facing::North, Facing::East]
                [(orientation % 4).unsigned_abs() as usize]
        });
        // The treasure alone faces no way, and starts at the middle of its chunk.
        let treasure = kind == PieceKind::BuriedTreasure;
        if facing.is_none() != treasure {
            return None;
        }
        let [width, height, depth] = kind.size()?;
        let [along_x, along_z] =
            facing.map_or([width, depth], |facing| facing.across([width, depth]));
        let offset = if treasure { 9 } else { 0 };
        let corner = chunk.map(|c| c.checked_mul(16).and_then(|c| c.checked_add(offset)));
        let at_corner = corner == [Some(x0), Some(z0)];
        let fits = at_corner
            && [x0, z0]
                .iter()
                .all(|c| c.unsigned_abs() <= MAX_HORIZONTAL as u32)
            && y0.unsigned_abs() <= MAX_VERTICAL as u32
            && x1 == x0 + along_x - 1
            && y1 == y0 + height - 1
            && z1 == z0 + along_z - 1;
        fits.then(|| Self {
            kind,
            bounds,
            facing,
            gen_depth: number(tag, "GD").unwrap_or(0),
            height_position: if treasure {
                -1
            } else {
                number(tag, "HPos").unwrap_or(0)
            },
        })
    }
}

/// Writes a start under the name of its structure (`StructureStart.createTag`).
pub fn write_start(structures: &mut Compound, name: &str, start: &Start) {
    let mut tag = Compound::new();
    tag.insert("ChunkX", Tag::Int(start.chunk[0]));
    tag.insert("ChunkZ", Tag::Int(start.chunk[1]));
    tag.insert("references", Tag::Int(start.references));
    let pieces = start.pieces.iter().map(|piece| Tag::Compound(piece.tag()));
    tag.insert("Children", Tag::List(pieces.collect()));
    with_child(structures, "starts", |starts| {
        starts.insert(name, Tag::Compound(tag));
    });
}

/// The start the file of `chunk` holds for a structure, `None` if it holds none which can
/// be built: of a type not written, broken, or of another chunk. Its entry is then to be
/// left alone.
#[must_use]
pub fn read_start(
    structures: &Compound,
    name: &str,
    index: usize,
    kind: StructureType,
    chunk: [i32; 2],
) -> Option<Start> {
    let tag = child(child(structures, "starts")?, name)?;
    let stored = ["ChunkX", "ChunkZ"].map(|key| number(tag, key).unwrap_or(0));
    if stored != chunk {
        return None;
    }
    let Some(Tag::List(children)) = tag.get("Children") else {
        return None;
    };
    // The structures written are of one piece: more of them would multiply the work.
    let [Tag::Compound(piece)] = children.as_slice() else {
        return None;
    };
    let piece = Piece::from_tag(piece, chunk)?;
    let expected = match piece.kind {
        PieceKind::SwampHut { .. } => StructureType::SwampHut,
        PieceKind::DesertPyramid { .. } => StructureType::DesertPyramid,
        PieceKind::BuriedTreasure => StructureType::BuriedTreasure,
        PieceKind::Mineshaft { .. } => StructureType::Mineshaft,
    };
    (kind == expected).then(|| Start {
        structure: index,
        chunk,
        references: number(tag, "references").unwrap_or(0),
        pieces: vec![piece],
    })
}

/// Whether the file holds a start of this structure, one which cannot be read here
/// included: none is to be made over it.
#[must_use]
pub fn has_start(structures: &Compound, name: &str) -> bool {
    child(structures, "starts").is_some_and(|starts| starts.get(name).is_some())
}

/// The chunks whose start of this structure reaches `chunk`, those too far to be left
/// out.
#[must_use]
pub fn references(structures: &Compound, name: &str, chunk: [i32; 2]) -> Vec<[i32; 2]> {
    let found = child(structures, "References").and_then(|all| all.get(name));
    let Some(Tag::LongArray(found)) = found else {
        return Vec::new();
    };
    let near = |from: &[i32; 2]| {
        let distance = |a: usize| from[a].abs_diff(chunk[a]);
        distance(0).max(distance(1)) <= REFERENCE_RADIUS as u32
    };
    let mut sources = Vec::new();
    for source in found.iter().map(|&from| unpacked(from)).filter(near) {
        // At most 17 x 17 of them.
        if !sources.contains(&source) {
            sources.push(source);
        }
    }
    sources
}

/// Adds the chunk `source` to the references of a structure, once.
pub fn add_reference(structures: &mut Compound, name: &str, source: [i32; 2]) {
    with_child(structures, "References", |all| {
        let mut held = match all.get(name) {
            Some(Tag::LongArray(held)) => held.clone(),
            _ => Vec::new(),
        };
        let source = packed(source);
        if !held.contains(&source) {
            held.push(source);
        }
        all.insert(name, Tag::LongArray(held));
    });
}
