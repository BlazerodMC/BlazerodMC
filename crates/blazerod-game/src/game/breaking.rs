//! Mining (`ServerPlayerGameMode`): the server counts its own progress, shows the cracks to the
//! others and breaks the block itself if the client stops too early. What the block gives is in
//! [`super::drops`].

use blazerod_data::{Block, BlockState, Item, MobEffect};
use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::clientbound::{BlockDestruction, LevelEvent};
use blazerod_protocol::play::serverbound::PlayerActionKind;
use blazerod_protocol::{BlockPos, VarInt};
use blazerod_world::save::GameType;

use super::drops::{double_plant, kept_back, shattered};
use super::effects::dig_speed;
use super::prediction::heights;
use super::{Game, Playing, encoded};
use crate::block::has_tag;
use crate::collision::BlockView;
use crate::fluid::left_by;
use crate::inventory::{Inventory, Slot, Stack};
use crate::tool::{self, Against};
use crate::world_change::{UPDATE_ALL, UPDATE_SUPPRESS_DROPS};

/// The share of the block that the server asks for when the client says it is done.
const ENOUGH: f32 = 0.7;
/// How far others see cracks (`ServerLevel.destroyBlockProgress`) and receive a level event.
const CRACK_RANGE: f64 = 32.0;
const EVENT_RANGE: f64 = 64.0;
/// `LevelEvent`: the particles of a broken block, and the particles and sound of a block being
/// mined, every fourth tick with the sound.
pub(super) const DESTROY_PARTICLES: i32 = 2001;
/// What piglins take as theirs.
pub(super) const GUARDED: &str = "minecraft:guarded_by_piglins";
const HITTING: i32 = 2019;
const HITTING_LOUD: i32 = 2020;
/// The `Inventory` slot of the helmet.
const HEAD: usize = 39;

#[derive(Debug)]
pub(super) struct Mining {
    /// `gameTicks`.
    ticks: u32,
    destroying: bool,
    /// The block last started, kept afterwards.
    pos: BlockPos,
    face: u8,
    start: u32,
    /// Stopped too early: the block and when it was started.
    delayed: Option<(BlockPos, u32)>,
    /// The crack stage the others were last told.
    shown: i32,
    /// The `player_action` to carry out once the packet is read.
    pub(super) request: Option<(PlayerActionKind, BlockPos, u8)>,
}

impl Default for Mining {
    fn default() -> Self {
        Self {
            ticks: 0,
            destroying: false,
            pos: BlockPos { x: 0, y: 0, z: 0 },
            face: 0,
            start: 0,
            delayed: None,
            shown: -1,
            request: None,
        }
    }
}

/// What the speed of a player depends on, besides the tool.
#[derive(Debug, Clone, Copy, Default)]
struct Miner {
    /// Levels, 0 without the enchantment.
    efficiency: i32,
    /// The amplifiers of the effects.
    haste: Option<u8>,
    fatigue: Option<u8>,
    aqua_affinity: i32,
    eyes_in_water: bool,
    on_ground: bool,
}

/// `BlockBehaviour.getDestroyProgress` with `Player.getDestroySpeed`: the share of the block
/// mined per tick. The attributes are at their base: only those of the two enchantments are read.
fn progress(state: BlockState, against: Against, miner: Miner) -> f32 {
    let hardness = state.destroy_speed();
    if hardness == -1.0 {
        return 0.0;
    }
    let mut speed = against.speed;
    if speed > 1.0 && miner.efficiency > 0 {
        // `mining_efficiency`: `levels_squared`, plus 1, and 1,024 at most.
        speed += (miner.efficiency * miner.efficiency + 1).min(1024) as f32;
    }
    if let Some(haste) = miner.haste {
        speed *= 1.0 + (f32::from(haste) + 1.0) * 0.2;
    }
    if let Some(fatigue) = miner.fatigue {
        speed *= 0.3_f64.powi(i32::from(fatigue) + 1) as f32;
    }
    if miner.eyes_in_water {
        // `submerged_mining_speed`: 0.2, multiplied by aqua affinity, and 20 at most.
        let bonus = f64::from(miner.aqua_affinity) * 4.0;
        speed *= (0.2 * (1.0 + bonus)).min(20.0) as f32;
    }
    if !miner.on_ground {
        speed /= 5.0;
    }
    let correct = !state.requires_tool() || against.correct;
    speed / hardness / if correct { 30.0 } else { 100.0 }
}

/// The item and stack in the slot `slot`; air for an empty or unreadable one.
fn stack_in(inventory: &Inventory, slot: usize) -> (Item, Option<&Stack>) {
    match &inventory.slots[slot] {
        Slot::Stack(stack) => (stack.kind.item, Some(stack)),
        _ => (Item::AIR, None),
    }
}

fn against(playing: &Playing, block: Block) -> Against {
    let inventory = playing.player.inventory();
    let (item, stack) = stack_in(&inventory, playing.player.selected_slot.into());
    tool::against(stack, item, block)
}

fn per_tick(playing: &Playing, state: BlockState) -> f32 {
    let inventory = playing.player.inventory();
    let (item, stack) = stack_in(&inventory, playing.player.selected_slot.into());
    let (_, helmet) = stack_in(&inventory, HEAD);
    let miner = Miner {
        efficiency: tool::enchantment(stack, "minecraft:efficiency"),
        aqua_affinity: tool::enchantment(helmet, "minecraft:aqua_affinity"),
        haste: dig_speed(&playing.player),
        fatigue: {
            let held = playing.player.effects.get(MobEffect::MINING_FATIGUE);
            held.map(|i| i.amplifier)
        },
        eyes_in_water: playing.body.wet.eyes,
        on_ground: playing.player.on_ground,
    };
    progress(state, tool::against(stack, item, state.block()), miner)
}

/// `Player.blockActionRestricted`: in adventure mode, only what `can_break` allows.
fn restricted(playing: &Playing, state: BlockState) -> bool {
    match playing.player.game_mode {
        GameType::Spectator => true,
        GameType::Adventure if !playing.player.abilities.may_build => {
            let inventory = playing.player.inventory();
            let (_, stack) = stack_in(&inventory, playing.player.selected_slot.into());
            !can_break(tool::components(stack), state)
        }
        _ => false,
    }
}

/// `AdventureModePredicate.test` on the `can_break` of a stack. A predicate on the data of a block
/// entity never matches: there are none yet.
fn can_break(components: Option<&Compound>, state: BlockState) -> bool {
    let matches = |predicate: &Tag| {
        let Tag::Compound(predicate) = predicate else {
            return false;
        };
        let blocks = predicate.get("blocks").is_none_or(|blocks| {
            match blocks {
            Tag::String(set) => tool::contains(&set.to_string_lossy(), state.block()),
            Tag::List(sets) => sets.iter().any(|set| {
                matches!(set, Tag::String(s) if tool::contains(&s.to_string_lossy(), state.block()))
            }),
            _ => false,
        }
        });
        let properties = predicate.get("state").is_none_or(|wanted| {
            let Tag::Compound(wanted) = wanted else {
                return false;
            };
            wanted.iter().all(|(name, value)| {
                let Tag::String(value) = value else {
                    return false;
                };
                let value = value.to_string_lossy();
                state
                    .properties()
                    .any(|(key, actual)| key == name.to_string_lossy() && actual == value)
            })
        });
        let data = ["nbt", "components", "predicates"];
        blocks && properties && data.iter().all(|key| predicate.get(key).is_none())
    };
    match components.and_then(|c| c.get("minecraft:can_break")) {
        Some(Tag::List(all)) => all.iter().any(matches),
        Some(one) => matches(one),
        None => false,
    }
}

impl Game {
    /// Sends to the players within `range` of the corner of `pos`, except `except`.
    fn near(&mut self, pos: BlockPos, range: f64, except: Option<i32>, packet: &Clientbound) {
        let Ok(out) = encoded(packet) else {
            return;
        };
        let corner = [pos.x, pos.y, pos.z];
        for (&id, playing) in &mut self.players {
            let away = playing.player.position.iter().zip(corner);
            let squared: f64 = away.map(|(&at, c)| (f64::from(c) - at).powi(2)).sum();
            if Some(id) != except && squared < range * range {
                playing.out.push(out.clone());
            }
        }
    }

    /// The crack stage of the block that `id` mines, -1 for none, to the others.
    fn crack(&mut self, id: i32, position: BlockPos, stage: i32) {
        let packet = Clientbound::BlockDestruction(BlockDestruction {
            entity_id: VarInt(id),
            position,
            // Written as a byte: -1 and anything past 9 clear the cracks.
            progress: stage as u8,
        });
        self.near(position, CRACK_RANGE, Some(id), &packet);
    }

    pub(super) fn event_around(
        &mut self,
        event: i32,
        position: BlockPos,
        data: i32,
        except: Option<i32>,
    ) {
        let packet = Clientbound::LevelEvent(LevelEvent {
            event,
            position,
            data,
            global: false,
        });
        self.near(position, EVENT_RANGE, except, &packet);
    }

    pub(super) fn state_at(&self, pos: BlockPos) -> BlockState {
        let state = self.chunks.block_state(pos.x, pos.y, pos.z);
        state.unwrap_or_else(|| Block::VOID_AIR.default_state())
    }

    /// `handleBlockBreakAction`.
    pub(super) fn block_action(
        &mut self,
        id: i32,
        action: PlayerActionKind,
        pos: BlockPos,
        face: u8,
    ) {
        use PlayerActionKind as Kind;
        let Some(playing) = self.players.get_mut(&id) else {
            return;
        };
        if !playing.within_reach(pos) {
            if playing.mining.destroying && action == Kind::AbortDestroyBlock {
                self.abort(id, pos);
            }
            return;
        }
        // Read from the file once, not on every tick of the mining.
        playing.player.inventory_mut();
        // Vanilla loads the chunk; here there is nothing to mine in one that is not there.
        let Some((_, top)) = heights(&self.chunks, pos) else {
            return;
        };
        if pos.y > top {
            playing.predictions.resend(pos);
            return;
        }
        if action == Kind::StartDestroyBlock
            && self
                .players
                .get(&id)
                .is_some_and(|playing| self.protected(playing, pos))
        {
            let BlockPos { x, y, z } = pos;
            self.overlay(
                id,
                "build.spawn_protection",
                format!("{x}, {y}, {z}").into(),
            );
            return;
        }
        let state = self.state_at(pos);
        let Some(playing) = self.players.get_mut(&id) else {
            return;
        };
        match action {
            Kind::StartDestroyBlock => {
                // `mayInteract`: the world border.
                if !self.border.holds_block(pos.x, pos.z) {
                    playing.predictions.resend(pos);
                    return;
                }
                if playing.player.abilities.instabuild {
                    self.destroy_or_resend(id, pos);
                    return;
                }
                if restricted(playing, state) {
                    playing.predictions.resend(pos);
                    return;
                }
                playing.mining.start = playing.mining.ticks;
                // `NoteBlock.attack`.
                if state.block() == blazerod_data::Block::NOTE_BLOCK {
                    self.chunks.play_note([pos.x, pos.y, pos.z]);
                }
                let Some(playing) = self.players.get_mut(&id) else {
                    return;
                };
                let each = if state.air() {
                    1.0
                } else {
                    per_tick(playing, state)
                };
                if !state.air() && each >= 1.0 {
                    self.destroy_or_resend(id, pos);
                    return;
                }
                // The client started another one without the server agreeing on the last.
                if playing.mining.destroying {
                    let last = playing.mining.pos;
                    playing.predictions.resend(last);
                }
                let stage = (each * 10.0) as i32;
                playing.mining.destroying = true;
                playing.mining.pos = pos;
                playing.mining.face = face;
                playing.mining.shown = stage;
                self.crack(id, pos, stage);
            }
            Kind::ChangeDestroyDirection => playing.mining.face = face,
            Kind::StopDestroyBlock => {
                if pos != playing.mining.pos || state.air() {
                    return;
                }
                let spent = playing.mining.ticks - playing.mining.start;
                if per_tick(playing, state) * (spent + 1) as f32 >= ENOUGH {
                    playing.mining.destroying = false;
                    self.crack(id, pos, -1);
                    self.destroy_or_resend(id, pos);
                } else if playing.mining.delayed.is_none() {
                    playing.mining.destroying = false;
                    playing.mining.delayed = Some((pos, playing.mining.start));
                }
            }
            Kind::AbortDestroyBlock => self.abort(id, pos),
            _ => {}
        }
    }

    fn abort(&mut self, id: i32, pos: BlockPos) {
        let Some(playing) = self.players.get_mut(&id) else {
            return;
        };
        playing.mining.destroying = false;
        let last = playing.mining.pos;
        if last != pos {
            self.crack(id, last, -1);
        }
        self.crack(id, pos, -1);
    }

    /// `ServerPlayerGameMode.tick`, for each player: from `ServerPlayer.tick`, so in the
    /// order of the level's entities, where a respawned player comes last.
    pub(super) fn tick_mining(&mut self) {
        for id in self.listed.clone() {
            let Some(playing) = self.players.get_mut(&id) else {
                continue;
            };
            playing.mining.ticks += 1;
            let mining = &playing.mining;
            let (pos, start, delayed) = match mining.delayed {
                Some((pos, start)) => (pos, start, true),
                None if mining.destroying => (mining.pos, mining.start, false),
                None => continue,
            };
            let spent = mining.ticks - start;
            let face = mining.face;
            let state = self.state_at(pos);
            let Some(playing) = self.players.get_mut(&id) else {
                continue;
            };
            if state.air() {
                if delayed {
                    playing.mining.delayed = None;
                } else {
                    playing.mining.destroying = false;
                    playing.mining.shown = -1;
                    self.crack(id, pos, -1);
                }
                continue;
            }
            let done = per_tick(playing, state) * (spent + 1) as f32;
            let stage = (done * 10.0) as i32;
            if stage != playing.mining.shown {
                playing.mining.shown = stage;
                self.crack(id, pos, stage);
            }
            if delayed {
                if done >= 1.0 {
                    if let Some(playing) = self.players.get_mut(&id) {
                        playing.mining.delayed = None;
                    }
                    self.destroy_or_resend(id, pos);
                }
            } else if (0.0..=1.0).contains(&done) {
                let event = if spent % 4 == 0 {
                    HITTING_LOUD
                } else {
                    HITTING
                };
                self.event_around(event, pos, face.into(), None);
            }
        }
    }

    fn destroy_or_resend(&mut self, id: i32, pos: BlockPos) {
        if !self.destroy(id, pos)
            && let Some(playing) = self.players.get_mut(&id)
        {
            playing.predictions.resend(pos);
        }
    }

    /// The creative half of `playerWillDestroy` for the blocks of two: the half that would drop
    /// the item goes first, without drops.
    fn take_other_half(&mut self, id: i32, pos: BlockPos, state: BlockState) {
        let value = |state: BlockState, name| {
            let mut properties = state.properties();
            properties.find(|p| p.0 == name).map(|p| p.1)
        };
        let towards = |facing| match facing {
            Some("north") => Some([0, 0, -1]),
            Some("south") => Some([0, 0, 1]),
            Some("west") => Some([-1, 0, 0]),
            Some("east") => Some([1, 0, 0]),
            Some("up") => Some([0, 1, 0]),
            Some("down") => Some([0, -1, 0]),
            _ => None,
        };
        let block = state.block();
        let facing = value(state, "facing");
        let upper = value(state, "half") == Some("upper");
        // Where the other half is, and the property that says it is the one. Doors and beds by
        // the class whose rules they inherit; some two block plants have their own.
        let other = match block.shape_update() {
            "AbstractBedBlock" => towards(facing)
                .filter(|_| value(state, "part") == Some("foot"))
                .map(|to| (to, ("part", "head"))),
            // A moving block has no shape update of its own to be known by.
            _ if block == Block::MOVING_PISTON || block == Block::PISTON_HEAD => {
                towards(facing).map(|[x, y, z]| ([-x, -y, -z], ("extended", "true")))
            }
            "DoorBlock" => upper.then_some(([0, -1, 0], ("half", "lower"))),
            _ if double_plant(block) => upper.then_some(([0, -1, 0], ("half", "lower"))),
            _ => None,
        };
        let Some(([dx, dy, dz], wanted)) = other else {
            return;
        };
        let at = BlockPos {
            x: pos.x + dx,
            y: pos.y + dy,
            z: pos.z + dz,
        };
        let there = self.state_at(at);
        let same = match block.class() {
            // `isFittingBase`.
            "PistonHeadBlock" => {
                let sticky = there.block() == Block::STICKY_PISTON;
                (sticky || there.block() == Block::PISTON)
                    && sticky == (value(state, "type") == Some("sticky"))
                    && value(there, "facing") == facing
            }
            "MovingPistonBlock" => {
                matches!(there.block(), Block::PISTON | Block::STICKY_PISTON)
            }
            _ => there.block() == block,
        };
        if !same || !there.properties().any(|p| p == wanted) {
            return;
        }
        let flags = UPDATE_ALL | UPDATE_SUPPRESS_DROPS;
        self.chunks
            .change_block([at.x, at.y, at.z], left_by(there), flags);
        self.event_around(DESTROY_PARTICLES, at, there.id().into(), Some(id));
    }

    /// `destroyBlock`: false if the player may not.
    pub(super) fn destroy(&mut self, id: i32, pos: BlockPos) -> bool {
        let state = self.state_at(pos);
        let Some(playing) = self.players.get(&id) else {
            return false;
        };
        let block = state.block();
        let inventory = playing.player.inventory();
        let (item, stack) = stack_in(&inventory, playing.player.selected_slot.into());
        // `#prevents_bee_spawns_when_mining` and `#prevents_decorated_pot_shattering`.
        let silk_touch = tool::enchantment(stack, "minecraft:silk_touch") > 0;
        // `DebugStickItem.canDestroyBlock`: it changes the block instead, not done yet.
        if item == Item::DEBUG_STICK {
            return false;
        }
        let creative = playing.player.abilities.instabuild;
        // `canUseGameMasterBlocks`: a `GameMasterBlock` is for operators of level 2 in creative.
        let game_master = creative && self.commands.level(playing.uuid) >= 2;
        let master = [
            "CommandBlock",
            "JigsawBlock",
            "StructureBlock",
            "TestBlock",
            "TestInstanceBlock",
        ];
        if (creative && !against(playing, block).destroys_in_creative)
            || (master.contains(&block.class()) && !game_master)
            || restricted(playing, state)
        {
            return false;
        }
        // `preRemoveSideEffects` reads the items, which draws the loot, with no player.
        if state.block_entity() {
            self.unpack_loot(pos, None);
        }
        // What the chunk keeps of its block entity, gone with the block.
        let entity = match state.block_entity() {
            true => self.chunks.synced_block_entity([pos.x, pos.y, pos.z]),
            false => None,
        };
        // What the block is as it breaks. Without an entry, a pot has no sherds to let go.
        let broken = match entity {
            Some(_) => shattered(state, item, silk_touch),
            None => state,
        };
        let releases = !creative && !silk_touch;
        if let Some(why) = entity.and_then(|entity| kept_back(broken, entity, releases)) {
            log::debug!("{} at {pos:?} stays: it holds {why}", block.name());
            return false;
        }
        let entity = entity.cloned();
        // `TntBlock.playerWillDestroy`: an unstable one is lit by nobody, and drops nothing.
        let unstable = state.properties().any(|p| p == ("unstable", "true"));
        if block == Block::TNT && unstable && !creative && self.game_rules.values.tnt_explodes {
            self.prime_tnt([pos.x, pos.y, pos.z]);
        }
        // `playerWillDestroy`: the one who breaks it made its own particles.
        self.event_around(DESTROY_PARTICLES, pos, state.id().into(), Some(id));
        if has_tag(block, GUARDED) {
            self.anger_piglins(id, false);
        }
        let before = [1, -1].map(|dy| self.chunks.block_state(pos.x, pos.y + dy, pos.z));
        if creative {
            self.take_other_half(id, pos, state);
        }
        // `TripWireBlock.playerWillDestroy`.
        if state.block() == Block::TRIPWIRE && item == Item::SHEARS {
            self.chunks.disarm_string([pos.x, pos.y, pos.z], state);
        }
        let changed = self
            .chunks
            .change_block([pos.x, pos.y, pos.z], left_by(state), UPDATE_ALL);
        if changed {
            if creative && let Some(entity) = &entity {
                self.spill_creative(pos, state, entity);
            }
            // Now, before the drops of the block itself.
            self.spill_removed();
            if !creative {
                self.harvest(id, pos, broken, before, entity.as_ref());
            }
        }
        true
    }
}

#[cfg(test)]
pub(super) mod tests;
