//! `NetherFossilStructure` and its piece: one template of bones, set on the first floor
//! under a drawn height, and now and then a dried ghast beside it.

use blazerod_data::Block;

use super::{BoundingBox, Facing, Piece, PieceKind, Placing, shipwreck::PLACER};
use crate::{
    feature::Level,
    random::{LegacyRandom, RandomSource, WorldgenRandom, position_seed},
    structure::template::{Mirror, Rotation, Settings, by_name},
};

/// The fossils, in the order they are drawn from.
const TEMPLATES: [&str; 14] = [
    "minecraft:nether_fossils/fossil_1",
    "minecraft:nether_fossils/fossil_2",
    "minecraft:nether_fossils/fossil_3",
    "minecraft:nether_fossils/fossil_4",
    "minecraft:nether_fossils/fossil_5",
    "minecraft:nether_fossils/fossil_6",
    "minecraft:nether_fossils/fossil_7",
    "minecraft:nether_fossils/fossil_8",
    "minecraft:nether_fossils/fossil_9",
    "minecraft:nether_fossils/fossil_10",
    "minecraft:nether_fossils/fossil_11",
    "minecraft:nether_fossils/fossil_12",
    "minecraft:nether_fossils/fossil_13",
    "minecraft:nether_fossils/fossil_14",
];

/// What a fossil is (`NetherFossilPiece`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fossil {
    /// The name of its template.
    pub template: &'static str,
    /// Where the corner of the unturned template is.
    pub position: [i32; 3],
    pub rotation: Rotation,
}

impl Fossil {
    /// The name among the templates a fossil can be.
    pub(crate) fn name_of(name: &str) -> Option<&'static str> {
        TEMPLATES.into_iter().find(|&known| known == name)
    }

    fn settings(&self) -> Settings<'static> {
        Settings {
            mirror: Mirror::None,
            rotation: self.rotation,
            pivot: [0; 3],
            position: self.position,
            ignored: &[Block::AIR, Block::STRUCTURE_BLOCK],
            own_random: false,
            processors: &[],
            archaeology: None,
            waterlogging: true,
        }
    }

    /// The piece of this fossil, its box that of its template.
    pub(crate) fn piece(self) -> Option<Piece> {
        let template = by_name(self.template)?;
        Some(Piece {
            bounds: self.settings().bounds(template),
            kind: PieceKind::NetherFossil(self),
            facing: Some(Facing::North),
            gen_depth: 0,
            height_position: -1,
        })
    }

    /// The fossil at `position` (`addPieces`): turned, then its template.
    pub fn start(position: [i32; 3], random: &mut WorldgenRandom) -> Option<Piece> {
        let rotation = Rotation::random(random);
        let template = TEMPLATES[random.next_int_bounded(TEMPLATES.len() as i32) as usize];
        Self {
            template,
            position,
            rotation,
        }
        .piece()
    }
}

/// `postProcess`: the whole of the fossil, whichever of its chunks is decorated, then
/// the dried ghast which half of them have beside them.
pub(super) fn place(piece: &Piece, fossil: &Fossil, placing: &mut Placing) {
    let Some(template) = by_name(fossil.template) else {
        return;
    };
    // The box of the chunk is stretched over that of the fossil.
    let within = placing.chunk_box.union(&piece.bounds);
    let region = &mut *placing.region;
    PLACER.place(
        region,
        template,
        &fossil.settings(),
        Some(within),
        placing.random,
        placing.connect,
    );
    // From the seed of the world and the middle of the box alone: every chunk asks the
    // same.
    let [x, y, z] = [0, 1, 2].map(|a| {
        let BoundingBox { min, max } = piece.bounds;
        min[a] + (max[a] - min[a] + 1) / 2
    });
    let fork = LegacyRandom::new(placing.seed).next_long();
    let mut random = LegacyRandom::new(position_seed(x, y, z) ^ fork);
    if random.next_float() >= 0.5 {
        return;
    }
    let BoundingBox { min, max } = piece.bounds;
    let at = [
        min[0] + random.next_int_bounded(max[0] - min[0] + 1),
        min[1],
        min[2] + random.next_int_bounded(max[2] - min[2] + 1),
    ];
    if region.block(at).air() && within.contains(at) {
        let facing = ["north", "east", "south", "west"][random.next_int_bounded(4) as usize];
        let ghast = Block::DRIED_GHAST.default_state();
        if let Some(turned) = ghast.with_property("facing", facing) {
            region.set_block(at, turned, 2);
        }
    }
}
