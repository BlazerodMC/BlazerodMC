//! The obstacles of a large area, read on demand: a long movement sweeps up to 287,000 cells, of
//! which the box only reaches a few thousand (#369).
//!
//! The answer is that of the full list ([`Region`]), to the bit. A sweep yields the closest
//! obstacle, whatever the order, except when it leaves less than 1e-7: the full list then yields +0
//! if an obstacle follows, and otherwise that remainder, sign included.

use std::cell::Cell;
use std::ops::ControlFlow;

use super::shape::{Region, Solid};
use super::{BlockView, Bounds, EPSILON, Mover, Obstacles};

/// Layers read at once along the swept axis, before checking whether the rest can matter.
const SLAB: i32 = 4;

pub(super) struct Lazy<'a, V> {
    view: &'a V,
    mover: Mover,
    region: Region,
    any: Cell<Option<bool>>,
    /// The last answer of `follows`: step attempts ask it again for the same cell.
    followed: Cell<Option<([i32; 3], bool)>>,
}

impl<'a, V: BlockView> Lazy<'a, V> {
    pub(super) fn new(view: &'a V, mover: Mover, region: Region) -> Self {
        Self {
            view,
            mover,
            region,
            any: Cell::new(None),
            followed: Cell::new(None),
        }
    }

    /// Calls `visit` on the obstacles of the cells from `low` to `high` that are in the area, in
    /// list order.
    fn visit(
        &self,
        low: [i32; 3],
        high: [i32; 3],
        visit: &mut impl FnMut([i32; 3], Solid) -> ControlFlow<()>,
    ) -> ControlFlow<()> {
        let low = [0, 1, 2].map(|a| low[a].max(self.region.first[a]));
        let high = [0, 1, 2].map(|a| high[a].min(self.region.last[a]));
        let mover = Some(self.mover);
        let stopped = self
            .region
            .walk_in(self.view, mover, [low, high], |cell, solid| {
                visit(cell, solid).is_break()
            });
        if stopped {
            ControlFlow::Break(())
        } else {
            ControlFlow::Continue(())
        }
    }

    fn holds(&self, low: [i32; 3], high: [i32; 3]) -> bool {
        self.visit(low, high, &mut |_, _| ControlFlow::Break(()))
            .is_break()
    }

    /// The area has an obstacle.
    fn any(&self) -> bool {
        let any = self
            .any
            .get()
            .unwrap_or_else(|| self.holds(self.region.first, self.region.last));
        self.any.set(Some(any));
        any
    }

    /// The list has an obstacle after that of the cell `cell`.
    fn follows(&self, cell: [i32; 3]) -> bool {
        if let Some((known, follows)) = self.followed.get()
            && known == cell
        {
            return follows;
        }
        let [x, y, z] = cell;
        let (first, last) = (self.region.first, self.region.last);
        let follows = self.holds([first[0], first[1], z.saturating_add(1)], last)
            || self.holds([first[0], y.saturating_add(1), z], [last[0], last[1], z])
            || self.holds([x.saturating_add(1), y, z], [last[0], y, z]);
        self.followed.set(Some((cell, follows)));
        follows
    }
}

impl<V: BlockView> Obstacles for Lazy<'_, V> {
    fn sweep(&self, bounds: Bounds, axis: usize, distance: f64) -> f64 {
        if distance.abs() < EPSILON {
            // +0 stays +0 whatever there is.
            return if distance.to_bits() != 0 && self.any() {
                0.0
            } else {
                distance
            };
        }
        let forward = distance > 0.0;
        let sign = if forward { 1 } else { -1 };
        let front = if forward {
            bounds.max[axis]
        } else {
            bounds.min[axis]
        };
        // The cells the box can meet: around its cross section, and starting two cells behind its
        // face.
        let mut low = bounds.min.map(|c| (c - EPSILON).floor() as i32 - 1);
        let mut high = bounds.max.map(|c| (c + EPSILON).floor() as i32 + 1);
        let start = (front.floor() as i32).saturating_sub(2 * sign);
        let end = if forward {
            self.region.last[axis]
        } else {
            self.region.first[axis]
        };
        let mut layer = if forward {
            start.max(self.region.first[axis])
        } else {
            start.min(self.region.last[axis])
        };
        let mut closest = distance;
        // The first obstacle that leaves less than 1e-7, and what it leaves. Those have their face
        // against the box, so their cell is in the first slice: the first one seen is the first in
        // the list.
        let mut stopper: Option<([i32; 3], f64)> = None;
        while (end - layer) * sign >= 0 {
            // A cell more than two cells away from there has no shape closer than `closest`.
            let reach = (front + closest) * f64::from(sign) + EPSILON;
            if f64::from(layer * sign - 2) > reach {
                break;
            }
            let next = layer.saturating_add((SLAB - 1) * sign);
            let next = if forward {
                next.min(end)
            } else {
                next.max(end)
            };
            (low[axis], high[axis]) = (layer.min(next), layer.max(next));
            let _ = self.visit(low, high, &mut |cell, solid| {
                let left = solid.stop(bounds, axis, distance);
                if stopper.is_some() {
                    return ControlFlow::Break(());
                }
                if left.abs() < EPSILON {
                    (stopper, closest) = (Some((cell, left)), left);
                } else if (left - closest) * f64::from(sign) < 0.0 {
                    closest = left;
                }
                ControlFlow::Continue(())
            });
            layer = next.saturating_add(sign);
        }
        match stopper {
            // Here too, +0 does not depend on what follows.
            Some((cell, left)) if left.to_bits() != 0 && self.follows(cell) => 0.0,
            Some((_, left)) => left,
            None => closest,
        }
    }

    fn each(&self, mut visit: impl FnMut(&Solid)) {
        let (first, last) = (self.region.first, self.region.last);
        let _ = self.visit(first, last, &mut |_, solid| {
            visit(&solid);
            ControlFlow::Continue(())
        });
    }
}
