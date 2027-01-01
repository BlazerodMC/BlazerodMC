//! Where each advancement stands on its tab (`TreeNodePosition`): the tidy tree of Buchheim,
//! Jünger and Leipert, with the depth across and the siblings down.

use super::tree::Node;

#[derive(Default)]
struct Spot {
    node: usize,
    parent: Option<usize>,
    before: Option<usize>,
    children: Vec<usize>,
    /// Its place among its siblings, from 1.
    place: usize,
    depth: u16,
    ancestor: usize,
    thread: Option<usize>,
    y: f32,
    shift_of_below: f32,
    change: f32,
    shift: f32,
}

struct Layout<'a> {
    tree: &'a [Node],
    spots: Vec<Spot>,
}

impl Layout<'_> {
    fn add(&mut self, node: usize, parent: Option<usize>, depth: u16) -> usize {
        let at = self.spots.len();
        let before = parent.and_then(|parent| self.spots[parent].children.last().copied());
        let place = parent.map_or(1, |parent| self.spots[parent].children.len() + 1);
        self.spots.push(Spot {
            node,
            parent,
            before,
            place,
            depth,
            ancestor: at,
            y: -1.0,
            ..Spot::default()
        });
        if let Some(parent) = parent {
            self.spots[parent].children.push(at);
        }
        self.add_below(node, at, depth);
        at
    }

    /// The children of `node` which show, those of one which does not in its place.
    fn add_below(&mut self, node: usize, under: usize, depth: u16) {
        for child in self.tree[node].children.clone() {
            if self.tree[child].display.is_some() {
                self.add(child, Some(under), depth + 1);
            } else {
                self.add_below(child, under, depth);
            }
        }
    }

    fn first_walk(&mut self, at: usize) {
        let children = self.spots[at].children.clone();
        let before = self.spots[at].before.map(|before| self.spots[before].y);
        let (Some(&first), Some(&last)) = (children.first(), children.last()) else {
            self.spots[at].y = before.map_or(0.0, |y| y + 1.0);
            return;
        };
        let mut ancestor = first;
        for child in children {
            self.first_walk(child);
            ancestor = self.apportion(child, ancestor);
        }
        self.execute_shifts(at);
        let middle = (self.spots[first].y + self.spots[last].y) / 2.0;
        let before = self.spots[at].before.map(|before| self.spots[before].y);
        match before {
            Some(y) => {
                self.spots[at].y = y + 1.0;
                self.spots[at].shift_of_below = y + 1.0 - middle;
            }
            None => self.spots[at].y = middle,
        }
    }

    fn execute_shifts(&mut self, at: usize) {
        let (mut shift, mut change) = (0.0, 0.0);
        for child in self.spots[at].children.clone().into_iter().rev() {
            let spot = &mut self.spots[child];
            spot.y += shift;
            spot.shift_of_below += shift;
            change += spot.change;
            shift += spot.shift + change;
        }
    }

    /// The next along the left or the right side of a subtree.
    fn down(&self, at: usize, last: bool) -> Option<usize> {
        let spot = &self.spots[at];
        let child = if last {
            spot.children.last()
        } else {
            spot.children.first()
        };
        spot.thread.or(child.copied())
    }

    /// Moves the subtree of `at` down until it clears those of the siblings before it.
    fn apportion(&mut self, at: usize, mut ancestor: usize) -> usize {
        let (Some(before), Some(parent)) = (self.spots[at].before, self.spots[at].parent) else {
            return ancestor;
        };
        let leftmost = self.spots[parent].children[0];
        // The inner and outer sides of the subtree of `at` and of those before it.
        let (mut inner, mut outer) = (at, at);
        let (mut left_inner, mut left_outer) = (before, leftmost);
        let below = |spots: &[Spot], at: usize| spots[at].shift_of_below;
        let mut inner_sum = below(&self.spots, at);
        let mut outer_sum = inner_sum;
        let mut left_inner_sum = below(&self.spots, before);
        let mut left_outer_sum = below(&self.spots, leftmost);
        while let (Some(next_left), Some(next_inner)) =
            (self.down(left_inner, true), self.down(inner, false))
        {
            (left_inner, inner) = (next_left, next_inner);
            left_outer = self.down(left_outer, false).unwrap_or(left_outer);
            outer = self.down(outer, true).unwrap_or(outer);
            self.spots[outer].ancestor = at;
            let shift =
                self.spots[left_inner].y + left_inner_sum - (self.spots[inner].y + inner_sum) + 1.0;
            if shift > 0.0 {
                let theirs = self.spots[left_inner].ancestor;
                let from = if self.spots[parent].children.contains(&theirs) {
                    theirs
                } else {
                    ancestor
                };
                self.move_subtree(from, at, shift);
                inner_sum += shift;
                outer_sum += shift;
            }
            left_inner_sum += below(&self.spots, left_inner);
            inner_sum += below(&self.spots, inner);
            left_outer_sum += below(&self.spots, left_outer);
            outer_sum += below(&self.spots, outer);
        }
        if let (Some(next), None) = (self.down(left_inner, true), self.down(outer, true)) {
            self.spots[outer].thread = Some(next);
            self.spots[outer].shift_of_below += left_inner_sum - outer_sum;
        } else {
            if let (Some(next), None) = (self.down(inner, false), self.down(left_outer, false)) {
                self.spots[left_outer].thread = Some(next);
                self.spots[left_outer].shift_of_below += inner_sum - left_outer_sum;
            }
            ancestor = at;
        }
        ancestor
    }

    fn move_subtree(&mut self, left: usize, right: usize, shift: f32) {
        #[allow(clippy::cast_precision_loss)]
        let between = self.spots[right].place.abs_diff(self.spots[left].place) as f32;
        if between != 0.0 {
            self.spots[right].change -= shift / between;
            self.spots[left].change += shift / between;
        }
        let spot = &mut self.spots[right];
        spot.shift += shift;
        spot.y += shift;
        spot.shift_of_below += shift;
    }

    fn second_walk(&mut self, at: usize, sum: f32, lowest: f32) -> f32 {
        self.spots[at].y += sum;
        let mut lowest = lowest.min(self.spots[at].y);
        let sum = sum + self.spots[at].shift_of_below;
        for child in self.spots[at].children.clone() {
            lowest = self.second_walk(child, sum, lowest);
        }
        lowest
    }
}

/// Places every tab: the root at the left, no row above the first.
pub(super) fn place(tree: &mut [Node]) {
    let roots: Vec<usize> = (0..tree.len())
        .filter(|&at| tree[at].parent.is_none() && tree[at].display.is_some())
        .collect();
    for root in roots {
        let mut layout = Layout {
            tree,
            spots: Vec::new(),
        };
        layout.add(root, None, 0);
        layout.first_walk(0);
        let lowest = layout.second_walk(0, 0.0, layout.spots[0].y);
        let up = if lowest < 0.0 { -lowest } else { 0.0 };
        let placed: Vec<(usize, [f32; 2])> = layout
            .spots
            .iter()
            .map(|spot| (spot.node, [f32::from(spot.depth), spot.y + up]))
            .collect();
        for (node, at) in placed {
            tree[node].at = at;
        }
    }
}
