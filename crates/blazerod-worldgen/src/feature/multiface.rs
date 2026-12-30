//! `multiface_growth`: a patch of glow lichen or sculk vein on a face next to the origin
//! or next to the block beside it, which may creep once to another face.

use blazerod_data::{Block, BlockState, Fluid};
use serde_json::Value;

use super::{Level, invalid, predicate, shuffle, step, survival};
use crate::{density::LoadError, random::RandomSource, region::Region};

/// The faces in the order of `Direction`: down, up, north, south, west, east. A face
/// and the one across from it differ in the last bit.
const FACES: usize = 6;

fn bad<T>(name: &str) -> Result<T, LoadError> {
    invalid(format!("multiface_growth: invalid {name}"))
}

/// The most one placement looks at: seven positions with their neighbours, and the
/// places a patch may creep to.
pub(super) const COST: u64 = 7 * 7 + 6 * 3 * 3;

#[derive(Debug)]
pub struct Multiface {
    block: Block,
    /// The faces a patch may be laid on, in the order they are shuffled from.
    faces: Vec<usize>,
    chance_of_spreading: f32,
    on: Vec<u16>,
}

impl Multiface {
    /// The sculk vein as a sculk patch creeps with it: by [`Self::room`] and
    /// [`Self::with_face`] alone.
    pub(super) fn vein() -> Self {
        Self {
            block: Block::SCULK_VEIN,
            faces: Vec::new(),
            chance_of_spreading: 0.0,
            on: Vec::new(),
        }
    }

    pub(super) fn from_json(json: &Value) -> Result<Self, LoadError> {
        let block = json["block"].as_str().and_then(Block::from_name);
        let Some(block @ (Block::GLOW_LICHEN | Block::SCULK_VEIN)) = block else {
            return bad("block");
        };
        // How far vanilla may walk to the side changes nothing: it looks at the same
        // block every step. It is still checked.
        match &json["search_range"] {
            Value::Null => {}
            range if range.as_i64().is_some_and(|n| (1..=64).contains(&n)) => {}
            _ => return bad("search_range"),
        }
        let flag = |name: &str| match &json[name] {
            Value::Null => Ok(false),
            Value::Bool(flag) => Ok(*flag),
            _ => bad(name),
        };
        let mut faces = Vec::new();
        if flag("can_place_on_ceiling")? {
            faces.push(1);
        }
        if flag("can_place_on_floor")? {
            faces.push(0);
        }
        if flag("can_place_on_wall")? {
            // North, east, south, west.
            faces.extend([2, 5, 3, 4]);
        }
        let chance_of_spreading = match &json["chance_of_spreading"] {
            Value::Null => 0.5,
            chance => match chance.as_f64() {
                Some(chance) if (0.0..=1.0).contains(&chance) => chance as f32,
                _ => return bad("chance_of_spreading"),
            },
        };
        let by_name = |name: &str| Block::from_name(name).map(Block::id);
        let on = predicate::holders(&json["can_be_placed_on"], "minecraft:block", by_name)?;
        Ok(Self {
            block,
            faces,
            chance_of_spreading,
            on,
        })
    }

    pub(super) fn place(
        &self,
        region: &mut Region<'_>,
        random: &mut impl RandomSource,
        origin: [i32; 3],
    ) -> bool {
        if !open(region.block(origin)) {
            return false;
        }
        let mut towards = self.faces.clone();
        shuffle(&mut towards, random);
        if self.grow(region, random, origin, &towards) {
            return true;
        }
        for &side in &towards {
            // Not back towards the origin.
            let mut faces = self.faces.clone();
            faces.retain(|&face| face != side ^ 1);
            shuffle(&mut faces, random);
            let beside = step(origin, side);
            let there = region.block(beside);
            if (open(there) || there.block() == self.block)
                && self.grow(region, random, beside, &faces)
            {
                return true;
            }
        }
        false
    }

    /// Lays a face at `pos` against the first block of `faces` which takes it. The first
    /// one ends the search, whether or not the face can be laid.
    fn grow(
        &self,
        region: &mut Region<'_>,
        random: &mut impl RandomSource,
        pos: [i32; 3],
        faces: &[usize],
    ) -> bool {
        let takes = |&face: &usize| {
            let block = region.block(step(pos, face)).block();
            self.on.contains(&block.id())
        };
        let Some(face) = faces.iter().copied().find(takes) else {
            return false;
        };
        let Some(state) = self.with_face(region, pos, face) else {
            return false;
        };
        region.set_block(pos, state, 3);
        region.mark_for_post_processing(pos);
        if random.next_float() < self.chance_of_spreading {
            self.spread(region, random, pos, state, face);
        }
        true
    }

    /// The block at `pos` with `face` added, if it can hold there.
    pub(super) fn with_face(
        &self,
        region: &Region<'_>,
        pos: [i32; 3],
        face: usize,
    ) -> Option<BlockState> {
        let there = region.block(pos);
        let same = there.block() == self.block;
        let next = region.block(step(pos, face));
        if same && has(there, face) || !survival::can_attach_to(next, face ^ 1) {
            return None;
        }
        let state = match () {
            () if same => there,
            () if source(there) => self.set(self.block.default_state(), "waterlogged"),
            () => self.block.default_state(),
        };
        Some(self.set(state, survival::STEPS[face].0))
    }

    fn set(&self, state: BlockState, property: &str) -> BlockState {
        state.with_property(property, "true").unwrap_or(state)
    }

    /// Creeps from `face` of the patch at `pos` to one more face: the first of the six
    /// directions, shuffled, which finds room.
    fn spread(
        &self,
        region: &mut Region<'_>,
        random: &mut impl RandomSource,
        pos: [i32; 3],
        state: BlockState,
        face: usize,
    ) {
        let mut directions: [usize; FACES] = std::array::from_fn(|i| i);
        shuffle(&mut directions, random);
        for towards in directions {
            // Along the axis of the face itself, or onto a face it has already.
            if towards / 2 == face / 2 || has(state, towards) {
                continue;
            }
            // Around the corner inside this block, along the surface, or around the
            // corner outside.
            let beside = step(pos, towards);
            let places = [
                (pos, towards),
                (beside, face),
                (step(beside, face), towards ^ 1),
            ];
            let room = places
                .into_iter()
                .enumerate()
                .find(|&(kind, (at, onto))| self.room(region, pos, at, onto, kind == 2));
            let Some((_, (at, onto))) = room else {
                continue;
            };
            let Some(grown) = self.with_face(region, at, onto) else {
                continue;
            };
            region.mark_for_post_processing(at);
            if region.set_block(at, grown, 2) {
                return;
            }
        }
    }

    /// Whether a patch at `from` may creep onto the face `onto` of the block at `at`.
    pub(super) fn room(
        &self,
        region: &Region<'_>,
        from: [i32; 3],
        at: [i32; 3],
        onto: usize,
        around: bool,
    ) -> bool {
        let there = region.block(at);
        let block = there.block();
        let free = there.air() || block == self.block || block == Block::WATER && source(there);
        let may = if self.block == Block::SCULK_VEIN {
            let against = region.block(step(at, onto)).block();
            // Around a corner, not past a face which closes it off: the block between,
            // on the side the patch crept to.
            let closed = around && {
                let between = step(from, onto ^ 1);
                survival::sturdy(region.block(between), onto, survival::FULL)
            };
            let water = there.fluid() == Fluid::EMPTY || source(there);
            ![Block::SCULK, Block::SCULK_CATALYST, Block::MOVING_PISTON].contains(&against)
                && !closed
                && water
                && block != Block::FIRE
                && block != Block::SOUL_FIRE
                && (there.replaceable() || free)
        } else {
            free
        };
        may && self.with_face(region, at, onto).is_some()
    }
}

/// Air, or water of any depth.
fn open(state: BlockState) -> bool {
    state.air() || state.block() == Block::WATER
}

/// Holds a source of water.
pub(super) fn source(state: BlockState) -> bool {
    state.fluid() == Fluid::WATER && state.fluid_amount() == 8 && !state.fluid_falling()
}

pub(super) fn has(state: BlockState, face: usize) -> bool {
    survival::property(state, survival::STEPS[face].0) == "true"
}
