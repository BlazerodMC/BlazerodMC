//! What the blocks a player is in or stands on do to them (`Entity.applyEffectsFromBlocks`), and
//! the fire this leaves on them (`Entity.baseTick`).

use blazerod_data::recipes::UNLOCKED_IN_WATER;
use std::collections::HashSet;

use super::posture::Size;
use super::traversal::{enters, intersected};
use crate::collision::bounded;
use blazerod_data::{Block, BlockState, SoundEvent};
use blazerod_protocol::BlockPos;
use blazerod_world::save::GameType;
use blazerod_worldgen::random::RandomSource;

use super::damage::tagged;
use super::movement::{Movement, View};
use super::{Game, Playing};
use crate::entity_data::SHIFT;
use crate::fluid::Liquid;
use crate::world_change::UPDATE_ALL;

/// `FLAG_ONFIRE` of the shared flags.
pub(super) const ON_FIRE: u8 = 1 << 0;
/// `Player.getFireImmuneTicks`: how long fire must be stood in before one catches.
const IMMUNE_TICKS: i32 = 20;
/// `igniteForSeconds` of fire and of lava, in ticks.
const FIRE_IGNITES: i32 = 160;
const LAVA_IGNITES: i32 = 300;
/// The steps the axes of one movement share (`checkInsideBlocks`).
const STEPS: i64 = 16;
/// The squared distance beyond which the position is not where the movements ended.
const APART: f64 = 9.999_999_4e-11_f32 as f64;
/// What the box of a player is deflated by.
const DEFLATE: f64 = 1.0e-5;

/// The game rules which spare a player some damage.
#[derive(Debug, Clone, Copy)]
pub(super) struct DamageRules {
    fire: bool,
    fall: bool,
    drowning: bool,
    freeze: bool,
}

impl Default for DamageRules {
    fn default() -> Self {
        Self {
            fire: true,
            fall: true,
            drowning: true,
            freeze: true,
        }
    }
}

impl DamageRules {
    pub(super) fn spares(self, kind: u16) -> bool {
        !self.fire && tagged(kind, "minecraft:is_fire")
            || !self.fall && tagged(kind, "minecraft:is_fall")
            || !self.drowning && tagged(kind, "minecraft:is_drowning")
            || !self.freeze && tagged(kind, "minecraft:is_freezing")
    }
}

/// What the cells a player went through hold.
#[derive(Default)]
struct Touched {
    cactus: bool,
    /// A water block, still or flowing: not a block which holds water.
    water: bool,
    berries: bool,
    campfire: Option<f32>,
    fire: Option<f32>,
    /// The fluid, which is what `isInLava` looks at.
    lava: bool,
    lava_cauldron: bool,
    /// The last group of cells where something set alight, and where something put out:
    /// cells reached in a row at the same step act together.
    ignited: Option<u32>,
    quenched: Option<u32>,
    /// The cauldrons and the powder snow which put a fire out.
    cauldrons: Vec<[i32; 3]>,
    snow: Vec<[i32; 3]>,
}

fn property(state: BlockState, name: &str) -> Option<&'static str> {
    state.properties().find(|p| p.0 == name).map(|p| p.1)
}

impl Touched {
    fn block(&mut self, state: BlockState, at: [i32; 3], now: Option<u32>) {
        match state.block() {
            Block::FIRE | Block::SOUL_FIRE | Block::LAVA_CAULDRON => {
                self.ignited = self.ignited.max(now);
            }
            Block::WATER_CAULDRON | Block::POWDER_SNOW_CAULDRON | Block::POWDER_SNOW => {
                self.quenched = self.quenched.max(now);
            }
            _ => {}
        }
        let lit = property(state, "lit") == Some("true");
        match state.block() {
            Block::CACTUS => self.cactus = true,
            Block::WATER => self.water = true,
            Block::SWEET_BERRY_BUSH => self.berries |= property(state, "age") != Some("0"),
            Block::CAMPFIRE if lit => self.campfire = self.campfire.or(Some(1.0)),
            Block::SOUL_CAMPFIRE if lit => self.campfire = Some(2.0),
            Block::FIRE => self.fire = self.fire.or(Some(1.0)),
            Block::SOUL_FIRE => self.fire = Some(2.0),
            Block::LAVA_CAULDRON => self.lava_cauldron = true,
            Block::WATER_CAULDRON | Block::POWDER_SNOW_CAULDRON => self.cauldrons.push(at),
            Block::POWDER_SNOW => self.snow.push(at),
            _ => {}
        }
    }
}

/// Whether it is lava, still or flowing, rather than water.
pub(super) fn lava(liquid: Liquid) -> bool {
    liquid.fluid.name().ends_with("lava")
}

/// The fluid of the cell if it reaches above `height`.
pub(super) fn liquid_over(view: &View, at: [i32; 3], height: f64) -> Option<Liquid> {
    let liquid = Liquid::of(view.state(at))?;
    let top = f64::from(at[1]) + f64::from(surface(view, at, liquid));
    (height < top).then_some(liquid)
}

/// `FluidState.getHeight`: full below the same fluid.
fn surface(view: &View, [x, y, z]: [i32; 3], liquid: Liquid) -> f32 {
    let above = view.state([x, y + 1, z]);
    let full = Liquid::of(above).is_some_and(|above| lava(above) == lava(liquid));
    if full {
        1.0
    } else {
        f32::from(liquid.amount) / 9.0
    }
}

/// What the box of a player of `size` goes through along `movements`, as
/// `checkInsideBlocks`: each cell once, when first entered, [`STEPS`] steps a movement.
fn touched(view: &View, movements: &[Movement], size: Size) -> Touched {
    let mut walk = Walk {
        view,
        size,
        touched: Touched::default(),
        seen: HashSet::new(),
        group: 0,
        step: None,
    };
    for &Movement { from, to, order } in movements {
        let delta: [f64; 3] = std::array::from_fn(|i| to[i] - from[i]);
        let mut left = STEPS;
        match order {
            Some(order) if delta != [0.0; 3] => {
                let mut at = from;
                for axis in order {
                    if delta[axis] != 0.0 {
                        let mut next = at;
                        next[axis] += delta[axis];
                        left -= walk.part(at, next, left);
                        at = next;
                    }
                }
            }
            _ => left -= walk.part(from, to, STEPS),
        }
        // With none left, the box where the movement ends is still looked at.
        if left <= 0 {
            walk.part(to, to, 1);
        }
    }
    walk.touched
}

/// The traversal of the movements of a tick.
struct Walk<'a, 'chunks> {
    view: &'a View<'chunks>,
    size: Size,
    touched: Touched,
    seen: HashSet<[i32; 3]>,
    /// The group of cells under way, and its step.
    group: u32,
    step: Option<u32>,
}

impl Walk<'_, '_> {
    /// One straight part, `most` steps of it at most. The steps it took.
    fn part(&mut self, from: [f64; 3], to: [f64; 3], most: i64) -> i64 {
        let movement: [f64; 3] = std::array::from_fn(|i| to[i] - from[i]);
        // What no packet can carry is not traversed.
        let movement = if bounded(movement) == movement {
            movement
        } else {
            [0.0; 3]
        };
        let mut at_target = self.size.bounds(to);
        at_target.min = at_target.min.map(|c| c + DEFLATE);
        at_target.max = at_target.max.map(|c| c - DEFLATE);
        // The full box at the start, against which a fluid is judged.
        let swept = self.size.bounds(from);
        let half: [f64; 3] = std::array::from_fn(|i| (swept.max[i] - swept.min[i]) * 0.5 - 1.0e-7);
        let center: [f64; 3] = std::array::from_fn(|i| swept.min[i] + half[i]);
        let end: [f64; 3] = std::array::from_fn(|i| center[i] + movement[i]);
        // The cells of this part, each counted at the first step which reaches it.
        let mut own = HashSet::new();
        let mut last = 0;
        intersected(movement, at_target, &mut |at, step| {
            if i64::from(step) >= most || !own.insert(at) {
                return;
            }
            last = step;
            let view = self.view;
            let state = view.state(at);
            if state.block() == Block::AIR || !self.seen.insert(at) {
                return;
            }
            if self.step != Some(step) {
                self.step = Some(step);
                self.group += 1;
            }
            let liquid = Liquid::of(state).filter(|&liquid| {
                let corner = at.map(f64::from);
                let top = corner[1] + f64::from(surface(view, at, liquid));
                let far = [corner[0] + 1.0, top, corner[2] + 1.0];
                let min: [f64; 3] = std::array::from_fn(|i| corner[i] - half[i]);
                let max: [f64; 3] = std::array::from_fn(|i| far[i] + half[i]);
                let holds = |p: [f64; 3]| (0..3).all(|i| p[i] >= min[i] && p[i] < max[i]);
                holds(center) || holds(end) || enters(center, end, min, max).is_some()
            });
            // Every block which acts here does so over its whole cell; a fluid only up to its
            // surface.
            let now = Some(self.group);
            self.touched.block(state, at, now);
            match liquid {
                Some(liquid) if lava(liquid) => {
                    self.touched.lava = true;
                    self.touched.ignited = self.touched.ignited.max(now);
                }
                Some(_) => self.touched.quenched = self.touched.quenched.max(now),
                None => {}
            }
        });
        i64::from(last) + 1
    }
}

impl Playing {
    /// `setRemainingFireTicks`: an invulnerable player hardly burns.
    pub(super) fn set_fire(&mut self, ticks: i32) {
        let most = if self.player.abilities.invulnerable {
            1
        } else {
            i32::MAX
        };
        self.player.fire_ticks = ticks.min(most);
    }

    /// `clearFire` and the flame flag, as `die` does.
    pub(super) fn clear_fire(&mut self) {
        self.player.fire_ticks = self.player.fire_ticks.min(0);
        self.body.data.set_flag(ON_FIRE, false);
    }

    /// `LivingEntity.igniteForTicks`: shortened by what is worn.
    pub(super) fn ignite(&mut self, ticks: i32) {
        self.set_frozen(0);
        let time = self.player.burning_time;
        let ticks = (f64::from(ticks) * time).ceil() as i32;
        if self.player.fire_ticks < ticks {
            self.set_fire(ticks);
        }
    }
}

impl Game {
    /// The game rules `fire_damage`, `fall_damage`, `drowning_damage` and `freeze_damage`.
    pub fn set_damage_rules(&mut self, fire: bool, fall: bool, drowning: bool, freeze: bool) {
        self.damage_rules = DamageRules {
            fire,
            fall,
            drowning,
            freeze,
        };
    }

    pub(super) fn tick_hazards(&mut self) {
        for id in self.ids() {
            self.tick_hazards_of(id);
        }
    }

    fn tick_hazards_of(&mut self, id: i32) {
        let Some(playing) = self.players.get_mut(&id) else {
            return;
        };
        let at = playing.player.position;
        let from = playing.damage.last_at.replace(at).unwrap_or(at);
        let mut paths = std::mem::take(&mut playing.travel.paths);
        playing.damage.extinguished = playing.damage.extinguished.saturating_sub(1);
        if playing.waits_for_terrain(&self.chunks)
            || !playing.client_loaded()
            || playing.player.health <= 0.0
        {
            return;
        }
        let spectator = playing.player.game_mode == GameType::Spectator;
        let size = playing.size();
        let view = View::new(&self.chunks);
        let in_lava = touched(&view, &[Movement::straight(at, at)], size).lava;
        // Without a movement, from where they were to where they are; else from where the
        // movements ended, if that is elsewhere.
        let apart = |end: [f64; 3]| (0..3).map(|i| (end[i] - at[i]).powi(2)).sum::<f64>() > APART;
        match paths.last() {
            None => paths.push(Movement::straight(from, at)),
            Some(&Movement { to, .. }) if apart(to) => paths.push(Movement::straight(to, at)),
            Some(_) => {}
        }
        let burns = playing.player.fire_ticks;
        if burns > 0 {
            playing.set_fire(burns - 1);
            if burns % 20 == 0 && !in_lava {
                self.hurt(id, "minecraft:on_fire", 1.0);
            }
        }
        self.fall_out_of_world(id);
        self.breathe(id);
        // A spectator burns out, and no block acts on them.
        let in_powder_snow = !spectator && self.blocks_on(id, from, &paths, size);
        self.thaw(id, in_powder_snow);
        if let Some(playing) = self.players.get_mut(&id) {
            let burning = playing.player.fire_ticks > 0;
            if playing.body.data.flag(ON_FIRE) != burning {
                playing.body.data.set_flag(ON_FIRE, burning);
            }
        }
    }

    /// `applyEffectsFromBlocks`: the block stood on, then those gone through since `from`.
    /// Whether they were in powder snow.
    fn blocks_on(&mut self, id: i32, from: [f64; 3], paths: &[Movement], size: Size) -> bool {
        let Some(playing) = self.players.get(&id) else {
            return false;
        };
        let player = &playing.player;
        let at @ [x, y, z] = player.position;
        let sneaking = playing.body.data.flag(SHIFT);
        let view = View::new(&self.chunks);
        // The block which carries, at an edge not the one under the centre (`getOnPos`).
        let under = view.state(playing.on_block(0.2, [x, y, z])).block();
        let magma = player.on_ground && !sneaking && under == Block::MAGMA_BLOCK;
        let went = touched(&view, paths, size);
        // `isInRain`: at the feet or at the head.
        let feet = [x, y, z].map(|v| v.floor() as i32);
        let head = [
            feet[0],
            (y + f64::from(size.height)).floor() as i32,
            feet[2],
        ];
        let rained_on = self.is_raining_at(feet) || self.is_raining_at(head);
        let before = player.fire_ticks;
        if magma {
            self.hurt(id, "minecraft:hot_floor", 1.0);
        }
        // In the order of vanilla: freeze, then what clears it, then what sets alight.
        let in_powder_snow = !went.snow.is_empty();
        if let Some(playing) = self.players.get_mut(&id) {
            // `CriteriaTriggers.ENTER_BLOCK`: the boats.
            if went.water {
                playing.earn_recipes(UNLOCKED_IN_WATER.to_vec());
            }
            if in_powder_snow {
                playing.freeze();
            }
            if went.fire.is_some() || went.lava || went.lava_cauldron {
                playing.set_frozen(0);
            }
        }
        if went.cactus {
            self.hurt(id, "minecraft:cactus", 1.0);
        }
        let walked = (at[0] - from[0]).abs() >= 0.003 || (at[2] - from[2]).abs() >= 0.003;
        if went.berries && walked {
            self.hurt(id, "minecraft:sweet_berry_bush", 1.0);
        }
        if let Some(damage) = went.campfire {
            self.hurt(id, "minecraft:campfire", damage);
        }
        if let Some(damage) = went.fire {
            self.fire_ignite(id);
            self.hurt(id, "minecraft:in_fire", damage);
        }
        if went.lava || went.lava_cauldron {
            self.lava(id);
        }
        let random = &mut self.entities.random;
        let pitch = 1.6 + (random.next_float() - random.next_float()) * 0.4;
        let Some(playing) = self.players.get_mut(&id) else {
            return false;
        };
        // What killed them may have set them on fire afterwards.
        if playing.player.health <= 0.0 {
            playing.clear_fire();
            return false;
        }
        let burning = playing.player.fire_ticks > 0;
        // Rain puts out whatever set alight; else what set alight after the last thing which
        // puts out wins, as step by step.
        if rained_on || (went.quenched.is_some() && went.quenched >= went.ignited) {
            playing.player.fire_ticks = playing.player.fire_ticks.min(0);
        }
        let ticks = playing.player.fire_ticks;
        let put_out = before > 0 && ticks <= 0 && playing.damage.extinguished == 0;
        if put_out {
            playing.damage.extinguished = IMMUNE_TICKS as u32;
        }
        // Not on fire and not set on fire by this tick: the immunity starts over.
        if ticks <= 0 && ticks <= before {
            playing.set_fire(-IMMUNE_TICKS);
        }
        if put_out {
            let at = playing.player.position;
            let sound = i32::from(SoundEvent::ENTITY_GENERIC_EXTINGUISH_FIRE.id());
            self.play_sound(None, at, sound, super::eating::PLAYERS_SOURCE, 0.7, pitch);
        }
        if burning {
            self.spend(id, went);
        }
        in_powder_snow
    }

    /// What putting out a player costs: a level of the cauldron, the whole powder snow. Nothing
    /// where they may not interact (`mayInteract`), though the fire goes out all the same.
    fn spend(&mut self, id: i32, mut went: Touched) {
        let Some(playing) = self.players.get(&id) else {
            return;
        };
        let free = |&[x, y, z]: &[i32; 3]| !self.protected(playing, BlockPos { x, y, z });
        went.cauldrons.retain(free);
        went.snow.retain(free);
        for &at in &went.cauldrons {
            self.lower_cauldron(at);
        }
        for &at in &went.snow {
            self.melt_snow(at);
        }
    }

    /// What a fire put out takes from a cauldron: a level.
    pub(super) fn lower_cauldron(&mut self, at: [i32; 3]) {
        let state = View::new(&self.chunks).state(at);
        let lower = match property(state, "level") {
            Some("2") => state.with_property("level", "1"),
            Some("3") => state.with_property("level", "2"),
            Some("1") => Some(Block::CAULDRON.default_state()),
            _ => None,
        };
        // Powder snow becomes water once it has put a fire out.
        let water = Block::WATER_CAULDRON.default_state();
        let lower = match (lower, state.block()) {
            (Some(lower), Block::POWDER_SNOW_CAULDRON) if lower.block() != Block::CAULDRON => {
                property(lower, "level").and_then(|level| water.with_property("level", level))
            }
            (lower, _) => lower,
        };
        if let Some(lower) = lower {
            self.chunks.change_block(at, lower, UPDATE_ALL);
        }
    }

    /// Powder snow which has put a fire out breaks.
    pub(super) fn melt_snow(&mut self, at: [i32; 3]) {
        let state = View::new(&self.chunks).state(at);
        let air = Block::AIR.default_state();
        if state.block() == Block::POWDER_SNOW && self.chunks.change_block(at, air, UPDATE_ALL) {
            // The particles and the sound of a broken block.
            self.level_event(2001, at, i32::from(state.id()));
        }
    }

    /// `BaseFireBlock.fireIgnite` of a player.
    fn fire_ignite(&mut self, id: i32) {
        let added = 1 + self.entities.random.next_int_bounded(2);
        let Some(playing) = self.players.get_mut(&id) else {
            return;
        };
        let ticks = playing.player.fire_ticks;
        let next = ticks.saturating_add(if ticks < 0 { 1 } else { added });
        playing.set_fire(next);
        if playing.player.fire_ticks >= 0 {
            playing.ignite(FIRE_IGNITES);
        }
    }

    /// `Entity.lavaIgnite`, then `lavaHurt`.
    fn lava(&mut self, id: i32) {
        let Some(playing) = self.players.get_mut(&id) else {
            return;
        };
        playing.ignite(LAVA_IGNITES);
        if self.hurt(id, "minecraft:lava", 4.0)
            && let Some(at) = self.players.get(&id).map(|p| p.player.position)
        {
            let pitch = 2.0 + self.entities.random.next_float() * 0.4;
            let sound = i32::from(SoundEvent::ENTITY_GENERIC_BURN.id());
            self.play_sound(None, at, sound, super::eating::PLAYERS_SOURCE, 0.4, pitch);
        }
    }
}

#[cfg(test)]
mod tests;
