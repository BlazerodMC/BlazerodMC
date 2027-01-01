//! The death of a player (`ServerPlayer.die`), its message (`CombatTracker`) and its respawn
//! (`PlayerList.respawn`).

use blazerod_data::{Block, BlockState, SoundEvent};
use blazerod_protocol::common::clientbound::PostEffects;
use blazerod_protocol::play::clientbound::{self as packets, GameEventKind, Sound, SoundHolder};
use blazerod_protocol::play::entity::{PlayerInfoUpdate, player_info};
use blazerod_protocol::play::{Clientbound, GlobalPos};
use blazerod_protocol::{BlockPos, List, RawNbt, VarInt};
use blazerod_text::{ClickEvent, HoverEvent, Text};
use blazerod_world::ChunkPos;
use blazerod_world::save::GameType;

use super::damage::{tagged, type_field};
use super::movement::{TRAPDOOR, tagged as tagged_block};
use super::place::BLOCKS_SOURCE;
use super::travel::Travel;
use super::{
    CLIENT_LOAD_TIMEOUT, Game, LEVELS, Playing, chunk_of, decorated_name, encoded, system_chat,
    track,
};
use crate::collision::BlockView;
use crate::player::Abilities;
use crate::spawn::find_spawn_under;

/// Ticks after which the body of a dead player is removed (`tickDeath`).
const DEATH_TICKS: i16 = 20;
/// Entity events: the death, then the removal of the body.
const DEATH_EVENT: i8 = 3;
const POOF_EVENT: i8 = 60;
/// Ticks without damage after which the tracker forgets what happened, and a fight.
const FORGOTTEN_AFTER: u32 = 100;
const FIGHT_FORGOTTEN_AFTER: u32 = 300;
/// `ChunkGenerator.getSpawnHeight` of noise terrain: where the ground is looked for from,
/// under a ceiling.
const SPAWN_HEIGHT: i32 = 64;
/// The `respawn_radius` game rule, whose stored value is not read yet (#217).
const RESPAWN_RADIUS: i32 = 10;

/// Where a player stands between death and respawn, and what led to it.
#[derive(Debug, Default)]
pub(super) struct Death {
    /// `waitingForRespawn`: from the death to the respawn, the client counts as not loaded.
    pub(super) waiting: bool,
    /// Asked to respawn: done once the chunks around the spawn are there.
    pub(super) requested: bool,
    /// The body is removed: nobody sees it and it sees nothing.
    pub(super) buried: bool,
    tracker: CombatTracker,
}

/// `CombatTracker`.
#[derive(Debug, Default)]
struct CombatTracker {
    entries: Vec<Entry>,
    /// The player's tick of the latest entry.
    last: u32,
    /// `inCombat`: a living entity hit since the tracker last forgot.
    fighting: bool,
}

/// `CombatEntry`.
#[derive(Debug, Clone)]
pub(super) struct Entry {
    pub(super) kind: u16,
    pub(super) damage: f32,
    pub(super) fall_distance: f32,
    /// `FellFromLocation`, the end of the language key.
    pub(super) fell_from: Option<&'static str>,
    /// The player who caused it (`DamageSource.causingEntity`) and their name.
    pub(super) attacker: Option<(i32, Text)>,
}

impl Death {
    pub(super) fn record(&mut self, tick: u32, entry: Entry) {
        let tracker = &mut self.tracker;
        let kept = if tracker.fighting {
            FIGHT_FORGOTTEN_AFTER
        } else {
            FORGOTTEN_AFTER
        };
        if tick.wrapping_sub(tracker.last) > kept {
            tracker.entries.clear();
            tracker.fighting = false;
        }
        tracker.fighting |= entry.attacker.is_some();
        tracker.entries.push(entry);
        tracker.last = tick;
    }
}

/// `getFellFromLocation` of the block last climbed.
pub(super) fn fell_from(climbed: BlockState) -> &'static str {
    let block = climbed.block();
    match block {
        Block::LADDER => "ladder",
        Block::VINE => "vines",
        Block::WEEPING_VINES | Block::WEEPING_VINES_PLANT => "weeping_vines",
        Block::TWISTING_VINES | Block::TWISTING_VINES_PLANT => "twisting_vines",
        Block::SCAFFOLDING => "scaffolding",
        _ if tagged_block(block, TRAPDOOR) => "ladder",
        _ => "other_climbable",
    }
}

/// What a fall, or a hit taken off a climb, has to exceed to be worth naming.
const WORTH_NAMING: f32 = 5.0;

/// The entry whose death message names the fall (`getMostSignificantFall`): the hit before the
/// longest fall, which is what made the player fall, else the hardest hit taken off a climb.
fn most_significant_fall(entries: &[Entry]) -> Option<Entry> {
    before_longest_fall(entries).or_else(|| hardest_off_a_climb(entries))
}

/// The entry before the first of the longest falls, or that fall when it is the first entry.
fn before_longest_fall(entries: &[Entry]) -> Option<Entry> {
    let (index, _) = entries
        .iter()
        .enumerate()
        .filter_map(|(index, entry)| Some((index, fall_length(entry)?)))
        .filter(|&(_, length)| length > WORTH_NAMING)
        .reduce(|longest, next| if next.1 > longest.1 { next } else { longest })?;
    Some(entries[index.saturating_sub(1)].clone())
}

/// How far a hit which counts as a fall fell; some count as longer than any other.
fn fall_length(entry: &Entry) -> Option<f32> {
    if tagged(entry.kind, "minecraft:always_most_significant_fall") {
        return Some(f32::MAX);
    }
    tagged(entry.kind, "minecraft:is_fall").then_some(entry.fall_distance)
}

/// The first of the hardest hits taken with a place fallen from.
fn hardest_off_a_climb(entries: &[Entry]) -> Option<Entry> {
    entries
        .iter()
        .filter(|entry| entry.fell_from.is_some())
        .reduce(|hardest, next| {
            if next.damage > hardest.damage {
                next
            } else {
                hardest
            }
        })
        .filter(|hardest| hardest.damage > WORTH_NAMING)
        .cloned()
}

/// `getDeathMessage`: what is said, with the players it names after the victim. `credit` is the
/// name of the player still credited for a death without an attacker, `held` the named item of an
/// attacker.
fn death_message(
    entries: &[Entry],
    victim: Text,
    credit: Option<Text>,
    held: impl Fn(i32) -> Option<Text>,
) -> Text {
    let Some(killing) = entries.last() else {
        return Text::translatable("death.attack.generic").arg(victim);
    };
    // With the name of the item, under its own key.
    let against = |key: String, (id, name): &(i32, Text), victim: Text| {
        let item = held(*id);
        let key = if item.is_some() {
            format!("{key}.item")
        } else {
            key
        };
        let message = Text::translatable(key).arg(victim).arg(name.clone());
        match item {
            Some(item) => message.arg(item),
            None => message,
        }
    };
    let variants = type_field(killing.kind, "death_message_type");
    if variants.as_deref() == Some("intentional_game_design") {
        let id = type_field(killing.kind, "message_id").unwrap_or_default();
        return intentional_design(&id, victim);
    }
    if variants.as_deref() == Some("fall_variants")
        && let Some(fall) = most_significant_fall(entries)
    {
        if tagged(fall.kind, "minecraft:is_fall")
            || tagged(fall.kind, "minecraft:always_most_significant_fall")
        {
            let from = fall.fell_from.unwrap_or("generic");
            return Text::translatable(format!("death.fell.accident.{from}")).arg(victim);
        }
        // Whoever made them fall, then whoever finished them.
        let pushed = fall.attacker.as_ref();
        let killer = killing.attacker.as_ref();
        return match (pushed, killer) {
            (Some(pushed), _) if killer.is_none_or(|killer| killer.1 != pushed.1) => {
                against("death.fell.assist".to_owned(), pushed, victim)
            }
            (_, Some(killer)) => against("death.fell.finish".to_owned(), killer, victim),
            _ => Text::translatable("death.fell.killer").arg(victim),
        };
    }
    let id = type_field(killing.kind, "message_id").unwrap_or_default();
    let key = format!("death.attack.{id}");
    match (&killing.attacker, credit) {
        (Some(attacker), _) => against(key, attacker, victim),
        (None, Some(credit)) => Text::translatable(format!("{key}.player"))
            .arg(victim)
            .arg(credit),
        (None, None) => Text::translatable(key).arg(victim),
    }
}

/// The message of a death by a block which blows up where it must not be used, with its link.
fn intentional_design(id: &str, victim: Text) -> Text {
    let word = Text::translatable(format!("death.attack.{id}.link"));
    let mut link = Text::translatable("chat.square_brackets").arg(word);
    let style = link.style_mut();
    let bug = "https://bugs.mojang.com/browse/MCPE-28723";
    style.click = Some(ClickEvent::OpenUrl(bug.into()));
    style.hover = Some(HoverEvent::ShowText(Box::new(Text::literal("MCPE-28723"))));
    Text::translatable(format!("death.attack.{id}.message"))
        .arg(victim)
        .arg(link)
}

impl Playing {
    /// Whether the body goes on this tick: `tickDeath` comes before the effects in vanilla.
    pub(super) fn goes_this_tick(&self) -> bool {
        self.player.health <= 0.0 && self.player.death_time >= DEATH_TICKS - 1
    }
}

impl Game {
    /// `ServerPlayer.die`. The `show_death_messages` rule is not read; no statistics.
    pub(super) fn die(&mut self, id: i32) {
        let Some(playing) = self.players.get(&id) else {
            return;
        };
        let credit = playing.damage.credit.and_then(|(by, _)| {
            let them = self.players.get(&by)?;
            Some(decorated_name(them))
        });
        // `createWitherRose`: where no player has the kill, the creature which hurt last.
        let slayer = playing
            .damage
            .slayer
            .filter(|_| playing.damage.credit.is_none());
        if slayer.is_some_and(|(by, ..)| self.is_wither(by)) {
            let at = playing.player.position;
            self.leave_rose(at);
        }
        let Some(playing) = self.players.get(&id) else {
            return;
        };
        let message = death_message(
            &playing.death.tracker.entries,
            decorated_name(playing),
            credit,
            |by| self.players.get(&by).and_then(Playing::named_weapon),
        );
        let Some(playing) = self.players.get_mut(&id) else {
            return;
        };
        playing.stop_using();
        playing.clear_fire();
        playing.set_frozen(0);
        playing.death.waiting = true;
        let [x, y, z] = playing.player.position.map(|c| c.floor() as i32);
        playing.player.last_death = Some(GlobalPos {
            dimension: playing.player.dimension.clone(),
            position: BlockPos { x, y, z },
        });
        let mut nbt = Vec::new();
        if blazerod_nbt::write_network(Some(&message.to_nbt()), &mut nbt).is_ok() {
            playing.send(&Clientbound::PlayerCombatKill(packets::PlayerCombatKill {
                player_id: VarInt(id),
                message: RawNbt(&nbt),
            }));
        }
        log::info!("{}", message.plain());
        if let Ok(message) = system_chat(&message) {
            self.broadcast(&message);
        }
        let killer = self.players.get(&id).and_then(|p| p.damage.credit);
        if let Some(playing) = self.players.get(&id)
            && playing.player.game_mode != GameType::Spectator
            && !self.rules.keep_inventory
        {
            // `getBaseExperienceReward`, at the place of the death (`dropExperience`).
            let player = &playing.player;
            // In `int` as vanilla: a huge level wraps, and nothing comes of a negative reward.
            let reward = player.xp_level.wrapping_mul(7).min(100);
            let at = player.position;
            self.drop_inventory(id);
            self.award_experience(at, [0.0; 3], reward);
        }
        self.count_death(id, killer.map(|(by, _)| by));
        self.count_own_death(id, killer.map(|(by, _)| by));
        self.show_to_viewers_and_self(
            id,
            Clientbound::EntityEvent(packets::EntityEvent {
                entity_id: id,
                event: DEATH_EVENT,
            }),
        );
        self.forgive(id);
    }

    /// Ages the dead, and brings back those who asked for it.
    pub(super) fn tick_deaths(&mut self) {
        let dead: Vec<i32> = self
            .players
            .iter()
            .filter(|(_, p)| p.player.health <= 0.0)
            .map(|(&id, _)| id)
            .collect();
        if dead.is_empty() {
            return;
        }
        let [x, _, z] = self.rules.spawn.pos;
        let center = ChunkPos {
            x: x >> 4,
            z: z >> 4,
        };
        for id in dead {
            let Some(playing) = self.players.get_mut(&id) else {
                continue;
            };
            if !playing.death.buried {
                playing.player.death_time = playing.player.death_time.saturating_add(1);
                if playing.player.death_time >= DEATH_TICKS {
                    self.show_to_viewers_and_self(
                        id,
                        Clientbound::EntityEvent(packets::EntityEvent {
                            entity_id: id,
                            event: POOF_EVENT,
                        }),
                    );
                    self.bury(id);
                }
            }
            let requested = self.players.get(&id).is_some_and(|p| p.death.requested);
            if !requested {
                continue;
            }
            // They come back in the dimension of their point, if it can be reached.
            let to = self.respawn_dimension(id);
            if to != self.dimension {
                self.travels.push(Travel {
                    id,
                    to,
                    place: None,
                    portal: None,
                    pearl: false,
                });
                continue;
            }
            // Vanilla loads them at once. A chunk of their point which cannot be loaded has
            // no bed.
            let home = self.dimension == self.spawn_rank();
            if home {
                self.hold_spawn(center);
            }
            let own = self.respawn_chunk(id);
            if let Some(own) = own {
                self.hold_spawn(own);
            }
            if (!home || matches!(self.spawn_ready(center), Some(Ok(()))))
                && own.is_none_or(|own| self.spawn_ready(own).is_some())
            {
                self.respawn(id);
            }
        }
    }

    /// Removes the body of a dead player (`removePlayerImmediately`): their window is closed and
    /// what it holds dropped, the others lose sight of them, and they lose sight of the world.
    pub(super) fn bury(&mut self, id: i32) {
        let Some(mut playing) = self.players.remove(&id) else {
            return;
        };
        self.drop_carried(&mut playing);
        // The one who respawns is a new player, who has opened no window.
        self.leave_containers(&mut playing);
        // Their respawn tries once again what could not be opened.
        self.forget_refusals();
        // A removed player is not ticked: the block they were mining is left.
        playing.mining = Default::default();
        playing.death.buried = true;
        // `triggerOnDeathMobEffects`: they go with the body, without a packet.
        playing.player.effects.clear();
        playing.chunks.leave();
        self.tickets.remove_player(playing.ticket);
        self.players.insert(id, playing);
        self.reconsider(id);
        self.reconsider_entities(id);
    }

    /// Where one appears at the world's spawn, in the dimension in the fields, whose chunks
    /// around it are there (`spawn_ready`).
    pub fn world_spawn_place(&mut self) -> [f64; 3] {
        let chunks = &self.chunks;
        let spawn = self.rules.spawn.pos;
        let center = chunk_of(spawn.map(f64::from));
        let chunk = |pos| chunks.get(pos).or_else(|| chunks.get(center));
        let random = &mut self.entities.random;
        let ceiling = LEVELS[self.dimension] == "minecraft:the_nether";
        find_spawn_under(
            |pos| chunk(pos).expect("spawn chunk").chunk.clone(),
            spawn,
            (self.rules.game_mode, RESPAWN_RADIUS),
            ceiling.then_some(SPAWN_HEIGHT),
            |bound| {
                use blazerod_worldgen::random::RandomSource;
                random.next_int_bounded(bound.try_into().unwrap_or(i32::MAX)) as u32
            },
        )
    }

    /// The rank of the dimension the dead player `id` comes back in: that of their point,
    /// else that of the world's spawn.
    fn respawn_dimension(&mut self, id: i32) -> usize {
        let point = self.players.get(&id);
        let point = point.and_then(|p| p.player.respawn.as_ref());
        let name = point.map(|point| point.dimension.clone());
        name.and_then(|name| self.reach_once(name.as_str()))
            .unwrap_or_else(|| self.spawn_rank())
    }

    /// `findRespawnDimension`: that of the world's spawn, else the overworld.
    fn spawn_rank(&mut self) -> usize {
        let name = self.rules.spawn.dimension.clone();
        self.reach_once(&name).unwrap_or(0)
    }

    /// The new player has no point (`copyRespawnPosition` is left out), and is told.
    fn lose_point(playing: &mut Playing) {
        playing.player.respawn = None;
        playing.send(&Clientbound::GameEvent(packets::GameEvent {
            event: GameEventKind::NoRespawnBlockAvailable,
            param: 0.0,
        }));
    }

    /// `RESPAWN_ANCHOR_DEPLETE`, told to the one who respawns if an anchor is at their point.
    fn hear_anchor(&mut self, playing: &mut Playing) {
        let here = LEVELS[self.dimension];
        let point = playing.player.respawn.as_ref();
        let Some(point) = point.filter(|point| point.dimension.as_str() == here) else {
            return;
        };
        let BlockPos { x, y, z } = point.position;
        let state = self.chunks.block_state(x, y, z);
        if state.is_none_or(|state| state.block() != Block::RESPAWN_ANCHOR) {
            return;
        }
        let event = i32::from(SoundEvent::BLOCK_RESPAWN_ANCHOR_DEPLETE.id());
        let seed = self.sound_seed([x, y, z].map(f64::from));
        playing.send(&Clientbound::Sound(Sound {
            sound: SoundHolder::Registered(event),
            source: VarInt(BLOCKS_SOURCE),
            x: x.saturating_mul(8),
            y: y.saturating_mul(8),
            z: z.saturating_mul(8),
            volume: 1.0,
            pitch: 1.0,
            seed,
        }));
    }

    /// `PlayerList.respawn`: beside their bed or anchor, else at the world spawn.
    fn respawn(&mut self, id: i32) {
        if self.players.get(&id).is_some_and(|p| !p.death.buried) {
            self.bury(id);
        }
        let beside = self.respawn_beside(id);
        // Nothing to come back to here: to the world's spawn, in its dimension.
        let home = self.spawn_rank();
        if self.dimension != home && !matches!(beside, Ok(Some(_))) {
            if beside.is_err()
                && let Some(playing) = self.players.get_mut(&id)
            {
                Self::lose_point(playing);
            }
            self.travels.push(Travel {
                id,
                to: home,
                place: None,
                portal: None,
                pearl: false,
            });
            return;
        }
        let position = match beside {
            Ok(Some((position, ..))) => position,
            _ => self.world_spawn_place(),
        };
        let rules = &self.rules;
        let (keep, hardcore) = (rules.keep_inventory, rules.hardcore);
        let (mut yaw, mut pitch) = (rules.spawn.yaw, rules.spawn.pitch);
        let missing = beside.is_err();
        if let Ok(Some((_, to_yaw, to_pitch))) = beside {
            (yaw, pitch) = (to_yaw, to_pitch);
        }
        // Their new body sits nowhere.
        self.get_off(id);
        let Some(mut playing) = self.players.remove(&id) else {
            return;
        };
        // `PlayerList.respawn` removes the player and adds them again.
        self.listed.retain(|&other| other != id);
        self.listed.push(id);
        let player = &mut playing.player;
        player.position = position;
        player.kept_place = None;
        (player.yaw, player.pitch) = (yaw, pitch);
        player.motion = [0.0; 3];
        player.on_ground = false;
        player.fall_distance = 0.0;
        (player.food, player.saturation) = (20, 5.0);
        (player.exhaustion, player.food_timer) = (0.0, 0);
        // Vanilla's new player has no cooldown, and neither has the client's.
        playing.cooldowns.clear();
        player.death_time = 0;
        player.portal_cooldown = 0;
        let spectator = player.game_mode == GameType::Spectator;
        if !keep && !spectator {
            // A new inventory: what the dead player put back in the old one goes with it.
            let inventory = player.inventory_mut();
            let _ = inventory.take_all();
            inventory.cursor = None;
            player.selected_slot = 0;
            // `ServerPlayer.restoreFrom`: the new player has no experience and no score.
            (player.xp_progress, player.xp_level, player.xp_total) = (0.0, 0, 0);
            player.score = 0;
        }
        player.reborn();
        player.health = player.max_health;
        if hardcore && !spectator {
            player.previous_game_mode = Some(player.game_mode);
            player.game_mode = GameType::Spectator;
        }
        let mut abilities = Abilities::default();
        abilities.apply(player.game_mode);
        player.abilities = abilities;
        playing.death = Death::default();
        playing.counted = Default::default();
        playing.damage = Default::default();
        playing.charge = Default::default();
        playing.loading = CLIENT_LOAD_TIMEOUT;
        playing.travel.restart(position);
        let dimension_type = self.dimension_type();
        playing.send_abilities();
        if missing {
            Self::lose_point(&mut playing);
        }
        playing.send(&Clientbound::Respawn(packets::Respawn {
            spawn: playing
                .player
                .spawn_info(dimension_type, self.noise_sea_level),
            data_to_keep: 0,
        }));
        playing.teleport();
        Self::send_spawn_position(&self.rules.spawn, &mut playing);
        self.send_difficulty(&mut playing);
        playing.send(&Clientbound::SetExperience(packets::SetExperience {
            progress: playing.player.xp_progress,
            level: VarInt(playing.player.xp_level),
            total: VarInt(playing.player.xp_total),
        }));
        playing.send(&Clientbound::PostEffects(PostEffects {
            post_effects: List(Vec::new()),
        }));
        self.level_info(&mut playing);
        self.send_permissions(id, &mut playing);
        self.hear_anchor(&mut playing);
        if hardcore {
            playing.send(&Clientbound::GameEvent(packets::GameEvent {
                event: GameEventKind::ChangeGameMode,
                param: f32::from(GameType::Spectator as u8),
            }));
        }
        let inventory = playing.player.inventory();
        playing.body =
            super::visibility::Body::new(id, &playing.player, &playing.client, &inventory);
        if let Ok((content, stripped)) = inventory.content() {
            playing.body.equipment.sent(stripped);
            playing.out.push(content);
        }
        playing.ticket = playing.chunk_pos();
        self.tickets.add_player(playing.ticket);
        track(&mut playing, self.rules.view_distance, &mut self.tickets);
        self.players.insert(id, playing);
        self.hide(id);
        self.show_newcomer(id);
        if hardcore
            && let Some(playing) = self.players.get(&id)
            && let Ok(update) = encoded(&Clientbound::PlayerInfoUpdate(PlayerInfoUpdate {
                actions: player_info::UPDATE_GAME_MODE,
                players: vec![playing.info()],
            }))
        {
            self.broadcast(&update);
        }
    }
}

#[cfg(test)]
pub(super) mod tests;
