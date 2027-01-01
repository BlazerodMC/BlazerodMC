//! The structures which have their own list of what appears in them
//! (`spawn_overrides`, `ChunkGenerator.getMobsAt`).

use std::sync::LazyLock;

use crate::collision::BlockView;
use blazerod_data::{Block, WORLDGEN};
use blazerod_worldgen::structure::nbt;
use serde_json::Value;

use super::lists::{self, Listed};
use super::{Game, chunk_of};
use crate::mob::Category;

/// `Structure.adjustBoundingBox`: how much wider the box of one which shapes the ground is.
const SHAPING: i32 = 12;

/// What one structure says of one category.
struct Own {
    structure: String,
    category: Category,
    /// In a piece of it, or else anywhere in the box around them all.
    by_piece: bool,
    margin: i32,
    list: Vec<Listed>,
}

static OWN: LazyLock<Vec<Own>> = LazyLock::new(|| {
    let structures = WORLDGEN
        .iter()
        .filter(|(registry, _)| *registry == "worldgen/structure")
        .flat_map(|(_, entries)| entries.iter());
    let mut own = Vec::new();
    for (name, json) in structures {
        let Ok(json) = serde_json::from_str::<Value>(json) else {
            continue;
        };
        let shapes = json
            .get("terrain_adaptation")
            .and_then(Value::as_str)
            .is_some_and(|found| found != "none");
        for category in Category::ALL {
            let Some(said) = json
                .get("spawn_overrides")
                .and_then(|all| all.get(lists::name(category)))
            else {
                continue;
            };
            let short = name.strip_prefix("minecraft:").unwrap_or(name);
            own.push(Own {
                structure: format!("minecraft:{short}"),
                category,
                by_piece: said.get("bounding_box").and_then(Value::as_str) == Some("piece"),
                margin: if shapes { SHAPING } else { 0 },
                list: lists::entries(said.get("spawns")),
            });
        }
    }
    own
});

impl Game {
    /// What may appear at `at`: the list of a structure which is there and has one for
    /// the category, or else that of the biome. None where nothing is loaded.
    pub(super) fn mobs_at(&self, category: Category, at: [i32; 3]) -> Option<&'static [Listed]> {
        self.on_fortress_bricks(category, at)
            .or_else(|| self.structure_list(category, at, None))
            .or_else(|| Some(lists::list(self.biome_at(at)?, category)))
    }

    /// `isInNetherFortressBounds`: a monster over nether bricks anywhere within a fortress
    /// is one of its own, in a piece or not.
    fn on_fortress_bricks(&self, category: Category, at: [i32; 3]) -> Option<&'static [Listed]> {
        let below = self.chunks.block_state(at[0], at[1] - 1, at[2])?;
        if category != Category::Monster || below.block() != Block::NETHER_BRICKS {
            return None;
        }
        self.structure_list(category, at, Some("minecraft:fortress"))
    }

    /// The list of a structure which covers `at`: of `only`, anywhere in its box.
    fn structure_list(
        &self,
        category: Category,
        at: [i32; 3],
        only: Option<&str>,
    ) -> Option<&'static [Listed]> {
        let (x, z) = chunk_of([f64::from(at[0]), 0.0, f64::from(at[2])]);
        let held = |x, z| {
            let chunk = self.chunks.get(blazerod_world::ChunkPos { x, z })?;
            chunk.structures()
        };
        // A chunk says which structures reach it, and where each of them starts.
        let here = held(x, z)?;
        // The dimension may have no structure at all.
        if here.is_empty() {
            return None;
        }
        let own = OWN.iter().filter(|own| own.category == category);
        let own = own.filter(|own| only.is_none_or(|only| own.structure == only));
        for own in own {
            let name = &own.structure;
            let found = nbt::references(here, name, [x, z]).iter().any(|&[sx, sz]| {
                held(sx, sz).is_some_and(|source| {
                    nbt::start_covers(source, name, at, own.by_piece && only.is_none(), own.margin)
                })
            });
            if found {
                return Some(&own.list);
            }
        }
        None
    }
}
