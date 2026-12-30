//! `sculk_patch`: charges which wander from the origin over sculk and its veins, turn the
//! ground under a vein into sculk and grow sensors and shriekers on it
//! (`SculkPatchFeature`, and `SculkSpreader` as generation makes it).

use blazerod_data::{Block, BlockState};
use serde_json::Value;

use super::multiface::{Multiface, has, source};
use super::{Level, invalid, offset_by, predicate, shuffle, step, survival};
use crate::{density::LoadError, random::RandomSource, region::Region};

/// The most charges at a time (`MAX_CURSORS`).
const MOST_CHARGES: u64 = 32;
/// What one step of a charge may look at: the box where a growth would be, the places
/// around the charge and the faces its veins creep over.
const STEP_COST: u64 = 9 * 3 * 9 + 18 * 3 + 6 * 6 * 3 * 7;
/// `chargeDecayRate`, `additionalDecayRate`, `growthSpawnCost` and `noGrowthRadius` of
/// the spreader of generation.
const DECAY_RATE: i32 = 5;
const EXTRA_DECAY_RATE: i32 = 10;
const GROWTH_COST: i32 = 50;
const NO_GROWTH_RADIUS: i32 = 1;
/// How far from the origin, along the ground, a charge goes: its square.
const REACH_SQUARED: i32 = 12 * 12;

#[derive(Debug)]
pub struct SculkPatch {
    charges: u32,
    amount: i32,
    attempts: u32,
    growth_rounds: u32,
    spread_rounds: u32,
    vein: Multiface,
    /// The tags `sculk_replaceable`, its counterpart of generation and
    /// `sculk_growth_inhibitors`.
    replaceable: &'static [u16],
    replaceable_here: &'static [u16],
    inhibitors: &'static [u16],
}

/// `SculkSpreader.ChargeCursor`.
struct Charge {
    pos: [i32; 3],
    charge: i32,
    decay_delay: u8,
    update_delay: u8,
    /// The faces of the vein it was on, as bits; none before it first moves.
    facings: Option<u8>,
}

impl SculkPatch {
    pub(super) fn from_json(json: &Value) -> Result<Self, LoadError> {
        let number = |name: &str, low: i64, high: i64| match json[name].as_i64() {
            Some(n) if (low..=high).contains(&n) => Ok(n as u32),
            _ => invalid(format!("sculk_patch: invalid {name}")),
        };
        let tag = |name| predicate::tag("minecraft:block", name);
        Ok(Self {
            charges: number("charge_count", 1, 32)?,
            amount: number("amount_per_charge", 1, 500)? as i32,
            attempts: number("spread_attempts", 1, 64)?,
            growth_rounds: number("growth_rounds", 0, 8)?,
            spread_rounds: number("spread_rounds", 0, 8)?,
            vein: Multiface::vein(),
            replaceable: tag("minecraft:sculk_replaceable")?,
            replaceable_here: tag("minecraft:sculk_replaceable_world_gen")?,
            inhibitors: tag("minecraft:sculk_growth_inhibitors")?,
        })
    }

    pub(super) fn cost(&self) -> u64 {
        let rounds = u64::from(self.growth_rounds + self.spread_rounds);
        let charges = u64::from(self.charges).min(MOST_CHARGES);
        1 + rounds * u64::from(self.attempts) * charges * STEP_COST
    }

    pub(super) fn place(
        &self,
        region: &mut Region<'_>,
        random: &mut impl RandomSource,
        origin: [i32; 3],
    ) -> bool {
        if !starts(region, origin) {
            return false;
        }
        for round in 0..self.spread_rounds + self.growth_rounds {
            let mut charges: Vec<Charge> = (0..self.charges)
                .map(|_| Charge {
                    pos: origin,
                    charge: self.amount,
                    decay_delay: 1,
                    update_delay: 0,
                    facings: None,
                })
                .collect();
            let spreads = round < self.spread_rounds;
            for _ in 0..self.attempts {
                charges.retain_mut(|charge| {
                    self.update(region, random, origin, charge, spreads);
                    charge.charge > 0
                });
            }
        }
        true
    }

    fn update(
        &self,
        region: &mut Region<'_>,
        random: &mut impl RandomSource,
        origin: [i32; 3],
        charge: &mut Charge,
        spreads: bool,
    ) {
        if charge.update_delay > 0 {
            charge.update_delay -= 1;
            return;
        }
        let mut state = region.block(charge.pos);
        if spreads && self.spread_vein(region, charge, state) && state.block() != Block::SCULK {
            state = region.block(charge.pos);
        }
        let kind = state.block();
        charge.charge = match kind {
            Block::SCULK => self.grow(region, random, origin, charge),
            Block::SCULK_VEIN => {
                if spreads && self.place_sculk(region, random, charge.pos) {
                    charge.charge - 1
                } else if random.next_int_bounded(DECAY_RATE) == 0 {
                    charge.charge / 2
                } else {
                    charge.charge
                }
            }
            _ if charge.decay_delay > 0 => charge.charge,
            _ => 0,
        };
        if charge.charge <= 0 {
            self.discharge(region, charge.pos, state);
            return;
        }
        let next = self.movement(region, random, origin, charge.pos);
        self.discharge(region, charge.pos, state);
        let Some(next) = next else {
            charge.charge = 0;
            return;
        };
        charge.pos = next;
        // Only sculk and its veins are moved to: both tell their faces.
        charge.facings = Some(faces(region.block(next)));
        charge.decay_delay = match kind {
            Block::SCULK | Block::SCULK_VEIN => 1,
            _ => charge.decay_delay.saturating_sub(1),
        };
        charge.update_delay = 1;
    }

    /// `attemptSpreadVein` of the block the charge is on: whether a vein was laid.
    fn spread_vein(&self, region: &mut Region<'_>, charge: &Charge, state: BlockState) -> bool {
        let pos = charge.pos;
        match (state.block(), charge.facings) {
            (Block::SCULK | Block::SCULK_VEIN, _) | (_, Some(0)) => {
                self.spread_all(region, pos, state, true)
            }
            (_, None) => self.spread_all(region, pos, state, false),
            (_, Some(facings)) => {
                (state.air() || source(state)) && regrow(region, pos, state, facings)
            }
        }
    }

    /// `spreadAll` of the vein from `state` at `pos`: from each face it has, or from all if it
    /// is no vein, towards each direction across. `away`: also to the neighbours, along
    /// the surface and around its edge; else only onto other faces of its own place.
    fn spread_all(
        &self,
        region: &mut Region<'_>,
        pos: [i32; 3],
        state: BlockState,
        away: bool,
    ) -> bool {
        let other = state.block() != Block::SCULK_VEIN;
        let mut laid = false;
        for from in 0..6 {
            if !other && !has(state, from) {
                continue;
            }
            for towards in 0..6 {
                if towards / 2 == from / 2 || !other && has(state, towards) {
                    continue;
                }
                let beside = step(pos, towards);
                let places = [
                    (pos, towards),
                    (beside, from),
                    (step(beside, from), towards ^ 1),
                ];
                let kinds = if away { 3 } else { 1 };
                let room = places.into_iter().take(kinds).enumerate();
                let mut room = room
                    .filter(|&(kind, (at, onto))| self.vein.room(region, pos, at, onto, kind == 2));
                let Some((_, (at, onto))) = room.next() else {
                    continue;
                };
                drop(room);
                if let Some(grown) = self.vein.with_face(region, at, onto) {
                    region.mark_for_post_processing(at);
                    laid |= region.set_block(at, grown, 2);
                }
            }
        }
        laid
    }

    /// A charge on a vein: the first block under it which may, taken in a drawn order,
    /// turns into sculk.
    fn place_sculk(
        &self,
        region: &mut Region<'_>,
        random: &mut impl RandomSource,
        pos: [i32; 3],
    ) -> bool {
        let state = region.block(pos);
        let mut towards = [0, 1, 2, 3, 4, 5];
        shuffle(&mut towards, random);
        let support = towards.into_iter().find(|&face| {
            has(state, face)
                && predicate::in_block_tag(self.replaceable_here, region.block(step(pos, face)))
        });
        let Some(support) = support else {
            return false;
        };
        let under = step(pos, support);
        let sculk = Block::SCULK.default_state();
        region.set_block(under, sculk, 3);
        self.spread_all(region, under, sculk, true);
        // The veins which now lie on the sculk lose that face.
        for face in 0..6 {
            if face != support ^ 1 {
                let beside = step(under, face);
                let there = region.block(beside);
                self.discharge(region, beside, there);
            }
        }
        true
    }

    /// `onDischarged` of a vein, `state` being what was read at `pos`: its faces on sculk
    /// go, and with the last one the vein.
    fn discharge(&self, region: &mut Region<'_>, pos: [i32; 3], state: BlockState) {
        if state.block() != Block::SCULK_VEIN {
            return;
        }
        let mut state = state;
        for (face, (name, _)) in survival::STEPS.iter().enumerate() {
            if has(state, face) && region.block(step(pos, face)).block() == Block::SCULK {
                state = state.with_property(name, "false").unwrap_or(state);
            }
        }
        if faces(state) == 0 {
            let water = region.block(pos).fluid() != blazerod_data::Fluid::EMPTY;
            let left = if water { Block::WATER } else { Block::AIR };
            state = left.default_state();
        }
        region.set_block(pos, state, 3);
    }

    /// A charge on sculk: it may grow a sensor or a shrieker above it, or decay.
    fn grow(
        &self,
        region: &mut Region<'_>,
        random: &mut impl RandomSource,
        origin: [i32; 3],
        charge: &Charge,
    ) -> i32 {
        let amount = charge.charge;
        if random.next_int_bounded(DECAY_RATE) != 0 {
            return amount;
        }
        let pos = charge.pos;
        let [x, y, z] = std::array::from_fn(|i| f64::from(pos[i]) - f64::from(origin[i]));
        let squared = x * x + y * y + z * z;
        let close = squared < f64::from(NO_GROWTH_RADIUS * NO_GROWTH_RADIUS);
        if !close && self.room_to_grow(region, pos) {
            if random.next_int_bounded(GROWTH_COST) < amount {
                let above = offset_by(pos, [0, 1, 0]);
                let block = if random.next_int_bounded(11) == 0 {
                    let shrieker = Block::SCULK_SHRIEKER.default_state();
                    shrieker
                        .with_property("can_summon", "true")
                        .unwrap_or(shrieker)
                } else {
                    Block::SCULK_SENSOR.default_state()
                };
                let wet = region.block(above).fluid() != blazerod_data::Fluid::EMPTY;
                let block = if wet {
                    block.with_property("waterlogged", "true").unwrap_or(block)
                } else {
                    block
                };
                region.set_block(above, block, 3);
            }
            return (amount - GROWTH_COST).max(0);
        }
        if random.next_int_bounded(EXTRA_DECAY_RATE) != 0 {
            return amount;
        }
        if close {
            return amount - 1;
        }
        let beyond = squared.sqrt() as f32 - NO_GROWTH_RADIUS as f32;
        let reach = 24 - NO_GROWTH_RADIUS;
        let factor = (beyond * beyond / (reach * reach) as f32).min(1.0);
        amount - ((amount as f32 * factor * 0.5) as i32).max(1)
    }

    /// `canPlaceGrowth`: air or a source above, and at most two growths nearby.
    fn room_to_grow(&self, region: &Region<'_>, pos: [i32; 3]) -> bool {
        let above = region.block(offset_by(pos, [0, 1, 0]));
        if !above.air() && !(above.block() == Block::WATER && source(above)) {
            return false;
        }
        let nearby = (-4..=4).flat_map(|x| {
            (0..=2).flat_map(move |y| (-4..=4).map(move |z| offset_by(pos, [x, y, z])))
        });
        let inhibitor = |&at: &[i32; 3]| predicate::in_block_tag(self.inhibitors, region.block(at));
        nearby.filter(inhibitor).nth(2).is_none()
    }

    /// `getValidMovementPos`: the sculk or vein beside `pos`, in a drawn order: the first
    /// vein on ground it can turn, or the last of them.
    fn movement(
        &self,
        region: &Region<'_>,
        random: &mut impl RandomSource,
        origin: [i32; 3],
        pos: [i32; 3],
    ) -> Option<[i32; 3]> {
        // `betweenClosed` of the cube around: `x` first, then `y`, then `z`.
        let mut offsets: Vec<[i32; 3]> = (0..27)
            .map(|i| [i % 3 - 1, i / 3 % 3 - 1, i / 9 - 1])
            .filter(|o| o.contains(&0) && *o != [0; 3])
            .collect();
        shuffle(&mut offsets, random);
        let mut found = None;
        for offset in offsets {
            let beside = offset_by(pos, offset);
            let [x, _, z] = std::array::from_fn(|i| origin[i].wrapping_sub(beside[i]));
            if x * x + z * z > REACH_SQUARED {
                continue;
            }
            let there = region.block(beside);
            if !matches!(there.block(), Block::SCULK | Block::SCULK_VEIN)
                || !unobstructed(region, pos, offset)
            {
                continue;
            }
            found = Some(beside);
            let turns = |face| {
                let under = region.block(step(beside, face));
                has(there, face) && predicate::in_block_tag(self.replaceable, under)
            };
            if there.block() == Block::SCULK_VEIN && (0..6).any(turns) {
                break;
            }
        }
        found
    }
}

/// Where a patch can start: on sculk or a vein, or in air or a water source beside a
/// full block.
fn starts(region: &Region<'_>, origin: [i32; 3]) -> bool {
    let start = region.block(origin);
    match start.block() {
        Block::SCULK | Block::SCULK_VEIN => return true,
        Block::WATER if source(start) => {}
        _ if start.air() => {}
        _ => return false,
    }
    let full = |face| {
        let shape = region.block(step(origin, face)).collision_shape();
        shape == [[0.0, 0.0, 0.0, 1.0, 1.0, 1.0]]
    };
    (0..6).any(full)
}

/// The faces of a vein or of any block with them, as bits.
fn faces(state: BlockState) -> u8 {
    let bits = (0..6)
        .filter(|&face| has(state, face))
        .map(|face| 1 << face);
    bits.sum()
}

/// `SculkVeinBlock.regrow`: a vein with the faces of `facings` which can hold here.
fn regrow(region: &mut Region<'_>, pos: [i32; 3], there: BlockState, facings: u8) -> bool {
    let mut vein = Block::SCULK_VEIN.default_state();
    for (face, (name, _)) in survival::STEPS.iter().enumerate() {
        let next = region.block(step(pos, face));
        if facings & (1 << face) != 0 && survival::can_attach_to(next, face ^ 1) {
            vein = vein.with_property(name, "true").unwrap_or(vein);
        }
    }
    if faces(vein) == 0 {
        return false;
    }
    if there.fluid() != blazerod_data::Fluid::EMPTY {
        vein = vein.with_property("waterlogged", "true").unwrap_or(vein);
    }
    region.set_block(pos, vein, 3);
    true
}

/// `isMovementUnobstructed`: a step across an edge needs one of the two ways around it
/// open.
fn unobstructed(region: &Region<'_>, from: [i32; 3], offset: [i32; 3]) -> bool {
    if offset.iter().filter(|&&along| along != 0).count() == 1 {
        return true;
    }
    // Down or up, north or south, west or east: by axis, `x`, `y`, `z`.
    let towards = [[4, 5], [0, 1], [2, 3]];
    offset.iter().zip(towards).any(|(&along, sides)| {
        let face = sides[usize::from(along > 0)];
        let there = region.block(step(from, face));
        along != 0 && !survival::sturdy(there, face ^ 1, survival::FULL)
    })
}
