//! Who sees whom, in both directions, and a grid to re-examine only the neighbors.
//!
//! Without a visibility rule: the caller decides it and reports it through [`Tracker::set`].

use std::collections::{BTreeSet, HashMap};

/// Side of a cell, in blocks.
const CELL: f64 = 128.0;

type Cell = (i32, i32);

#[derive(Debug, Default)]
struct Node {
    cell: Cell,
    seen_by: BTreeSet<i32>,
    sees: BTreeSet<i32>,
}

#[derive(Debug, Default)]
pub struct Tracker {
    cells: HashMap<Cell, BTreeSet<i32>>,
    nodes: HashMap<i32, Node>,
}

fn cell([x, _, z]: [f64; 3]) -> Cell {
    // The conversion saturates: every position has a cell.
    ((x / CELL).floor() as i32, (z / CELL).floor() as i32)
}

impl Tracker {
    pub fn insert(&mut self, id: i32, position: [f64; 3]) {
        let cell = cell(position);
        self.cells.entry(cell).or_default().insert(id);
        self.nodes.insert(
            id,
            Node {
                cell,
                ..Node::default()
            },
        );
    }

    fn leave_cell(&mut self, id: i32, cell: Cell) {
        if let Some(ids) = self.cells.get_mut(&cell) {
            ids.remove(&id);
            if ids.is_empty() {
                self.cells.remove(&cell);
            }
        }
    }

    pub fn move_to(&mut self, id: i32, position: [f64; 3]) {
        let to = cell(position);
        let Some(node) = self.nodes.get_mut(&id) else {
            return;
        };
        let from = std::mem::replace(&mut node.cell, to);
        if from != to {
            self.leave_cell(id, from);
            self.cells.entry(to).or_default().insert(id);
        }
    }

    /// The entities whose visibility with `id` may have changed: those within less than `radius`
    /// blocks (and a bit beyond), and those it was following or that were following it.
    /// `None` once the cells around hold more than `most`, `id` included: the caller then
    /// does better to look at everyone.
    #[must_use]
    pub fn candidates(&self, id: i32, radius: f64, most: usize) -> Option<Vec<i32>> {
        let Some(node) = self.nodes.get(&id) else {
            return Some(Vec::new());
        };
        let reach = (radius / CELL).ceil() as i32;
        let (x, z) = node.cell;
        let mut found: Vec<i32> = Vec::new();
        for x in x.saturating_sub(reach)..=x.saturating_add(reach) {
            for z in z.saturating_sub(reach)..=z.saturating_add(reach) {
                let Some(ids) = self.cells.get(&(x, z)) else {
                    continue;
                };
                if found.len() + ids.len() > most {
                    return None;
                }
                found.extend(ids);
            }
        }
        // The cells are disjoint and sorted: a single occupied one is already in order.
        found.sort_unstable();
        // Almost all of those followed are in these cells: only the others are added.
        let mut at = 0;
        let followed = node.seen_by.union(&node.sees).copied();
        let gone: Vec<i32> = followed
            .filter(|&other| {
                while found.get(at).is_some_and(|&near| near < other) {
                    at += 1;
                }
                found.get(at) != Some(&other)
            })
            .collect();
        if !gone.is_empty() {
            found.extend(gone);
            found.sort_unstable();
        }
        found.retain(|&other| other != id);
        Some(found)
    }

    /// Whether `viewer` follows `target`; true if this changes.
    pub fn set(&mut self, viewer: i32, target: i32, sees: bool) -> bool {
        let Some(node) = self.nodes.get_mut(&target) else {
            return false;
        };
        let changed = if sees {
            node.seen_by.insert(viewer)
        } else {
            node.seen_by.remove(&viewer)
        };
        if let Some(node) = self.nodes.get_mut(&viewer).filter(|_| changed) {
            if sees {
                node.sees.insert(target);
            } else {
                node.sees.remove(&target);
            }
        }
        changed
    }

    /// Those who follow `id`.
    pub fn seen_by(&self, id: i32) -> impl Iterator<Item = i32> {
        self.nodes
            .get(&id)
            .into_iter()
            .flat_map(|node| node.seen_by.iter().copied())
    }

    /// Those `id` follows.
    pub fn sees(&self, id: i32) -> impl Iterator<Item = i32> {
        self.nodes
            .get(&id)
            .into_iter()
            .flat_map(|node| node.sees.iter().copied())
    }

    /// Removes `id` and returns those who were following it.
    pub fn remove(&mut self, id: i32) -> BTreeSet<i32> {
        let Some(node) = self.nodes.remove(&id) else {
            return BTreeSet::new();
        };
        self.leave_cell(id, node.cell);
        for target in node.sees {
            if let Some(target) = self.nodes.get_mut(&target) {
                target.seen_by.remove(&id);
            }
        }
        for viewer in &node.seen_by {
            if let Some(viewer) = self.nodes.get_mut(viewer) {
                viewer.sees.remove(&id);
            }
        }
        node.seen_by
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn listed(tracker: &Tracker, id: i32) -> Vec<i32> {
        tracker.candidates(id, 160.0, usize::MAX).unwrap()
    }

    #[test]
    fn only_neighbours_and_those_already_seen_are_looked_at() {
        let mut tracker = Tracker::default();
        tracker.insert(1, [0.0, 0.0, 0.0]);
        tracker.insert(2, [100.0, 0.0, -100.0]);
        tracker.insert(3, [5000.0, 0.0, 0.0]);
        assert_eq!(listed(&tracker, 1), [2]);
        assert!(tracker.set(1, 2, true));
        assert!(!tracker.set(1, 2, true));
        tracker.move_to(2, [5000.0, 0.0, 0.0]);
        // Gone far away, but still followed: it must be re-examined.
        assert_eq!(listed(&tracker, 1), [2]);
        assert_eq!(listed(&tracker, 2), [1, 3]);
        assert!(tracker.set(1, 2, false));
        assert!(listed(&tracker, 1).is_empty());
    }

    #[test]
    fn candidates_are_in_order_across_cells_and_beyond_them() {
        let mut tracker = Tracker::default();
        tracker.insert(1, [0.0; 3]);
        tracker.insert(2, [200.0, 0.0, 0.0]);
        tracker.insert(3, [5000.0, 0.0, 0.0]);
        tracker.insert(4, [-200.0, 0.0, 0.0]);
        tracker.insert(5, [0.0; 3]);
        tracker.set(3, 1, true);
        tracker.set(1, 3, true);
        assert_eq!(listed(&tracker, 1), [2, 3, 4, 5]);
        // With no tracking to add: the cells alone must come out in order.
        assert_eq!(listed(&tracker, 5), [1, 2, 4]);
    }

    #[test]
    fn a_removed_entity_is_forgotten_on_both_sides() {
        let mut tracker = Tracker::default();
        tracker.insert(1, [0.0; 3]);
        tracker.insert(2, [0.0; 3]);
        tracker.set(1, 2, true);
        tracker.set(2, 1, true);
        assert_eq!(tracker.remove(2), BTreeSet::from([1]));
        assert_eq!(tracker.seen_by(1).count(), 0);
        assert!(listed(&tracker, 1).is_empty());
    }

    #[test]
    fn candidates_are_not_listed_past_the_limit() {
        let mut tracker = Tracker::default();
        tracker.insert(1, [0.0; 3]);
        tracker.insert(2, [200.0, 0.0, 0.0]);
        assert_eq!(tracker.candidates(1, 160.0, 2), Some(vec![2]));
        assert_eq!(tracker.candidates(1, 160.0, 1), None);
    }
}
