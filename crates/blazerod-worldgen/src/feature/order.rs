//! The order in which the features of all the biomes are placed (`FeatureSorter`): one
//! list per step, in which each feature comes after those listed before it in any biome.
//! The index of a feature in its step is part of its seed.

use std::collections::{BTreeMap, BTreeSet};

/// A step and the rank of a feature by first appearance: the order of the vertices.
type Vertex = (usize, usize);

/// The features of each step, from those of each source (biome), step by step. `None`
/// if two sources order features in a way which no list can follow.
pub(super) fn sort(sources: &[&[Vec<usize>]]) -> Option<Vec<Vec<usize>>> {
    let mut ranks = BTreeMap::new();
    let mut features = Vec::new();
    let mut edges: BTreeMap<Vertex, BTreeSet<Vertex>> = BTreeMap::new();
    let mut steps = 0;
    for source in sources {
        steps = steps.max(source.len());
        let mut list = Vec::new();
        for (step, of_step) in source.iter().enumerate() {
            for &feature in of_step {
                let rank = *ranks.entry(feature).or_insert_with(|| {
                    features.push(feature);
                    features.len() - 1
                });
                list.push((step, rank));
            }
        }
        for (i, &vertex) in list.iter().enumerate() {
            let next = edges.entry(vertex).or_default();
            next.extend(list.get(i + 1));
        }
    }
    // Depth first, without recursion: a datapack may list very many features.
    let mut done = BTreeSet::new();
    let mut visiting = BTreeSet::new();
    let mut sorted = Vec::with_capacity(edges.len());
    for &start in edges.keys() {
        if done.contains(&start) {
            continue;
        }
        visiting.insert(start);
        let mut stack = vec![(start, edges[&start].iter())];
        while let Some((vertex, rest)) = stack.last_mut() {
            let vertex = *vertex;
            match rest.next() {
                Some(next) if done.contains(next) => {}
                Some(next) if !visiting.insert(*next) => return None,
                Some(next) => stack.push((*next, edges[next].iter())),
                None => {
                    stack.pop();
                    visiting.remove(&vertex);
                    done.insert(vertex);
                    sorted.push(vertex);
                }
            }
        }
    }
    let mut order = vec![Vec::new(); steps];
    for &(step, rank) in sorted.iter().rev() {
        order[step].push(features[rank]);
    }
    Some(order)
}
