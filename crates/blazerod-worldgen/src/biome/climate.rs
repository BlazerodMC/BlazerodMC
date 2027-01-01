//! Climate parameters and vanilla's search tree over them (`biome.Climate`).

/// The six climate values of a position, quantized: temperature, humidity (the router's
/// `vegetation`), continentalness, erosion, depth and weirdness (its `ridges`).
pub type Target = [i64; 6];

/// `Climate.quantizeCoord`.
pub fn quantize(value: f32) -> i64 {
    (value * 10000.0) as i64
}

/// The six ranges of a biome, then its offset as a seventh, empty one.
pub(super) type Bounds = [(i64, i64); 7];

/// `Climate.Parameter.distance`, squared. A value on the upper bound of a range is already
/// one away from it, as in vanilla: ties are common there. A huge value wraps around, as
/// `long` does.
#[must_use]
pub fn squared_distance(value: i64, (min, max): (i64, i64)) -> i64 {
    let above = value.wrapping_sub(max).wrapping_add(1);
    let apart = if above > 0 {
        above
    } else {
        min.wrapping_sub(value).max(0)
    };
    apart.wrapping_mul(apart)
}

fn distance(bounds: &Bounds, target: &Target) -> i64 {
    bounds.iter().enumerate().fold(0, |sum, (i, &range)| {
        let value = target.get(i).copied().unwrap_or(0);
        sum.wrapping_add(squared_distance(value, range))
    })
}

const CHILDREN: usize = 19;

#[derive(Clone, Debug)]
struct Node {
    bounds: Bounds,
    /// Indices in [`Tree::nodes`]; empty for a leaf.
    children: Vec<u32>,
    /// What a leaf gives.
    value: u16,
}

/// `Climate.RTree`. Its answer to a tie depends on the order of its nodes, which is that
/// of vanilla, and on the leaf it answered last, which the caller keeps.
#[derive(Clone, Debug)]
pub(super) struct Tree {
    nodes: Vec<Node>,
    root: u32,
}

impl Tree {
    /// Over the entries `(ranges, value)`, in the order of the list. It must not be empty.
    pub fn new(entries: impl Iterator<Item = (Bounds, u16)>) -> Self {
        let mut nodes: Vec<Node> = entries
            .map(|(bounds, value)| Node {
                bounds,
                children: Vec::new(),
                value,
            })
            .collect();
        let leaves = (0..nodes.len() as u32).collect();
        let root = build(&mut nodes, leaves);
        Self { nodes, root }
    }

    /// The value of the closest entry. `last` is the leaf answered before: it stays the
    /// answer unless another is strictly closer.
    pub fn search(&self, target: &Target, last: &mut Option<u32>) -> u16 {
        let candidate = last.map(|leaf| (leaf, distance(&self.node(leaf).bounds, target)));
        let leaf = match self.node(self.root).children[..] {
            [] => self.root,
            _ => self.closest(self.root, target, candidate).0,
        };
        *last = Some(leaf);
        self.node(leaf).value
    }

    /// The leaf closest to `target` if no other entry is as close: [`Self::search`] then
    /// gives it whatever it answered before.
    pub fn only_closest(&self, target: &Target) -> Option<u32> {
        let mut leaf = None;
        self.search(target, &mut leaf);
        let leaf = leaf?;
        let best = distance(&self.node(leaf).bounds, target);
        (self.within(self.root, target, best) == 1).then_some(leaf)
    }

    /// The leaves under `node` at `best` or closer, counted up to 2.
    fn within(&self, node: u32, target: &Target, best: i64) -> u32 {
        let node = self.node(node);
        if distance(&node.bounds, target) > best {
            return 0;
        }
        if node.children.is_empty() {
            return 1;
        }
        let mut found = 0;
        for &child in &node.children {
            found += self.within(child, target, best);
            if found > 1 {
                break;
            }
        }
        found
    }

    /// What the leaf `index` gives.
    pub fn value(&self, index: u32) -> u16 {
        self.node(index).value
    }

    fn node(&self, index: u32) -> &Node {
        &self.nodes[index as usize]
    }

    /// The closest leaf under `node` and its distance, if strictly closer than `best`.
    fn closest(&self, node: u32, target: &Target, best: Option<(u32, i64)>) -> (u32, i64) {
        // Node 0 is a leaf: it stands where wrapped distances leave none under
        // `i64::MAX`, where vanilla has no answer.
        let mut best = best.unwrap_or((0, i64::MAX));
        for &child in &self.node(node).children {
            let node = self.node(child);
            let apart = distance(&node.bounds, target);
            if best.1 > apart {
                let found = if node.children.is_empty() {
                    (child, apart)
                } else {
                    self.closest(child, target, Some(best))
                };
                if best.1 > found.1 {
                    best = found;
                }
            }
        }
        best
    }
}

fn centre((min, max): (i64, i64)) -> i64 {
    (min + max) / 2
}

/// Sorts by the centres of the ranges, from `dimension` onwards and around. Stable, so
/// that equal nodes keep their order, as in vanilla.
fn sort(nodes: &[Node], list: &mut [u32], dimension: usize, absolute: bool) {
    list.sort_by_cached_key(|&node| {
        let bounds = &nodes[node as usize].bounds;
        let key: [i64; 7] = std::array::from_fn(|i| {
            let centre = centre(bounds[(dimension + i) % 7]);
            if absolute { centre.abs() } else { centre }
        });
        key
    });
}

/// A node over `children`, itself appended to `nodes`.
fn subtree(nodes: &mut Vec<Node>, children: Vec<u32>) -> u32 {
    let mut bounds = [(i64::MAX, i64::MIN); 7];
    for &child in &children {
        for (all, one) in bounds.iter_mut().zip(nodes[child as usize].bounds) {
            *all = (all.0.min(one.0), all.1.max(one.1));
        }
    }
    nodes.push(Node {
        bounds,
        children,
        value: 0,
    });
    nodes.len() as u32 - 1
}

/// `RTree.build`.
fn build(nodes: &mut Vec<Node>, mut children: Vec<u32>) -> u32 {
    if let [only] = children[..] {
        return only;
    }
    if children.len() <= CHILDREN {
        children.sort_by_key(|&node| {
            let bounds = &nodes[node as usize].bounds;
            bounds.iter().map(|&range| centre(range).abs()).sum::<i64>()
        });
        return subtree(nodes, children);
    }
    // The largest power of 19 under the count.
    let mut size = 1;
    while size * CHILDREN < children.len() {
        size *= CHILDREN;
    }
    let mut chosen = (i64::MAX, 0, Vec::new());
    for dimension in 0..7 {
        sort(nodes, &mut children, dimension, false);
        let mark = nodes.len();
        let buckets: Vec<u32> = children
            .chunks(size)
            .map(|bucket| subtree(nodes, bucket.to_vec()))
            .collect();
        let cost: i64 = buckets
            .iter()
            .flat_map(|&bucket| nodes[bucket as usize].bounds)
            .map(|(min, max)| (max - min).abs())
            .sum();
        let kept: Vec<Vec<u32>> = nodes
            .split_off(mark)
            .into_iter()
            .map(|n| n.children)
            .collect();
        if chosen.0 > cost {
            chosen = (cost, dimension, kept);
        }
    }
    let (_, dimension, kept) = chosen;
    let mark = nodes.len();
    let mut buckets: Vec<u32> = kept.into_iter().map(|b| subtree(nodes, b)).collect();
    sort(nodes, &mut buckets, dimension, true);
    let kept: Vec<Vec<u32>> = {
        let taken = nodes.split_off(mark);
        buckets
            .iter()
            .map(|&b| taken[b as usize - mark].children.clone())
            .collect()
    };
    let built = kept
        .into_iter()
        .map(|bucket| build(nodes, bucket))
        .collect();
    subtree(nodes, built)
}
