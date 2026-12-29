//! What block shapes stop of light, with the result of `LightEngine`: a shape cut into masks, one
//! per face.

use std::sync::LazyLock;

use blazerod_data::{Aabb, BlockState};

/// 1/16 by 1/16 cells covered on a face.
type Face = [u16; 16];

/// A direction is `2 * axe`, plus 1 toward positive, the axes in the order `x`, `y`, `z`: the
/// opposite is `direction ^ 1`.
pub(super) const DOWN: usize = 2;

/// What the occlusion shape of `state` covers of its face `direction`, projected onto the other two
/// axes. Only blocks that occlude through their shape count.
fn face(state: BlockState, direction: usize) -> Face {
    let mut rows = [0; 16];
    if !(state.can_occlude() && state.shape_light_occlusion()) {
        return rows;
    }
    let axis = direction / 2;
    let [u, v] = [[1, 2], [0, 2], [0, 1]][axis];
    // A box can extend beyond the block (piston arm): it is cut to the block's size.
    let cell = |v: f64| (v.clamp(0.0, 1.0) * 16.0) as u32;
    let touches = |b: &&Aabb| {
        let (low, high) = (b[axis], b[axis + 3]);
        if direction % 2 == 0 {
            low <= 0.0 && high > 0.0
        } else {
            low < 1.0 && high >= 1.0
        }
    };
    for b in state.occlusion_shape().iter().filter(touches) {
        let columns = ((1u32 << cell(b[u + 3])) - (1 << cell(b[u]))) as u16;
        for row in &mut rows[cell(b[v]) as usize..cell(b[v + 3]) as usize] {
            *row |= columns;
        }
    }
    rows
}

struct Faces {
    /// Per state and direction, the rank of its face among the distinct faces; 0 is empty.
    states: Box<[[u8; 6]]>,
    /// `count` x `count`: the two faces together cover the whole square.
    covers: Box<[bool]>,
    count: usize,
}

static FACES: LazyLock<Faces> = LazyLock::new(|| {
    let mut distinct = vec![[0; 16]];
    let states = (0..BlockState::COUNT)
        .filter_map(BlockState::from_id)
        .map(|state| {
            std::array::from_fn(|direction| {
                let face = face(state, direction);
                let id = distinct.iter().position(|&f| f == face);
                let id = id.unwrap_or_else(|| {
                    distinct.push(face);
                    distinct.len() - 1
                });
                u8::try_from(id).expect("fewer than 256 distinct faces")
            })
        })
        .collect();
    let covers = distinct
        .iter()
        .flat_map(|a| {
            distinct
                .iter()
                .map(|b| a.iter().zip(b).all(|(a, b)| a | b == u16::MAX))
        })
        .collect();
    Faces {
        states,
        covers,
        count: distinct.len(),
    }
});

/// Do the touching faces of `from` and its neighbor `to`, in `direction`, together cover the whole
/// square?
#[inline]
pub fn faces_block(from: BlockState, to: BlockState, direction: usize) -> bool {
    let faces = &*FACES;
    let a = usize::from(faces.states[usize::from(from.id())][direction]);
    let b = usize::from(faces.states[usize::from(to.id())][direction ^ 1]);
    faces.covers[a * faces.count + b]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// [`face`] assumes boxes aligned on sixteenths.
    #[test]
    fn light_occlusion_shapes_are_aligned_on_sixteenths() {
        let states = (0..BlockState::COUNT).filter_map(BlockState::from_id);
        for state in states.filter(|s| s.can_occlude() && s.shape_light_occlusion()) {
            for b in state.occlusion_shape() {
                assert!(
                    b.iter().all(|v| (v * 16.0).fract() == 0.0),
                    "{} {b:?}",
                    state.block().name()
                );
            }
        }
    }
}
