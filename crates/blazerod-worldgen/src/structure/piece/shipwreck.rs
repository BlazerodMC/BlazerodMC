//! `ShipwreckPieces`: one template, set on the floor of the sea or half sunk in a beach,
//! its chests given their loot by the data markers above them.

use std::sync::LazyLock;

use blazerod_data::Block;

use super::{BoundingBox, Facing, Piece, PieceKind, Placing};
use crate::{
    feature::{Heightmap, Level},
    random::{RandomSource, WorldgenRandom},
    region::Loot,
    structure::template::{Mirror, Placer, Rotation, Settings, by_name},
};

/// What a template turns around.
const PIVOT: [i32; 3] = [4, 0, 15];

/// The shapes a template can have are those of blocks of vanilla: its tags cannot lack.
static PLACER: LazyLock<Placer> = LazyLock::new(|| Placer::load().expect("vanilla block tags"));

/// The templates of a wreck on a beach and of one under the sea, in the order they are
/// drawn from.
const BEACHED: [&str; 11] = [
    "minecraft:shipwreck/with_mast",
    "minecraft:shipwreck/sideways_full",
    "minecraft:shipwreck/sideways_fronthalf",
    "minecraft:shipwreck/sideways_backhalf",
    "minecraft:shipwreck/rightsideup_full",
    "minecraft:shipwreck/rightsideup_fronthalf",
    "minecraft:shipwreck/rightsideup_backhalf",
    "minecraft:shipwreck/with_mast_degraded",
    "minecraft:shipwreck/rightsideup_full_degraded",
    "minecraft:shipwreck/rightsideup_fronthalf_degraded",
    "minecraft:shipwreck/rightsideup_backhalf_degraded",
];
const OCEAN: [&str; 20] = [
    "minecraft:shipwreck/with_mast",
    "minecraft:shipwreck/upsidedown_full",
    "minecraft:shipwreck/upsidedown_fronthalf",
    "minecraft:shipwreck/upsidedown_backhalf",
    "minecraft:shipwreck/sideways_full",
    "minecraft:shipwreck/sideways_fronthalf",
    "minecraft:shipwreck/sideways_backhalf",
    "minecraft:shipwreck/rightsideup_full",
    "minecraft:shipwreck/rightsideup_fronthalf",
    "minecraft:shipwreck/rightsideup_backhalf",
    "minecraft:shipwreck/with_mast_degraded",
    "minecraft:shipwreck/upsidedown_full_degraded",
    "minecraft:shipwreck/upsidedown_fronthalf_degraded",
    "minecraft:shipwreck/upsidedown_backhalf_degraded",
    "minecraft:shipwreck/sideways_full_degraded",
    "minecraft:shipwreck/sideways_fronthalf_degraded",
    "minecraft:shipwreck/sideways_backhalf_degraded",
    "minecraft:shipwreck/rightsideup_full_degraded",
    "minecraft:shipwreck/rightsideup_fronthalf_degraded",
    "minecraft:shipwreck/rightsideup_backhalf_degraded",
];

/// The table of the chest under each marker.
const LOOT: [(&str, &str); 3] = [
    ("map_chest", "minecraft:chests/shipwreck_map"),
    ("treasure_chest", "minecraft:chests/shipwreck_treasure"),
    ("supply_chest", "minecraft:chests/shipwreck_supply"),
];

/// What a wreck is (`ShipwreckPiece`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Wreck {
    /// The name of its template.
    pub template: &'static str,
    /// Where the corner of the unturned template is: its height is the ground's once
    /// `settled`.
    pub position: [i32; 3],
    pub rotation: Rotation,
    pub beached: bool,
    /// `height_adjusted`.
    pub settled: bool,
}

impl Wreck {
    /// The name among the templates a wreck can be.
    pub(crate) fn name_of(name: &str) -> Option<&'static str> {
        OCEAN
            .into_iter()
            .chain(BEACHED)
            .find(|&known| known == name)
    }

    fn settings(&self) -> Settings {
        Settings {
            mirror: Mirror::None,
            rotation: self.rotation,
            pivot: PIVOT,
            position: self.position,
            ignored: &[Block::AIR, Block::STRUCTURE_BLOCK],
            own_random: false,
            loot: None,
        }
    }

    /// The piece of this wreck, its box that of its template.
    pub(crate) fn piece(self) -> Option<Piece> {
        let template = by_name(self.template)?;
        Some(Piece {
            bounds: self.settings().bounds(template),
            kind: PieceKind::Shipwreck(self),
            facing: Some(Facing::North),
            gen_depth: 0,
            height_position: -1,
        })
    }

    /// The wreck which starts in `chunk` (`generatePieces`): turned, then its template,
    /// high above the ground it is set on when placed.
    pub fn start(chunk: [i32; 2], beached: bool, random: &mut WorldgenRandom) -> Option<Piece> {
        let rotations = [
            Rotation::None,
            Rotation::Quarter,
            Rotation::Half,
            Rotation::ThreeQuarters,
        ];
        let rotation = rotations[random.next_int_bounded(4) as usize];
        let names: &[&'static str] = if beached { &BEACHED } else { &OCEAN };
        let template = names[random.next_int_bounded(names.len() as i32) as usize];
        let [x, z] = chunk.map(|c| c.wrapping_mul(16));
        Self {
            template,
            position: [x, 90, z],
            rotation,
            beached,
            settled: false,
        }
        .piece()
    }
}

/// `postProcess`: the height first, if no chunk settled it, then what of the template is
/// in the chunk, then the loot of its chests.
pub(super) fn place(piece: &mut Piece, wreck: &mut Wreck, placing: &mut Placing) {
    let Some(template) = by_name(wreck.template) else {
        return;
    };
    let region = &mut *placing.region;
    if !wreck.settled {
        // Over the template as it is not turned, whatever way the wreck is.
        let [x, _, z] = wreck.position;
        let [along_x, height, along_z] = template.size.map(i32::from);
        let map = if wreck.beached {
            Heightmap::WorldSurfaceWg
        } else {
            Heightmap::OceanFloorWg
        };
        let columns = (z..z + along_z).flat_map(|z| (x..x + along_x).map(move |x| [x, z]));
        let (total, lowest) = columns
            .map(|[x, z]| region.height(map, x, z))
            .fold((0, region.max_y() + 1), |(total, lowest), found| {
                (total + found, lowest.min(found))
            });
        wreck.position[1] = if wreck.beached {
            lowest - height / 2 - placing.random.next_int_bounded(3)
        } else {
            total / (along_x * along_z).max(1)
        };
        wreck.settled = true;
    }
    let settings = wreck.settings();
    piece.bounds = settings.bounds(template);
    PLACER.place(
        region,
        template,
        &settings,
        Some(placing.chunk_box),
        placing.random,
        placing.connect,
    );
    mark(
        region,
        placing.chunk_box,
        &settings,
        template,
        placing.random,
    );
}

/// `handleDataMarker`: the container under a marker gets its loot.
fn mark(
    region: &mut crate::region::Region,
    chunk_box: BoundingBox,
    settings: &Settings,
    template: &blazerod_data::Template,
    random: &mut WorldgenRandom,
) {
    for ([x, y, z], metadata) in settings.markers(template, chunk_box) {
        let below = [x, y - 1, z];
        let table = LOOT.iter().find(|(marker, _)| *marker == metadata);
        let chest = region.block(below).block() == Block::CHEST;
        if let Some(&(_, table)) = table.filter(|_| chest) {
            let seed = random.next_long();
            region.set_loot(below, Loot { table, seed });
        }
    }
}
