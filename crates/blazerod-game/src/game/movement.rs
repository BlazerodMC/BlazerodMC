//! Movement validation. Observable rules (`ServerGamePacketListenerImpl`, `Entity.move`):
//! - the client proposes, the server replays the path against the blocks and compares;
//! - a jump too long for the number of packets in the tick is canceled before any computation;
//! - a horizontal difference of more than a quarter block from the simulation (except creative and
//!   spectator), or entering a block that was not being touched, sends the player back to the
//!   start;
//! - leaving the ground upward is a jump, whose velocity is added to the one the server keeps; on
//!   every tick it makes it fall, drag and bump, without moving the player;
//! - while a teleport is not confirmed, only the rotation is taken.
//!
//! A chunk requested but not arrived obstructs nothing, as in vanilla.
//!
//! Not simulated: movement in fluids, what blocks do to those passing through them (cobwebs, honey,
//! bubble columns), the `elytra_movement_check` rule, beds, pushing
//! between entities.

use std::cell::Cell;
use std::sync::LazyLock;

use blazerod_data::synced;
use blazerod_data::{Block, BlockState, CustomStat, Item, MobEffect};
use blazerod_protocol::play::clientbound::{self as packets};
use blazerod_protocol::play::entity::Pose;
use blazerod_protocol::play::{Clientbound, Vec3};
use blazerod_protocol::{BlockPos, VarInt};
use blazerod_world::ChunkPos;
use blazerod_world::save::GameType;

use super::damage::Landing;
use super::effects::jump_boost;
use super::gliding::{crash, glide};
use super::posture::{Size, Touched, size};
use super::travel;
use super::{Game, Input, InvalidMovement, Playing, wrap_degrees};
use crate::block::Direction;
use crate::collision::Parts;
use crate::collision::{BlockView, Bounds, Collider, Mover, bounded};
use crate::entity_data::{SHIFT, SPRINT, SWIMMING};
use crate::inventory::BUILD_BUDGET;
use crate::inventory::Creative;
use crate::loaded_chunks::poi::{Around, Occupancy};
use crate::loaded_chunks::{LoadedChunk, LoadedChunks};
use crate::mob::tagged as block_tagged;
use crate::player::FEET_SLOT;

/// Per packet, the square of the tolerated distance beyond the velocity.
const TOO_FAST: f32 = 100.0;
const TOO_FAST_GLIDING: f32 = 300.0;
/// Beyond that, the packets of a tick only count as one.
const BURST: u32 = 5;
/// Square of the horizontal difference tolerated from the simulation.
const TOO_FAR: f64 = 0.0625;
/// A player's `step_height`.
const STEP: f32 = 0.6;
/// The `gravity` attribute.
const GRAVITY: f64 = 0.08;
// The cost of movements (#369), counted in block cells to read in the worst case ([`cost`]) and not
// on what is actually read: it does not depend on the world.
/// Beyond that, a player's packets wait for the next tick.
const OWN: u64 = 12_000;
/// For all players together: beyond that each one only gets one movement, or several up to
/// [`SHARE`], and those of [`LARGE`] or more that would exceed it queue up.
pub(super) const ALL: u64 = 200_000;
const SHARE: u64 = 1_000;
/// About six blocks per axis, nine when sneaking on the ground: more than an official client sends,
/// elytra and trident included.
const LARGE: u64 = 1_500;
/// Edge back-off, per horizontal block: its lookups read almost nothing but air, much faster than a
/// sweep reads shapes.
const LOOKS: f64 = 100.0;
/// What a movement packet costs, on top of the cells.
const PACKET: u64 = 200;
/// Ticks between two resends of the blocks under a player.
const SUPPORT_COOLDOWN: u32 = 200;
const MARGIN: f64 = 1.0e-5_f32 as f64;

#[derive(Debug)]
struct Teleport {
    id: i32,
    /// `awaitingPositionFromClient`.
    awaiting: Option<[f64; 3]>,
    sent_at: u32,
}

/// `Entity.Movement`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Movement {
    pub from: [f64; 3],
    pub to: [f64; 3],
    /// The axes in the order they were moved along; `None` for a straight line.
    pub order: Option<[usize; 3]>,
}

impl Movement {
    pub(super) fn straight(from: [f64; 3], to: [f64; 3]) -> Self {
        Self {
            from,
            to,
            order: None,
        }
    }
}

/// What validation keeps about a player from one packet to the next.
#[derive(Debug)]
pub(super) struct Travel {
    /// When a rider who does not steer was last told where their vehicle is
    /// (`vehiclePositionLastResetAt`).
    pub(super) vehicle_reset: i64,
    /// The water cells or fall-stopping cells already encountered since the last tick: vanilla
    /// judges each one only on the first pass (`visitedBlocks`).
    pub(super) seen: Vec<[i32; 3]>,
    /// The movements since the blocks last acted (`movementThisTick`).
    pub(super) paths: Vec<Movement>,
    teleport: Teleport,
    /// The position at the end of the last tick.
    tick_start: [f64; 3],
    /// Movement packets since then.
    packets: u32,
    /// The last simulation with a non-zero height was stopped vertically (`verticalCollision`), and
    /// while going down (`verticalCollisionBelow`).
    stopped: bool,
    supported: bool,
    pub(super) support_sent: u32,
    /// `mainSupportingBlockPos`: the cell carrying the player, and whether they claim to be on the
    /// ground without one.
    carried: Option<[i32; 3]>,
    carried_by_nothing: bool,
    /// What a server tick left unchanged: the next one would leave it the same way.
    rest: Option<Rest>,
    /// What the packets have cost since the last tick.
    pub(super) spent: u64,
    /// Has been waiting for a large movement since the last tick.
    pub(super) waits: bool,
}

impl Travel {
    pub(super) fn waits(&self) -> bool {
        self.waits
    }

    pub(super) fn record(&mut self, movement: Movement) {
        // As vanilla, the two oldest become one, whose axes are forgotten.
        if self.paths.len() >= MOVEMENTS {
            let first = self.paths.remove(0);
            self.paths[0] = Movement {
                from: first.from,
                to: self.paths[0].to,
                order: None,
            };
        }
        self.paths.push(movement);
    }

    /// After a respawn (`resetPosition`), before the client answers the new position: its next
    /// movement is not one from where it died. The teleports of the connection keep their count.
    pub(super) fn restart(&mut self, position: [f64; 3]) {
        let (id, support_sent) = (self.teleport.id, self.support_sent);
        *self = Self::new(position);
        // Vanilla keeps the time of the last support blocks on the connection too.
        (self.teleport.id, self.support_sent) = (id, support_sent);
    }

    pub(super) fn new(position: [f64; 3]) -> Self {
        Self {
            teleport: Teleport {
                id: 0,
                awaiting: None,
                sent_at: 0,
            },
            tick_start: position,
            vehicle_reset: 0,
            packets: 0,
            stopped: false,
            supported: false,
            support_sent: 0,
            carried: None,
            carried_by_nothing: false,
            rest: None,
            spent: 0,
            waits: false,
            seen: Vec::new(),
            paths: Vec::new(),
        }
    }
}

/// The chunks in memory, and the collision buffers.
pub(super) struct Terrain<'a> {
    pub chunks: &'a LoadedChunks,
    pub collider: &'a mut Collider,
    /// What everyone's movements have cost since the last tick.
    pub load: &'a mut u64,
    /// The game rule `player_movement_check`.
    pub check_movement: bool,
}

/// The price of a movement of `by`: the cells of the swept volume and, with `edge`, the edge
/// back-off lookups.
fn cost(by: [f64; 3], edge: bool) -> u64 {
    let [x, y, z] = bounded(by).map(f64::abs);
    let swept = (x + 4.0) * (y + 5.0) * (z + 4.0);
    let looks = if edge { LOOKS * (x + z) } else { 0.0 };
    PACKET + (swept + looks) as u64
}

/// What a `set_creative_mode_slot` costs the tick: its stack is compared, written and sent to
/// the others.
pub(super) fn creative_price(stack: &Creative) -> u64 {
    let weight = match stack {
        Creative::Set(Some(stack)) => stack.kind.weight,
        _ => 0,
    };
    PACKET + (weight / 8) as u64
}

impl Game {
    /// The game rule `player_movement_check`: without it, no move is too quick.
    pub fn set_movement_check(&mut self, check: bool) {
        self.movement_check = check;
    }

    pub fn movement_check(&self) -> bool {
        self.movement_check
    }

    /// `input` and those following it must wait for the next tick: this tick has cost enough.
    /// Whoever is waiting for a large movement takes a place in the queue, which
    /// [`Game::next_turn`] serves.
    #[must_use]
    pub fn must_wait(&mut self, id: i32, input: &Input) -> bool {
        if let Some(there) = self.elsewhere(id) {
            let waits = self.in_level(there, |game| game.must_wait(id, input));
            return waits.unwrap_or_default();
        }
        let ridden = match input {
            Input::MoveVehicle { .. } => self.steered(id).map(|boat| boat.position),
            _ => None,
        };
        let Some(playing) = self.players.get_mut(&id) else {
            return false;
        };
        // What builds a result waits once this tick has built enough of them.
        let builds = matches!(
            input,
            Input::Click { .. }
                | Input::ContainerButton { .. }
                | Input::SlotState { .. }
                | Input::PlaceRecipe { .. }
                | Input::RenameItem(_)
                | Input::CreativeSlot(..)
                | Input::UseItemOn { .. }
        );
        if builds && playing.built() >= BUILD_BUDGET {
            return true;
        }
        let (own, price) = (playing.travel.spent, playing.price_of(input, ridden));
        if own >= OWN {
            return true;
        }
        if self.turn == Some(id) {
            if price >= LARGE {
                self.queue.retain(|&other| other != id);
            }
            return false;
        }
        if price >= LARGE && self.load + price > ALL {
            playing.travel.waits = true;
            if !self.queue.contains(&id) {
                self.queue.push_back(id);
            }
            return true;
        }
        self.load >= ALL && price > 0 && own > 0 && own + price > SHARE
    }

    /// Gives the next tick's turn to the oldest of those who have waited during this one, the
    /// only one that the others' load will not hold back.
    pub(super) fn next_turn(&mut self) {
        let (players, others) = (&mut self.players, &mut self.others);
        self.queue.retain(|id| {
            let mut all = travel::everyone_mut(players, others);
            all.find(|(other, _)| other == id)
                .is_some_and(|(_, p)| std::mem::take(&mut p.travel.waits))
        });
        self.turn = self.queue.front().copied();
    }
}

/// The movements of a tick which are kept apart.
pub(super) const MOVEMENTS: usize = 100;

/// See [`Playing::rest_state`].
#[derive(Debug, Clone, Copy, PartialEq)]
struct Rest {
    floats: [[u64; 3]; 2],
    fall_distance: u64,
    mode: GameType,
    flags: [bool; 3],
    ground: [bool; 2],
    /// The levels of levitation and slow falling.
    lift: [Option<u8>; 2],
    support: [bool; 4],
    pending: Touched,
    carried: Option<[i32; 3]>,
    pose: Pose,
    scale: u32,
    /// Those of the chunks within one block of the box.
    chunks: [u64; 4],
}

/// The blocks in memory, with the last chunk read kept at hand.
pub(super) struct View<'a> {
    chunks: &'a LoadedChunks,
    last: Cell<Option<(ChunkPos, &'a LoadedChunk)>>,
    border: Option<[f64; 4]>,
    /// The way of the piston which is moving an entity through this view (`NOCLIP`).
    noclip: Option<Direction>,
}

impl<'a> View<'a> {
    pub(super) fn new(chunks: &'a LoadedChunks) -> Self {
        Self {
            chunks,
            last: Cell::new(None),
            border: None,
            noclip: None,
        }
    }

    /// The same, for what a piston which moves `towards` is moving.
    pub(super) fn noclip(mut self, towards: Direction) -> Self {
        self.noclip = Some(towards);
        self
    }

    /// The same, for what flies and stops at the world border.
    pub(super) fn bordered(mut self, edges: [f64; 4]) -> Self {
        self.border = Some(edges);
        self
    }

    fn chunk(&self, pos: ChunkPos) -> Option<&'a LoadedChunk> {
        match self.last.get() {
            Some((at, chunk)) if at == pos => Some(chunk),
            _ => {
                let chunk: &'a LoadedChunk = self.chunks.get(pos)?;
                self.last.set(Some((pos, chunk)));
                Some(chunk)
            }
        }
    }

    pub(super) fn has_chunk(&self, x: i32, z: i32) -> bool {
        self.chunk(ChunkPos { x, z }).is_some()
    }

    /// The state at `at`, air if its chunk is not there.
    pub(super) fn state(&self, [x, y, z]: [i32; 3]) -> BlockState {
        let air = Block::AIR.default_state();
        self.block_state(x, y, z).unwrap_or(air)
    }
}

impl BlockView for View<'_> {
    fn block_state(&self, x: i32, y: i32, z: i32) -> Option<BlockState> {
        let pos = ChunkPos {
            x: x >> 4,
            z: z >> 4,
        };
        self.chunk(pos).map(|loaded| loaded.chunk.block(x, y, z))
    }

    /// By the counters of the sections (`hasFluidAndLoaded`).
    fn may_hold_fluid(&self, low: [i32; 3], high: [i32; 3]) -> bool {
        let mut held = false;
        for x in low[0] >> 4..=high[0] >> 4 {
            for z in low[2] >> 4..=high[2] >> 4 {
                let Some(loaded) = self.chunk(ChunkPos { x, z }) else {
                    return false;
                };
                let (chunk, min_y) = (&loaded.chunk, loaded.chunk.min_y());
                for section in (low[1] - min_y) >> 4..=(high[1] - min_y) >> 4 {
                    let section = usize::try_from(section).ok();
                    let found = section.and_then(|at| chunk.sections().get(at));
                    held |= found.is_some_and(|one| one.counts().fluids > 0);
                }
            }
        }
        held
    }

    fn sees_sky(&self, pos @ [x, _, z]: [i32; 3]) -> bool {
        let chunk = ChunkPos {
            x: x >> 4,
            z: z >> 4,
        };
        self.chunk(chunk).map_or(!self.chunks.no_sky, |loaded| {
            super::weather::sees_sky(self.chunks, loaded, pos)
        })
    }

    fn beds(&self, center: [i32; 3], radius: i32, free: bool) -> Vec<[i32; 3]> {
        let occupancy = if free {
            Occupancy::HasSpace
        } else {
            Occupancy::Any
        };
        let around = Around {
            center,
            radius,
            occupancy,
        };
        let found = self
            .chunks
            .points_closest_first(around, |kind| kind.name == "minecraft:home");
        found.into_iter().map(|(at, _)| at).collect()
    }

    fn bed_at(&self, at: [i32; 3]) -> bool {
        let record = self.chunks.point_at(at);
        record.is_some_and(|record| record.kind.name == "minecraft:home")
    }

    fn job_sites(&self, center: [i32; 3], radius: i32, of: Option<&str>) -> Vec<[i32; 3]> {
        let around = Around {
            center,
            radius,
            occupancy: Occupancy::HasSpace,
        };
        let found = self.chunks.points_closest_first(around, |kind| match of {
            Some(of) => kind.name.strip_prefix("minecraft:") == Some(of),
            None => kind.is_in("minecraft:acquirable_job_site"),
        });
        found.into_iter().map(|(at, _)| at).collect()
    }

    fn site_at(&self, at: [i32; 3]) -> Option<&'static str> {
        self.chunks.point_at(at).map(|record| record.kind.name)
    }

    fn border(&self) -> Option<[f64; 4]> {
        self.border
    }

    fn moves_blocks(&self) -> bool {
        self.chunks.any_moving()
    }

    fn moving_shapes(&self, pos: [i32; 3]) -> Parts {
        let moving = self.chunks.moving(pos);
        moving.map_or([None; 2], |moving| moving.shapes(self.noclip))
    }
}

fn squared(a: [f64; 3], b: [f64; 3]) -> f64 {
    let [x, y, z] = [0, 1, 2].map(|i| a[i] - b[i]);
    x * x + y * y + z * z
}

/// `computeModifiedFriction`, a player's modifiers being 1.
fn modified(friction: f32) -> f32 {
    (1.0 - (1.0 - friction)).clamp(0.0, 1.0)
}

fn property(state: BlockState, name: &str) -> Option<&'static str> {
    let found = state.properties().find(|property| property.0 == name);
    found.map(|property| property.1)
}

pub(crate) const CLIMBABLE: u8 = 1;
pub(super) const TRAPDOOR: u8 = 2;
pub(super) const FALL_RESETTING: u8 = 4;
pub(crate) const DOORS: u8 = 8;
pub(crate) const FENCES: u8 = 16;
/// The walls and the fence gates, which `getOnPos` keeps as the block stood on at more depths.
pub(crate) const WALLS_AND_GATES: u8 = 32;

/// The tags physics and walking read, resolved once for each block.
static TAGS: LazyLock<Vec<u8>> = LazyLock::new(|| {
    let mut tags = Vec::new();
    let names = [
        ("minecraft:climbable", CLIMBABLE),
        ("minecraft:trapdoors", TRAPDOOR),
        ("minecraft:fall_damage_resetting", FALL_RESETTING),
        ("minecraft:doors", DOORS),
        ("minecraft:fences", FENCES),
        ("minecraft:walls", WALLS_AND_GATES),
        ("minecraft:fence_gates", WALLS_AND_GATES),
    ];
    let blocks = synced::TAGS
        .iter()
        .filter(|registry| registry.registry == Block::REGISTRY.name)
        .flat_map(|registry| registry.tags);
    for (name, ids) in blocks {
        for &(_, bit) in names.iter().filter(|wanted| wanted.0 == *name) {
            for &id in *ids {
                let id = usize::from(id);
                tags.resize(tags.len().max(id + 1), 0);
                tags[id] |= bit;
            }
        }
    }
    tags
});

/// Whether the block is in one of the tags of `tag`.
pub(crate) fn tagged(block: Block, tag: u8) -> bool {
    TAGS.get(usize::from(block.id()))
        .is_some_and(|tags| tags & tag != 0)
}

pub(super) fn cell([x, y, z]: [f64; 3]) -> [i32; 3] {
    [x, y, z].map(|c| c.floor() as i32)
}

impl Playing {
    /// [`cost`] for this player; a spectator collides with nothing.
    fn price(&self, by: [f64; 3]) -> u64 {
        let spectator = self.player.game_mode == GameType::Spectator;
        // The conditions of `back_off_from_edge`.
        let edge = self.body.data.flag(SHIFT)
            && !self.player.abilities.flying
            && by[1] <= 0.0
            && (self.player.on_ground || self.player.fall_distance < f64::from(STEP));
        cost(if spectator { [0.0; 3] } else { by }, edge)
    }

    /// What `input` will cost if it moves the player or brings a stack, 0 otherwise.
    fn price_of(&self, input: &Input, ridden: Option<[f64; 3]>) -> u64 {
        if let Input::CreativeSlot(_, stack) = input {
            return creative_price(stack);
        }
        let awaiting = self.travel.teleport.awaiting;
        let (from, to) = match *input {
            Input::Move {
                position: Some(to), ..
            } if awaiting.is_none() => (self.player.position, to),
            Input::AcceptTeleport { id, position, .. } if id == self.travel.teleport.id => {
                (awaiting.unwrap_or(position), position)
            }
            // From where the boat is: the seat follows only at the tick.
            Input::MoveVehicle { position, .. } => match ridden {
                Some(from) => (from, position),
                None => return 0,
            },
            _ => return 0,
        };
        self.price([0, 1, 2].map(|a| to[a] - from[a]))
    }

    /// Takes the cost of having a vehicle moved to `to` from the budget of the tick.
    pub(super) fn charge_vehicle(&mut self, from: [f64; 3], to: [f64; 3], load: &mut u64) {
        let price = self.price([0, 1, 2].map(|a| to[a] - from[a]));
        self.travel.spent += price;
        *load += price;
    }

    /// A `move_player` packet. `position` may be infinite, not NaN.
    pub(super) fn move_packet(
        &mut self,
        terrain: Terrain,
        position: Option<[f64; 3]>,
        rotation: Option<[f32; 2]>,
        on_ground: bool,
    ) -> Result<(), InvalidMovement> {
        let [x, y, z] = position.unwrap_or_default();
        let finite = rotation.unwrap_or_default().iter().all(|a| a.is_finite());
        if x.is_nan() || y.is_nan() || z.is_nan() || !finite {
            return Err(InvalidMovement);
        }
        if position.is_some() && std::mem::replace(&mut self.moved_this_tick, true) {
            return Err(InvalidMovement);
        }
        if !self.client_loaded() {
            return Ok(());
        }
        let rotation = rotation.unwrap_or([self.player.yaw, self.player.pitch]);
        if self.travel.teleport.awaiting.is_some() {
            // `updateAwaitingTeleport`: reminded every second.
            if self.ticks - self.travel.teleport.sent_at > 20 {
                self.teleport();
            }
            self.turn(rotation);
        } else if self.riding().is_some() {
            // `handleMovePlayer` of a passenger: only where they look.
            self.turn(rotation);
        } else {
            let position = position.unwrap_or(self.player.position);
            self.travel_to(terrain, position, rotation, on_ground);
        }
        Ok(())
    }

    /// Whether the client has yet to accept a teleport: what it says of where it is counts not.
    pub(super) fn awaits_teleport(&self) -> bool {
        self.travel.teleport.awaiting.is_some()
    }

    /// The teleport a client is to accept, for tests.
    #[cfg(test)]
    pub(super) fn teleport_id(&self) -> i32 {
        self.travel.teleport.id
    }

    /// Set elsewhere without having to go there, for tests.
    #[cfg(test)]
    pub(super) fn place(&mut self, at: [f64; 3]) {
        self.player.position = at;
        self.travel.tick_start = at;
    }

    /// `accept_teleportation`, which also carries a movement.
    pub(super) fn accept_teleport(
        &mut self,
        terrain: Terrain,
        id: i32,
        position: [f64; 3],
        rotation: [f32; 2],
    ) -> Result<(), InvalidMovement> {
        if id != self.travel.teleport.id {
            return Ok(());
        }
        let finite = rotation.iter().all(|a| a.is_finite());
        let number = !position.iter().any(|c| c.is_nan());
        let awaiting = self.travel.teleport.awaiting.filter(|_| finite && number);
        self.player.position = awaiting.ok_or(InvalidMovement)?;
        self.travel.teleport.awaiting = None;
        self.travel_to(terrain, position, rotation, false);
        Ok(())
    }

    /// [`Self::teleport_relatively`] without relative component: the velocity the server
    /// keeps is lost.
    pub(super) fn teleport(&mut self) {
        let position = self.player.position;
        let rotation = [self.player.yaw, self.player.pitch];
        self.teleport_relatively(position, rotation, packets::Relatives(0));
    }

    /// `ServerGamePacketListenerImpl.teleport`: the player is already where they go. The
    /// client is told `change` and `turn` (yaw, pitch), to be added to its own where
    /// `relatives` says so.
    pub(super) fn teleport_relatively(
        &mut self,
        [x, y, z]: [f64; 3],
        [y_rot, x_rot]: [f32; 2],
        relatives: packets::Relatives,
    ) {
        let teleport = &mut self.travel.teleport;
        teleport.sent_at = self.ticks;
        teleport.id = match teleport.id + 1 {
            i32::MAX => 0,
            id => id,
        };
        teleport.awaiting = Some(self.player.position);
        let teleport_id = VarInt(teleport.id);
        self.body.velocity = [0.0; 3];
        // `teleportSetPosition` forgets the movements of the tick.
        self.damage.last_at = None;
        self.travel.paths.clear();
        self.body.wet.pending = Touched::default();
        self.travel.seen.clear();
        self.send(&Clientbound::PlayerPosition(packets::PlayerPosition {
            teleport_id,
            position: Vec3 { x, y, z },
            delta_movement: Vec3 {
                x: 0.0,
                y: 0.0,
                z: 0.0,
            },
            y_rot,
            x_rot,
            relatives,
        }));
    }

    /// `absSnapRotationTo` of wrapped angles: the pitch is clamped.
    pub(super) fn turn(&mut self, rotation: [f32; 2]) {
        let [yaw, pitch] = rotation.map(wrap_degrees);
        [self.player.yaw, self.player.pitch] = [yaw, pitch.clamp(-90.0, 90.0)];
    }

    /// The box and the eyes, in their pose and at their scale.
    pub(super) fn size(&self) -> Size {
        size(self.body.pose, self.player.scale)
    }

    pub(super) fn bounds(&self) -> Bounds {
        self.size().bounds(self.player.position)
    }

    pub(super) fn mover(&self) -> Mover {
        Mover {
            bottom: self.player.position[1],
            sneaking: self.body.data.flag(SHIFT),
            fall_distance: self.player.fall_distance,
            snowshoes: self.player.wears(FEET_SLOT, Item::LEATHER_BOOTS),
        }
    }

    /// `handlePlayerPositionChange`.
    fn travel_to(
        &mut self,
        terrain: Terrain,
        [x, y, z]: [f64; 3],
        rotation: [f32; 2],
        on_ground: bool,
    ) {
        let target = [
            x.clamp(-3.0e7, 3.0e7),
            y.clamp(-2.0e7, 2.0e7),
            z.clamp(-3.0e7, 3.0e7),
        ];
        let start = self.player.position;
        // A sleeper stays where they lie (`handlePlayerPositionChange`).
        if self.player.sleeping.is_some() {
            if squared(target, start) > 1.0 {
                self.turn(rotation);
                self.teleport();
            }
            return;
        }
        self.travel.packets += 1;
        let counted = Some(self.travel.packets)
            .filter(|&n| n <= BURST)
            .unwrap_or(1);
        let excess =
            squared(target, self.travel.tick_start) - squared(self.body.velocity, [0.0; 3]);
        let delta = [0, 1, 2].map(|i| target[i] - start[i]);
        // Without the check, what is too long to be replayed is still refused.
        let too_quick = if terrain.check_movement {
            let most = if self.gliding() {
                TOO_FAST_GLIDING
            } else {
                TOO_FAST
            };
            excess > f64::from(most * counted as f32)
        } else {
            bounded(delta) != delta
        };
        if too_quick {
            log::warn!("{} moved too quickly!", self.name);
            self.teleport();
            return;
        }
        let price = self.price(delta);
        self.travel.spent += price;
        *terrain.load += price;
        let old = self.bounds();
        if self.player.on_ground && !on_ground && target[1] > start[1] {
            // At the yaw from before the packet.
            let factor = self.jump_factor(terrain.chunks);
            let boost = jump_boost(&self.player);
            self.body.jump(self.player.yaw, factor, boost);
            // `ServerPlayer.jumpFromGround`, of an accepted movement or not.
            self.count(CustomStat::JUMP, 1);
            let sprinting = self.body.data.flag(SPRINT);
            self.player.exhaust(if sprinting { 0.2 } else { 0.05 });
        }
        let stood = self.travel.supported;
        self.simulate(terrain.chunks, terrain.collider, delta);
        if on_ground && !stood {
            self.resend_support(terrain.chunks);
        }

        // Height does not count in the difference.
        let here = self.player.position;
        let [dx, dz] = [target[0] - here[0], target[2] - here[2]];
        let creative = self.player.game_mode == GameType::Creative;
        let spectator = self.player.game_mode == GameType::Spectator;
        // The push of a smash is forgiven (`isInPostImpulseGraceTime`).
        let smashed = self.damage.grace > 0;
        let wrongly = dx * dx + dz * dz > TOO_FAR && !creative && !spectator && !smashed;
        let accepted = spectator || {
            let view = View::new(terrain.chunks);
            let new = self.bounds().moved([0, 1, 2].map(|i| target[i] - here[i]));
            // A difference is forgiven for someone who was already inside a block.
            (!wrongly || terrain.collider.touches(&view, self.mover(), old))
                && !terrain.collider.touches_new(&view, old, new)
        };
        self.turn(rotation);
        if accepted {
            if !spectator {
                // How far the blocks let it go.
                self.wade(&View::new(terrain.chunks), start, here, delta);
            }
            self.player.position = target;
            self.player.on_ground = on_ground;
            let moved = [0, 1, 2].map(|i| target[i] - start[i]);
            self.find_support(terrain.chunks, terrain.collider, on_ground, moved);
            self.fall(terrain.chunks, moved, on_ground);
            if target[1] - start[1] > 0.0 {
                self.player.fall_distance = 0.0;
            }
            self.travelled(terrain.chunks, moved);
            self.known_movement = moved;
            self.judge_move(&terrain, moved, stood);
            self.body.moved = true;
        } else {
            if wrongly {
                log::warn!("{} moved wrongly!", self.name);
            }
            self.player.position = start;
            self.teleport();
            if !self.near_unloaded_chunk(terrain.chunks) {
                self.find_support(terrain.chunks, terrain.collider, on_ground, [0.0; 3]);
            }
            self.fall(terrain.chunks, [0.0; 3], on_ground);
        }
    }

    /// The statistics of a movement by the way it was made, and what it costs in hunger
    /// (`ServerPlayer.checkMovementStatistics`).
    pub(super) fn travelled(&mut self, chunks: &LoadedChunks, [x, y, z]: [f64; 3]) {
        if [x, y, z] == [0.0; 3] {
            return;
        }
        // Whole centimetres, as the statistics count them.
        let centimetres = |squared: f64| (squared.sqrt() as f32 * 100.0 + 0.5).floor();
        let (all, level) = (x * x + y * y + z * z, x * x + z * z);
        let wet = self.body.wet;
        let (stat, per_centimetre, distance) = if self.body.data.flag(SWIMMING) {
            (CustomStat::SWIM_ONE_CM, 0.01, centimetres(all))
        } else if wet.eyes {
            (CustomStat::WALK_UNDER_WATER_ONE_CM, 0.01, centimetres(all))
        } else if wet.water {
            (CustomStat::WALK_ON_WATER_ONE_CM, 0.01, centimetres(level))
        } else if self.climbing(chunks) {
            // Only the way up.
            let up = (y.max(0.0) * 100.0).round() as f32;
            (CustomStat::CLIMB_ONE_CM, 0.0, up)
        } else if self.player.on_ground {
            // Walking costs nothing, but goes through the cap all the same.
            let (stat, cost) = if self.body.data.flag(SPRINT) {
                (CustomStat::SPRINT_ONE_CM, 0.1)
            } else if self.body.pose == Pose::Crouching {
                (CustomStat::CROUCH_ONE_CM, 0.0)
            } else {
                (CustomStat::WALK_ONE_CM, 0.0)
            };
            (stat, cost, centimetres(level))
        } else if self.gliding() {
            (CustomStat::AVIATE_ONE_CM, 0.0, centimetres(all))
        } else {
            // Not the small drifts of one who hovers.
            let flown = centimetres(level);
            let flown = if flown > 25.0 { flown } else { 0.0 };
            (CustomStat::FLY_ONE_CM, 0.0, flown)
        };
        if distance > 0.0 {
            self.count(stat, distance as i32);
            self.player.exhaust(per_centimetre * distance * 0.01);
        }
    }

    /// The hop of Riptide off the ground.
    pub(super) fn hop(&mut self, chunks: &LoadedChunks, collider: &mut Collider) {
        self.simulate(chunks, collider, [0.0, f64::from(1.199_999_9_f32), 0.0]);
        self.player.on_ground = false;
    }

    /// `Player.move` on the server side: the position, flags and velocity that the obstacles leave.
    /// Returns true if it bumped horizontally.
    fn simulate(
        &mut self,
        chunks: &LoadedChunks,
        collider: &mut Collider,
        delta: [f64; 3],
    ) -> bool {
        // Before edge back-off, which shortens step by step.
        let delta = bounded(delta);
        if self.player.game_mode == GameType::Spectator {
            self.player.position = [0, 1, 2].map(|i| self.player.position[i] + delta[i]);
            self.travel.stopped = false;
            self.travel.supported = false;
            return false;
        }
        let delta = self.back_off_from_edge(chunks, collider, delta);
        let outcome = collider.movement(
            &View::new(chunks),
            self.mover(),
            self.bounds(),
            delta,
            self.player.on_ground,
            STEP,
        );
        let moved = outcome.movement;
        if outcome.applies {
            self.player.position = [0, 1, 2].map(|i| self.player.position[i] + moved[i]);
        }
        let falls_or_rises = delta[1] != 0.0;
        if falls_or_rises {
            self.travel.stopped = outcome.vertical_collision;
            self.travel.supported = outcome.collision_below;
            self.player.on_ground = outcome.collision_below;
            self.find_support(chunks, collider, outcome.collision_below, moved);
        }
        let hit = [0, 2].map(|i| (delta[i] - moved[i]).abs() >= MARGIN);
        if (falls_or_rises && self.travel.stopped) || hit[0] || hit[1] {
            self.bounce(chunks, hit, moved[1]);
        }
        let factor = f64::from(self.speed_factor(chunks));
        self.body.velocity[0] *= factor;
        self.body.velocity[2] *= factor;
        hit[0] || hit[1]
    }

    /// `restituteMovementAfterCollisions`: the velocity against the obstacle is zeroed, except when
    /// falling onto a bouncy block without sneaking.
    fn bounce(&mut self, chunks: &LoadedChunks, hit: [bool; 2], fallen: f64) {
        // The player's own restitution (`bounciness`) is zero.
        let velocity = &mut self.body.velocity;
        for (axis, hit) in [0, 2].into_iter().zip(hit) {
            if hit {
                velocity[axis] = -velocity[axis] * 0.0;
            }
        }
        if !self.travel.stopped {
            return;
        }
        let speed = velocity[1];
        let gravity = self.gravity(speed <= 0.0);
        let mut restitution = 0.0;
        if self.travel.supported && -speed > gravity && !self.body.data.flag(SHIFT) {
            let [x, y, z] = self.player.position;
            let under = self.on_block(0.2, [x, y, z]);
            let block = Self::state_at(chunks, under).block();
            // The only block that the `suppresses_bounce` tag holds, honey, does not bounce.
            restitution = f64::from(block.bounce_restitution());
        }
        self.body.velocity[1] = if restitution > 0.0 {
            let part = fallen / speed;
            let drag = 1.0 + part * (f64::from(modified(0.98)) - 1.0);
            (part * gravity - speed) * drag * restitution
        } else {
            // Canceled; the sign of zero matters.
            (0.0 - speed) * 0.0
        };
    }

    /// `getEffectiveGravity`: slow falling lets down gently.
    fn gravity(&self, falling: bool) -> f64 {
        let slow = self.player.effects.get(MobEffect::SLOW_FALLING).is_some();
        if falling && slow { 0.01 } else { GRAVITY }
    }

    /// `onClimbable`: a climbable block, or a trapdoor open in the direction of the ladder it
    /// extends.
    pub(super) fn climbing(&self, chunks: &LoadedChunks) -> bool {
        let [x, y, z] = cell(self.player.position);
        let state = Self::state_at(chunks, [x, y, z]);
        // Wings go through vines and their like.
        if self.gliding() && block_tagged(state.block(), "minecraft:can_glide_through") {
            return false;
        }
        let ladder_on = || {
            let below = Self::state_at(chunks, [x, y - 1, z]);
            below.block() == Block::LADDER && property(below, "facing") == property(state, "facing")
        };
        self.player.game_mode != GameType::Spectator
            && (tagged(state.block(), CLIMBABLE)
                || tagged(state.block(), TRAPDOOR)
                    && property(state, "open") == Some("true")
                    && ladder_on())
    }

    /// The tick the server simulates without input (`aiStep`, `travelInAir`): the velocity it keeps
    /// falls and drags, the ground flags follow. The caller restores the position.
    fn drift(&mut self, chunks: &LoadedChunks, collider: &mut Collider) {
        let start = self.player.position;
        let flying = self.player.abilities.flying;
        if flying {
            self.player.fall_distance = 0.0;
        }
        let [x, y, z] = self.body.velocity;
        let still = x * x + z * z < 9.0e-6;
        self.body.velocity = [
            if still { 0.0 } else { x },
            if y.abs() < 0.003 { 0.0 } else { y },
            if still { 0.0 } else { z },
        ];
        let rising = self.body.velocity[1];
        let friction = if self.player.on_ground {
            let [_, below] = self.here_and_below(chunks);
            modified(below.block().friction())
        } else {
            1.0
        };
        // `moveRelative` without input still adds a zero vector: -0 becomes 0.
        self.body.velocity = self.body.velocity.map(|v| v + 0.0);
        if self.climbing(chunks) {
            self.player.fall_distance = 0.0;
            let max = f64::from(0.15_f32);
            let scaffolding = Self::state_at(chunks, cell(start)).block() == Block::SCAFFOLDING;
            let held = self.body.data.flag(SHIFT) && !scaffolding;
            let [x, y, z] = &mut self.body.velocity;
            *x = x.clamp(-max, max);
            *z = z.clamp(-max, max);
            *y = y.max(-max);
            if held {
                *y = y.max(0.0);
            }
        }
        // A glide takes the place of the travel through the air (`travelFallFlying`). A liquid is
        // travelled through as without wings, which stay open (`travel` asks for it first).
        let gliding = self.gliding() && !self.body.wet.water && !self.body.wet.lava;
        if gliding && !self.climbing(chunks) {
            let (yaw, pitch) = (self.player.yaw, self.player.pitch);
            let falling = self.body.velocity[1] <= 0.0;
            let gravity = self.gravity(falling);
            self.body.velocity = glide(self.body.velocity, yaw, pitch, gravity);
            let level = |[x, _, z]: [f64; 3]| (x * x + z * z).sqrt();
            let before = level(self.body.velocity);
            if self.simulate(chunks, collider, self.body.velocity) {
                self.crashed = crash(before - level(self.body.velocity));
            }
            return;
        }
        let blocked = self.simulate(chunks, collider, self.body.velocity);
        let falling = self.body.velocity[1] <= 0.0;
        if blocked && self.climbing(chunks) {
            self.body.velocity[1] = 0.2;
        }
        let horizontal = f64::from(friction * modified(0.91));
        let [x, y, z] = self.body.velocity;
        // Levitation pulls toward its own speed, in place of gravity (`travelInAir`).
        let y = match self.player.effects.get(MobEffect::LEVITATION) {
            Some(held) => y + (0.05 * (f64::from(held.amplifier) + 1.0) - y) * 0.2,
            None => y - self.gravity(falling),
        };
        self.body.velocity = [
            x * horizontal,
            y * f64::from(modified(0.98)),
            z * horizontal,
        ];
        if flying {
            self.body.velocity[1] = rising * 0.6;
        }
        // Here in a glide only on what is climbed: it is moved as through the air, and ends.
        if gliding {
            self.stop_gliding();
        }
    }

    /// `maybeBackOffFromEdge`: sneaking on the ground, one does not walk out over the void.
    fn back_off_from_edge(
        &self,
        chunks: &LoadedChunks,
        collider: &mut Collider,
        delta: [f64; 3],
    ) -> [f64; 3] {
        let flying = self.player.abilities.flying;
        if flying || delta[1] > 0.0 || !self.body.data.flag(SHIFT) {
            return delta;
        }
        let (view, mover, bounds) = (View::new(chunks), self.mover(), self.bounds());
        let step = f64::from(STEP);
        // Nothing under the box offset by `x`, `z`, over the depth `depth`.
        let mut void = |x: f64, z: f64, depth: f64| {
            let [min, max] = [bounds.min, bounds.max];
            let under = Bounds {
                min: [
                    min[0] + 1.0e-7 + x,
                    min[1] - depth - 1.0e-7,
                    min[2] + 1.0e-7 + z,
                ],
                max: [max[0] - 1.0e-7 + x, min[1], max[2] - 1.0e-7 + z],
            };
            !collider.touches(&view, mover, under)
        };
        let fallen = self.player.fall_distance;
        let above_ground = self.player.on_ground || fallen < step && !void(0.0, 0.0, step - fallen);
        if !above_ground {
            return delta;
        }
        let shorter = |d: f64| {
            if d.abs() <= 0.05 {
                0.0
            } else {
                d - 0.05_f64.copysign(d)
            }
        };
        let [mut x, y, mut z] = delta;
        while x != 0.0 && void(x, 0.0, step) {
            x = shorter(x);
        }
        while z != 0.0 && void(0.0, z, step) {
            z = shorter(z);
        }
        while x != 0.0 && z != 0.0 && void(x, z, step) {
            (x, z) = (shorter(x), shorter(z));
        }
        [x, y, z]
    }

    fn state_at(chunks: &LoadedChunks, at: [i32; 3]) -> BlockState {
        View::new(chunks).state(at)
    }

    /// `checkSupportingBlock`: the cell under the feet, or under where one comes from.
    fn find_support(
        &mut self,
        chunks: &LoadedChunks,
        collider: &mut Collider,
        on_ground: bool,
        movement: [f64; 3],
    ) {
        if !on_ground {
            self.travel.carried_by_nothing = false;
            self.travel.carried = None;
            return;
        }
        let Bounds { min, max } = self.bounds();
        let under = Bounds {
            min: [min[0], min[1] - 1.0e-6, min[2]],
            max: [max[0], min[1], max[2]],
        };
        let (view, mover, from) = (View::new(chunks), self.mover(), self.player.position);
        let found = collider.supporting(&view, mover, under, from);
        if found.is_some() || self.travel.carried_by_nothing {
            self.travel.carried = found;
        } else {
            let before = under.moved([-movement[0], 0.0, -movement[2]]);
            self.travel.carried = collider.supporting(&view, mover, before, from);
        }
        self.travel.carried_by_nothing = self.travel.carried.is_none();
    }

    /// `getOnPos`: the cell `offset` below the feet, in the column of the one that carries. Vanilla
    /// keeps the supporting cell of a fence or a wall; at both depths read here the observable
    /// result is the same.
    pub(super) fn on_block(&self, offset: f32, [x, y, z]: [f64; 3]) -> [i32; 3] {
        let [below_x, below_y, below_z] = cell([x, y - f64::from(offset), z]);
        match self.travel.carried {
            Some([x, _, z]) => [x, below_y, z],
            None => [below_x, below_y, below_z],
        }
    }

    /// The block at the feet, then the one just below.
    fn here_and_below(&self, chunks: &LoadedChunks) -> [BlockState; 2] {
        let at = self.player.position;
        let below = self.on_block(0.500_001, at);
        [cell(at), below].map(|at| Self::state_at(chunks, at))
    }

    fn jump_factor(&self, chunks: &LoadedChunks) -> f32 {
        let [here, below] = self.here_and_below(chunks).map(|s| s.block().jump_factor());
        if here == 1.0 { below } else { here }
    }

    pub(super) fn speed_factor(&self, chunks: &LoadedChunks) -> f32 {
        if self.player.abilities.flying || self.gliding() {
            return 1.0;
        }
        let [here, below] = self.here_and_below(chunks);
        let factor = here.block().speed_factor();
        let keeps = matches!(here.block(), Block::WATER | Block::BUBBLE_COLUMN);
        let factor = if keeps || factor != 1.0 {
            factor
        } else {
            below.block().speed_factor()
        };
        // `getBlockSpeedFactor`: `movement_efficiency` makes up what a block takes.
        let made_up = self.player.movement_efficiency;
        factor + made_up * (1.0 - factor)
    }

    /// `doTick` skips a spectator against a chunk that is not there.
    pub(super) fn waits_for_terrain(&self, chunks: &LoadedChunks) -> bool {
        self.player.game_mode == GameType::Spectator && self.near_unloaded_chunk(chunks)
    }

    /// The box, inflated by one block, reaches a chunk that is not there.
    fn near_unloaded_chunk(&self, chunks: &LoadedChunks) -> bool {
        let bounds = self.bounds();
        let range = |axis: usize| {
            let first = (bounds.min[axis] - 1.0).floor() as i32 >> 4;
            first..=(bounds.max[axis] + 1.0).ceil() as i32 >> 4
        };
        range(0).any(|x| range(2).any(|z| chunks.get(ChunkPos { x, z }).is_none()))
    }

    /// The fall lengthens while going down and stops on the ground or in water.
    fn fall(&mut self, chunks: &LoadedChunks, movement: [f64; 3], on_ground: bool) {
        if self.near_unloaded_chunk(chunks) {
            return;
        }
        let rise = movement[1];
        if rise < 0.0 {
            self.cross(&View::new(chunks), movement);
            self.player.fall_distance -= rise;
        }
        // `checkFallDamage` looks for the fluids again out of water: one which is forgiven is
        // in lava from the movement which enters it.
        if self.damage.impulse.is_some() && !self.body.wet.water {
            // What the movement went through is kept.
            let crossed = self.body.wet.crossed_water;
            self.sense(&View::new(chunks));
            self.body.wet.crossed_water |= crossed;
        }
        let wet = self.body.wet;
        if wet.water || wet.crossed_water {
            self.player.fall_distance = 0.0;
        } else if wet.lava {
            self.player.fall_distance *= 0.5;
        }
        // `onClimbable`, which a movement in the air asks.
        if !on_ground && self.climbing(chunks) {
            let at = cell(self.player.position);
            self.damage.climbed = Some(Self::state_at(chunks, at));
        }
        // A movement which ends at rest, in a glide, in a spin or of a spectator forgets a smash
        // or a burst, once the grace is over; one which ends a fall is judged first.
        let liquid = wet.water || wet.crossed_water || wet.lava;
        let landed_in_liquid = movement[1] < 1.0e-5 && liquid;
        let carried = self.gliding() || self.spin.is_some();
        let spectator = self.player.game_mode == GameType::Spectator;
        let resting =
            on_ground || landed_in_liquid || carried || spectator || self.climbing(chunks);
        if resting && !(on_ground && self.player.fall_distance > 0.0) {
            self.damage.settle();
        }
        if on_ground {
            let climbed = self.damage.climbed.take();
            if self.player.fall_distance > 0.0 {
                // `getOnPosLegacy`.
                let on = self.on_block(0.2, self.player.position);
                self.damage.landing = Some(Landing {
                    distance: self.player.fall_distance,
                    on: Self::state_at(chunks, on),
                    climbed,
                });
            }
            self.player.fall_distance = 0.0;
        }
    }

    /// `forceSendPlayerSupportBlocks`: the client believes it stands on something the server does
    /// not see, so the blocks under its four corners are sent again.
    fn resend_support(&mut self, chunks: &LoadedChunks) {
        if self.ticks < self.travel.support_sent + SUPPORT_COOLDOWN {
            return;
        }
        self.travel.support_sent = self.ticks;
        let Bounds { min, max } = self.bounds();
        let y = min[1] - MARGIN;
        let mut corners = Vec::with_capacity(4);
        for [x, z] in [
            [min[0], min[2]],
            [max[0], min[2]],
            [min[0], max[2]],
            [max[0], max[2]],
        ] {
            let corner = cell([x, y, z]);
            if !corners.contains(&corner) {
                corners.push(corner);
            }
        }
        for [x, y, z] in corners {
            let state = Self::state_at(chunks, [x, y, z]);
            self.send(&Clientbound::BlockUpdate(packets::BlockUpdate {
                position: BlockPos { x, y, z },
                state: VarInt(state.id().into()),
            }));
        }
    }

    /// Everything the tick of a motionless player reads and writes.
    fn rest_state(&self, chunks: &LoadedChunks) -> Rest {
        let (player, body, travel) = (&self.player, &self.body, &self.travel);
        let flags = [SHIFT, SPRINT, SWIMMING].map(|flag| body.data.flag(flag));
        let bounds = self.bounds();
        let low = cell(bounds.min.map(|c| c - 1.0));
        let high = cell(bounds.max.map(|c| c + 1.0));
        let stamp = |x: i32, z: i32| {
            chunks.stamp(ChunkPos {
                x: x >> 4,
                z: z >> 4,
            })
        };
        Rest {
            floats: [player.position, body.velocity].map(|v| v.map(f64::to_bits)),
            fall_distance: player.fall_distance.to_bits(),
            mode: player.game_mode,
            flags,
            ground: [player.on_ground, player.abilities.flying],
            lift: [MobEffect::LEVITATION, MobEffect::SLOW_FALLING]
                .map(|effect| player.effects.get(effect).map(|i| i.amplifier)),
            support: [
                travel.stopped,
                travel.supported,
                travel.carried_by_nothing,
                body.wet.crossed_water,
            ],
            carried: travel.carried,
            pending: body.wet.pending,
            pose: body.pose,
            scale: player.scale.to_bits(),
            chunks: [
                stamp(low[0], low[2]),
                stamp(low[0], high[2]),
                stamp(high[0], low[2]),
                stamp(high[0], high[2]),
            ],
        }
    }

    /// A teleport not yet confirmed: the position of the player is not to be trusted.
    pub(super) fn awaiting_teleport(&self) -> bool {
        self.travel.teleport.awaiting.is_some()
    }

    /// `resetPosition`: the movements of this tick are measured from where the player is.
    pub(super) fn reset_position(&mut self) {
        self.travel.tick_start = self.player.position;
    }

    /// The connection's `doTick`, and the starting point of the next tick. `turn`: it is their
    /// turn, the others' load does not hold them back.
    pub(super) fn settle_travel(&mut self, terrain: Terrain, turn: bool) {
        self.travel.spent = 0;
        self.travel.tick_start = self.player.position;
        self.travel.packets = 0;
        let before = self.rest_state(terrain.chunks);
        if self.travel.rest == Some(before) {
            self.travel.seen.clear();
            return;
        }
        let chunks = terrain.chunks;
        let spectator = self.player.game_mode == GameType::Spectator;
        if spectator {
            // `Player.tick`: a spectator is never on the ground.
            self.player.on_ground = false;
            self.travel.carried = None;
            self.travel.carried_by_nothing = false;
        }
        self.settle_swimming(&View::new(terrain.chunks));
        let start = self.player.position;
        // When the tick has already cost too much, the drift of a high velocity waits for the next
        // one.
        let price = self.price(self.body.velocity);
        let late = price >= LARGE && *terrain.load + price > ALL && !turn;
        // The drift of a player on their turn goes through: they leave the queue.
        self.travel.waits |= late;
        if !late && !(spectator && self.near_unloaded_chunk(terrain.chunks)) {
            *terrain.load += price;
            self.drift(terrain.chunks, terrain.collider);
        }
        if !spectator {
            let end = self.player.position;
            let moved = [0, 1, 2].map(|i| end[i] - start[i]);
            self.wade(&View::new(terrain.chunks), start, end, moved);
        }
        self.settle_crossed(&View::new(terrain.chunks));
        // The pose is judged where this tick leads, before the position comes back.
        self.settle_pose(terrain);
        self.player.position = start;
        let after = self.rest_state(chunks);
        self.travel.rest = (!late && after == before).then_some(after);
    }
}

#[cfg(test)]
pub(super) mod tests;
