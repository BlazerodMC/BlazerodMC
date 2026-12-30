//! `IglooPieces`: the dome, and half of the time a shaft of ladders down to a basement,
//! all set on the ground under the door. The villager and the zombie villager of the
//! basement are not made yet.

use blazerod_data::Block;

use super::{BoundingBox, Facing, Piece, PieceKind, Placing, shipwreck::PLACER};
use crate::{
    feature::{Heightmap, Level},
    random::{RandomSource, WorldgenRandom},
    region::Loot,
    structure::template::{Mirror, Rotation, Settings, by_name},
};

/// The height pieces are laid out at, before the ground is known.
const HEIGHT: i32 = 90;

/// One of the three templates: what it turns around, and where its corner is from that of
/// the start, a level of the shaft aside.
#[derive(Debug, PartialEq, Eq)]
pub struct Part {
    pub template: &'static str,
    pivot: [i32; 3],
    offset: [i32; 3],
}

pub(crate) const DOME: Part = Part {
    template: "minecraft:igloo/top",
    pivot: [3, 5, 5],
    offset: [0, 0, 0],
};
pub(crate) const SHAFT: Part = Part {
    template: "minecraft:igloo/middle",
    pivot: [1, 3, 1],
    offset: [2, -3, 4],
};
pub(crate) const BASEMENT: Part = Part {
    template: "minecraft:igloo/bottom",
    pivot: [3, 6, 7],
    offset: [0, -3, -2],
};

/// The most pieces a start can have: the basement, ten lengths of shaft and the dome.
pub(crate) const MOST: usize = 12;

/// What one piece of an igloo is (`IglooPiece`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Igloo {
    pub part: &'static Part,
    /// Where the corner of the unturned template is laid out, before the ground moves it.
    pub position: [i32; 3],
    pub rotation: Rotation,
}

impl Igloo {
    /// The part whose template has this name.
    pub(crate) fn part_of(name: &str) -> Option<&'static Part> {
        [&DOME, &SHAFT, &BASEMENT]
            .into_iter()
            .find(|part| part.template == name)
    }

    /// The piece of `part`, `depth` blocks down, of the start at the corner `[x, z]`.
    fn at(part: &'static Part, [x, z]: [i32; 2], rotation: Rotation, depth: i32) -> Self {
        let [dx, dy, dz] = part.offset;
        Self {
            part,
            position: [x.wrapping_add(dx), HEIGHT + dy - depth, z.wrapping_add(dz)],
            rotation,
        }
    }

    /// Whether it is where the start at the corner `corner` can have put it.
    pub(crate) fn fits(&self, corner: [i32; 2]) -> bool {
        let [x, y, z] = self.position;
        let expected = Self::at(self.part, corner, self.rotation, 0).position;
        let deepest = expected[1] - 33;
        [x, z] == [expected[0], expected[2]] && (deepest..=expected[1]).contains(&y)
    }

    fn settings(&self, position: [i32; 3]) -> Settings<'static> {
        Settings {
            mirror: Mirror::None,
            rotation: self.rotation,
            pivot: self.part.pivot,
            position,
            ignored: &[Block::STRUCTURE_BLOCK],
            processors: &[],
            archaeology: None,
            waterlogging: false,
            own_random: false,
        }
    }

    /// The piece of this part, its box that of its template.
    pub(crate) fn piece(self) -> Option<Piece> {
        let template = by_name(self.part.template)?;
        Some(Piece {
            bounds: self.settings(self.position).bounds(template),
            kind: PieceKind::Igloo(self),
            facing: Some(Facing::North),
            gen_depth: 0,
            height_position: -1,
        })
    }

    /// The pieces of the igloo which starts in `chunk` (`generatePieces`), in the order
    /// they are written: from the bottom up.
    pub fn start(chunk: [i32; 2], random: &mut WorldgenRandom) -> Vec<Piece> {
        let rotation = Rotation::random(random);
        let corner = chunk.map(|c| c.wrapping_mul(16));
        let mut parts = Vec::new();
        if random.next_double() < 0.5 {
            let levels = random.next_int_bounded(8) + 4;
            parts.push(Self::at(&BASEMENT, corner, rotation, levels * 3));
            let shaft = (0..levels - 1).map(|i| Self::at(&SHAFT, corner, rotation, i * 3));
            parts.extend(shaft);
        }
        parts.push(Self::at(&DOME, corner, rotation, 0));
        parts.into_iter().filter_map(Self::piece).collect()
    }
}

/// `postProcess`: the whole moved so that the ground under the door is where the dome
/// stands, what of the template is in the chunk, its chest, and under the dome the block
/// which closes the floor where there is no shaft.
pub(super) fn place(piece: &mut Piece, igloo: Igloo, placing: &mut Placing) {
    let Some(template) = by_name(igloo.part.template) else {
        return;
    };
    let region = &mut *placing.region;
    let [dx, _, dz] = igloo.part.offset;
    let laid_out = igloo.settings(igloo.position);
    let [x, _, z] = laid_out.world_pos([3 - dx, 0, -dz]);
    let ground = region.height(Heightmap::WorldSurfaceWg, x, z);
    let [x, y, z] = igloo.position;
    let settings = igloo.settings([x, y + ground - HEIGHT - 1, z]);
    piece.bounds = settings.bounds(template);
    PLACER.place(
        region,
        template,
        &settings,
        Some(placing.chunk_box),
        placing.random,
        placing.connect,
    );
    chests(
        region,
        placing.chunk_box,
        &settings,
        template,
        placing.random,
    );
    if igloo.part == &DOME {
        let [x, y, z] = settings.world_pos([3, 0, 5]);
        let below = region.block([x, y - 1, z]);
        if !below.air() && below.block() != Block::LADDER {
            region.set_block([x, y, z], Block::SNOW_BLOCK.default_state(), 3);
        }
    }
}

/// `handleDataMarker`: the marker goes, and the chest under it gets its loot.
fn chests(
    region: &mut crate::region::Region,
    chunk_box: BoundingBox,
    settings: &Settings,
    template: &blazerod_data::Template,
    random: &mut WorldgenRandom,
) {
    for ([x, y, z], metadata) in settings.markers(template, chunk_box) {
        if metadata != "chest" {
            continue;
        }
        region.set_block([x, y, z], Block::AIR.default_state(), 3);
        let below = [x, y - 1, z];
        if region.block(below).block() == Block::CHEST {
            let seed = random.next_long();
            let table = "minecraft:chests/igloo_chest";
            region.set_loot(below, Loot { table, seed });
        }
    }
}
