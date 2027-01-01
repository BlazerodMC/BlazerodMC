//! The `structures` of a chunk's file, as `SerializableChunkData` holds them: the starts
//! of the chunk, by structure, and for each structure the chunks whose start reaches it.
//! Only what is written is touched: the other entries of the file stay as they are.

mod fortress;
mod stronghold;

use blazerod_nbt::{Compound, Tag};

use super::{
    BoundingBox, Facing, Piece, PieceKind, Portal, Shaft, Site, Start, StructureType, jigsaw,
    piece::{
        HUT_SIZE, PYRAMID_SIZE, TEMPLE_SIZE, igloo, igloo::Igloo, jungle_temple,
        nether_fossil::Fossil, ocean_ruin, ocean_ruin::Ruin, shipwreck::Wreck,
    },
    template::Rotation,
};

/// `ChunkGenerator.createReferences` looks no further, and a reference further is dropped
/// when read.
pub const REFERENCE_RADIUS: i32 = 8;

/// No block of a world is further from its middle, horizontally.
const MAX_HORIZONTAL: i32 = 30_100_000;
/// Nor vertically.
const MAX_VERTICAL: i32 = 4096;
/// More pieces than a mineshaft can have: its branches fill a square of 190 blocks.
const MAX_PIECES: usize = 2048;
/// No part of a mineshaft is further from its room, horizontally.
const MINESHAFT_REACH: i32 = 128;
/// A room has at most three doorways on each side.
const MAX_ENTRANCES: usize = 16;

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
            Self::JungleTemple(_) => "minecraft:tejp",
            Self::BuriedTreasure => "minecraft:btp",
            Self::NetherFossil(_) => "minecraft:nefos",
            Self::Shipwreck(_) => "minecraft:shipwreck",
            Self::OceanRuin(_) => "minecraft:orp",
            Self::Igloo(_) => "minecraft:iglu",
            Self::Jigsaw(_) => "minecraft:jigsaw",
            Self::RuinedPortal(_) => "minecraft:rupo",
            &Self::Stronghold(room) => stronghold::id(room),
            &Self::Fortress(part) => fortress::id(part),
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
            Self::JungleTemple(_) => Some(TEMPLE_SIZE),
            Self::BuriedTreasure => Some([1, 1, 1]),
            Self::Mineshaft { .. }
            | Self::NetherFossil(_)
            | Self::Shipwreck(_)
            | Self::OceanRuin(_)
            | Self::Igloo(_)
            | Self::Jigsaw(_)
            | Self::Stronghold(_)
            | Self::Fortress(_)
            | Self::RuinedPortal(_) => None,
        }
    }
}

/// `Rotation.LEGACY_CODEC`.
const ROTATIONS: [(Rotation, &str); 4] = [
    (Rotation::None, "NONE"),
    (Rotation::Quarter, "CLOCKWISE_90"),
    (Rotation::Half, "CLOCKWISE_180"),
    (Rotation::ThreeQuarters, "COUNTERCLOCKWISE_90"),
];

/// What a piece of an ocean ruin holds (`addAdditionalSaveData`).
fn ruin_tags(tag: &mut Compound, ruin: &Ruin) {
    for (key, value) in ["TPX", "TPY", "TPZ"].into_iter().zip(ruin.position) {
        tag.insert(key, Tag::Int(value));
    }
    tag.insert("Template", Tag::String(ruin.template.into()));
    tag.insert("Rot", Tag::String(rotation_name(ruin.rotation).into()));
    tag.insert("Integrity", Tag::Float(ruin.integrity));
    let biome = if ruin.warm { "WARM" } else { "COLD" };
    tag.insert("BiomeType", Tag::String(biome.into()));
    tag.insert("IsLarge", Tag::Byte(ruin.large.into()));
}

/// How far from the corner of its start chunk the corner of a ruin of a cluster can be.
const RUIN_SPREAD: u32 = 48;

/// A piece of the ruin of a start in `chunk`, `None` for one which vanilla cannot have
/// made: an unknown template, turn or sea, an integrity which is none, or too far from
/// its chunk.
fn ruin_piece(tag: &Compound, chunk: [i32; 2]) -> Option<Piece> {
    let template = Ruin::name_of(&string(tag, "Template")?)?;
    let rotation = string(tag, "Rot")?;
    let rotation = ROTATIONS.iter().find(|known| known.1 == rotation)?.0;
    let warm = match string(tag, "BiomeType")?.as_str() {
        "WARM" => true,
        "COLD" => false,
        _ => return None,
    };
    let &Tag::Float(integrity) = tag.get("Integrity")? else {
        return None;
    };
    let position = [
        number(tag, "TPX")?,
        number(tag, "TPY")?,
        number(tag, "TPZ")?,
    ];
    let [x, y, z] = position;
    let [from_x, from_z] = chunk.map(|c| c.checked_mul(16));
    let near = |at: i32, from: Option<i32>| {
        at.unsigned_abs() <= MAX_HORIZONTAL as u32
            && from.is_some_and(|from| at.abs_diff(from) <= RUIN_SPREAD)
    };
    let fits = near(x, from_x)
        && near(z, from_z)
        && y.unsigned_abs() <= MAX_VERTICAL as u32
        && (0.0..=1.0).contains(&integrity);
    let ruin = Ruin {
        template,
        position,
        rotation,
        integrity,
        warm,
        large: flag(tag, "IsLarge"),
    };
    fits.then(|| ruin.piece()).flatten()
}

/// What a portal holds (`addAdditionalSaveData`).
fn portal_tags(tag: &mut Compound, portal: &Portal) {
    for (key, value) in ["TPX", "TPY", "TPZ"].into_iter().zip(portal.position) {
        tag.insert(key, Tag::Int(value));
    }
    tag.insert("Template", Tag::String(portal.template.into()));
    tag.insert(
        "Rotation",
        Tag::String(rotation_name(portal.rotation).into()),
    );
    let mirror = if portal.mirrored {
        "FRONT_BACK"
    } else {
        "NONE"
    };
    tag.insert("Mirror", Tag::String(mirror.into()));
    let site = Site::ALL.iter().find(|known| known.0 == portal.site);
    let site = site.map_or("on_land_surface", |known| known.1);
    tag.insert("VerticalPlacement", Tag::String(site.into()));
    let mut held = Compound::new();
    held.insert("mossiness", Tag::Float(portal.mossiness));
    for (key, value) in [
        ("cold", portal.cold),
        ("air_pocket", portal.air_pocket),
        ("overgrown", portal.overgrown),
        ("vines", portal.vines),
        ("replace_with_blackstone", portal.blackstone),
    ] {
        held.insert(key, Tag::Byte(value.into()));
    }
    tag.insert("Properties", Tag::Compound(held));
}

/// The portal of a start in `chunk`, `None` for one which vanilla cannot have made: an
/// unknown template, turn, mirror or site, a mossiness which is none, or elsewhere than
/// at the corner of its chunk.
fn portal_piece(tag: &Compound, chunk: [i32; 2]) -> Option<Piece> {
    let template = Portal::name_of(&string(tag, "Template")?)?;
    let rotation = string(tag, "Rotation")?;
    let rotation = ROTATIONS.iter().find(|known| known.1 == rotation)?.0;
    let mirrored = match string(tag, "Mirror")?.as_str() {
        "FRONT_BACK" => true,
        "NONE" => false,
        _ => return None,
    };
    let site = string(tag, "VerticalPlacement")?;
    let site = Site::ALL.iter().find(|known| known.1 == site)?.0;
    let held = child(tag, "Properties")?;
    let &Tag::Float(mossiness) = held.get("mossiness")? else {
        return None;
    };
    let position = [
        number(tag, "TPX")?,
        number(tag, "TPY")?,
        number(tag, "TPZ")?,
    ];
    let [x, y, z] = position;
    let corner = chunk.map(|c| c.checked_mul(16));
    let fits = corner == [Some(x), Some(z)]
        && [x, z]
            .iter()
            .all(|c| c.unsigned_abs() <= MAX_HORIZONTAL as u32)
        && y.unsigned_abs() <= MAX_VERTICAL as u32
        && (0.0..=1.0).contains(&mossiness);
    let portal = Portal {
        template,
        position,
        rotation,
        mirrored,
        site,
        cold: flag(held, "cold"),
        mossiness,
        air_pocket: flag(held, "air_pocket"),
        overgrown: flag(held, "overgrown"),
        vines: flag(held, "vines"),
        blackstone: flag(held, "replace_with_blackstone"),
    };
    fits.then(|| portal.piece()).flatten()
}

fn string(tag: &Compound, key: &str) -> Option<String> {
    match tag.get(key) {
        Some(Tag::String(text)) => Some(text.to_string_lossy()),
        _ => None,
    }
}

fn rotation_name(rotation: Rotation) -> &'static str {
    let known = ROTATIONS.iter().find(|known| known.0 == rotation);
    known.map_or("NONE", |known| known.1)
}

/// What a wreck holds (`addAdditionalSaveData`).
fn wreck_tags(tag: &mut Compound, wreck: &Wreck) {
    for (key, value) in ["TPX", "TPY", "TPZ"].into_iter().zip(wreck.position) {
        tag.insert(key, Tag::Int(value));
    }
    tag.insert("Template", Tag::String(wreck.template.into()));
    tag.insert("Rot", Tag::String(rotation_name(wreck.rotation).into()));
    tag.insert("isBeached", Tag::Byte(wreck.beached.into()));
    tag.insert("height_adjusted", Tag::Byte(wreck.settled.into()));
}

/// The wreck of a start in `chunk`, `None` for one which vanilla cannot have made: an
/// unknown template or turn, or elsewhere than at the corner of its chunk. Its box is
/// made again from these, as vanilla does.
fn wreck_piece(tag: &Compound, chunk: [i32; 2]) -> Option<Piece> {
    let template = Wreck::name_of(&string(tag, "Template")?)?;
    let rotation = string(tag, "Rot")?;
    let rotation = ROTATIONS.iter().find(|known| known.1 == rotation)?.0;
    let position = [
        number(tag, "TPX")?,
        number(tag, "TPY")?,
        number(tag, "TPZ")?,
    ];
    let [x, y, z] = position;
    let corner = chunk.map(|c| c.checked_mul(16));
    let fits = corner == [Some(x), Some(z)]
        && [x, z]
            .iter()
            .all(|c| c.unsigned_abs() <= MAX_HORIZONTAL as u32)
        && y.unsigned_abs() <= MAX_VERTICAL as u32;
    let wreck = Wreck {
        template,
        position,
        rotation,
        beached: flag(tag, "isBeached"),
        settled: flag(tag, "height_adjusted"),
    };
    // Not laid out from numbers which do not fit: they would overflow.
    fits.then(|| wreck.piece()).flatten()
}

/// `TemplateStructurePiece.addAdditionalSaveData` and the rotation of a fossil.
fn fossil_tags(tag: &mut Compound, fossil: &Fossil) {
    for (key, value) in ["TPX", "TPY", "TPZ"].into_iter().zip(fossil.position) {
        tag.insert(key, Tag::Int(value));
    }
    tag.insert("Template", Tag::String(fossil.template.into()));
    tag.insert("Rot", Tag::String(rotation_name(fossil.rotation).into()));
}

/// The piece of a fossil which starts in `chunk`, `None` for one which vanilla cannot
/// have made: an unknown template or turn, or a corner out of its chunk.
fn fossil_piece(tag: &Compound, chunk: [i32; 2]) -> Option<Piece> {
    let template = Fossil::name_of(&string(tag, "Template")?)?;
    let rotation = string(tag, "Rot")?;
    let rotation = ROTATIONS.iter().find(|known| known.1 == rotation)?.0;
    let position = [
        number(tag, "TPX")?,
        number(tag, "TPY")?,
        number(tag, "TPZ")?,
    ];
    let [x, y, z] = position;
    let fits = [x >> 4, z >> 4] == chunk
        && [x, z]
            .iter()
            .all(|c| c.unsigned_abs() <= MAX_HORIZONTAL as u32)
        && y.unsigned_abs() <= MAX_VERTICAL as u32;
    let fossil = Fossil {
        template,
        position,
        rotation,
    };
    fits.then(|| fossil.piece()).flatten()
}

/// What a piece of an igloo holds (`addAdditionalSaveData`).
fn igloo_tags(tag: &mut Compound, igloo: &Igloo) {
    for (key, value) in ["TPX", "TPY", "TPZ"].into_iter().zip(igloo.position) {
        tag.insert(key, Tag::Int(value));
    }
    tag.insert("Template", Tag::String(igloo.part.template.into()));
    tag.insert("Rot", Tag::String(rotation_name(igloo.rotation).into()));
}

/// A piece of the igloo of a start in `chunk`, `None` for one which vanilla cannot have
/// made: an unknown template or turn, or elsewhere than where that template is put.
fn igloo_piece(tag: &Compound, chunk: [i32; 2]) -> Option<Piece> {
    let part = Igloo::part_of(&string(tag, "Template")?)?;
    let rotation = string(tag, "Rot")?;
    let rotation = ROTATIONS.iter().find(|known| known.1 == rotation)?.0;
    let position = [
        number(tag, "TPX")?,
        number(tag, "TPY")?,
        number(tag, "TPZ")?,
    ];
    let [x, z] = chunk;
    let corner = [x.checked_mul(16)?, z.checked_mul(16)?];
    let igloo = Igloo {
        part,
        position,
        rotation,
    };
    let fits = corner
        .iter()
        .all(|c| c.unsigned_abs() <= MAX_HORIZONTAL as u32)
        && igloo.fits(corner);
    fits.then(|| igloo.piece()).flatten()
}

/// The pieces of an igloo, no more of them than a start can have.
fn igloo_pieces(children: &[Tag], chunk: [i32; 2]) -> Option<Vec<Piece>> {
    if children.is_empty() || children.len() > igloo::MOST {
        return None;
    }
    let piece = |child: &Tag| {
        let Tag::Compound(child) = child else {
            return None;
        };
        let piece = Piece::from_tag(child, chunk)?;
        matches!(piece.kind, PieceKind::Igloo(_)).then_some(piece)
    };
    children.iter().map(piece).collect()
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
        if let PieceKind::Jigsaw(part) = &self.kind {
            jigsaw::write(&mut tag, part);
            return tag;
        }
        if let PieceKind::Mineshaft { mesa, part } = &self.kind {
            shaft_tags(&mut tag, *mesa, part);
            return tag;
        }
        if let PieceKind::OceanRuin(ruin) = &self.kind {
            ruin_tags(&mut tag, ruin);
            return tag;
        }
        if let PieceKind::Igloo(igloo) = &self.kind {
            igloo_tags(&mut tag, igloo);
            return tag;
        }
        if let PieceKind::NetherFossil(fossil) = &self.kind {
            fossil_tags(&mut tag, fossil);
            return tag;
        }
        if let PieceKind::Shipwreck(wreck) = &self.kind {
            wreck_tags(&mut tag, wreck);
            return tag;
        }
        if let PieceKind::RuinedPortal(portal) = &self.kind {
            portal_tags(&mut tag, portal);
            return tag;
        }
        if let &PieceKind::Stronghold(room) = &self.kind {
            stronghold::write(&mut tag, room);
            return tag;
        }
        if let &PieceKind::Fortress(part) = &self.kind {
            fortress::write(&mut tag, part);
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
            PieceKind::BuriedTreasure
            | PieceKind::Mineshaft { .. }
            | PieceKind::NetherFossil(_)
            | PieceKind::Shipwreck(_)
            | PieceKind::OceanRuin(_)
            | PieceKind::Igloo(_)
            | PieceKind::Jigsaw(_)
            | PieceKind::Stronghold(_)
            | PieceKind::Fortress(_)
            | PieceKind::RuinedPortal(_) => {}
            PieceKind::SwampHut { witch, cat } => {
                flag("Witch", witch);
                flag("Cat", cat);
            }
            PieceKind::JungleTemple(made) => {
                flag("placedMainChest", made.main_chest);
                flag("placedHiddenChest", made.hidden_chest);
                flag("placedTrap1", made.trap1);
                flag("placedTrap2", made.trap2);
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
            "minecraft:tejp" | "tejp" => PieceKind::JungleTemple(jungle_temple::Made {
                main_chest: flag(tag, "placedMainChest"),
                hidden_chest: flag(tag, "placedHiddenChest"),
                trap1: flag(tag, "placedTrap1"),
                trap2: flag(tag, "placedTrap2"),
            }),
            "minecraft:btp" | "btp" => PieceKind::BuriedTreasure,
            "minecraft:nefos" | "nefos" => return fossil_piece(tag, chunk),
            "minecraft:shipwreck" | "shipwreck" => return wreck_piece(tag, chunk),
            "minecraft:orp" | "orp" => return ruin_piece(tag, chunk),
            "minecraft:iglu" | "iglu" => return igloo_piece(tag, chunk),
            "minecraft:rupo" | "rupo" => return portal_piece(tag, chunk),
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

/// Six numbers within a world, the lower corner first (`BoundingBox.CODEC`).
fn bounds(tag: Option<&Tag>) -> Option<BoundingBox> {
    let Some(Tag::IntArray(ints)) = tag else {
        return None;
    };
    let &[x0, y0, z0, x1, y1, z1] = ints.as_slice() else {
        return None;
    };
    let across = [x0, z0, x1, z1].into_iter();
    let fits = across
        .map(i32::unsigned_abs)
        .all(|c| c <= MAX_HORIZONTAL as u32)
        && [y0, y1]
            .iter()
            .all(|c| c.unsigned_abs() <= MAX_VERTICAL as u32)
        && x0 <= x1
        && y0 <= y1
        && z0 <= z1;
    fits.then_some(BoundingBox {
        min: [x0, y0, z0],
        max: [x1, y1, z1],
    })
}

/// `Direction.from2DDataValue`.
fn facing_of(data_2d: i32) -> Facing {
    [Facing::South, Facing::West, Facing::North, Facing::East]
        [(data_2d % 4).unsigned_abs() as usize]
}

/// A piece of a mineshaft, `None` for one which vanilla cannot have made: what it
/// writes is bounded by its size.
fn shaft_piece(tag: &Compound) -> Option<Piece> {
    let Some(Tag::String(id)) = tag.get("id") else {
        return None;
    };
    let id = id.to_string_lossy().to_ascii_lowercase();
    let held = bounds(tag.get("BB"))?;
    let size: [i32; 3] = std::array::from_fn(|a| held.max[a] - held.min[a] + 1);
    let orientation = number(tag, "O").unwrap_or(0);
    let facing = (orientation != -1).then(|| facing_of(orientation));
    let oriented = |width, length| facing.map(|facing| facing.across([width, length]));
    let part = match id.trim_start_matches("minecraft:") {
        "msroom" => {
            let fits = facing.is_none()
                && [size[0], size[2]].iter().all(|s| (8..=13).contains(s))
                && (5..=10).contains(&size[1]);
            let entrances = match tag.get("Entrances") {
                Some(Tag::List(boxes)) if boxes.len() <= MAX_ENTRANCES => boxes
                    .iter()
                    .map(|entry| bounds(Some(entry)))
                    .collect::<Option<Vec<_>>>()?,
                Some(_) => return None,
                None => Vec::new(),
            };
            let near = |door: &BoundingBox| {
                (0..3).all(|a| door.min[a] >= held.min[a] - 8 && door.max[a] <= held.max[a] + 8)
            };
            (fits && entrances.iter().all(near)).then_some(Shaft::Room { entrances })?
        }
        "mscorridor" => {
            let sections = number(tag, "Num")?;
            let length = (1..=4).contains(&sections).then(|| sections * 5)?;
            let [x, z] = oriented(3, length)?;
            (size == [x, 3, z]).then_some(Shaft::Corridor {
                rails: flag(tag, "hr"),
                spiders: flag(tag, "sc"),
                spawner: flag(tag, "hps"),
                sections,
            })?
        }
        "mscrossing" => {
            let two_floored = flag(tag, "tf");
            let height = if two_floored { 7 } else { 3 };
            let from = facing_of(number(tag, "D").unwrap_or(0));
            (facing.is_none() && size == [5, height, 5])
                .then_some(Shaft::Crossing { from, two_floored })?
        }
        "msstairs" => {
            let [x, z] = oriented(3, 9)?;
            (size == [x, 8, z]).then_some(Shaft::Stairs)?
        }
        _ => return None,
    };
    Some(Piece {
        kind: PieceKind::Mineshaft {
            mesa: number(tag, "MST") == Some(1),
            part,
        },
        bounds: held,
        facing,
        gen_depth: number(tag, "GD").unwrap_or(0),
        height_position: -1,
    })
}

/// The pieces of the mineshaft of `chunk`: its room first, where vanilla puts it, and
/// the others around it.
fn shaft_pieces(children: &[Tag], chunk: [i32; 2]) -> Option<Vec<Piece>> {
    if children.len() > MAX_PIECES {
        return None;
    }
    let pieces = children
        .iter()
        .map(|child| match child {
            Tag::Compound(tag) => shaft_piece(tag),
            _ => None,
        })
        .collect::<Option<Vec<_>>>()?;
    let room = pieces.first()?;
    let corner = chunk.map(|c| c.checked_mul(16).and_then(|c| c.checked_add(2)));
    let start = room.bounds.min;
    let is_room = matches!(
        room.kind,
        PieceKind::Mineshaft {
            part: Shaft::Room { .. },
            ..
        }
    );
    let near = |piece: &Piece| {
        [0, 2].iter().all(|&a| {
            piece.bounds.min[a] >= start[a] - MINESHAFT_REACH
                && piece.bounds.max[a] <= start[a] + MINESHAFT_REACH
        })
    };
    let fits = is_room && corner == [Some(start[0]), Some(start[2])] && pieces.iter().all(near);
    fits.then_some(pieces)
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
    let pieces = if kind == StructureType::Mineshaft {
        shaft_pieces(children, chunk)?
    } else if kind == StructureType::OceanRuin {
        ruin_pieces(children, chunk)?
    } else if kind == StructureType::Igloo {
        igloo_pieces(children, chunk)?
    } else if kind == StructureType::Jigsaw {
        jigsaw::read_pieces(children)?
    } else if kind == StructureType::Stronghold {
        stronghold::pieces(children, chunk)?
    } else if kind == StructureType::Fortress {
        fortress::pieces(children, chunk)?
    } else {
        // The other structures written are of one piece: more of them would multiply
        // the work.
        let [Tag::Compound(piece)] = children.as_slice() else {
            return None;
        };
        let piece = Piece::from_tag(piece, chunk)?;
        let expected = match piece.kind {
            PieceKind::SwampHut { .. } => StructureType::SwampHut,
            PieceKind::DesertPyramid { .. } => StructureType::DesertPyramid,
            PieceKind::JungleTemple(_) => StructureType::JungleTemple,
            PieceKind::BuriedTreasure => StructureType::BuriedTreasure,
            PieceKind::NetherFossil(_) => StructureType::NetherFossil,
            PieceKind::Shipwreck(_) => StructureType::Shipwreck,
            PieceKind::OceanRuin(_) => StructureType::OceanRuin,
            PieceKind::Igloo(_) => StructureType::Igloo,
            PieceKind::RuinedPortal(_) => StructureType::RuinedPortal,
            PieceKind::Mineshaft { .. } => StructureType::Mineshaft,
            PieceKind::Jigsaw(_) => StructureType::Jigsaw,
            PieceKind::Stronghold(_) => StructureType::Stronghold,
            PieceKind::Fortress(_) => StructureType::Fortress,
        };
        (kind == expected).then(|| vec![piece])?
    };
    Some(Start {
        structure: index,
        chunk,
        references: number(tag, "references").unwrap_or(0),
        pieces,
    })
}

/// The pieces of an ocean ruin, no more of them than a start can have.
fn ruin_pieces(children: &[Tag], chunk: [i32; 2]) -> Option<Vec<Piece>> {
    if children.is_empty() || children.len() > ocean_ruin::MOST {
        return None;
    }
    let piece = |child: &Tag| {
        let Tag::Compound(child) = child else {
            return None;
        };
        let piece = Piece::from_tag(child, chunk)?;
        matches!(piece.kind, PieceKind::OceanRuin(_)).then_some(piece)
    };
    children.iter().map(piece).collect()
}

/// Whether the file holds a start of this structure, one which cannot be read here
/// included: none is to be made over it.
#[must_use]
pub fn has_start(structures: &Compound, name: &str) -> bool {
    child(structures, "starts").is_some_and(|starts| starts.get(name).is_some())
}

/// Whether `at` is in the start of this structure which the file holds: in one of its
/// pieces, or else in the box around them all, grown by `margin`.
#[must_use]
pub fn start_covers(
    structures: &Compound,
    name: &str,
    at: [i32; 3],
    by_piece: bool,
    margin: i32,
) -> bool {
    let start = child(structures, "starts").and_then(|starts| child(starts, name));
    let Some(Tag::List(children)) = start.and_then(|start| start.get("Children")) else {
        return false;
    };
    let mut pieces = children.iter().filter_map(|piece| match piece {
        Tag::Compound(piece) => bounds(piece.get("BB")),
        _ => None,
    });
    let inside = |found: &BoundingBox, margin: i32| {
        (0..3).all(|a| {
            (found.min[a].saturating_sub(margin)..=found.max[a].saturating_add(margin))
                .contains(&at[a])
        })
    };
    if by_piece {
        return pieces.any(|piece| inside(&piece, 0));
    }
    let Some(mut all) = pieces.next() else {
        return false;
    };
    for piece in pieces {
        for a in 0..3 {
            all.min[a] = all.min[a].min(piece.min[a]);
            all.max[a] = all.max[a].max(piece.max[a]);
        }
    }
    inside(&all, margin)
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
