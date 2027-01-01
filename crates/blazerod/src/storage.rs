//! The player files and `level.dat`, on a thread of their own: the tick never waits for the disk. Jobs run in
//! the order they are asked, so a player back at once reads what was just saved. What cannot be
//! written is kept and tried again. The spawn of a new player is searched on another thread, so
//! that neither the saves nor the other logins wait for it.

use blazerod_nbt::{Compound, Tag};
use std::cell::RefCell;
use std::collections::HashMap;
use std::io;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use blazerod_game::advancements::Advancements;
use blazerod_game::game::{LEVELS, OVERWORLD};
use blazerod_game::map::{COUNTER, file_id};
use blazerod_game::player::{JoinRules, Player};
use blazerod_game::spawn::find_spawn;
use blazerod_game::stats::Statistics;
use blazerod_protocol::Identifier;
use blazerod_text::Text;
use blazerod_world::save::{GameType, LevelData, Spawn, WorldDir};
use tokio::sync::oneshot;

use crate::bridge::{Prepared, Refusal};
use crate::chunks::Source;

/// The `respawn_radius` game rule, whose stored value is not read yet (#217).
const RESPAWN_RADIUS: i32 = 10;

/// The saved data of the loot sequences.
pub const RANDOM_SEQUENCES: &str = "minecraft:random_sequences";
/// The saved data of the border, which is the overworld's own.
const NETHER: &str = "minecraft:the_nether";

pub const WORLD_BORDER: &str = "minecraft:world_border";
/// The saved data of the forced chunks of a dimension.
pub const CHUNK_TICKETS: &str = "minecraft:chunk_tickets";
/// The saved data of the clocks.
pub const WORLD_CLOCKS: &str = "minecraft:world_clocks";
/// The saved data of rain and thunder.
pub const WEATHER: &str = "minecraft:weather";
pub const SCOREBOARD: &str = "minecraft:scoreboard";
/// The path of the saved data which each namespace of the command storage has.
pub const COMMAND_STORAGE: &str = "command_storage";
pub const GAME_RULES: &str = "minecraft:game_rules";

/// Between two tries of what could not be written.
const RETRY: Duration = Duration::from_secs(5);
/// At the stop: the tries of what is left, and the wait between them.
const LAST_TRIES: u32 = 5;
const LAST_WAIT: Duration = Duration::from_secs(1);

/// The spawn searches which may wait for their turn: what clients can have queued. Vanilla has
/// no bound.
const SEARCHES: usize = 1024;
const TOO_MANY: &str = "Too many new players are waiting for a place to appear. Try again in a \
    moment.";

/// What a player file is read with.
pub struct Arrivals {
    pub dir: Arc<WorldDir>,
    /// The game type of the world, forced on every player with `force-gamemode`.
    /// `defaultgamemode` changes it.
    pub game_mode: Arc<Mutex<GameType>>,
    pub forced: bool,
    /// The world spawn, which `setworldspawn` changes.
    pub spawn: Arc<Mutex<Spawn>>,
    /// The dimensions beside the overworld which the server can open.
    pub elsewhere: Arc<Mutex<Vec<&'static str>>>,
    /// The chunks the spawn of a new player is searched in.
    pub source: Arc<Source>,
}

enum Job {
    Load {
        uuid: u128,
        /// Whether a place is to be found for a player who has no position.
        search: bool,
        reply: oneshot::Sender<Prepared>,
    },
    Save(Save),
    /// Searches a place at the world spawn for a player whose dimension cannot be opened.
    SetDown {
        player: Box<Player>,
        reply: oneshot::Sender<Prepared>,
    },
    /// The file of a map.
    Map(i32),
    /// Tries what could not be written once more, then says whether everything is on disk.
    Flush(mpsc::Sender<bool>),
    /// Dropped once the jobs before it are done.
    Done(mpsc::Sender<()>),
    /// Nothing further is done before the other end is dropped.
    #[cfg(test)]
    Hold(mpsc::Receiver<()>),
}

/// Something to write.
enum Save {
    Player {
        uuid: u128,
        name: String,
        player: Box<Player>,
    },
    Level(Box<LevelData>),
    Sequences(Tag),
    Clocks(Tag),
    /// A file of a dimension, its border or its tickets: the dimension, the file, and the
    /// count of those of this file asked, this one included.
    OfDimension(&'static str, &'static str, u64, Tag),
    Weather(Tag),
    GameRules(Tag),
    Scoreboard(Tag),
    /// The command storage of each namespace: all of them at once, so that a later write
    /// which takes the place of one not made yet loses nothing.
    CommandStorage(Vec<(String, Tag)>),
    /// The map `id`, or without one the counter of their ids.
    Map(Option<i32>, Tag),
}

/// What a write replaces.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Key {
    Player(u128),
    Level,
    Sequences,
    Clocks,
    OfDimension(&'static str, &'static str),
    Weather,
    GameRules,
    Scoreboard,
    CommandStorage,
    Map(Option<i32>),
}

impl Save {
    fn key(&self) -> Key {
        match self {
            Self::Player { uuid, .. } => Key::Player(*uuid),
            Self::Level(_) => Key::Level,
            Self::Sequences(_) => Key::Sequences,
            Self::Clocks(_) => Key::Clocks,
            Self::OfDimension(dimension, file, ..) => Key::OfDimension(dimension, file),
            Self::Weather(_) => Key::Weather,
            Self::GameRules(_) => Key::GameRules,
            Self::Scoreboard(_) => Key::Scoreboard,
            Self::CommandStorage(_) => Key::CommandStorage,
            Self::Map(id, _) => Key::Map(*id),
        }
    }

    fn what(&self) -> String {
        match self {
            Self::Player { name, .. } => format!("player data for {name}"),
            Self::Level(_) => "level.dat".to_owned(),
            Self::Sequences(_) => "random sequences".to_owned(),
            Self::Clocks(_) => "the clocks".to_owned(),
            Self::OfDimension(_, WORLD_BORDER, ..) => "the world border".to_owned(),
            Self::OfDimension(..) => "the forced chunks".to_owned(),
            Self::Weather(_) => "the weather".to_owned(),
            Self::GameRules(_) => "the game rules".to_owned(),
            Self::Scoreboard(_) => "the scoreboard".to_owned(),
            Self::CommandStorage(_) => "the command storage".to_owned(),
            Self::Map(Some(id), _) => format!("map {id}"),
            Self::Map(None, _) => "the map ids".to_owned(),
        }
    }

    fn write(&self, dir: &WorldDir) -> Result<(), blazerod_world::Error> {
        match self {
            Self::Player { uuid, player, .. } => {
                dir.save_player(*uuid, player.save(*uuid))?;
                let date = |when| chrono::DateTime::<chrono::Local>::from(when);
                let date = |when| date(when).format(crate::lists::DATE_FORMAT).to_string();
                if let Some(text) = player.advancements.write(date) {
                    dir.save_advancements(*uuid, &text)?;
                }
                match player.statistics.write() {
                    Some(text) => dir.save_statistics(*uuid, &text),
                    None => Ok(()),
                }
            }
            Self::Level(level) => dir.save_level(level),
            Self::Sequences(data) => dir.save_saved_data(None, RANDOM_SEQUENCES, data.clone()),
            Self::Clocks(data) => dir.save_saved_data(None, WORLD_CLOCKS, data.clone()),
            Self::OfDimension(dimension, file, _, data) => {
                dir.save_saved_data(Some(dimension), file, data.clone())
            }
            Self::Weather(data) => dir.save_saved_data(None, WEATHER, data.clone()),
            Self::GameRules(data) => dir.save_saved_data(None, GAME_RULES, data.clone()),
            Self::Scoreboard(data) => dir.save_saved_data(None, SCOREBOARD, data.clone()),
            Self::Map(id, data) => dir.save_saved_data(None, &map_file(*id), data.clone()),
            Self::CommandStorage(namespaces) => {
                // A file which cannot be written does not keep the others from being so.
                let mut written = Ok(());
                for (namespace, data) in namespaces {
                    let id = format!("{namespace}:{COMMAND_STORAGE}");
                    let this = dir.save_saved_data(None, &id, data.clone());
                    written = written.and(this);
                }
                written
            }
        }
    }
}

fn map_file(id: Option<i32>) -> String {
    id.map_or_else(|| COUNTER.to_owned(), file_id)
}

/// The data of the file of a map, or `None` if there is none which can be read. Such a file
/// is left as it is.
fn read_map(dir: &WorldDir, id: i32) -> Option<Tag> {
    dir.load_saved_data(None, &file_id(id))
        .unwrap_or_else(|error| {
            log::error!("Failed to load map {id}: {error}");
            None
        })
}

/// A player without a position, to be given one around `around`.
struct Search {
    player: Box<Player>,
    around: [i32; 3],
    reply: oneshot::Sender<Prepared>,
}

/// The player files asked to be written before [`Storage::written`] was called, for another
/// thread to write after them, as vanilla saves the players before the chunks.
#[derive(Clone)]
pub struct Written {
    done: Arc<Mutex<mpsc::Receiver<()>>>,
    #[cfg(test)]
    held: Held,
}

impl Written {
    /// Returns once they are written, at once after that.
    pub fn wait(&self) {
        // Whoever waits lets the thread go on: a test which holds it sees who does not wait.
        #[cfg(test)]
        drop(
            self.held
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .take(),
        );
        // Nothing is ever sent: the drop is what tells.
        let done = self.done.lock().unwrap_or_else(PoisonError::into_inner);
        let _ = done.recv();
    }
}

#[cfg(test)]
impl Written {
    /// One whose files are written once the sender is dropped. The receiver ends once
    /// somebody waits for it.
    pub fn by_hand() -> (Self, mpsc::Sender<()>, mpsc::Receiver<()>) {
        let (release, done) = mpsc::channel();
        let (held, waited) = mpsc::channel();
        let written = Self {
            done: Arc::new(Mutex::new(done)),
            held: Arc::new(Mutex::new(Some(held))),
        };
        (written, release, waited)
    }
}

/// What holds the file thread since [`Storage::hold`].
#[cfg(test)]
type Held = Arc<Mutex<Option<mpsc::Sender<()>>>>;

/// Faults for the tests: each entry makes a thread panic once where it is named.
#[cfg(test)]
pub type Faults = Arc<std::sync::Mutex<Vec<&'static str>>>;

#[cfg(test)]
fn fault(faults: &Faults, at: &str) {
    let mut faults = faults.lock().expect("no panic with the faults held");
    let found = faults.iter().position(|&fault| fault == at);
    let found = found.map(|index| faults.remove(index));
    drop(faults);
    assert!(found.is_none(), "{at}: a fault put in on purpose");
}

/// What the tests see and hold of the search thread.
#[cfg(test)]
#[derive(Clone, Default)]
pub struct Searches {
    /// While it is locked, the thread does not search.
    pub hold: Arc<std::sync::Mutex<()>>,
    /// The searches made.
    pub made: Arc<std::sync::atomic::AtomicUsize>,
}

pub struct Storage {
    jobs: mpsc::Sender<Job>,
    thread: JoinHandle<()>,
    /// The thread which searches the spawns. It ends once `thread` has.
    searcher: JoinHandle<()>,
    /// The maps read, by id.
    maps: mpsc::Receiver<(i32, Option<Tag>)>,
    #[cfg(test)]
    pub searches: Searches,
    #[cfg(test)]
    held: Held,
    /// For each file of a dimension, how often it was handed over, and the last written.
    borders_asked: RefCell<HashMap<(&'static str, &'static str), u64>>,
    borders_written: Borders,
    /// For what is to be written once the thread is gone.
    dir: Arc<WorldDir>,
    #[cfg(test)]
    pub faults: Faults,
}

impl Storage {
    pub fn start(arrivals: Arrivals) -> io::Result<Self> {
        Self::timed(arrivals, RETRY, LAST_WAIT)
    }

    fn timed(arrivals: Arrivals, retry: Duration, last_wait: Duration) -> io::Result<Self> {
        let (jobs, queue) = mpsc::channel();
        let (read_maps, maps) = mpsc::channel();
        let dir = arrivals.dir.clone();
        #[cfg(test)]
        let faults = Faults::default();
        #[cfg(test)]
        let searches = Searches::default();
        let arrivals = Arc::new(arrivals);
        let (to_search, waiting) = mpsc::sync_channel(SEARCHES);
        let searcher = Searcher {
            arrivals: arrivals.clone(),
            #[cfg(test)]
            faults: faults.clone(),
            #[cfg(test)]
            searches: searches.clone(),
        };
        let searcher = thread::Builder::new()
            .name("Spawn search".to_owned())
            .spawn(move || searcher.run(&waiting))?;
        let borders_written = Borders::default();
        let files = Files {
            borders_written: borders_written.clone(),
            queue,
            arrivals,
            to_search,
            read_maps,
            unwritten: HashMap::new(),
            retry,
            last_wait,
            #[cfg(test)]
            faults: faults.clone(),
        };
        let thread = thread::Builder::new()
            .name("Player IO".to_owned())
            .spawn(move || files.run())?;
        Ok(Self {
            borders_asked: RefCell::default(),
            borders_written,
            jobs,
            thread,
            searcher,
            maps,
            #[cfg(test)]
            searches,
            #[cfg(test)]
            held: Default::default(),
            dir,
            #[cfg(test)]
            faults,
        })
    }

    /// Whether the threads still run: without them, not everyone can be loaded any more.
    pub fn is_alive(&self) -> bool {
        !self.thread.is_finished() && !self.searcher.is_finished()
    }

    /// The player for its arrival, with a place to appear if it has none. The reply is dropped
    /// when the thread is gone. A search not started when the reply is given up is not made.
    pub fn load(&self, uuid: u128, reply: oneshot::Sender<Prepared>) {
        let search = true;
        let _ = self.jobs.send(Job::Load {
            uuid,
            search,
            reply,
        });
    }

    /// The file again, for a player whose place is known already: nothing is searched.
    pub fn reload(&self, uuid: u128, reply: oneshot::Sender<Prepared>) {
        let search = false;
        let _ = self.jobs.send(Job::Load {
            uuid,
            search,
            reply,
        });
    }

    /// Finds a place for `player` around the world spawn, as for a new player.
    pub fn set_down(&self, player: Box<Player>, reply: oneshot::Sender<Prepared>) {
        let _ = self.jobs.send(Job::SetDown { player, reply });
    }

    pub fn save(&self, uuid: u128, name: String, player: Box<Player>) {
        self.write(Save::Player { uuid, name, player });
    }

    pub fn save_level(&self, level: LevelData) {
        self.write(Save::Level(Box::new(level)));
    }

    pub fn save_sequences(&self, data: Tag) {
        self.write(Save::Sequences(data));
    }

    pub fn save_clocks(&self, data: Tag) {
        self.write(Save::Clocks(data));
    }

    pub fn save_border(&self, dimension: &'static str, data: Tag) {
        self.save_of_dimension(dimension, WORLD_BORDER, data);
    }

    pub fn save_tickets(&self, dimension: &'static str, data: Tag) {
        self.save_of_dimension(dimension, CHUNK_TICKETS, data);
    }

    fn save_of_dimension(&self, dimension: &'static str, file: &'static str, data: Tag) {
        let mut asked = self.borders_asked.borrow_mut();
        let count = asked.entry((dimension, file)).or_insert(0);
        *count += 1;
        self.write(Save::OfDimension(dimension, file, *count, data));
    }

    /// Whether the last border and tickets handed over for this dimension are on disk.
    pub fn border_written(&self, dimension: &str) -> bool {
        let written = self.borders_written.lock();
        let written = written.unwrap_or_else(PoisonError::into_inner);
        let asked = self.borders_asked.borrow();
        let mut files = asked.iter().filter(|((of, _), _)| *of == dimension);
        files.all(|(key, count)| written.get(key) == Some(count))
    }

    pub fn save_weather(&self, data: Tag) {
        self.write(Save::Weather(data));
    }

    pub fn save_game_rules(&self, data: Tag) {
        self.write(Save::GameRules(data));
    }

    pub fn save_scoreboard(&self, data: Tag) {
        self.write(Save::Scoreboard(data));
    }

    pub fn save_command_storage(&self, namespaces: Vec<(String, Tag)>) {
        self.write(Save::CommandStorage(namespaces));
    }

    pub fn save_map(&self, id: Option<i32>, data: Tag) {
        self.write(Save::Map(id, data));
    }

    /// Asks for the file of the map `id`, answered in [`Storage::maps_read`].
    pub fn load_map(&self, id: i32) {
        let _ = self.jobs.send(Job::Map(id));
    }

    pub fn maps_read(&self) -> impl Iterator<Item = (i32, Option<Tag>)> {
        self.maps.try_iter()
    }

    /// Hands `save` to the thread, or writes it here once that is gone: the server is then
    /// stopping, and a panic here is caught for the other saves to be made.
    fn write(&self, save: Save) {
        let Err(mpsc::SendError(Job::Save(save))) = self.jobs.send(Job::Save(save)) else {
            return;
        };
        let written = catch_unwind(AssertUnwindSafe(|| {
            #[cfg(test)]
            fault(&self.faults, "fallback");
            save.write(&self.dir)
        }));
        let error = match written {
            Ok(Ok(())) => return,
            Ok(Err(error)) => error.to_string(),
            Err(_) => "writing it panicked".to_owned(),
        };
        log::error!("Failed to save {}: {error}", save.what());
    }

    /// Returns once every job asked so far is done, what was refused being tried once more;
    /// false if something is not on disk.
    pub fn flush(&self) -> bool {
        let (done, told) = mpsc::channel();
        // Without the thread, nothing gets written.
        let _ = self.jobs.send(Job::Flush(done));
        told.recv().unwrap_or(false)
    }

    /// Disconnects once every job asked so far is done.
    pub fn done(&self) -> mpsc::Receiver<()> {
        let (done, told) = mpsc::channel();
        // Without the thread, nothing is waited for.
        let _ = self.jobs.send(Job::Done(done));
        told
    }

    /// What is to be written after every job asked so far.
    pub fn written(&self) -> Written {
        Written {
            done: Arc::new(Mutex::new(self.done())),
            #[cfg(test)]
            held: self.held.clone(),
        }
    }

    /// Returns once every job asked so far is done.
    pub fn wait(&self) {
        self.written().wait();
    }

    /// Holds the thread before the jobs asked from now on, until somebody waits for them.
    #[cfg(test)]
    pub fn hold(&self) {
        let (release, held) = mpsc::channel();
        let _ = self.jobs.send(Job::Hold(held));
        *self.held.lock().unwrap_or_else(PoisonError::into_inner) = Some(release);
    }

    /// Returns once every job asked is done, or could not be after several tries, and the world
    /// directory is released. A search under way is finished; those which wait are made only if
    /// their reply is still expected, which a stopping server has given up.
    pub fn close(self) {
        drop(self.jobs);
        if self.thread.join().is_err() {
            log::error!("The player file thread panicked");
        }
        if self.searcher.join().is_err() {
            log::error!("The spawn search thread panicked");
        }
    }
}

type Borders = Arc<Mutex<HashMap<(&'static str, &'static str), u64>>>;

struct Files {
    queue: mpsc::Receiver<Job>,
    arrivals: Arc<Arrivals>,
    to_search: mpsc::SyncSender<Search>,
    read_maps: mpsc::Sender<(i32, Option<Tag>)>,
    /// What the disk has refused. A player back meanwhile is read from here.
    unwritten: HashMap<Key, Save>,
    /// For each dimension, the count of the last border written.
    borders_written: Borders,
    retry: Duration,
    last_wait: Duration,
    #[cfg(test)]
    faults: Faults,
}

impl Files {
    fn run(mut self) {
        let mut retry_at = Instant::now() + self.retry;
        loop {
            // Outside of what is caught: the thread dies.
            self.fault("thread");
            let job = if self.unwritten.is_empty() {
                self.queue
                    .recv()
                    .map_err(|_| RecvTimeoutError::Disconnected)
            } else {
                self.queue
                    .recv_timeout(retry_at.saturating_duration_since(Instant::now()))
            };
            match job {
                Ok(job) => {
                    if self.unwritten.is_empty() {
                        retry_at = Instant::now() + self.retry;
                    }
                    self.work(job);
                }
                Err(RecvTimeoutError::Disconnected) => break,
                Err(RecvTimeoutError::Timeout) => {}
            }
            if !self.unwritten.is_empty() && Instant::now() >= retry_at {
                self.retry();
                retry_at = Instant::now() + self.retry;
            }
        }
    }

    /// One job. A panic in it is answered, and the thread goes on.
    fn work(&mut self, job: Job) {
        match job {
            Job::SetDown { player, reply } => {
                let spawn = self.arrivals.spawn.lock();
                let around = spawn.unwrap_or_else(PoisonError::into_inner).pos;
                self.search(Search {
                    player,
                    around,
                    reply,
                });
            }
            Job::Load {
                uuid,
                search,
                reply,
            } => {
                let loaded = catch_unwind(AssertUnwindSafe(|| self.load(uuid)));
                let loaded = loaded.unwrap_or_else(|_| {
                    log::error!("Failed to load player data: reading it panicked");
                    Err(Refusal::Unreadable)
                });
                match loaded {
                    Ok((mut player, Some(around)))
                        if search && player.dimension.as_str() == NETHER =>
                    {
                        // Its chunks are the server's to load: it searches there.
                        player.unplaced = true;
                        player.position = around.map(f64::from);
                        drop(reply.send(Ok(player)));
                    }
                    Ok((player, Some(around))) if search => self.search(Search {
                        player,
                        around,
                        reply,
                    }),
                    // The connection may be gone already.
                    loaded => drop(reply.send(loaded.map(|(player, _)| player))),
                }
            }
            Job::Save(save) => self.attempt(save, false),
            Job::Map(id) => {
                // What the disk has refused is newer than the file.
                let data = match self.unwritten.get(&Key::Map(Some(id))) {
                    Some(Save::Map(_, data)) => Some(data.clone()),
                    _ => catch_unwind(AssertUnwindSafe(|| read_map(&self.arrivals.dir, id)))
                        .unwrap_or_else(|_| {
                            log::error!("Failed to load map {id}: reading it panicked");
                            None
                        }),
                };
                // The server may be stopping.
                let _ = self.read_maps.send((id, data));
            }
            Job::Flush(done) => {
                self.retry();
                let _ = done.send(self.unwritten.is_empty());
            }
            #[cfg(test)]
            Job::Hold(held) => drop(held.recv()),
            Job::Done(done) => {
                // Whoever waits is told by the drop, panic or not.
                let _ = catch_unwind(AssertUnwindSafe(move || {
                    self.fault("done");
                    drop(done);
                }));
            }
        }
    }

    fn search(&self, search: Search) {
        let (search, reason) = match self.to_search.try_send(search) {
            Ok(()) => return,
            Err(mpsc::TrySendError::Full(search)) => {
                (search, Refusal::Terrain(Text::literal(TOO_MANY.to_owned())))
            }
            Err(mpsc::TrySendError::Disconnected(search)) => {
                log::error!("No spawn can be searched: the search thread is gone");
                (search, Refusal::Unreadable)
            }
        };
        drop(search.reply.send(Err(reason)));
    }

    fn load(&self, uuid: u128) -> Loaded {
        self.fault("load");
        match self.unwritten.get(&Key::Player(uuid)) {
            // What waits to be written is newer than what the files hold.
            Some(Save::Player { player, .. }) => {
                let (mut joined, search) = self.arrivals.join(Some(player.save(uuid)))?;
                joined.advancements = player.advancements.clone();
                joined.statistics = player.statistics.clone();
                Ok((joined, search))
            }
            _ => self.arrivals.load(uuid),
        }
    }

    /// Writes `save`, keeping it if that fails. `retrying`: the failure has been said.
    fn attempt(&mut self, save: Save, retrying: bool) {
        let kind = match save.key() {
            Key::Player(_) => "save",
            Key::Level => "level",
            Key::Sequences => "sequences",
            Key::Clocks => "clocks",
            Key::OfDimension(_, WORLD_BORDER) => "border",
            Key::OfDimension(..) => "tickets",
            Key::Weather => "weather",
            Key::GameRules => "game rules",
            Key::Scoreboard => "scoreboard",
            Key::CommandStorage => "command storage",
            Key::Map(_) => "map",
        };
        let written = catch_unwind(AssertUnwindSafe(|| {
            self.fault(kind);
            save.write(&self.arrivals.dir)
        }));
        let error = match written {
            Ok(Ok(())) => {
                if let Save::OfDimension(dimension, file, count, _) = save {
                    let written = self.borders_written.lock();
                    let mut written = written.unwrap_or_else(PoisonError::into_inner);
                    written.insert((dimension, file), count);
                }
                // What was kept is older.
                self.unwritten.remove(&save.key());
                if retrying {
                    log::info!("Saved {}", save.what());
                }
                return;
            }
            Ok(Err(error)) => error.to_string(),
            Err(_) => "writing it panicked".to_owned(),
        };
        if !retrying {
            log::error!("Failed to save {}, to be tried again: {error}", save.what());
        }
        self.unwritten.insert(save.key(), save);
    }

    fn retry(&mut self) {
        let waiting: Vec<_> = self.unwritten.keys().copied().collect();
        for key in waiting {
            if let Some(save) = self.unwritten.remove(&key) {
                self.attempt(save, true);
            }
        }
    }

    #[cfg(test)]
    fn fault(&self, at: &str) {
        fault(&self.faults, at);
    }

    #[cfg(not(test))]
    #[allow(clippy::unused_self)]
    fn fault(&self, _at: &str) {}
}

/// The last tries, at the stop and when a panic ends the thread: nothing is dropped unsaid.
impl Drop for Files {
    fn drop(&mut self) {
        for attempt in 0..LAST_TRIES {
            // What still waits to be written, the thread having died, is newer than what is kept.
            let queued: Vec<_> = self.queue.try_iter().collect();
            for job in queued {
                if let Job::Save(save) = job {
                    self.unwritten.insert(save.key(), save);
                }
            }
            if self.unwritten.is_empty() {
                break;
            }
            if attempt > 0 {
                thread::sleep(self.last_wait);
            }
            self.retry();
        }
        for save in self.unwritten.values() {
            log::error!("Could not save {}: the last changes are lost", save.what());
        }
    }
}

/// The search thread. It reads and generates chunks, and writes nothing.
struct Searcher {
    arrivals: Arc<Arrivals>,
    #[cfg(test)]
    faults: Faults,
    #[cfg(test)]
    searches: Searches,
}

impl Searcher {
    fn run(self, waiting: &mpsc::Receiver<Search>) {
        for search in waiting {
            #[cfg(test)]
            fault(&self.faults, "search-thread");
            #[cfg(test)]
            let _held = self.searches.hold.lock();
            let Search {
                mut player,
                around,
                reply,
            } = search;
            // The connection is gone, or the server stops.
            if reply.is_closed() {
                continue;
            }
            let found = catch_unwind(AssertUnwindSafe(|| {
                #[cfg(test)]
                fault(&self.faults, "search");
                self.arrivals.find(around)
            }));
            #[cfg(test)]
            self.searches
                .made
                .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            let found = match found {
                Ok(position) => {
                    player.position = position;
                    Ok(player)
                }
                Err(_) => {
                    log::error!("Failed to search a spawn: it panicked");
                    Err(Refusal::Unreadable)
                }
            };
            drop(reply.send(found));
        }
    }
}

/// A player read from its file, with where to search its spawn around if it has no position.
type Loaded = Result<(Box<Player>, Option<[i32; 3]>), Refusal>;

impl Arrivals {
    fn game_mode(&self) -> GameType {
        *self
            .game_mode
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// `PrepareSpawnTask` and `ServerPlayer.load`. It writes nothing.
    fn load(&self, uuid: u128) -> Loaded {
        match self.dir.load_player(uuid) {
            Ok(loaded) => {
                let (mut player, search) = self.join(loaded.value)?;
                player.advancements = Arc::new(self.advancements(uuid));
                player.statistics = Arc::new(self.statistics(uuid));
                Ok((player, search))
            }
            Err(error) => {
                log::error!("Failed to load player data: {error}");
                Err(Refusal::Unreadable)
            }
        }
    }

    /// The advancements its own file holds, none without one.
    fn advancements(&self, uuid: u128) -> Advancements {
        match self.dir.load_advancements(uuid) {
            Ok(text) => text.map_or_else(Advancements::default, |text| {
                Advancements::read(&text, uuid)
            }),
            Err(error) => {
                log::error!("Failed to read the advancements of player {uuid:032x}: {error}");
                Advancements::unreadable()
            }
        }
    }

    /// The statistics its own file holds, none without one.
    fn statistics(&self, uuid: u128) -> Statistics {
        match self.dir.load_statistics(uuid) {
            Ok(text) => text.map_or_else(Statistics::default, |text| Statistics::read(&text, uuid)),
            Err(error) => {
                log::error!("Failed to read the statistics of player {uuid:032x}: {error}");
                Statistics::unreadable()
            }
        }
    }

    /// The player its file `data` makes.
    fn join(&self, data: Option<Compound>) -> Loaded {
        let mode = self.game_mode();
        let spawn = self
            .spawn
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        let rules = JoinRules {
            default_game_mode: mode,
            forced_game_mode: self.forced.then_some(mode),
            dimensions: &LEVELS,
            spawn: &spawn,
            random_yaw: random(360) as f32,
        };
        // Only asked for a player without a position, which is then searched elsewhere: until
        // then it is where the search starts from.
        let mut unplaced = None;
        let find = |_: &Identifier, around: [i32; 3]| {
            unplaced = Some(around);
            around.map(f64::from)
        };
        let mut player = Player::join(data, &rules, find).map_err(Refusal::Invalid)?;
        // Vanilla places it in that dimension. Placed anywhere else, it would be saved there.
        let dimension = player.dimension.as_str();
        let served = self.elsewhere.lock();
        let served = served.unwrap_or_else(PoisonError::into_inner);
        if dimension == NETHER && !served.contains(&NETHER) {
            // Not open: set down at the spawn, as a new player would be, and of the overworld
            // from then on. Vanilla puts the player of a dimension which is gone at the same
            // coordinates, which here would be inside the ground.
            let there = (player.dimension.clone(), player.position);
            player.set_down_from = Some(Box::new(there));
            player.sleeping = None;
            let overworld = Identifier::parse(OVERWORLD);
            player.dimension = overworld.map_err(|_| Refusal::Unreadable)?;
            player.position = spawn.pos.map(f64::from);
            (player.motion, player.fall_distance) = ([0.0; 3], 0.0);
            unplaced = Some(spawn.pos);
        } else if dimension != OVERWORLD && !served.contains(&dimension) {
            return Err(Refusal::Dimension(player.dimension.as_str().to_owned()));
        }
        Ok((Box::new(player), unplaced))
    }

    /// Where a new player appears around `around` (`PlayerSpawnFinder.findSpawn`).
    fn find(&self, around: [i32; 3]) -> [f64; 3] {
        let mut regions = self.source.regions();
        let mut read = HashMap::new();
        let chunk = |pos| {
            let loaded = read.entry(pos).or_insert_with(|| {
                let loading = self.source.ready(&mut regions, pos);
                // One that cannot be loaded turns the player away, later.
                loading.unwrap_or_else(|_| Arc::new(self.source.generate(pos)))
            });
            loaded.chunk.clone()
        };
        find_spawn(chunk, around, self.game_mode(), RESPAWN_RADIUS, random)
    }
}

/// A number below `bound`, which is not zero.
pub fn random(bound: u32) -> u32 {
    let mut bytes = [0; 4];
    // Without randomness, the first choice.
    let _ = getrandom::fill(&mut bytes);
    u32::from_le_bytes(bytes) % bound
}

#[cfg(test)]
mod tests;
