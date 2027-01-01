//! The portals recorded in chunks which are not loaded (`PoiManager.ensureLoadedAndValid`):
//! the game cannot read a file within a tick, so it leaves a [`PortalSearch`] which the server
//! answers once it has read them.

#![cfg_attr(
    not(test),
    expect(dead_code, reason = "asked by the travelling between dimensions, #590")
)]

use std::collections::{HashMap, HashSet};

use blazerod_world::ChunkPos;

use super::{Game, LEVELS};
use crate::loaded_chunks::poi::Found;

/// A square of chunks to read for portals.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PortalSearch {
    pub request: u64,
    /// The dimension searched.
    pub dimension: &'static str,
    pub center: [i32; 3],
    /// How far along x and along z.
    pub reach: i32,
}

impl PortalSearch {
    /// The chunks of the square, by z then x.
    pub fn chunks(&self) -> impl Iterator<Item = ChunkPos> + use<> {
        let [x, _, z] = self.center;
        let reach = self.reach;
        let (west, east) = ((x - reach) >> 4, (x + reach) >> 4);
        ((z - reach) >> 4..=(z + reach) >> 4)
            .flat_map(move |z| (west..=east).map(move |x| ChunkPos { x, z }))
    }

    /// Whether `found` is a portal of the square.
    #[must_use]
    pub fn holds(&self, (at, record): &Found) -> bool {
        record.kind.name == "minecraft:nether_portal"
            && (at[0] - self.center[0]).abs() <= self.reach
            && (at[2] - self.center[2]).abs() <= self.reach
    }
}

/// The searches asked and not yet taken back.
#[derive(Debug, Default)]
pub(super) struct PortalSearches {
    requests: u64,
    asked: Vec<PortalSearch>,
    waiting: HashSet<u64>,
    found: HashMap<u64, Vec<Found>>,
}

impl Game {
    /// Asks for the portals up to `reach` from `center` in the dimension in the fields.
    pub(super) fn ask_portals(&mut self, center: [i32; 3], reach: i32) -> u64 {
        let searches = &mut self.portal_searches;
        searches.requests += 1;
        let request = searches.requests;
        searches.waiting.insert(request);
        searches.asked.push(PortalSearch {
            request,
            dimension: LEVELS[self.dimension],
            center,
            reach,
        });
        request
    }

    /// What the search `request` found, once it is read: it is then forgotten.
    pub(super) fn portals_found(&mut self, request: u64) -> Option<Vec<Found>> {
        self.portal_searches.found.remove(&request)
    }

    /// Nobody waits for the search `request` any more.
    pub(super) fn forget_portals(&mut self, request: u64) {
        let searches = &mut self.portal_searches;
        searches.waiting.remove(&request);
        searches.found.remove(&request);
        searches.asked.retain(|search| search.request != request);
    }

    /// The searches for the server to read.
    pub fn take_portal_searches(&mut self) -> Vec<PortalSearch> {
        std::mem::take(&mut self.portal_searches.asked)
    }

    /// The portals which were read for the search `request`.
    pub fn portals_read(&mut self, request: u64, found: Vec<Found>) {
        if self.portal_searches.waiting.remove(&request) {
            self.portal_searches.found.insert(request, found);
        }
    }
}

#[cfg(test)]
mod tests;
