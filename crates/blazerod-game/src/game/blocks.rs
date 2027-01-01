//! What the watchers of a chunk learn of its changed blocks, once per tick
//! (`ChunkHolder.broadcastChanges`), and the particles of the destroyed ones.

use blazerod_data::{Block, BlockState, SoundEvent};
use blazerod_nbt::{Compound, Tag};
use std::collections::{BTreeMap, BTreeSet};

use blazerod_protocol::play::clientbound::{BlockUpdate, LevelEvent, SectionBlocksUpdate};
use blazerod_protocol::play::{BlockEntityData, Clientbound};
use blazerod_protocol::{BlockPos, List, VarInt, VarLong};
use blazerod_world::ChunkPos;
use blazerod_worldgen::random::RandomSource;

use super::buttons;
use super::place::BLOCKS_SOURCE;
use super::plates::Weighing;
use super::{Game, Out, Playing, encoded};
use crate::block_entity;
use crate::chunk_levels::BLOCK_TICKING_LEVEL;
use crate::chunk_packet::encode_light_update;
use crate::collision::BlockView;
use crate::container;
use crate::post_processing::{MARKS_A_TICK, distance_to_nearest};

/// `LevelEvent.PARTICLES_DESTROY_BLOCK`, its data being the destroyed state.
const DESTROY_PARTICLES: i32 = 2001;
/// `LevelEvent` 2014, the same particles.
const DESTROY_PARTICLES_SILENT: i32 = 2014;
/// How far a level event is heard (`ServerLevel.levelEvent`).
const EVENT_RANGE: f64 = 64.0;

/// `SectionPos.asLong`.
fn packed(x: i32, y: i32, z: i32) -> i64 {
    (i64::from(x) & 0x3f_ffff) << 42 | (i64::from(z) & 0x3f_ffff) << 20 | (i64::from(y) & 0xf_ffff)
}

impl Game {
    /// The chunks which have just come to tick blocks get what generation left to them.
    pub(super) fn post_process_chunks(&mut self) {
        let tickets = &self.tickets;
        let full = |at| tickets.levels(at).loading <= BLOCK_TICKING_LEVEL;
        let near: Vec<ChunkPos> = self.players.values().map(Playing::chunk_pos).collect();
        let distance = |at| distance_to_nearest(&near, at);
        let marks = self
            .chunks
            .take_post_processing(full, distance, MARKS_A_TICK);
        // What it makes heard is told with the fluid ticks.
        self.chunks.post_process(&marks, &mut self.loot.level);
    }

    /// `blockTicks.tick` in `ServerLevel.tick`: the due ticks of the chunks which tick blocks.
    pub(super) fn tick_blocks(&mut self) {
        let tickets = &self.tickets;
        // The full status of a chunk is that of its loading level, what runs that of its
        // simulation level.
        let starting = |at| tickets.levels(at).loading <= BLOCK_TICKING_LEVEL;
        let ticking = |at| tickets.levels(at).simulation <= BLOCK_TICKING_LEVEL;
        // What lies on the plates which tick now.
        let mut weighing = Weighing::default();
        for (at, tick) in self.chunks.due_ticks(self.time, starting, ticking) {
            if matches!(tick.kind, Block::DROPPER | Block::DISPENSER) {
                self.chunks.has_run(&tick);
                self.tick_dropper(tick.pos);
                continue;
            }
            if tick.kind == Block::CRAFTER {
                self.chunks.has_run(&tick);
                self.tick_crafter(tick.pos);
                continue;
            }
            // Barrels and chests count who looks into them.
            if tick.kind == Block::ENDER_CHEST || container::kind(tick.kind).is_some() {
                let [x, y, z] = tick.pos;
                let there = self.chunks.block_state(x, y, z);
                if there.is_some_and(|state| state.block() == tick.kind) {
                    self.recheck_openers(tick.pos);
                }
                continue;
            }
            if tick.kind == Block::FIRE {
                self.tick_fire(tick.pos);
                continue;
            }
            // A button which an arrow holds asks again later.
            if buttons::answers_arrows(tick.kind) {
                let [x, y, z] = tick.pos;
                let there = self.chunks.block_state(x, y, z);
                if let Some(state) = there.filter(|state| state.block() == tick.kind)
                    && self.held_by_arrow(tick.pos, state)
                    && let Some(again) = tick.kind.opening().and_then(|kind| kind.press_ticks)
                {
                    self.chunks.has_run(&tick);
                    let priority = blazerod_world::ticks::NORMAL_PRIORITY;
                    self.chunks
                        .schedule_tick(tick.pos, tick.kind, again.into(), priority);
                    continue;
                }
            }
            if tick.kind == Block::TRIPWIRE {
                self.chunks.has_run(&tick);
                self.tick_string(tick.pos, &mut weighing);
                continue;
            }
            if tick.kind.opening().is_some_and(|kind| kind.plate.is_some()) {
                self.chunks.has_run(&tick);
                let [x, y, z] = tick.pos;
                let there = self.chunks.block_state(x, y, z);
                if there.is_some_and(|state| state.block() == tick.kind) {
                    self.tick_plate(tick.pos, &mut weighing);
                }
                continue;
            }
            if let Some(sound) = self.chunks.tick_block(at, tick) {
                let at = tick.pos.map(|c| f64::from(c) + 0.5);
                self.play_sound(None, at, sound, BLOCKS_SOURCE, 1.0, 1.0);
            }
            self.spawn_fallen();
        }
    }

    /// `light_update` of the sections changed since the last tick, only to the players who have
    /// the chunk at the edge of what they see: the others compute its light themselves
    /// (`ChunkHolder.broadcastChanges`, `ChunkMap.isChunkOnTrackedBorder`).
    pub(super) fn send_light_changes(&mut self) {
        for (pos, changed) in self.chunks.take_relit() {
            let Some(chunk) = self.chunks.sendable(pos) else {
                continue;
            };
            let mut bytes = Vec::new();
            let (sky, block) = (Some(&changed.sky[..]), Some(&changed.block[..]));
            if encode_light_update(pos, &chunk.light, sky, block, &mut bytes).is_err() {
                continue;
            }
            let out = Out::Packet(bytes.into());
            for playing in self.players.values_mut() {
                if playing.chunks.is_on_border(pos) {
                    playing.out.push(out.clone());
                }
            }
        }
    }

    pub(super) fn send_block_changes(&mut self) {
        // Vanilla sends the particles as the block is destroyed, so before the tick's blocks.
        self.spill_removed();
        let destroyed = std::mem::take(&mut self.chunks.destroyed);
        self.drop_destroyed(&destroyed);
        let soaked = std::mem::take(&mut self.chunks.soaked);
        self.drop_destroyed(&soaked);
        self.chunks.washed_entities.clear();
        // `destroyBlock` of a fire breaks nothing to see.
        let broken = |state: &BlockState| !matches!(state.block(), Block::FIRE | Block::SOUL_FIRE);
        for (pos, state) in destroyed.into_iter().filter(|(_, state)| broken(state)) {
            // A straw bed goes without the sound of a broken block.
            let event = match state.block() {
                Block::STRAW_BED => DESTROY_PARTICLES_SILENT,
                _ => DESTROY_PARTICLES,
            };
            self.level_event(event, pos, state.id().into());
        }
        self.send_rings();
        self.send_tilts();
        self.send_hook_sounds();
        for (pos, event, data) in std::mem::take(&mut self.chunks.level_events) {
            self.level_event(event, pos, data);
        }
        for (pos, sound) in std::mem::take(&mut self.chunks.sounds) {
            let at = pos.map(|c| f64::from(c) + 0.5);
            // What a shelf says has no chance in it.
            let shelf = [
                SoundEvent::BLOCK_SHELF_ACTIVATE,
                SoundEvent::BLOCK_SHELF_DEACTIVATE,
            ]
            .iter()
            .any(|said| i32::from(said.id()) == sound);
            let pitch = match shelf {
                true => 1.0,
                false => self.entities.random.next_float() * 0.1 + 0.9,
            };
            self.play_sound(None, at, sound, BLOCKS_SOURCE, 1.0, pitch);
        }
        // By chunk, then by section: each position once, with its state now.
        let mut sections: BTreeMap<(i32, i32, i32), BTreeSet<[i32; 3]>> = BTreeMap::new();
        for [x, y, z] in std::mem::take(&mut self.chunks.block_changes) {
            let section = (x >> 4, z >> 4, y >> 4);
            sections.entry(section).or_default().insert([x, y, z]);
        }
        for ((x, z, y), positions) in sections {
            let state = |[x, y, z]: [i32; 3]| {
                let state = self.chunks.block_state(x, y, z)?;
                Some(([x, y, z], state.id()))
            };
            let changes: Vec<_> = positions.into_iter().filter_map(state).collect();
            let packet = match changes[..] {
                [] => continue,
                [([x, y, z], state)] => Clientbound::BlockUpdate(BlockUpdate {
                    position: BlockPos { x, y, z },
                    state: VarInt(state.into()),
                }),
                _ => Clientbound::SectionBlocksUpdate(SectionBlocksUpdate {
                    section: packed(x, y, z),
                    changes: List(
                        changes
                            .iter()
                            .map(|&(at, state)| change(at, state))
                            .collect(),
                    ),
                }),
            };
            let Ok(out) = encoded(&packet) else {
                continue;
            };
            let pos = ChunkPos { x, z };
            // `broadcastBlockEntity`, after the blocks.
            let entities = changes.iter().filter_map(|&(at, _)| {
                let data = self.sign_data(at).or_else(|| self.banner_data(at));
                let data = data.or_else(|| self.trial_data(at));
                data.or_else(|| self.spawner_data(at))
                    .or_else(|| self.campfire_data(at))
            });
            let entities: Vec<_> = entities.collect();
            for out in std::iter::once(out).chain(entities) {
                for playing in self.players.values_mut() {
                    if playing.chunks.is_tracked(pos) {
                        playing.out.push(out.clone());
                    }
                }
            }
        }
    }

    /// `block_entity_data` of the spawner at `at`: what turns in its cage.
    fn spawner_data(&self, at @ [x, y, z]: [i32; 3]) -> Option<Out> {
        let state = self.chunks.block_state(x, y, z)?;
        if state.block() != Block::SPAWNER {
            return None;
        }
        let tag = crate::chunk_packet::spawner_update(self.chunks.block_entity(at)?);
        let data = BlockEntityData {
            position: BlockPos { x, y, z },
            kind: block_entity::kind(state.block())?,
            tag: Some(tag),
        };
        encoded(&Clientbound::BlockEntityData(data)).ok()
    }

    /// `block_entity_data` of the trial spawner at `at`, if there is one.
    fn trial_data(&self, at @ [x, y, z]: [i32; 3]) -> Option<Out> {
        let state = self.chunks.block_state(x, y, z)?;
        if state.block() != Block::TRIAL_SPAWNER {
            return None;
        }
        let tag = crate::trial_spawner::update_tag(state, self.chunks.block_entity(at)?);
        let data = BlockEntityData {
            position: BlockPos { x, y, z },
            kind: block_entity::kind(state.block())?,
            tag: Some(Tag::Compound(tag)),
        };
        encoded(&Clientbound::BlockEntityData(data)).ok()
    }

    /// `block_entity_data` of the banner, shelf, vault, suspicious block, beacon or pot at
    /// `at`, if there is one: what it shows is seen at once.
    fn banner_data(&self, at @ [x, y, z]: [i32; 3]) -> Option<Out> {
        let state = self.chunks.block_state(x, y, z)?;
        let kind = block_entity::kind(state.block())?;
        if !matches!(
            kind.name(),
            "minecraft:banner"
                | "minecraft:shelf"
                | "minecraft:vault"
                | "minecraft:brushable_block"
                | "minecraft:beacon"
                | "minecraft:decorated_pot"
        ) {
            return None;
        }
        let tag = block_entity::update_tag(kind, self.chunks.block_entity(at)?);
        let data = BlockEntityData {
            position: BlockPos { x, y, z },
            kind,
            // Sent with nothing in it for a plain one.
            tag: Some(tag.unwrap_or_else(|| Tag::Compound(Compound::new()))),
        };
        encoded(&Clientbound::BlockEntityData(data)).ok()
    }

    pub(super) fn level_event(&mut self, event: i32, at: [i32; 3], data: i32) {
        self.level_event_except(None, event, at, data);
    }

    /// The same but for `except`, whose client has shown it already.
    pub(super) fn level_event_except(
        &mut self,
        except: Option<i32>,
        event: i32,
        [x, y, z]: [i32; 3],
        data: i32,
    ) {
        let packet = Clientbound::LevelEvent(LevelEvent {
            event,
            position: BlockPos { x, y, z },
            data,
            global: false,
        });
        let Ok(out) = encoded(&packet) else {
            return;
        };
        for (&id, playing) in &mut self.players {
            if Some(id) == except {
                continue;
            }
            let away = playing.player.position.iter().zip([x, y, z]);
            let squared: f64 = away.map(|(&at, c)| (f64::from(c) - at).powi(2)).sum();
            if squared < EVENT_RANGE * EVENT_RANGE {
                playing.out.push(out.clone());
            }
        }
    }
}

/// One entry of `section_blocks_update`.
fn change([x, y, z]: [i32; 3], state: u16) -> VarLong {
    let local = (x & 15) << 8 | (z & 15) << 4 | (y & 15);
    VarLong(i64::from(state) << 12 | i64::from(local))
}

#[cfg(test)]
mod tests {
    use blazerod_data::Block;
    use blazerod_data::packets::play::clientbound as ids;
    use blazerod_world::light::ChangedSections;
    use blazerod_world::save::GameType;

    use super::*;
    use crate::game::movement::tests::{FLOOR, arrive, world};
    use crate::game::{Input, Out};
    use crate::world_change::UPDATE_ALL;

    fn told(game: &mut Game, id: i32) -> Vec<Clientbound<'static>> {
        use blazerod_data::packets::play::clientbound as ids;
        let read = |out: Out| {
            let Out::Packet(body) = out else {
                return None;
            };
            let wanted = [
                ids::BLOCK_UPDATE,
                ids::SECTION_BLOCKS_UPDATE,
                ids::LEVEL_EVENT,
            ];
            let kind = body.first().copied()?;
            if !wanted.contains(&kind.into()) {
                return None;
            }
            // These three packets borrow nothing: a leaked body keeps the signature simple.
            Clientbound::decode(body.to_vec().leak()).ok()
        };
        game.take_out(id).into_iter().filter_map(read).collect()
    }

    #[test]
    fn a_light_change_is_only_told_to_those_at_the_edge_of_whom_it_is() {
        let (mut game, id) = world(GameType::Survival, &[]);
        game.take_out(id);
        let mut changed = ChangedSections::default();
        changed.block[0] = 0b10;
        let told = |game: &mut Game, x| {
            game.chunk_relit(ChunkPos { x, z: 0 }, &changed);
            game.tick();
            let light = |out: &Out| matches!(out, Out::Packet(body) | Out::Signed(body, _) if i32::from(body[0]) == ids::LIGHT_UPDATE);
            game.take_out(id).iter().filter(|out| light(out)).count()
        };
        // The chunk of the player is inside what it is sent, the next one at its edge.
        assert_eq!(told(&mut game, 0), 0);
        assert_eq!(told(&mut game, 1), 1);
        assert_eq!(told(&mut game, 2), 0);
        // The light of a tick comes before its blocks.
        let glass = Block::GLASS.default_state();
        assert!(
            game.chunks
                .change_block([16, FLOOR as i32, 0], glass, UPDATE_ALL)
        );
        game.chunk_relit(ChunkPos { x: 1, z: 0 }, &changed);
        game.tick();
        let wanted = [ids::LIGHT_UPDATE, ids::BLOCK_UPDATE];
        let sent: Vec<i32> = game
            .take_out(id)
            .into_iter()
            .filter_map(|out| match out {
                Out::Packet(body) | Out::Signed(body, _) => Some(i32::from(body[0])),
                _ => None,
            })
            .filter(|kind| wanted.contains(kind))
            .collect();
        assert_eq!(sent, wanted);
    }

    /// The level events a tick sends, with their data.
    fn events(game: &mut Game, id: i32) -> Vec<(i32, i32)> {
        game.tick();
        let event = |packet| match packet {
            Clientbound::LevelEvent(event) => Some((event.event, event.data)),
            _ => None,
        };
        told(game, id).into_iter().filter_map(event).collect()
    }

    #[test]
    fn a_bed_without_its_other_half_shows_the_particles_of_its_kind() {
        let y = FLOOR as i32;
        for (bed, event) in [(Block::RED_BED, 2001), (Block::STRAW_BED, 2014)] {
            let (mut game, id) = world(GameType::Survival, &[]);
            let half = |part| {
                let half = bed.default_state().with_property("part", part);
                half.and_then(|half| half.with_property("facing", "east"))
                    .expect("a half")
            };
            let (foot, head) = (half("foot"), half("head"));
            game.chunks.change_block([2, y, 0], foot, 0);
            game.chunks.change_block([3, y, 0], head, 0);
            game.take_out(id);
            let air = Block::AIR.default_state();
            assert!(game.chunks.change_block([2, y, 0], air, UPDATE_ALL));
            assert_eq!(
                events(&mut game, id),
                [(event, head.id().into())],
                "{bed:?}"
            );
        }
    }

    #[test]
    fn an_egg_is_heard_or_seen_as_it_is_written_on_its_ground() {
        let y = FLOOR as i32;
        let turtle = Block::TURTLE_EGG.default_state();
        let two = turtle.with_property("eggs", "2").expect("eggs");
        let sniffer = Block::SNIFFER_EGG.default_state();
        for (egg, ground, expected) in [
            (sniffer, Block::MOSS_BLOCK, Some((3009, 0))),
            (sniffer, Block::STONE, None),
            (turtle, Block::SAND, Some((2012, 15))),
            (two, Block::SAND, Some((2012, 15))),
            (turtle, Block::STONE, None),
        ] {
            let (mut game, id) = world(GameType::Survival, &[]);
            let under = ground.default_state();
            game.chunks.change_block([2, y - 1, 0], under, 0);
            game.take_out(id);
            assert!(game.chunks.change_block([2, y, 0], egg, UPDATE_ALL));
            let expected = Vec::from_iter(expected);
            assert_eq!(events(&mut game, id), expected, "{egg:?} on {ground:?}");
            // Written again as it is, nothing was placed.
            game.chunks.change_block([2, y, 0], egg, UPDATE_ALL);
            assert_eq!(events(&mut game, id), []);
        }
    }

    #[test]
    fn a_tick_tells_the_watchers_what_changed_and_what_broke() {
        let y = FLOOR as i32;
        let (mut game, id) = world(GameType::Survival, &[]);
        let torch = Block::TORCH.default_state();
        let air = Block::AIR.default_state();
        let stone = Block::STONE.default_state();
        assert!(game.chunks.change_block([2, y, 0], torch, UPDATE_ALL));
        assert!(told(&mut game, id).is_empty());
        game.tick();
        let one = BlockUpdate {
            position: BlockPos { x: 2, y, z: 0 },
            state: VarInt(torch.id().into()),
        };
        assert_eq!(told(&mut game, id), [Clientbound::BlockUpdate(one)]);
        // The floor under it goes: both positions in one packet, and the particles of the torch.
        assert!(game.chunks.change_block([2, y - 1, 0], air, UPDATE_ALL));
        game.tick();
        let section = packed(0, (y - 1) >> 4, 0);
        assert_eq!((y - 1) >> 4, y >> 4, "one section");
        let changes = [[2, y - 1, 0], [2, y, 0]].map(|at| change(at, air.id()));
        let both = SectionBlocksUpdate {
            section,
            changes: List(changes.to_vec()),
        };
        let particles = LevelEvent {
            event: DESTROY_PARTICLES,
            position: BlockPos { x: 2, y, z: 0 },
            data: torch.id().into(),
            global: false,
        };
        assert_eq!(
            told(&mut game, id),
            [
                Clientbound::LevelEvent(particles),
                Clientbound::SectionBlocksUpdate(both)
            ]
        );
        // Unchanged, nothing is written nor told.
        assert!(!game.chunks.change_block([2, y, 0], air, UPDATE_ALL));
        // Without `UPDATE_CLIENTS`, stored and nothing said.
        assert!(game.chunks.change_block([2, y, 0], stone, 0));
        game.tick();
        assert!(told(&mut game, id).is_empty());
    }

    #[test]
    fn a_section_is_written_as_vanilla_writes_it() {
        let (mut game, id) = world(GameType::Survival, &[]);
        // A second player, who has gone and no longer has these chunks.
        let away = arrive(&mut game, GameType::Survival, 2);
        game.players
            .get_mut(&away)
            .unwrap()
            .place([1000.5, FLOOR, 1000.5]);
        game.update_view(away);
        // The rest of the chunks around the first player.
        for _ in 0..8 {
            game.input(id, Input::ChunkBatch(64.0)).unwrap();
            game.tick();
        }
        game.take_out(id);
        game.take_out(away);
        let stone = Block::STONE.default_state();
        assert!(game.chunks.change_block([-3, -57, -26], stone, UPDATE_ALL));
        assert!(game.chunks.change_block([-2, -52, -23], stone, UPDATE_ALL));
        game.tick();
        // `SectionPos.asLong(-1, -4, -2)` and state 1 at (13, 7, 6) and (14, 12, 9), from vanilla.
        let both = SectionBlocksUpdate {
            section: -1_048_580,
            changes: List(vec![VarLong(0x1d67), VarLong(0x1e9c)]),
        };
        assert_eq!(
            told(&mut game, id),
            [Clientbound::SectionBlocksUpdate(both)]
        );
        assert!(told(&mut game, away).is_empty());
    }

    #[test]
    fn particles_reach_64_blocks() {
        let y = FLOOR as i32;
        for (x, heard) in [(65.0, 1), (68.0, 0)] {
            let (mut game, id) = world(GameType::Survival, &[]);
            let torch = Block::TORCH.default_state();
            assert!(game.chunks.change_block([2, y, 0], torch, UPDATE_ALL));
            game.players.get_mut(&id).unwrap().place([x, FLOOR, 0.5]);
            game.take_out(id);
            let air = Block::AIR.default_state();
            game.chunks.change_block([2, y - 1, 0], air, UPDATE_ALL);
            game.send_block_changes();
            let particles = told(&mut game, id)
                .into_iter()
                .filter(|packet| matches!(packet, Clientbound::LevelEvent(_)))
                .count();
            assert_eq!(particles, heard, "{x}");
        }
    }
}
