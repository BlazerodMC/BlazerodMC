//! The questions of `PoiManager` about the points of interest of the loaded chunks, and the
//! claims taken on them. Only the chunks around a position are looked at, so their cost does
//! not grow with the world.

use std::sync::Arc;

use blazerod_data::PoiKind;
use blazerod_world::ChunkPos;
use blazerod_world::poi::{ChunkPois, PoiRecord};

use super::LoadedChunks;

/// Which records are asked for (`PoiManager.Occupancy`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Occupancy {
    /// With a claim left.
    HasSpace,
    /// With a claim taken.
    IsOccupied,
    Any,
}

impl Occupancy {
    fn admits(self, record: PoiRecord) -> bool {
        match self {
            Self::HasSpace => record.free_tickets > 0,
            Self::IsOccupied => record.free_tickets != record.kind.max_tickets,
            Self::Any => true,
        }
    }
}

/// What a question is about: the records within `radius` blocks of `center`.
#[derive(Debug, Clone, Copy)]
pub struct Around {
    pub center: [i32; 3],
    pub radius: i32,
    pub occupancy: Occupancy,
}

/// A record found, and where.
pub type Found = ([i32; 3], PoiRecord);

/// `Vec3i.distSqr`.
fn distance_squared(a: [i32; 3], b: [i32; 3]) -> i64 {
    let squared = |axis: usize| (i64::from(a[axis]) - i64::from(b[axis])).pow(2);
    squared(0) + squared(1) + squared(2)
}

fn chunk_of([x, _, z]: [i32; 3]) -> ChunkPos {
    ChunkPos {
        x: x >> 4,
        z: z >> 4,
    }
}

/// `SectionPos.VILLAGE` reach: farther than this is no village.
const VILLAGE_REACH: i32 = 6;

impl LoadedChunks {
    fn pois_of(&self, pos: ChunkPos) -> Option<&ChunkPois> {
        self.get(pos).map(|chunk| chunk.pois())
    }

    /// `getInRange`, in its order: the chunks by `z` then `x`, their sections from the
    /// bottom. Vanilla's order within a section is that of a hash set.
    pub fn points_in_range(
        &self,
        around: Around,
        wanted: impl Fn(&PoiKind) -> bool,
    ) -> impl Iterator<Item = Found> {
        let Around {
            center,
            radius,
            occupancy,
        } = around;
        let reach = radius.div_euclid(16) + 1;
        let middle = chunk_of(center);
        let chunks = (middle.z - reach..=middle.z + reach)
            .flat_map(move |z| (middle.x - reach..=middle.x + reach).map(move |x| (x, z)))
            .map(|(x, z)| ChunkPos { x, z });
        let records = chunks
            .filter_map(move |pos| Some((pos, self.pois_of(pos)?)))
            .flat_map(|(pos, pois)| pois.heights().flat_map(move |y| pois.section(pos, y)));
        let squared = i64::from(radius) * i64::from(radius);
        // `getInSquare` first in vanilla: the ball lies within the square.
        records.filter(move |&(at, record)| {
            distance_squared(at, center) <= squared
                && occupancy.admits(record)
                && wanted(record.kind)
        })
    }

    /// `findClosestWithType`: the first of those as close.
    #[must_use]
    pub fn closest_point(
        &self,
        around: Around,
        wanted: impl Fn(&PoiKind) -> bool,
    ) -> Option<Found> {
        self.points_in_range(around, wanted)
            .min_by_key(|&(at, _)| distance_squared(at, around.center))
    }

    /// `findAllClosestFirstWithType`.
    #[must_use]
    pub fn points_closest_first(
        &self,
        around: Around,
        wanted: impl Fn(&PoiKind) -> bool,
    ) -> Vec<Found> {
        let mut found: Vec<_> = self.points_in_range(around, wanted).collect();
        found.sort_by_key(|&(at, _)| distance_squared(at, around.center));
        found
    }

    /// The record at a position (`getType`, `exists`).
    #[must_use]
    pub fn point_at(&self, at: [i32; 3]) -> Option<PoiRecord> {
        self.pois_of(chunk_of(at))?.get(at)
    }

    /// `take`: claims the first record with room which `keep` takes, and tells where it is.
    pub fn take_point(
        &mut self,
        center: [i32; 3],
        radius: i32,
        wanted: impl Fn(&PoiKind) -> bool,
        mut keep: impl FnMut(&PoiKind, [i32; 3]) -> bool,
    ) -> Option<[i32; 3]> {
        let around = Around {
            center,
            radius,
            occupancy: Occupancy::HasSpace,
        };
        let (at, _) = self
            .points_in_range(around, wanted)
            .find(|&(at, record)| keep(record.kind, at))?;
        self.claim(at, Occupancy::HasSpace, ChunkPois::take)
            .then_some(at)
    }

    /// `release`. False if nothing was claimed there.
    pub fn release_point(&mut self, at: [i32; 3]) -> bool {
        self.claim(at, Occupancy::IsOccupied, ChunkPois::release)
    }

    /// Changes the claims of the record at `at`: its chunk is then to be written.
    fn claim(
        &mut self,
        at: [i32; 3],
        of: Occupancy,
        change: fn(&mut ChunkPois, [i32; 3]) -> bool,
    ) -> bool {
        let pos = chunk_of(at);
        // A chunk is not copied for what would change nothing.
        if !self.point_at(at).is_some_and(|record| of.admits(record)) {
            return false;
        }
        let Some(Some((Ok(chunk), _))) = self.chunks.get_mut(&pos) else {
            return false;
        };
        let changed = Arc::make_mut(chunk).change_claim(at, change);
        if changed {
            self.mark_changed(pos);
        }
        changed
    }

    /// `sectionsToVillage`: how many sections, diagonals counting for one, from `section` to
    /// the nearest one with a claimed point of interest of a village, 7 for none within 6.
    #[must_use]
    pub fn sections_to_village(&self, [x, y, z]: [i32; 3]) -> u8 {
        let mut nearest = VILLAGE_REACH + 1;
        for cz in z - VILLAGE_REACH..=z + VILLAGE_REACH {
            for cx in x - VILLAGE_REACH..=x + VILLAGE_REACH {
                let pos = ChunkPos { x: cx, z: cz };
                let Some(pois) = self.pois_of(pos) else {
                    continue;
                };
                for cy in pois.heights() {
                    let distance = (cx - x).abs().max((cy - y).abs()).max((cz - z).abs());
                    let village = |(_, record): Found| {
                        record.kind.is_in("minecraft:village")
                            && Occupancy::IsOccupied.admits(record)
                    };
                    if distance < nearest && pois.section(pos, cy).any(village) {
                        nearest = distance;
                    }
                }
            }
        }
        u8::try_from(nearest).unwrap_or_default()
    }
}

#[cfg(test)]
mod tests;
