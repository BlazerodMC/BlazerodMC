//! The tick's side of the connections: who holds which player, and the game they play in.
//! Vanilla's `PacketProcessor` and `PlayerList`.

use std::collections::HashMap;
use std::collections::HashSet;
use std::io;
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::sleep;
use std::time::{Duration, Instant};

use blazerod_game::game::{
    Answer, Arrival, CommandRules, ConsoleOutput, EntityJob, Game, Input, InvalidMovement,
    OVERWORLD, Rules, chunk_of,
};
use blazerod_game::loaded_chunks::LoadedChunk;
use blazerod_game::loaded_chunks::poi::{Found, locate_stored};
use blazerod_game::loot::RandomSequences;
use blazerod_game::map::COUNTER;
use blazerod_game::player::Player;
use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::Identifier;
use blazerod_protocol::Uuid;
use blazerod_protocol::status::PlayerSample;
use blazerod_text::Text;
use blazerod_world::ChunkPos;
use blazerod_world::light::ChangedSections;
use blazerod_world::region::Compression;
use blazerod_world::save::WorldDir;
use blazerod_world::save::{GameType, LevelData, Spawn as WorldSpawn};
use tokio::sync::{mpsc, oneshot};

use crate::bridge::{
    Admit, Gate, INBOX, Inbound, Join, Outbox, Prepare, Prepared, REQUESTS, Refusal, Request,
    ToClient,
};
use crate::chunks::{Saver, Source};
use crate::config::Config;
use crate::entities::EntityFiles;
use crate::generator::Terrain;
use crate::journal;
use crate::light::{Light, Lit};
use crate::lists::Lists;
use crate::locate::{Broken, Locator};
use crate::storage::{
    Arrivals, CHUNK_TICKETS, COMMAND_STORAGE, GAME_RULES, RANDOM_SEQUENCES, SCOREBOARD, Storage,
    WEATHER, WORLD_BORDER, WORLD_CLOCKS, Written, random,
};
use crate::world::{self, World};
use blazerod_game::game::Wanted;

/// `MinecraftServer.STATUS_EXPIRE_TIME_NANOS`, in ticks.
const STATUS_INTERVAL: u32 = 100;
/// `MinecraftServer.buildPlayerStatus`.
const SAMPLE: usize = 12;
/// `ChunkMap.saveChunksEagerly`: the chunks handed to the writer in one tick, and the writes
/// under way beyond which no more are.
const SAVES_PER_TICK: usize = 20;
const ACTIVE_WRITES: usize = 128;
/// `ANONYMOUS_PLAYER_PROFILE`.
const ANONYMOUS: &str = "Anonymous Player";
/// How long a stopping server waits for its players to be told.
const GOODBYE: Duration = Duration::from_secs(2);
const NO_TERRAIN: &str = "This world cannot be entered yet: BlazerodMC only generates the \
    terrain of flat worlds.";

/// One connection from its `prepare_spawn` on. Only one of those of a player enters the
/// world, so that its file is never written by two.
struct Session {
    uuid: u128,
    inbox: mpsc::Receiver<Inbound>,
    spawn: Spawn,
    /// While its file is read and its chunks arrive, before it enters.
    joining: Option<(Box<Join>, Entry)>,
    /// Once it is in the world.
    playing: Option<Playing>,
    /// The next packet, kept for a later tick.
    /// An input that waits for a later tick, with what tells its connection once it is handled.
    held: Option<(Input, Option<oneshot::Sender<()>>)>,
}

/// `PrepareSpawnTask`.
enum Spawn {
    /// The file is being read; then the connection is answered.
    Reading(oneshot::Receiver<Prepared>, oneshot::Sender<Prepared>),
    /// The chunks around where the player appears are being loaded.
    Loading(Box<Player>, oneshot::Sender<Prepared>),
    /// Where the player appears, its chunks kept until it does.
    At {
        dimension: Identifier,
        position: [f64; 3],
        yaw: f32,
        pitch: f32,
    },
    Refused,
}

impl Spawn {
    /// The chunk whose surroundings are held for the entry, and its dimension.
    fn center(&self) -> Option<(Identifier, ChunkPos)> {
        match self {
            Self::Loading(player, _) => Some((player.dimension.clone(), chunk_of(player.position))),
            Self::At {
                dimension,
                position,
                ..
            } => Some((dimension.clone(), chunk_of(*position))),
            Self::Reading(..) | Self::Refused => None,
        }
    }
}

/// The file of an entering player, read again.
enum Entry {
    Reading(oneshot::Receiver<Prepared>),
    Read(Box<Player>),
}

/// What a player is told when a chunk it needs cannot be loaded.
fn no_terrain(reason: &str) -> Text {
    Text::literal(format!(
        "This world cannot be entered where you are: a chunk there cannot be loaded \
         ({reason}). It is left untouched."
    ))
}

struct Playing {
    id: i32,
    name: String,
    outbox: Outbox,
}

#[cfg(test)]
type Look = Box<dyn FnOnce(&Players)>;

pub struct Players {
    pub game: Game,
    /// Where `/locate` searches.
    locator: Locator,
    nether_files: NetherFiles,
    portal_reads: portal_records::PortalReads,
    requests: mpsc::Receiver<Request>,
    /// Where the chunks come from.
    source: Arc<Source>,
    sessions: Vec<Session>,
    /// The players of the sessions which are `joining`: in the world, as far as the
    /// others are concerned.
    entering: HashSet<u128>,
    /// Logins which wait for their player to be in the world, to have it leave.
    waiting: Vec<Admit>,
    storage: Storage,
    /// The players saved until now: the chunks handed over from here on are written after them.
    written: Option<Written>,
    light: Light,
    saver: Saver,
    /// The disk of the world, whose warnings the tick sends.
    disk: Arc<crate::disk::Disk>,
    entity_files: EntityFiles,
    /// The files of the other dimensions which are open.
    dimensions: Vec<dimensions::Files>,
    /// The dimensions the server can open, which the file thread reads.
    elsewhere: Arc<Mutex<Vec<&'static str>>>,
    /// The files of the dimensions which the game opened and no turn has taken yet.
    prepared: Arc<Mutex<Vec<dimensions::Files>>>,
    #[cfg(test)]
    flat_nether: Option<blazerod_world::flat::FlatSettings>,
    /// What the files of another dimension are opened with.
    dir: Arc<WorldDir>,
    writing: (Compression, bool),
    /// `level.dat` as read at the start: only its time changes while running.
    level: LevelData,
    /// The game mode of who arrives, which the file thread reads.
    arrival_mode: Arc<Mutex<GameType>>,
    arrival_spawn: Arc<Mutex<WorldSpawn>>,
    force_gamemode: bool,
    hide_online_players: bool,
    /// Whether the status is out of date (`invalidateStatus`).
    changed: bool,
    status_ticks: u32,
    /// Whether the last status said secure chat is enforced.
    status_secure: bool,
    /// Looks at the disk when the stop starts to wait for the light.
    #[cfg(test)]
    before_the_light: Option<Look>,
    /// Looks at the disk when chunks are about to be handed to their writer.
    #[cfg(test)]
    at_the_hand_over: Option<Look>,
}

/// `RegionFileVersion.configure`.
fn compression(config: &Config) -> Compression {
    let name = config.region_file_compression.as_str();
    Compression::from_option(name).unwrap_or_else(|| {
        log::error!(
            "Invalid `region-file-compression` value `{name}` in server.properties. Please \
             use one of: deflate, none, lz4"
        );
        Compression::default()
    })
}

/// Whether the saved tickets of the dimension hold any.
fn forces_chunks(dir: &WorldDir, dimension: &str) -> bool {
    let data = dir.load_saved_data(Some(dimension), CHUNK_TICKETS);
    let Ok(Some(Tag::Compound(data))) = data else {
        return false;
    };
    matches!(data.get("tickets"), Some(Tag::List(list)) if !list.is_empty())
}

/// `world_clocks.dat`, `weather.dat` and the overworld's `world_border.dat`. Unreadable data is
/// set aside: the clocks then start again from the game time, the weather clear and the border
/// the default one.
fn load_world_state(
    dir: &WorldDir,
    dimension: Option<&str>,
    id: &str,
    what: &str,
    load: impl FnOnce(&Tag) -> bool,
) -> io::Result<()> {
    let problem = match dir.load_saved_data(dimension, id) {
        Ok(None) => return Ok(()),
        Ok(Some(data)) if load(&data) => return Ok(()),
        Ok(Some(_)) => "it is not as vanilla writes it".to_owned(),
        Err(error @ blazerod_world::Error::Corrupt(_)) => error.to_string(),
        Err(error) => return Err(io::Error::other(error)),
    };
    let aside = dir
        .set_aside_saved_data(dimension, id)
        .map_err(io::Error::other)?;
    log::error!(
        "{what} start again, {problem}; the file is kept in {}",
        aside.display()
    );
    Ok(())
}

/// `random_sequences.dat`. Unreadable data is set aside, and new sequences start: vanilla starts
/// them too, and writes over the file.
fn sequences(dir: &WorldDir) -> io::Result<RandomSequences> {
    let problem = match dir.load_saved_data(None, RANDOM_SEQUENCES) {
        Ok(None) => return Ok(RandomSequences::default()),
        Ok(Some(data)) => match RandomSequences::load(&data) {
            Some(sequences) => return Ok(sequences),
            None => "it is not as vanilla writes it".to_owned(),
        },
        Err(error @ blazerod_world::Error::Corrupt(_)) => error.to_string(),
        Err(error) => return Err(io::Error::other(error)),
    };
    let aside = dir
        .set_aside_saved_data(None, RANDOM_SEQUENCES)
        .map_err(io::Error::other)?;
    log::error!(
        "The random sequences start again, {problem}; the file is kept in {}",
        aside.display()
    );
    Ok(RandomSequences::default())
}

/// The files of the nether, once it has been opened: what `/locate` reads of its chunks.
type NetherFiles = Arc<Mutex<Option<Arc<Source>>>>;

/// The search of `/locate`: that of the noise terrain of the dimension asked, or in a flat
/// world, which has no structure here, its one biome at the first block vanilla looks at.
fn locator(world: &World, source: &Arc<Source>, nether: &NetherFiles) -> io::Result<Locator> {
    let stored = source.stored_structures();
    let points = source.stored_points();
    let noise = world.noise.clone();
    let (nether_noise, nether) = (world.nether.clone(), Arc::clone(nether));
    let flat = match &world.terrain {
        Terrain::Flat(flat) => Some(flat.biome),
        Terrain::Unavailable(_) => None,
    };
    Locator::start(move |job| {
        let there = job.dimension == "minecraft:the_nether";
        let files = nether
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        // Before its files are there nothing of the nether is saved to be read.
        let files = files.filter(|_| there);
        let noise = if there { &nether_noise } else { &noise };
        let flat = flat.filter(|_| !there);
        match &job.wanted {
            Wanted::Biomes(wanted) => Answer::Place(match flat {
                None => noise
                    .as_ref()
                    .and_then(|noise| noise.closest_biome(job.origin, wanted)),
                Some(biome) => {
                    let [x, y, z] = job.origin;
                    let y = y.clamp(world::MIN_Y + 1, world::MIN_Y + i32::from(world::HEIGHT));
                    let names = &blazerod_data::synced::WORLDGEN_BIOME.registry.entries;
                    let name = names.get(usize::from(biome));
                    name.filter(|_| wanted.contains(&biome))
                        .map(|name| ([x, y, z], *name))
                }
            }),
            Wanted::Structures(wanted) => {
                let in_nether = files.as_ref().map(Source::stored_structures);
                let none = |_| None;
                let saved: &dyn Fn(ChunkPos) -> Option<Compound> = match (&in_nether, there) {
                    (Some(saved), _) => saved,
                    (None, true) => &none,
                    (None, false) => &stored,
                };
                // As far as `/locate` looks: 100 squares of each grid.
                Answer::Place(noise.as_ref().and_then(|noise| {
                    noise.closest_structure_within(job.origin, wanted, 100, saved)
                }))
            }
            Wanted::Points {
                kinds,
                loaded_closest,
                loaded,
            } => {
                let in_nether = files.as_ref().map(Source::stored_points);
                let none = |_| Vec::new();
                let saved: &dyn Fn(ChunkPos) -> Vec<Found> = match (&in_nether, there) {
                    (Some(saved), _) => saved,
                    (None, true) => &none,
                    (None, false) => &points,
                };
                let found = locate_stored(job.origin, kinds, *loaded_closest, loaded, saved);
                Answer::Place(found.map(|(at, record)| (at, record.kind.name)))
            }
            Wanted::Chart(chart) => Answer::Chart(noise.as_ref().and_then(|noise| {
                let (at, _) = noise.closest_structure_within(
                    job.origin,
                    chart.structures,
                    chart.radius,
                    &|pos| (!there).then(|| stored(pos)).flatten(),
                )?;
                Some((at, noise.preview_map([at[0], at[2]], chart.scale)))
            })),
        }
    })
}

/// The way in, and the tick's side of it. Without terrain there is only a closed gate.
pub fn open(config: &Config, world: &World, lists: Lists) -> io::Result<(Gate, Option<Players>)> {
    let source = match (&world.terrain, &world.noise) {
        (Terrain::Flat(flat), _) => Source::new(&world.dir, world::flat_generator(flat)),
        (Terrain::Unavailable(_), Some(noise)) => Source::new(&world.dir, noise.clone()),
        (Terrain::Unavailable(_), None) => return Ok((Gate::Closed(NO_TERRAIN), None)),
    };
    let source = Arc::new(source.map_err(io::Error::other)?);
    let level = &world.level;
    let rules = Rules {
        hardcore: level.hardcore,
        difficulty: level.difficulty,
        difficulty_locked: level.difficulty_locked,
        online_mode: config.online_mode,
        max_players: config.max_players,
        view_distance: config.view_distance,
        simulation_distance: config.simulation_distance,
        entity_broadcast_range_percentage: config.entity_broadcast_range_percentage,
        spawn: level.spawn.clone(),
        allow_flight: config.allow_flight,
        player_idle_timeout: config.player_idle_timeout,
        max_world_size: config.max_world_size,
        max_chained_neighbor_updates: config.max_chained_neighbor_updates,
        spawn_protection: config.spawn_protection,
        game_mode: level.game_type,
        // Not read from the world (#217): vanilla's default.
        keep_inventory: false,
        server_data: None,
    };
    let sequences = sequences(&world.dir)?;
    let arrival_mode = Arc::new(Mutex::new(level.game_type));
    let arrival_spawn = Arc::new(Mutex::new(level.spawn.clone()));
    let elsewhere = Arc::new(Mutex::new(Vec::new()));
    let storage = Storage::start(Arrivals {
        elsewhere: elsewhere.clone(),
        dir: world.dir.clone(),
        game_mode: arrival_mode.clone(),
        forced: config.force_gamemode,
        spawn: arrival_spawn.clone(),
        source: source.clone(),
    })?;
    let entity_folder = world.dir.dimension_dir(OVERWORLD);
    let entity_folder = entity_folder.map_err(io::Error::other)?.join("entities");
    let (sender, requests) = mpsc::channel(REQUESTS);
    let saver = Saver::start(&source, compression(config), config.sync_chunk_writes)?;
    if let Some(noise) = &world.noise {
        source.start_generation(noise.clone(), Some(saver.handle()))?;
    }
    let nether_files = NetherFiles::default();
    let locator = locator(world, &source, &nether_files)?;
    let players = Players {
        game: Game::new(rules, level.time),
        locator,
        nether_files,
        portal_reads: Default::default(),
        light: Light::start(&source)?,
        saver,
        disk: source.disk.clone(),
        source: source.clone(),
        entity_files: EntityFiles::start(
            entity_folder,
            compression(config),
            config.sync_chunk_writes,
            source.disk.clone(),
        )?,
        dimensions: Vec::new(),
        prepared: Arc::default(),
        elsewhere,
        #[cfg(test)]
        flat_nether: None,
        dir: world.dir.clone(),
        writing: (compression(config), config.sync_chunk_writes),
        level: level.clone(),
        requests,
        sessions: Vec::new(),
        entering: HashSet::new(),
        waiting: Vec::new(),
        storage,
        arrival_mode,
        arrival_spawn,
        force_gamemode: config.force_gamemode,
        hide_online_players: config.hide_online_players,
        changed: false,
        status_ticks: 0,
        status_secure: false,
        written: None,
        #[cfg(test)]
        before_the_light: None,
        #[cfg(test)]
        at_the_hand_over: None,
    };
    let mut players = players;
    let mut level_seed = [0; 8];
    getrandom::fill(&mut level_seed).map_err(io::Error::other)?;
    players
        .game
        .set_loot(world.seed, i64::from_le_bytes(level_seed), sequences);
    if let Some(noise) = &world.noise {
        players.game.set_noise_terrain(noise.sea_level());
    }
    if let Some(noise) = &world.nether {
        if dimensions::nether_is_open(noise.missing()) {
            players.offer_nether(Some(noise.clone()));
        } else {
            let lacks = noise.missing().join(", ");
            log::warn!("The Nether is not open: its land still lacks {lacks}");
        }
    }
    if let Some(noise) = &world.end {
        if dimensions::end_is_open(noise.missing(), dimensions::END_LACKS) {
            players.offer(dimensions::END, Some(noise.clone()));
        } else {
            let land = noise.missing().iter().map(String::as_str);
            let lacks: Vec<&str> = land
                .chain(dimensions::END_LACKS.iter().map(|&(what, _)| what))
                .collect();
            log::info!("The End is not open: it still lacks {}", lacks.join(", "));
        }
    }
    let game = &mut players.game;
    load_world_state(&world.dir, None, GAME_RULES, "The game rules", |data| {
        game.load_game_rules(data)
    })?;
    load_world_state(&world.dir, None, COUNTER, "The map ids", |data| {
        game.load_map_counter(data)
    })?;
    let overworld = Some(OVERWORLD);
    load_world_state(
        &world.dir,
        overworld,
        WORLD_BORDER,
        "The border settings",
        |data| game.load_border(data),
    )?;
    load_world_state(
        &world.dir,
        overworld,
        CHUNK_TICKETS,
        "The forced chunks",
        |data| game.load_chunk_tickets(data),
    )?;
    load_world_state(&world.dir, None, WORLD_CLOCKS, "The clocks", |data| {
        game.load_clocks(data)
    })?;
    load_world_state(&world.dir, None, WEATHER, "Rain and thunder", |data| {
        game.load_weather(data)
    })?;
    load_world_state(
        &world.dir,
        None,
        SCOREBOARD,
        "Objectives and scores",
        |data| game.load_scoreboard(data),
    )?;
    let namespaces = world.dir.saved_data_namespaces(COMMAND_STORAGE);
    for namespace in namespaces.map_err(io::Error::other)? {
        let id = format!("{namespace}:{COMMAND_STORAGE}");
        load_world_state(&world.dir, None, &id, "The command storage", |data| {
            game.load_command_storage(&namespace, data)
        })?;
    }
    let rules = command_rules(config, lists.operators());
    players.game.set_command_rules(rules);
    players.game.set_access(Box::new(lists));
    let gate = Gate::Open { requests: sender };
    Ok((gate, Some(players)))
}

/// What the settings say of commands and chat.
fn command_rules(config: &Config, operators: HashMap<u128, u8>) -> CommandRules {
    CommandRules {
        forced_game_mode: config.force_gamemode,
        operators,
        spam_threshold_seconds: config.command_spam_threshold_seconds,
        chat_spam_threshold_seconds: config.chat_spam_threshold_seconds,
        // Followed once the network has started.
        profile_keys_known: Default::default(),
        // `DedicatedServer.enforceSecureProfile`.
        enforces_secure_profile: config.online_mode && config.enforce_secure_profile,
    }
}

impl Players {
    /// What every connection sent since the last tick, then the players to prepare
    /// (CFG-0096). Returns how many are in the world.
    ///
    /// # Panics
    ///
    /// If the light thread, the player file thread or the spawn search thread has stopped: the server must stop.
    pub fn receive(&mut self) -> usize {
        assert!(
            self.storage.is_alive(),
            "A player file thread stopped (see its error above): players can no longer be \
             loaded or saved"
        );
        // Vanilla tells those who are there at the time: nothing is kept while nobody is.
        if self.game.is_empty() {
            self.disk.take_warnings();
        }
        // Taken before the departures, handled after them: a connection which ended before
        // its player came back is then seen to have ended. Bounded, so that a flood of
        // connections cannot hold the tick.
        let requests: Vec<_> = std::iter::from_fn(|| self.requests.try_recv().ok())
            .take(REQUESTS)
            .collect();
        self.each_dimension(|players| {
            let applied = players.light.applied();
            let arrived = players.light.arrived();
            players.take_light(arrived, applied);
        });
        let mut sessions = std::mem::take(&mut self.sessions);
        sessions.retain_mut(|session| self.serve(session));
        self.sessions = sessions;
        for request in requests {
            match request {
                Request::Prepare(request) => self.prepare(request),
                Request::Admit(admit) => self.admit(admit),
            }
        }
        self.admit_waiting();
        self.each_dimension(|players| {
            players.take_entities_read();
            let changes = players.game.take_chunk_requests();
            players.write_entities();
            // Before the light thread hears of them: a chunk asked again is found there.
            players.save_chunks();
            players.saver.holds(&changes);
            let centers = players.game.chunk_centers();
            players.light.request(changes, centers);
        });
        self.close_idle_dimensions();
        self.game.len()
    }

    /// The players in the world, and those about to be.
    fn online(&self) -> usize {
        self.game.len() + self.entering.len()
    }

    /// Whether a connection has `uuid` in the world, or is about to.
    fn holds(&self, uuid: u128) -> bool {
        self.entering.contains(&uuid) || self.game.players().any(|(other, ..)| other == uuid)
    }

    /// `verifyLoginAndFinishConnectionSetup`, first half.
    fn admit(&mut self, admit: Admit) {
        // The connection may be gone already.
        if admit.reply.is_closed() {
            return;
        }
        match self.game.refusal(admit.uuid, admit.ip, self.online()) {
            Some(reason) => drop(admit.reply.send(Err(reason))),
            None => self.waiting.push(admit),
        }
    }

    /// `disconnectAllPlayersWithProfile`, then `WAITING_FOR_DUPE_DISCONNECT`: whoever
    /// plays the player is out, and its state queued to be written, before the login goes
    /// on. A player about to enter is waited for, to be put out in turn.
    fn admit_waiting(&mut self) {
        for admit in std::mem::take(&mut self.waiting) {
            // A newcomer which is gone puts nobody out.
            if admit.reply.is_closed() {
                continue;
            }
            if self.entering.contains(&admit.uuid) {
                self.waiting.push(admit);
                continue;
            }
            let mut sessions = std::mem::take(&mut self.sessions);
            sessions.retain_mut(|session| {
                if session.uuid != admit.uuid || session.playing.is_none() {
                    return true;
                }
                let reason = "multiplayer.disconnect.duplicate_login";
                self.kick(session, Text::translatable(reason));
                false
            });
            self.sessions = sessions;
            let _ = admit.reply.send(Ok(()));
        }
    }

    fn prepare(&mut self, request: Prepare) {
        let Prepare { uuid, inbox, reply } = request;
        let (read, loaded) = oneshot::channel();
        self.storage.load(uuid, read);
        self.sessions.push(Session {
            uuid,
            inbox,
            spawn: Spawn::Reading(loaded, reply),
            joining: None,
            playing: None,
            held: None,
        });
    }

    /// `false` once the session is over.
    fn serve(&mut self, session: &mut Session) -> bool {
        self.prepare_spawn(session);
        if !self.enter(session) {
            return false;
        }
        // What follows the acknowledgement waits until the player is in the world.
        if session.joining.is_some() {
            return true;
        }
        // What has arrived by now, or a client that never stops would hold the tick. One
        // more, to see that the connection is gone.
        for _ in 0..=session.inbox.len().min(INBOX) {
            // `shouldHandleMessage`: what a connection left queued when it closed is ignored.
            if session.inbox.is_closed() {
                self.leave(session);
                return false;
            }
            let next = match session.held.take() {
                Some((input, Some(done))) => Ok(Inbound::Heavy(input, done)),
                Some((input, None)) => Ok(Inbound::Input(input)),
                None => session.inbox.try_recv(),
            };
            match next {
                Ok(Inbound::Join(join)) => {
                    return self.check(session, join);
                }
                Ok(inbound) => {
                    let (input, done) = match inbound {
                        Inbound::Heavy(input, done) => (input, Some(done)),
                        Inbound::Input(input) => (input, None),
                        Inbound::Join(_) => continue,
                    };
                    let Some(playing) = &session.playing else {
                        continue;
                    };
                    let id = playing.id;
                    // The rest waits for a later tick, in order (#369).
                    if self.game.must_wait(id, &input) {
                        session.held = Some((input, done));
                        break;
                    }
                    if !self.handle(session, |game| game.input(id, input)) {
                        return false;
                    }
                }
                // Nothing left, or closed since: the next tick sees it.
                Err(_) => break,
            }
        }
        // Vanilla follows the view in the handler of the movement: a fault there is that
        // of a packet.
        let Some(id) = session.playing.as_ref().map(|playing| playing.id) else {
            return true;
        };
        self.handle(session, |game| {
            game.update_view(id);
            Ok(())
        })
    }

    /// Runs what a packet asks of the game; `false` if its player had to leave. A panic is
    /// `onPacketError`: that player is put out, and the server goes on.
    fn handle(
        &mut self,
        session: &mut Session,
        work: impl FnOnce(&mut Game) -> Result<(), InvalidMovement>,
    ) -> bool {
        let mut moved = Ok(());
        let reason = match journal::catch(|| moved = work(&mut self.game)) {
            Ok(()) if moved.is_ok() => return true,
            Ok(()) => "multiplayer.disconnect.invalid_player_movement",
            Err(panic) => {
                log::error!(
                    "Failed to handle packet, suppressing error: {}",
                    journal::lines(&panic)
                );
                "disconnect.packetError"
            }
        };
        self.kick(session, Text::translatable(reason));
        false
    }

    /// `PrepareSpawnTask.tick` and `keepAlive`: the connection goes on once the file is read
    /// and the chunks around the player are there.
    fn prepare_spawn(&mut self, session: &mut Session) {
        if session.playing.is_some() {
            return;
        }
        session.spawn = match std::mem::replace(&mut session.spawn, Spawn::Refused) {
            Spawn::Reading(mut read, reply) => match read.try_recv() {
                // Their dimension cannot be opened: to the overworld's spawn for this time.
                Ok(Ok(mut player)) if !self.game.reach_dimension(player.dimension.as_str()) => {
                    log::warn!(
                        "{} cannot be opened: a player saved there waits at the spawn",
                        player.dimension.as_str()
                    );
                    player.dimension = Identifier::parse(OVERWORLD).expect("a valid name");
                    let (searched, read) = oneshot::channel();
                    self.storage.set_down(player, searched);
                    Spawn::Reading(read, reply)
                }
                Ok(Ok(player)) => {
                    // A new connection tries again what failed for an earlier one.
                    let center = chunk_of(player.position);
                    self.there(&player.dimension, |game| game.retry_spawn(center));
                    Spawn::Loading(player, reply)
                }
                Ok(Err(refusal)) => {
                    let _ = reply.send(Err(refusal));
                    Spawn::Refused
                }
                Err(oneshot::error::TryRecvError::Empty) => Spawn::Reading(read, reply),
                // The file thread is gone.
                Err(oneshot::error::TryRecvError::Closed) => {
                    let _ = reply.send(Err(Refusal::Unreadable));
                    Spawn::Refused
                }
            },
            Spawn::Loading(mut player, reply) => {
                let center = chunk_of(player.position);
                let ready = self.there(&player.dimension, |game| game.spawn_ready(center));
                match ready.flatten() {
                    None => Spawn::Loading(player, reply),
                    Some(Ok(())) => {
                        if std::mem::take(&mut player.unplaced) {
                            let found =
                                self.there(&player.dimension, |game| game.world_spawn_place());
                            player.position = found.unwrap_or(player.position);
                        }
                        let at = Spawn::At {
                            dimension: player.dimension.clone(),
                            position: player.position,
                            yaw: player.yaw,
                            pitch: player.pitch,
                        };
                        let _ = reply.send(Ok(player));
                        at
                    }
                    Some(Err(reason)) => {
                        let _ = reply.send(Err(Refusal::Terrain(no_terrain(&reason))));
                        Spawn::Refused
                    }
                }
            }
            state => state,
        };
        if let Some((dimension, center)) = session.spawn.center() {
            self.there(&dimension, |game| game.hold_spawn(center));
        }
    }

    /// Runs `run` with the dimension of this name in the fields of the game, opened if need
    /// be. `None`, and nothing run, if it cannot be.
    fn there<T>(&mut self, dimension: &Identifier, run: impl FnOnce(&mut Game) -> T) -> Option<T> {
        let name = dimension.as_str();
        if !self.game.reach_dimension(name) {
            return None;
        }
        self.game.in_dimension(name, run)
    }

    /// `handleConfigurationFinished`: the checks again, then the file is read, as
    /// `PrepareSpawnTask.Ready.spawn` does.
    fn check(&mut self, session: &mut Session, mut join: Box<Join>) -> bool {
        let refusal = if self.holds(session.uuid) {
            Some(Text::translatable("multiplayer.disconnect.duplicate_login"))
        } else {
            self.game.refusal(session.uuid, join.ip, self.online())
        };
        if let Some(reason) = refusal {
            join.outbox.send(vec![ToClient::Disconnect(reason)]);
            return false;
        }
        let (reply, loaded) = oneshot::channel();
        // It appears where the first read put it (`enter`).
        self.storage.reload(session.uuid, reply);
        self.entering.insert(session.uuid);
        session.joining = Some((join, Entry::Reading(loaded)));
        true
    }

    /// `placeNewPlayer`, once the file is read and the chunks are there. `false` if the player cannot enter.
    fn enter(&mut self, session: &mut Session) -> bool {
        let Some((mut join, entry)) = session.joining.take() else {
            return true;
        };
        let loaded = match entry {
            Entry::Read(player) => Ok(player),
            Entry::Reading(mut read) => match read.try_recv() {
                Ok(loaded) => loaded,
                Err(oneshot::error::TryRecvError::Empty) => {
                    session.joining = Some((join, Entry::Reading(read)));
                    return true;
                }
                // The file thread is gone.
                Err(oneshot::error::TryRecvError::Closed) => Err(Refusal::Unreadable),
            },
        };
        // It appears where its chunks were loaded, not where a second search would put it.
        let loaded = loaded.and_then(|mut player| {
            // Without prepared chunks, because its file could not be read then, it cannot
            // enter: nothing would ask for them.
            let Spawn::At {
                ref dimension,
                position,
                yaw,
                pitch,
            } = session.spawn
            else {
                return Err(Refusal::Unreadable);
            };
            // The file names a dimension which could not be opened: it keeps their place.
            if player.dimension != *dimension {
                let place = (player.dimension.clone(), player.position);
                player.kept_place = Some(Box::new(place));
                player.sleeping = None;
                (player.motion, player.fall_distance) = ([0.0; 3], 0.0);
            }
            (player.position, player.yaw, player.pitch) = (position, yaw, pitch);
            player.dimension = dimension.clone();
            let center = chunk_of(player.position);
            let ready = self.there(&player.dimension, |game| game.spawn_ready(center));
            match ready.flatten() {
                Some(Err(reason)) => Err(Refusal::Terrain(no_terrain(&reason))),
                ready => Ok((player, ready.is_some())),
            }
        });
        let loaded = match loaded {
            Ok((player, false)) => {
                session.joining = Some((join, Entry::Read(player)));
                return true;
            }
            Ok((player, true)) => Ok(player),
            Err(refusal) => Err(refusal),
        };
        self.entering.remove(&session.uuid);
        let invalid = || Text::translatable("multiplayer.disconnect.invalid_player_data");
        let mut player = match loaded {
            Ok(player) => player,
            Err(refusal) => {
                let reason = match refusal {
                    Refusal::Terrain(reason) => reason,
                    Refusal::Unreadable => invalid(),
                    Refusal::Invalid(error) => {
                        log::error!("Couldn't place player in world: {error}");
                        invalid()
                    }
                };
                join.outbox.send(vec![ToClient::Disconnect(reason)]);
                return false;
            }
        };
        // Read by the file thread, maybe before `defaultgamemode`: vanilla decides here.
        if self.force_gamemode {
            player.force_game_mode(self.game.level_settings().1);
        }
        let [x, y, z] = player.position;
        let arrival = Arrival {
            player,
            uuid: session.uuid,
            name: join.name.clone(),
            properties: join.properties,
            client: join.client,
            latency: join.latency,
            transferred: join.transferred,
        };
        if let Some(from) = &arrival.player.set_down_from {
            let (dimension, [x, y, z]) = from.as_ref();
            let dimension = dimension.as_str();
            log::info!(
                "{} is set down at the spawn: {dimension} is not open. They were at {x} {y} {z}",
                arrival.name
            );
        }
        match self.place(session.uuid, |game| game.join(arrival)) {
            Some(id) => {
                self.game.joined(session.uuid, &join.name, join.ip);
                log::info!(
                    "{}[{}] logged in with entity id {id} at ({x:?}, {y:?}, {z:?})",
                    join.name,
                    join.address
                );
                log::info!("{} joined the game", join.name);
                self.changed = true;
                session.playing = Some(Playing {
                    id,
                    name: join.name,
                    outbox: join.outbox,
                });
                true
            }
            None => {
                join.outbox.send(vec![ToClient::Disconnect(invalid())]);
                false
            }
        }
    }

    /// The `try` of `handleConfigurationFinished`: a player that cannot be placed, by an
    /// error or a panic, is turned away, and what was placed of it taken out. `check` lets
    /// no `uuid` in twice (`holds`): what bears it here comes from this entry.
    fn place<E: std::fmt::Display>(
        &mut self,
        uuid: u128,
        work: impl FnOnce(&mut Game) -> Result<i32, E>,
    ) -> Option<i32> {
        let mut placed = None;
        let fault = match journal::catch(|| placed = Some(work(&mut self.game))) {
            Err(panic) => journal::lines(&panic),
            Ok(()) => match placed? {
                Ok(id) => return Some(id),
                Err(error) => error.to_string(),
            },
        };
        log::error!("Couldn't place player in world: {fault}");
        if let Some(id) = self.game.entity_id(uuid) {
            // Its file is left as it was.
            self.game.leave(id);
        }
        None
    }

    /// Sends the last message, after what was queued, and takes the player out.
    fn kick(&mut self, session: &mut Session, reason: Text) {
        if let Some(playing) = &mut session.playing {
            let mut batch = game_batch(&mut self.game, playing.id);
            batch.push(ToClient::Disconnect(reason));
            playing.outbox.send(batch);
        }
        self.leave(session);
    }

    /// `PlayerList.remove`: out of the world, then saved.
    fn leave(&mut self, session: &mut Session) {
        if let Some(playing) = session.playing.take() {
            self.remove(playing.id, playing.name);
        }
    }

    fn remove(&mut self, id: i32, name: String) {
        if let Some((uuid, player)) = self.game.leave(id) {
            log::info!("{name} left the game");
            self.storage.save(uuid, name, player);
            self.written = Some(self.storage.written());
            self.changed = true;
        }
    }

    /// `PlayerList.removeAll` then `saveAll`: everyone is told, taken out and saved. Returns
    /// once the files are written and the connections are over, or give no sign.
    pub fn close(mut self) {
        // Says in the log how far a stop has got: one which hangs shows where.
        let mut since = Instant::now();
        let mut done = |what: &str| {
            log::info!("Stop: {what} in {} ms", since.elapsed().as_millis());
            since = Instant::now();
        };
        // What no player will see is not made, and the light does not wait for it.
        self.each_dimension(|players| players.source.halt_generation());
        let mut told = Vec::new();
        for mut session in std::mem::take(&mut self.sessions) {
            if let Some((mut join, _)) = session.joining.take() {
                let reason = Text::translatable("multiplayer.disconnect.server_shutdown");
                if join.outbox.send(vec![ToClient::Disconnect(reason)]) {
                    told.push(join.outbox);
                }
            }
            let Some(playing) = session.playing.take() else {
                continue;
            };
            let mut batch = game_batch(&mut self.game, playing.id);
            let reason = Text::translatable("multiplayer.disconnect.server_shutdown");
            batch.push(ToClient::Disconnect(reason));
            let mut outbox = playing.outbox;
            if outbox.send(batch) {
                told.push(outbox);
            }
            self.remove(playing.id, playing.name);
        }
        // Whoever a panic left without its session is saved too.
        for id in self.game.ids() {
            self.remove(id, id.to_string());
        }
        // As `MinecraftServer.stopServer`, the players' files first: a kill in between leaves what
        // one of them took from a chest or from the ground in both places rather than in none.
        self.storage.wait();
        done("players saved");
        // What the light thread has answered by now: those chunks are then written once, with
        // their light, and those it found outdated are on disk before the wait.
        self.each_dimension(|players| {
            let applied = players.light.applied();
            let arrived = players.light.arrived_so_far();
            players.take_light(arrived, applied);
            // What changed goes to the writers before the wait for the light, which the
            // process may not outlive: Windows gives a closed console window 5 s (#543).
            players.save_chunks();
            let (chunks, time) = players.game.take_chunks_before_light(Instant::now());
            players.hand_over(chunks, time);
            // `stopServer` turns saving back on. Only now, so that what players changed and is
            // still loaded leaves with the rest of it, before the new terrain.
            players.saver.hold(false);
            players.game.release_entities();
            players.write_entities();
            players.save_border();
        });
        self.save_level();
        self.save_sequences();
        self.save_world_state();
        #[cfg(test)]
        if let Some(look) = self.before_the_light.take() {
            look(&self);
        }
        done("chunks handed to the writers");
        // Then again what was written without its light, or has changed with it.
        self.each_dimension(|players| {
            let arrived = players.light.drain();
            let applied = players.light.applied();
            players.take_light(arrived, applied);
            players.game.unload_chunks();
            players.save_chunks();
        });
        done("light waited for, chunks unloaded");
        for files in std::mem::take(&mut self.dimensions) {
            files.close();
        }
        self.light.close();
        done("light thread ended");
        // Before the writer, which waits for it.
        self.source.stop_generation();
        done("chunk workers ended");
        self.saver.close();
        self.entity_files.close();
        self.storage.close();
        done("files written");
        let deadline = Instant::now() + GOODBYE;
        while Instant::now() < deadline && !told.iter().all(Outbox::is_closed) {
            sleep(Duration::from_millis(5));
        }
        done("connections closed");
    }

    /// Gives the game what the light thread answered, which holds the first `applied` batches of
    /// written blocks.
    fn take_light(&mut self, arrived: Vec<Lit>, applied: u64) {
        for (pos, loading, sendable, whole, changed) in arrived {
            self.game.chunk_lit(pos, loading, sendable, whole);
            if changed != ChangedSections::default() {
                self.game.chunk_relit(pos, &changed);
            }
        }
        self.game.light_applied(applied);
        // Not those the game has taken back since: it saves them itself.
        let mut outdated = self.light.take_outdated();
        outdated.retain(|chunk| !self.game.has_chunk(chunk.chunk.pos()));
        self.hand_over(outdated, self.game.time());
    }

    /// Gives the game what the entity thread has read.
    fn take_entities_read(&mut self) {
        let read: Vec<_> = self.entity_files.read().collect();
        for (pos, request, entities) in read {
            self.game.entities_read(pos, request, entities);
        }
    }

    /// Hands the entity thread what the game asked, after the players saved until now.
    fn write_entities(&mut self) {
        let jobs = self.game.take_entity_jobs();
        if jobs.is_empty() {
            return;
        }
        let written = jobs
            .iter()
            .any(|job| matches!(job, EntityJob::Write { .. }));
        if written {
            self.entity_files.ask_after(self.storage.done(), jobs);
        } else {
            self.entity_files.ask(jobs);
        }
    }

    /// Every chunk goes to its writer from here.
    fn hand_over(&mut self, chunks: Vec<Arc<LoadedChunk>>, time: i64) {
        #[cfg(test)]
        if !chunks.is_empty()
            && let Some(look) = self.at_the_hand_over.take()
        {
            look(self);
        }
        self.saver.save_after(chunks, time, self.written.as_ref());
    }

    /// Hands the writer what the game let go of. Nothing is encoded here.
    fn save_chunks(&mut self) {
        // Before the releases, which follow the writes.
        self.light.change(self.game.take_written_blocks());
        let (mut chunks, time) = self.game.take_released_chunks();
        // Saved or not: the light thread may hold what they were.
        self.light.keep(chunks.clone());
        chunks.retain(|chunk| chunk.is_unsaved());
        self.hand_over(chunks, time);
    }

    /// `MinecraftServer.autoSave`: every player, every changed chunk and `level.dat`, only
    /// handed to the file threads. After `save-off`, the chunks are held by their writer,
    /// and neither the entities nor the border are saved.
    pub fn save(&mut self) {
        self.save_everything(self.game.saves_world());
    }

    /// `saveEverything`, `level` being false to leave out what `save-off` does.
    fn save_everything(&mut self, level: bool) {
        for (uuid, name, player) in self.game.save_players() {
            self.storage.save(uuid, name, player);
        }
        // `saveEverything` writes the players first; here the chunk writer waits for them, not
        // the tick.
        self.written = Some(self.storage.written());
        self.each_dimension(|players| {
            players.save_chunks();
            // The writer holds them back by itself after `save-off`.
            let (chunks, time) = players.game.take_changed_chunks(Instant::now());
            players.hand_over(chunks, time);
            if level {
                players.game.save_entities();
                players.save_border();
            }
            // Also what unloading asked, which `save-off` leaves to be written.
            players.write_entities();
        });
        self.save_level();
        self.save_sequences();
        self.save_world_state();
        // `saveEverything`.
        self.disk.check();
    }

    fn save_border(&mut self) {
        if let Some(data) = self.game.take_border() {
            self.storage.save_border(self.game.dimension(), data);
        }
        if let Some(data) = self.game.take_chunk_tickets() {
            self.storage.save_tickets(self.game.dimension(), data);
        }
    }

    /// The saved data of the server, not of a level.
    fn save_world_state(&mut self) {
        for (id, data) in self.game.take_maps() {
            self.storage.save_map(id, data);
        }
        self.storage.save_clocks(self.game.clocks());
        self.storage.save_weather(self.game.weather());
        if let Some(data) = self.game.take_game_rules() {
            self.storage.save_game_rules(data);
        }
        if let Some(data) = self.game.take_scoreboard() {
            self.storage.save_scoreboard(data);
        }
        let namespaces = self.game.take_command_storage();
        if !namespaces.is_empty() {
            self.storage.save_command_storage(namespaces);
        }
    }

    fn save_sequences(&mut self) {
        if let Some(data) = self.game.take_random_sequences() {
            self.storage.save_sequences(data);
        }
    }

    fn save_level(&mut self) {
        self.level.time = self.game.time();
        (self.level.difficulty, self.level.game_type) = self.game.level_settings();
        self.level.spawn = self.game.world_spawn().clone();
        self.storage.save_level(self.level.clone());
    }

    /// The directory of the server, where a chunk which cannot be read or written is reported.
    pub fn report_failures_in(&self, server: &std::path::Path) {
        self.disk.report_in(server);
    }

    /// Hands the searches asked for to their thread, and answers those which are over.
    /// What is left for the console and for RCON.
    pub fn located(&mut self) -> Vec<ConsoleOutput> {
        for job in self.game.take_locate_jobs() {
            self.locator.ask(job);
        }
        let found: Vec<_> = self.locator.found().collect();
        let answers = found.into_iter();
        answers
            .map(|(request, outcome)| match outcome {
                Ok(Answer::Place(found)) => self.game.located(request, found),
                Ok(Answer::Chart(found)) => {
                    self.game.charted(request, found);
                    ConsoleOutput::default()
                }
                // A map which cannot be searched for is not given.
                Err(Broken) if self.game.is_hunt(request) => {
                    self.game.charted(request, None);
                    ConsoleOutput::default()
                }
                Err(Broken) => self.game.locate_broke(request),
            })
            .collect()
    }

    /// Runs a line of the console; `inform_ops` is `broadcast-console-to-ops`.
    pub fn run_console(&mut self, line: &str, inform_ops: bool) -> ConsoleOutput {
        let mut output = self.game.run_console(line, inform_ops);
        self.after_commands(&mut output);
        output
    }

    /// Runs a command received by RCON; `inform_ops` is `broadcast-rcon-to-ops`.
    pub fn run_rcon(&mut self, line: &str, inform_ops: bool) -> ConsoleOutput {
        let mut output = self.game.run_rcon(line, inform_ops);
        self.after_commands(&mut output);
        output
    }

    /// A tick of the game; not called while paused.
    pub fn tick(&mut self) {
        self.game.tick();
        self.search_portals();
        for id in self.game.take_map_requests() {
            self.storage.load_map(id);
        }
        for (id, data) in self.storage.maps_read() {
            self.game.map_read(id, data.as_ref());
        }
        // `ChunkMap.tick` saves nothing eagerly after `save-off`.
        if self.game.saves_world() {
            self.each_dimension(|players| {
                let max = SAVES_PER_TICK.min(players.saver.room(ACTIVE_WRITES));
                let (chunks, time) = players.game.take_due_chunks(Instant::now(), max);
                players.hand_over(chunks, time);
            });
        }
        // One packet a tick, whatever failed since the last one.
        if self.disk.take_warnings() > 0 {
            self.game.warn_low_disk_space();
        }
        self.status_ticks += 1;
        let expelled = self.game.take_expelled().into_iter();
        for (id, reason) in expelled {
            self.put_out(id, Text::translatable(reason));
        }
        // What a player's command leaves is answered on their connection; its lines for the
        // log, as `[name: Saved the game]`, are logged as those of `player_command`.
        let mut output = ConsoleOutput::default();
        self.after_commands(&mut output);
        output.lines.iter().for_each(|line| log::info!("{line}"));
    }

    /// What commands leave to the server: who they put out, at once as vanilla's
    /// `disconnect`, the game mode of who arrives, `save-off`, `save-on` and `save-all`.
    fn after_commands(&mut self, output: &mut ConsoleOutput) {
        // From here on the chunks stay in memory, where vanilla does not unload them.
        let hold = !self.game.saves_world();
        self.each_dimension(|players| players.saver.hold(hold));
        for (id, reason) in self.game.take_dismissed() {
            self.put_out(id, reason);
        }
        if let Some(mode) = self.game.take_default_game_mode() {
            *self
                .arrival_mode
                .lock()
                .unwrap_or_else(PoisonError::into_inner) = mode;
        }
        // Who arrives from now on begins where `setworldspawn` said.
        if let Some(spawn) = self.game.take_world_spawn() {
            *self
                .arrival_spawn
                .lock()
                .unwrap_or_else(PoisonError::into_inner) = spawn;
        }
        let asked = self.game.take_saves_asked();
        if asked.is_empty() {
            return;
        }
        let flush = asked.iter().any(|save| save.flush);
        if flush {
            // `PersistentEntitySectionManager.saveAll` waits for the chunks being loaded, whose
            // entities cannot be written before.
            self.each_dimension(|players| {
                players.write_entities();
                players.entity_files.flush();
                players.take_entities_read();
            });
        }
        self.save_everything(true);
        self.each_dimension(|players| players.saver.write_held());
        // What is still held back is in a chunk which cannot be read, where vanilla waits for
        // ever.
        let written = !flush || self.flush_disk() && !self.game.entities_held_back();
        for save in asked {
            let saved = !save.flush || written;
            self.game.save_done(save, saved, output);
        }
    }

    /// Returns once what was handed to the file threads is written; false if something could
    /// not be. All are waited for, whatever the others say.
    fn flush_disk(&mut self) -> bool {
        let players = self.storage.flush();
        let mut written = players;
        self.each_dimension(|players| {
            let chunks = players.saver.flush();
            let entities = players.entity_files.flush();
            written &= chunks && entities;
        });
        written
    }

    fn put_out(&mut self, id: i32, reason: Text) {
        let mut sessions = std::mem::take(&mut self.sessions);
        sessions.retain_mut(|session| {
            if session.playing.as_ref().is_none_or(|p| p.id != id) {
                return true;
            }
            self.kick(session, reason.clone());
            false
        });
        self.sessions = sessions;
    }

    /// Hands each connection what the game has for it.
    pub fn flush(&mut self) {
        let mut sessions = std::mem::take(&mut self.sessions);
        sessions.retain_mut(|session| {
            let Some(playing) = &mut session.playing else {
                return true;
            };
            let batch = game_batch(&mut self.game, playing.id);
            if batch.is_empty() || playing.outbox.send(batch) {
                return true;
            }
            log::warn!(
                "{} does not read what it is sent: disconnected",
                playing.name
            );
            self.leave(session);
            false
        });
        self.sessions = sessions;
    }

    /// The names of the players in the world, in the order of `Game::players`.
    pub fn names(&self) -> Vec<String> {
        let names = self.game.players().map(|(_, name, _)| name.to_owned());
        names.collect()
    }

    /// The players online and a sample of them, when the status is to be built again.
    pub fn status(&mut self) -> Option<(usize, Vec<PlayerSample>)> {
        let expired = self.status_ticks >= STATUS_INTERVAL && !self.game.is_empty();
        // The keys of the services are read on their own thread, after the first status.
        let secure = self.game.enforces_secure_profile();
        if !self.changed && !expired && secure == self.status_secure {
            return None;
        }
        self.status_secure = secure;
        self.changed = false;
        self.status_ticks = 0;
        let online = self.game.len();
        if self.hide_online_players {
            return Some((online, Vec::new()));
        }
        let size = online.min(SAMPLE);
        let offset = random((online - size) as u32 + 1) as usize;
        let shown = |(uuid, name, listed): (u128, &str, bool)| {
            let (uuid, name) = if listed { (uuid, name) } else { (0, ANONYMOUS) };
            PlayerSample {
                id: Uuid(uuid),
                name: name.to_owned(),
            }
        };
        let mut sample: Vec<_> = self
            .game
            .players()
            .skip(offset)
            .take(size)
            .map(shown)
            .collect();
        for i in (1..sample.len()).rev() {
            sample.swap(i, random(i as u32 + 1) as usize);
        }
        Some((online, sample))
    }
}

fn game_batch(game: &mut Game, id: i32) -> Vec<ToClient> {
    game.take_out(id).into_iter().map(ToClient::Game).collect()
}

#[cfg(test)]
mod tests;

mod dimensions;
mod portal_records;
