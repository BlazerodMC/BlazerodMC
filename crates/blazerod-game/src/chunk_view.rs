//! The chunks a player sees (`server/level/ChunkTrackingView`).

use std::ops::RangeInclusive;

use blazerod_world::ChunkPos;

/// `ChunkMap.getPlayerViewDistance`: the distance requested by the client (`requested`), bounded by
/// `view-distance` (`server`), itself clamped to 2 to 32 as by `setServerViewDistance`.
#[must_use]
pub fn player_view_distance(requested: i32, server: i32) -> i32 {
    requested.clamp(2, server.clamp(2, 32))
}

/// `ChunkTrackingView.Positioned`. Vanilla's empty view is `None`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChunkView {
    pub center: ChunkPos,
    pub distance: i32,
}

impl ChunkView {
    /// `contains`: a square with rounded corners, neighbor border included.
    #[must_use]
    pub fn contains(self, pos: ChunkPos) -> bool {
        let delta = |a: i32, b: i32| (i64::from(a.abs_diff(b)) - 2).max(0);
        let (x, z) = (delta(pos.x, self.center.x), delta(pos.z, self.center.z));
        x * x + z * z < i64::from(self.distance).pow(2)
    }

    /// The `z` values the view contains at abscissa `x`: [`Self::contains`] solved for `z`. A
    /// single centered interval, or nothing.
    fn column(self, x: i32) -> Option<RangeInclusive<i32>> {
        let dx = (i64::from(x.abs_diff(self.center.x)) - 2).max(0);
        let room = i64::from(self.distance).pow(2) - dx.saturating_mul(dx);
        (room > 0).then(|| {
            let half = i32::try_from((room - 1).isqrt() + 2).unwrap_or(i32::MAX);
            // Saturated: coordinates stop at the limits of an `int`.
            self.center.z.saturating_sub(half)..=self.center.z.saturating_add(half)
        })
    }

    /// The chunks of this view that are not in `other`, by increasing `x` then `z`.
    fn for_each_outside(self, other: Option<Self>, mut visit: impl FnMut(ChunkPos)) {
        let reach = self.distance.saturating_abs().saturating_add(1);
        for x in self.center.x.saturating_sub(reach)..=self.center.x.saturating_add(reach) {
            let Some(own) = self.column(x) else { continue };
            let (low, high) = own.clone().into_inner();
            // What remains of `own` below and above the interval of the other view.
            let (below, above) = match other.and_then(|view| view.column(x)) {
                Some(cut) => (
                    cut.start().checked_sub(1).map(|z| low..=high.min(z)),
                    cut.end().checked_add(1).map(|z| low.max(z)..=high),
                ),
                None => (Some(own), None),
            };
            for z in below.into_iter().chain(above).flatten() {
                visit(ChunkPos { x, z });
            }
        }
    }

    /// Calls `changed` for each chunk that leaves (`false`) then for each chunk that enters
    /// (`true`) when the view goes from `from` to `to`, each group by increasing `x` then `z`. The
    /// order of leaving chunks is that of the forget packets, as in `ChunkTrackingView.difference`;
    /// that of entering chunks is not observable, since sending sorts them by distance.
    pub fn difference(
        from: Option<Self>,
        to: Option<Self>,
        mut changed: impl FnMut(ChunkPos, bool),
    ) {
        // A view that does not move, the case on almost every tick, costs nothing.
        if from == to {
            return;
        }
        for (view, other, enters) in [(from, to, false), (to, from, true)] {
            if let Some(view) = view {
                view.for_each_outside(other, |pos| changed(pos, enters));
            }
        }
    }
}
