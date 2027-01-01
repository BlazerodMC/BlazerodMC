//! The endermen: who looks at them, the anger it rouses, and their teleporting
//! (`Enderman` and the goals of its own).

use blazerod_data::{Block, BlockState, Fluid, Item, SoundEvent};
use blazerod_protocol::BlockPos;
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::clientbound::EntityEvent;
use blazerod_worldgen::random::RandomSource;

use super::super::Game;
use super::super::drops::DEFAULT_PICKUP_DELAY;
use crate::block::can_survive;
use crate::collision::Bounds;
use crate::collision::Collider;
use crate::experience_orb::Follower;
use crate::game::LEVELS;
use crate::game::movement::View;
use crate::inventory::{Slot, item_tagged};
use crate::loot::{Broken, Cause, Tool};
use crate::mob::{Mob, tagged};
use crate::raycast::{clip, clip_colliders, clip_visual};
use crate::world_change::UPDATE_ALL;
use blazerod_world::save::GameType;

/// How straight one must look at it, shared out over the distance.
const CONE: f64 = 0.025;
/// Checks between being looked at and turning (`adjustedTickDelay(5)`), one every other tick.
const ROUSING: u8 = 3;
/// The square of the distance under which one it is watched by makes it leave.
const TOO_CLOSE: f64 = 16.0;
/// The square of the distance beyond which it comes nearer, after this many checks, and
/// within which it freezes while watched.
const FAR: f64 = 256.0;
const PATIENCE: u16 = 15;
/// Ticks for which the daylight lets a new target be.
const CALM: u32 = 600;
/// `LevelEvent.PARTICLES_ENDERMAN_TELEPORT` and `EntityEvent.TELEPORT`.
const PARTICLES: i32 = 2018;
const TELEPORTED: i8 = 46;
/// How often it tries to get out of the way of a projectile.
const TRIES: u32 = 64;
/// The odds at each check of setting a block down, and of taking one up (`reducedTickDelay`).
const LEAVES: i32 = 1000;
const TAKES: i32 = 10;

impl Game {
    /// Once every other tick for each enderman, as its goals are asked.
    pub(in crate::game) fn tend_endermen(&mut self) {
        let due: Vec<i32> = self
            .mobs()
            .iter()
            .filter(|mob| mob.is_enderman() && !mob.dead() && !mob.no_ai)
            .filter(|mob| (self.time + i64::from(mob.id)).rem_euclid(2) == 0)
            .map(|mob| mob.id)
            .collect();
        if due.is_empty() {
            return;
        }
        let players = self.followers();
        for id in due {
            self.tend_enderman(id, &players);
            self.daylight_enderman(id);
            self.meddle(id);
        }
    }

    /// `isBeingStaredBy`: no disguise on the head, the eyes on its eyes, and nothing between.
    fn stares(&self, mob: &Mob, player: &Follower) -> bool {
        let Some(playing) = self.players.get(&player.id) else {
            return false;
        };
        let head = playing.player.equipment_slot(5);
        if let Some(Slot::Stack(stack)) = playing.player.inventory().slots.get(head)
            && item_tagged(stack.kind.item, "minecraft:gaze_disguise_equipment")
        {
            return false;
        }
        let [x, y, z] = player.position;
        let eyes = [x, y + player.eye_height, z];
        let [x, y, z] = mob.position;
        let theirs = [x, y + mob.eye_height(), z];
        let toward: [f64; 3] = std::array::from_fn(|i| theirs[i] - eyes[i]);
        let far = toward.iter().map(|c| c * c).sum::<f64>().sqrt();
        let (yaw, pitch) = (
            f64::from(player.yaw).to_radians(),
            f64::from(playing.player.pitch).to_radians(),
        );
        let look = [
            -yaw.sin() * pitch.cos(),
            -pitch.sin(),
            yaw.cos() * pitch.cos(),
        ];
        let straight: f64 = (0..3).map(|i| look[i] * toward[i] / far).sum();
        straight > 1.0 - CONE / far && clip_visual(&View::new(&self.chunks), eyes, theirs).is_none()
    }

    /// Whether the player looks at it, or is whom it is angry at: enough to turn on them.
    fn rouses(&self, mob: &Mob, player: &Follower) -> bool {
        player.attackable
            && (self.stares(mob, player) || mob.anger.angry && mob.anger.id == Some(player.id))
    }

    /// The nearest player who rouses it, within its range and in its sight.
    fn rousing_player(&self, mob: &Mob, players: &[Follower]) -> Option<i32> {
        let [x, y, z] = mob.position;
        let eyes = [x, y + mob.eye_height(), z];
        let view = View::new(&self.chunks);
        let range = mob.follow_range();
        let squared =
            |at: [f64; 3]| -> f64 { (0..3).map(|i| (at[i] - mob.position[i]).powi(2)).sum() };
        players
            .iter()
            .filter(|one| {
                let far = (range * one.visibility).max(2.0);
                squared(one.position) <= far * far && self.rouses(mob, one)
            })
            .filter(|one| {
                let [x, y, z] = one.position;
                clip_colliders(&view, eyes, [x, y + one.eye_height, z]).is_none()
            })
            .min_by(|a, b| squared(a.position).total_cmp(&squared(b.position)))
            .map(|one| one.id)
    }

    fn tend_enderman(&mut self, id: i32, players: &[Follower]) {
        let Some(mob) = self.mobs().get(id) else {
            return;
        };
        let of = |id: i32| players.iter().find(|one| one.id == id);
        let mut state = mob.enderman.clone();
        let mut target = mob.hunt.target;
        let mut leaves = false;
        let mut closes = None;
        let mut looks = None;
        if state.target != target {
            if target.is_none() {
                state.stared_at = false;
            }
            // `setTarget(null)` sets the time of the change back to nothing.
            let since = if target.is_some() { mob.ticks } else { 0 };
            (state.target, state.since) = (target, since);
        }
        state.watched = false;
        if let Some(player) = target.and_then(of) {
            state.rousing = None;
            let far: f64 = (0..3)
                .map(|i| (player.position[i] - mob.position[i]).powi(2))
                .sum();
            if self.stares(mob, player) {
                state.watched = far <= FAR;
                leaves = far < TOO_CLOSE;
                state.far = 0;
            } else if far > FAR {
                if state.far >= PATIENCE {
                    closes = Some(*player);
                } else {
                    state.far += 1;
                }
            }
        } else {
            // A player who looks at it comes before the endermite it is after.
            let roused = match state.rousing {
                Some((by, left)) => of(by)
                    .filter(|one| self.rouses(mob, one))
                    .map(|_| (by, left)),
                None => self.rousing_player(mob, players).map(|by| {
                    state.stared_at = true;
                    (by, ROUSING)
                }),
            };
            state.rousing = None;
            match roused {
                Some((by, 0 | 1)) => {
                    target = Some(by);
                    (state.target, state.since, state.far) = (target, mob.ticks, 0);
                }
                Some((by, left)) => {
                    looks = of(by).map(|one| {
                        let [x, y, z] = one.position;
                        [x, y + one.eye_height, z]
                    });
                    state.rousing = Some((by, left - 1));
                }
                None => state.stared_at = false,
            }
        }
        let Some(mob) = self.entities.store.get_mut::<Mob>(id) else {
            return;
        };
        if let Some(at) = looks {
            mob.control.look_at(at);
        }
        mob.turn_on(target);
        mob.enderman = state;
        if leaves {
            self.teleport_away(id);
        } else if let Some(player) = closes
            && self.teleport_towards(id, &player)
            && let Some(mob) = self.entities.store.get_mut::<Mob>(id)
        {
            mob.enderman.far = 0;
        }
    }

    /// `customServerAiStep`: under the sky by day it loses interest and leaves.
    fn daylight_enderman(&mut self, id: i32) {
        let Some(mob) = self.mobs().get(id) else {
            return;
        };
        // `isBrightOutside`: never where the time stands still, as in the End.
        let bright = LEVELS[self.dimension] == "minecraft:overworld" && !self.is_dark();
        if mob.ticks < mob.enderman.since + CALM || !bright {
            return;
        }
        let (glow, open) = self.sunlight_on(mob);
        if glow <= 0.5 || !open {
            return;
        }
        // Asked every other tick here: twice the chance.
        if self.entities.random.next_float() * 30.0 >= (glow - 0.4) * 4.0 {
            return;
        }
        if let Some(mob) = self.entities.store.get_mut::<Mob>(id) {
            mob.forget_target();
            mob.anger.targeted = false;
        }
        self.teleport_away(id);
    }

    /// `EndermanLeaveBlockGoal` and `EndermanTakeBlockGoal`, when `mob_griefing` lets it.
    fn meddle(&mut self, id: i32) {
        if !self.game_rules.values.mob_griefing {
            return;
        }
        let Some(mob) = self.entities.store.get_mut::<Mob>(id) else {
            return;
        };
        let (carried, [x, y, z]) = (mob.enderman.carried, mob.position);
        let random = &mut mob.ai.random;
        let one_in = if carried.is_some() { LEAVES } else { TAKES };
        if random.next_int_bounded(one_in) != 0 {
            return;
        }
        // Where: `wide` blocks about it, and `high` up from its feet.
        let (wide, high) = match carried {
            Some(_) => (2.0, 2.0),
            None => (4.0, 3.0),
        };
        let at = [
            x - wide / 2.0 + random.next_double() * wide,
            y + random.next_double() * high,
            z - wide / 2.0 + random.next_double() * wide,
        ]
        .map(|c| c.floor() as i32);
        match carried {
            Some(state) => {
                self.leave_block(id, at, state);
            }
            None => {
                self.take_block(id, at);
            }
        }
    }

    /// Takes the block at `at`, if it may be carried and nothing is before it.
    pub(super) fn take_block(&mut self, id: i32, at: [i32; 3]) -> bool {
        let Some(mob) = self.mobs().get(id) else {
            return false;
        };
        let [x, _, z] = mob.position.map(|c| c.floor());
        let middle = at.map(|c| f64::from(c) + 0.5);
        let from = [x + 0.5, middle[1], z + 0.5];
        let view = View::new(&self.chunks);
        let state = view.state(at);
        // Straight from over its feet. A line which meets nothing ends in the cell aimed at,
        // which then counts too: a mushroom's outline lies under it.
        let reached = clip(&view, from, middle, false).is_none_or(|hit| hit.pos == at);
        if !reached || !tagged(state.block(), "minecraft:enderman_holdable") {
            return false;
        }
        self.chunks
            .change_block(at, Block::AIR.default_state(), UPDATE_ALL);
        if let Some(mob) = self.entities.store.get_mut::<Mob>(id) {
            mob.enderman.carried = Some(state.block().default_state());
        }
        // It counts for no cap from now on.
        self.entity_moved(id);
        true
    }

    /// Sets what it carries down at `at`: in air, on a whole block, where it can stay and
    /// nobody is.
    pub(super) fn leave_block(&mut self, id: i32, at: [i32; 3], carried: BlockState) -> bool {
        let [x, y, z] = at;
        let Some(heights) = self.chunks.heights(at) else {
            return false;
        };
        let state = self.chunks.shaped_by_neighbors(at, carried);
        let view = View::new(&self.chunks);
        let below = view.state([x, y - 1, z]);
        let whole = matches!(below.collision_shape(), [[0.0, 0.0, 0.0, 1.0, 1.0, 1.0]]);
        let min = at.map(f64::from);
        let cell = Bounds {
            min,
            max: min.map(|c| c + 1.0),
        };
        if !view.state(at).air()
            || below.block() == Block::BEDROCK
            || !whole
            || !can_survive(&view, heights, at, state)
            || self.entities.store.anything_in(cell, id)
            // A player, who is not in the store: a spectator is nobody.
            || self.players.values().any(|one| {
                let seen = one.player.game_mode != GameType::Spectator && !one.death.buried;
                let body = one.size().bounds(one.player.position);
                seen && (0..3).all(|a| body.min[a] < cell.max[a] && body.max[a] > cell.min[a])
            })
        {
            return false;
        }
        self.chunks.change_block(at, state, UPDATE_ALL);
        if let Some(mob) = self.entities.store.get_mut::<Mob>(id) {
            mob.enderman.carried = None;
        }
        self.entity_moved(id);
        true
    }

    /// `dropCustomDeathLoot`: what a tool with silk touch gets of the block it carried.
    pub(super) fn drop_carried_block(&mut self, id: i32, at: [f64; 3]) {
        let Some(state) = self.mobs().get(id).and_then(|mob| mob.enderman.carried) else {
            return;
        };
        let tool = Tool {
            item: Item::DIAMOND_AXE,
            enchantments: &[("minecraft:silk_touch", 1)],
        };
        let broken = Broken {
            state,
            cause: Cause::Player(tool),
            correct_tool: true,
            above: None,
            below: None,
        };
        let [x, y, z] = at.map(|c| c.floor() as i32);
        for stack in self.rolled_stacks(BlockPos { x, y, z }, &broken, None) {
            let mut item = self.new_item(at, stack);
            item.pickup_delay = DEFAULT_PICKUP_DELAY;
            self.add_item(item);
        }
    }

    /// `teleport`: anywhere within 32 blocks, 32 down to 31 up.
    pub(super) fn teleport_away(&mut self, id: i32) -> bool {
        let Some(mob) = self.entities.store.get_mut::<Mob>(id) else {
            return false;
        };
        let [x, y, z] = mob.position;
        let random = &mut mob.ai.random;
        let to = [
            x + (random.next_double() - 0.5) * 64.0,
            y + f64::from(random.next_int_bounded(64) - 32),
            z + (random.next_double() - 0.5) * 64.0,
        ];
        self.teleport_enderman(id, to)
    }

    /// `teleportTowards`: some sixteen blocks nearer to the player.
    fn teleport_towards(&mut self, id: i32, player: &Follower) -> bool {
        let Some(mob) = self.entities.store.get_mut::<Mob>(id) else {
            return false;
        };
        let [x, y, z] = mob.position;
        let [px, py, pz] = player.position;
        let middle = y + f64::from(mob.dimensions()[1]) * 0.5;
        let away = [x - px, middle - (py + player.eye_height), z - pz];
        let length = away.iter().map(|c| c * c).sum::<f64>().sqrt();
        let [dx, dy, dz] = away.map(|c| c / length);
        let random = &mut mob.ai.random;
        let to = [
            x + (random.next_double() - 0.5) * 8.0 - dx * 16.0,
            y + f64::from(random.next_int_bounded(16) - 8) - dy * 16.0,
            z + (random.next_double() - 0.5) * 8.0 - dz * 16.0,
        ];
        self.teleport_enderman(id, to)
    }

    /// A projectile never reaches it: it leaves, as long as it finds somewhere.
    pub(super) fn dodge(&mut self, id: i32) {
        for _ in 0..TRIES {
            if self.teleport_away(id) {
                return;
            }
        }
    }

    /// `randomTeleport`: down from the place to the first block which stops a body, and there
    /// if the ground is allowed, nothing is in the way, and no water is under its feet.
    pub(super) fn teleport_enderman(&mut self, id: i32, [x, y, z]: [f64; 3]) -> bool {
        // Neither a passenger nor the dead go anywhere.
        let may = |mob: &Mob| mob.vehicle.is_none() && !mob.dead();
        if !self.mobs().get(id).is_some_and(may) {
            return false;
        }
        // `clampVec3ToBound`: never past the world border.
        let [west, north, east, south] = self.border.edges();
        let short = f64::from(1.0e-5_f32);
        let (x, z) = (x.clamp(west, east - short), z.clamp(north, south - short));
        let cell = |c: f64| c.floor() as i32;
        let (bx, mut by, bz) = (cell(x), cell(y), cell(z));
        if self
            .chunks
            .get(blazerod_world::ChunkPos {
                x: bx >> 4,
                z: bz >> 4,
            })
            .is_none()
        {
            return false;
        }
        let min = self.min_y();
        let mut y = y;
        let ground: BlockState = loop {
            if by <= min {
                return false;
            }
            by -= 1;
            let state = View::new(&self.chunks).state([bx, by, bz]);
            if tagged(state.block(), "minecraft:entities_can_teleport_to") {
                break state;
            }
            y -= 1.0;
        };
        let forbidden =
            |state: BlockState| tagged(state.block(), "minecraft:enderman_does_not_teleport_to");
        let Some(mob) = self.mobs().get(id) else {
            return false;
        };
        let mut body = mob.body.clone();
        let from = mob.position;
        body.position = [x, y, z];
        let bounds = body.bounds();
        let view = View::new(&self.chunks);
        if forbidden(ground) || Collider::default().touches(&view, body.mover(), bounds) {
            return false;
        }
        let span = |a: usize| cell(bounds.min[a])..=cell(bounds.max[a] - 1.0e-7);
        let mut inside =
            span(0).flat_map(|x| span(1).flat_map(move |y| span(2).map(move |z| [x, y, z])));
        let spoiled = inside.any(|at| {
            let state = view.state(at);
            state.fluid() != Fluid::EMPTY || forbidden(state)
        });
        if spoiled || view.state([bx, cell(y) - 1, bz]).fluid() == Fluid::WATER {
            return false;
        }
        let Some(mob) = self.entities.store.get_mut::<Mob>(id) else {
            return false;
        };
        mob.set_down_at([x, y, z]);
        self.entity_moved(id);
        self.show_teleport(id, from, [x, y, z]);
        true
    }

    fn show_teleport(&mut self, id: i32, from: [f64; 3], to: [f64; 3]) {
        let event = EntityEvent {
            entity_id: id,
            event: TELEPORTED,
        };
        self.send_to_viewers(id, &Clientbound::EntityEvent(event));
        let cell = |at: [f64; 3]| at.map(|c| c.floor() as i32);
        let (old, new) = (cell(from), cell(to));
        let part = |a: usize| ((new[a] - old[a]).clamp(-127, 127) + 127) & 0xFF;
        self.level_event(PARTICLES, old, part(0) << 16 | part(1) << 8 | part(2));
        let Some(mob) = self.mobs().get(id) else {
            return;
        };
        let source = mob.species.category.sound_source();
        let sound = i32::from(SoundEvent::ENTITY_ENDERMAN_TELEPORT.id());
        for at in [from, to] {
            self.creature_sound(id, at, sound, source, (1.0, 1.0));
        }
    }
}
