use std::net::{IpAddr, Ipv4Addr};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::Ordering;

use blazerod_data::synced::WORLDGEN_BIOME;
use blazerod_data::{Block, BlockState, EntityType};
use blazerod_game::game::{CommandRules, Input, Out};
use blazerod_game::generation::NoiseGenerator;
use blazerod_game::loaded_chunks::LoadedChunk;
use blazerod_game::map::{COUNTER, file_id};
use blazerod_nbt::read_named;
use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::McString;
use blazerod_protocol::common::serverbound::{
    ChatVisibility, ClientInformation, MainHand, ParticleStatus,
};
use blazerod_protocol::play::Clientbound;
use blazerod_text::Text;
use blazerod_world::flat::{FlatGenerator, FlatSettings, Layer};
use blazerod_world::light::SectionLight;
use blazerod_world::region::RegionStorage;
use blazerod_world::save::WorldDir;
use blazerod_world::saved_chunk::{self, Dimension};

use std::cell::RefCell;
use std::collections::HashMap;

use super::*;
use crate::bridge::{OUTBOUND_LIMIT, Queue, outbound};
use crate::journal;
use crate::light::Answer;
use crate::lists::Lists;
use crate::properties::Properties;
use crate::scratch::Scratch;
use crate::test_dir;
use crate::tick::TickLoop;

mod admin;
mod end;
mod respawn;
mod save;

/// Enough that their files are not all written by the time `close` could return.
const ENTERED: u128 = 50;

/// A connection of `uuid` which has finished its configuration, and its queue.
#[track_caller]
fn connect(
    players: &mut Players,
    requests: &mpsc::Sender<Request>,
    uuid: u128,
) -> (mpsc::Sender<Inbound>, Queue) {
    let (sender, queue, join) = configured(players, requests, uuid);
    assert!(sender.try_send(join).is_ok());
    players.receive();
    (sender, queue)
}

/// The same, with the acknowledgement it has not sent yet.
#[track_caller]
fn configured(
    players: &mut Players,
    requests: &mpsc::Sender<Request>,
    uuid: u128,
) -> (mpsc::Sender<Inbound>, Queue, Inbound) {
    let (sender, inbox) = mpsc::channel(INBOX);
    let (reply, prepared) = oneshot::channel();
    let prepare = Request::Prepare(Prepare { uuid, inbox, reply });
    assert!(requests.try_send(prepare).is_ok());
    assert!(answered(players, prepared).is_ok());
    let (outbox, queue, _) = outbound();
    let join = Join {
        name: format!("p{uuid}"),
        properties: Default::default(),
        client: information(),
        latency: 0,
        transferred: false,
        ip: IpAddr::V4(Ipv4Addr::LOCALHOST),
        address: String::new(),
        outbox,
    };
    (sender, queue, Inbound::Join(Box::new(join)))
}

fn information() -> ClientInformation<'static> {
    ClientInformation {
        language: McString("en_us".into()),
        view_distance: 2,
        chat_visibility: ChatVisibility::Full,
        chat_colors: true,
        model_customisation: 0,
        main_hand: MainHand::Right,
        text_filtering: false,
        allows_listing: true,
        particle_status: ParticleStatus::All,
    }
}

/// When a wait gives up, so that a test fails instead of hanging.
fn patient() -> std::time::Instant {
    std::time::Instant::now() + Duration::from_secs(60)
}

#[track_caller]
fn waited(deadline: std::time::Instant) {
    assert!(std::time::Instant::now() < deadline, "waited too long");
    std::thread::yield_now();
}

/// Ticks until the preparation is answered: the file read and the chunks there.
#[track_caller]
fn answered(players: &mut Players, mut prepared: oneshot::Receiver<Prepared>) -> Prepared {
    let deadline = patient();
    loop {
        waited(deadline);
        players.receive();
        if let Ok(answer) = prepared.try_recv() {
            return answer;
        }
    }
}

/// Ticks until those about to enter have.
#[track_caller]
fn settle(players: &mut Players) {
    let deadline = patient();
    while !players.entering.is_empty() {
        waited(deadline);
        players.receive();
    }
}

/// The players of a new flat world, with [`ENTERED`] in it, and their inboxes.
fn entered(name: &str) -> (Scratch, World, Players, Vec<mpsc::Sender<Inbound>>) {
    let (dir, world, mut players, requests) = flat(name, "max-players=100");
    // The connections are gone as soon as their queues are.
    let inboxes = (0..ENTERED)
        .map(|uuid| connect(&mut players, &requests, uuid).0)
        .collect();
    settle(&mut players);
    assert_eq!(players.game.len(), ENTERED as usize);
    (dir, world, players, inboxes)
}

/// A new flat world with these settings, and the way into it.
fn flat(name: &str, settings: &str) -> (Scratch, World, Players, mpsc::Sender<Request>) {
    let dir = test_dir(name);
    let (world, players, requests) = reopen(&dir, settings);
    (dir, world, players, requests)
}

/// The same, on the world which `dir` already holds.
fn reopen(dir: &std::path::Path, settings: &str) -> (World, Players, mpsc::Sender<Request>) {
    let properties = format!("level-type=flat\nview-distance=2\nwhite-list=false\n{settings}");
    let config = Config::load(&mut Properties::parse(&properties).unwrap()).unwrap();
    let world = world::open(&config, dir).unwrap().unwrap();
    let lists = Lists::load(dir, &config).unwrap();
    let (gate, players) = open(&config, &world, lists).unwrap();
    let (Gate::Open { requests, .. }, Some(players)) = (gate, players) else {
        panic!("closed");
    };
    (world, players, requests)
}

/// The search is another thread's: the command returns, and the answer comes later.
#[test]
fn a_search_of_locate_is_answered_by_its_thread() {
    let (path, _world, mut players, _requests) = flat("locate-flat", "");
    let output = players.run_console("locate biome plains", true);
    assert!(output.lines.is_empty() && output.later.is_some());
    let deadline = std::time::Instant::now() + Duration::from_secs(30);
    let answer = loop {
        if let Some(answer) = players.located().pop() {
            break answer;
        }
        assert!(std::time::Instant::now() < deadline, "no answer");
        std::thread::sleep(Duration::from_millis(1));
    };
    assert_eq!(answer.later, output.later);
    assert!(
        answer.lines[0].contains("minecraft:plains"),
        "{:?}",
        answer.lines
    );
    // A flat world has its one biome, and no other.
    players.run_console("locate biome desert", true);
    let answer = loop {
        if let Some(answer) = players.located().pop() {
            break answer;
        }
        assert!(std::time::Instant::now() < deadline, "no answer");
        std::thread::sleep(Duration::from_millis(1));
    };
    let asked = "minecraft:desert";
    let none = blazerod_text::english_message("commands.locate.biome.not_found", &[asked]);
    assert!(answer.lines[0].contains(&none), "{:?}", answer.lines);
    players.close();
    std::fs::remove_dir_all(path).unwrap();
}

/// A structure is searched for by the same thread, in the terrain of the noise.
#[test]
fn a_search_of_locate_finds_a_structure() {
    let settings = "level-type=minecraft:normal\nexperimental-noise-terrain=true\nlevel-seed=1";
    let (path, world, mut players, _requests) = flat("locate-structure", settings);
    // The village of this seed at 640 816 starts in chunk (40, 51), which is saved
    // without it: the search asks the file, not the seed.
    let mut old = blazerod_nbt::Compound::new();
    let full = blazerod_nbt::Tag::String("minecraft:full".into());
    old.insert("status", full);
    let mut nbt = Vec::new();
    blazerod_nbt::write_named(&old, &mut nbt);
    let folder = world.dir.dimension_dir("minecraft:overworld").unwrap();
    let compression = blazerod_world::region::Compression::Deflate;
    let mut regions =
        blazerod_world::region::RegionStorage::new(folder.join("region"), compression, false);
    let at = blazerod_world::ChunkPos { x: 40, z: 51 };
    std::fs::create_dir_all(folder.join("region")).unwrap();
    regions.write(at, &nbt).unwrap();
    regions.close().unwrap();
    players.run_console("locate structure mineshaft", true);
    let deadline = std::time::Instant::now() + Duration::from_secs(120);
    let answer = loop {
        if let Some(answer) = players.located().pop() {
            break answer;
        }
        assert!(std::time::Instant::now() < deadline, "no answer");
        std::thread::sleep(Duration::from_millis(1));
    };
    let asked = "minecraft:mineshaft";
    let none = blazerod_text::english_message("commands.locate.structure.not_found", &[asked]);
    let line = &answer.lines[0];
    assert!(line.contains(asked) && !line.contains(&none), "{line}");
    players.run_console("locate structure village_plains", true);
    let passed = loop {
        if let Some(answer) = players.located().pop() {
            break answer.lines[0].clone();
        }
        assert!(std::time::Instant::now() < deadline, "no answer");
        std::thread::sleep(Duration::from_millis(1));
    };
    assert!(
        passed.contains("is at") && !passed.contains("640"),
        "{passed}"
    );
    players.close();
    std::fs::remove_dir_all(path).unwrap();
}

/// The same thread reads the `poi` files of what is not loaded.
#[test]
fn a_search_of_locate_finds_a_point_of_interest_of_a_chunk_not_loaded() {
    let (path, world, mut players, _requests) = flat("locate-poi", "");
    // A bell 100 blocks east of the spawn, which only its file tells of.
    let [x, y, z] = world.level.spawn.pos;
    let at = [x + 100, y, z];
    let mut record = blazerod_nbt::Compound::new();
    record.insert("pos", blazerod_nbt::Tag::IntArray(at.to_vec()));
    let bell = blazerod_nbt::Tag::String("minecraft:meeting".into());
    record.insert("type", bell);
    let mut section = blazerod_nbt::Compound::new();
    let records = vec![blazerod_nbt::Tag::Compound(record)];
    section.insert("Records", blazerod_nbt::Tag::List(records));
    let mut sections = blazerod_nbt::Compound::new();
    let height = (y >> 4).to_string();
    sections.insert(height.as_str(), blazerod_nbt::Tag::Compound(section));
    let mut root = blazerod_nbt::Compound::new();
    root.insert("Sections", blazerod_nbt::Tag::Compound(sections));
    let mut nbt = Vec::new();
    blazerod_nbt::write_named(&root, &mut nbt);
    let folder = world.dir.dimension_dir("minecraft:overworld").unwrap();
    let compression = blazerod_world::region::Compression::Deflate;
    let mut regions =
        blazerod_world::region::RegionStorage::new(folder.join("poi"), compression, false);
    let chunk = blazerod_world::ChunkPos {
        x: at[0] >> 4,
        z: at[2] >> 4,
    };
    regions.write(chunk, &nbt).unwrap();
    regions.close().unwrap();

    players.run_console("locate poi #village", true);
    let deadline = std::time::Instant::now() + Duration::from_secs(60);
    let answer = loop {
        if let Some(answer) = players.located().pop() {
            break answer;
        }
        assert!(std::time::Instant::now() < deadline, "no answer");
        std::thread::sleep(Duration::from_millis(1));
    };
    let line = &answer.lines[0];
    assert!(
        line.contains("minecraft:meeting") && line.contains("100"),
        "{line}"
    );
    players.close();
    std::fs::remove_dir_all(path).unwrap();
}

fn saved(dir: &WorldDir, uuid: u128) -> bool {
    dir.load_player(uuid).unwrap().value.is_some()
}

#[test]
fn a_connection_that_is_gone_takes_its_player_out_and_saves_it() {
    let (path, world, mut players, mut inboxes) = entered("players-gone");
    drop(inboxes.remove(0));
    assert_eq!(players.receive(), ENTERED as usize - 1);
    assert_eq!(players.sessions.len(), ENTERED as usize - 1);
    // A new one waits for the file thread to be done with the one before.
    let (_sender, inbox) = mpsc::channel(INBOX);
    let (reply, prepared) = oneshot::channel();
    players.prepare(Prepare {
        uuid: 0,
        inbox,
        reply,
    });
    assert!(answered(&mut players, prepared).is_ok());
    assert!(saved(&world.dir, 0));
    players.close();
    std::fs::remove_dir_all(path).unwrap();
}

#[test]
fn a_client_given_up_for_not_reading_is_taken_out_and_saved() {
    let (path, world, mut players, _inboxes) = entered("players-overflow");
    let playing = players.sessions[0].playing.as_mut().unwrap();
    let waiting = vec![0; OUTBOUND_LIMIT].into();
    let full = vec![ToClient::Game(Out::Packet(waiting))];
    assert!(playing.outbox.send(full));
    // What the entry queued is too much on top of it.
    players.flush();
    assert_eq!(players.game.len(), ENTERED as usize - 1);
    assert_eq!(players.sessions.len(), ENTERED as usize - 1);
    players.close();
    assert!(saved(&world.dir, 0));
    std::fs::remove_dir_all(path).unwrap();
}

#[test]
fn a_closed_server_has_written_every_player() {
    let (path, world, players, _inboxes) = entered("players-close");
    players.close();
    // The file thread is over: it no longer holds the world, and its lock.
    assert_eq!(Arc::strong_count(&world.dir), 1);
    assert!((0..ENTERED).all(|uuid| saved(&world.dir, uuid)));
    std::fs::remove_dir_all(path).unwrap();
}

/// Everything a queue holds, the last disconnection apart.
fn kicked(queue: &mut Queue) -> Option<Text> {
    let mut reason = None;
    while let Some(batch) = queue.try_next() {
        for message in batch {
            if let ToClient::Disconnect(text) = message {
                reason = Some(text);
            }
        }
    }
    reason
}

fn admit(players: &mut Players, uuid: u128) -> oneshot::Receiver<Result<(), Text>> {
    let (reply, answer) = oneshot::channel();
    let ip = IpAddr::V4(Ipv4Addr::LOCALHOST);
    players.admit(Admit { uuid, ip, reply });
    players.admit_waiting();
    answer
}

#[test]
fn a_panic_while_handling_a_packet_only_puts_its_player_out() {
    journal::keep_traces();
    let (path, world, mut players, requests) = flat("players-panic", "max-players=2");
    let (first, mut told) = connect(&mut players, &requests, 1);
    let (second, mut untold) = connect(&mut players, &requests, 2);
    settle(&mut players);
    // As the server does: the tick loop runs in a `catch`, and each packet in another.
    let outer = journal::catch(|| {
        assert!(first.try_send(Inbound::Input(Input::TickEnd)).is_ok());
        players.receive();
        panic!("the tick loop");
    });
    assert!(outer.unwrap_err().contains("the tick loop"));
    let mut session = players.sessions.remove(0);
    assert!(players.handle(&mut session, |_| Ok(())));
    let id = players.game.entity_id(1).unwrap();
    assert!(!players.handle(&mut session, |game| {
        // Half done when the fault comes.
        let _ = game.input(id, Input::Flying(true));
        panic!("a fault of ours");
    }));
    let reason = Text::translatable("disconnect.packetError");
    assert_eq!(kicked(&mut told), Some(reason));
    // The server goes on, with the other player.
    assert!(second.try_send(Inbound::Input(Input::TickEnd)).is_ok());
    assert_eq!(players.receive(), 1);
    players.tick();
    players.flush();
    assert_eq!(kicked(&mut untold), None);
    // The file of the one put out is whole: it is read once written, and it enters again.
    let (_first, _queue) = connect(&mut players, &requests, 1);
    settle(&mut players);
    assert!(saved(&world.dir, 1));
    assert_eq!(players.game.len(), 2);
    players.close();
    std::fs::remove_dir_all(path).unwrap();
}

/// `ensureRunningOnSameThread`: what the network received waits for the tick, which takes
/// it in the order it came.
#[test]
fn packets_wait_for_the_tick_and_are_taken_in_order() {
    let (path, _world, mut players, requests) = flat("players-order", "max-players=2");
    let (sender, _queue) = connect(&mut players, &requests, 1);
    settle(&mut players);
    let listed = |players: &Players| players.game.players().all(|(.., listed)| listed);
    for allows_listing in [true, false] {
        let client = ClientInformation {
            allows_listing,
            ..information()
        };
        let input = Inbound::Input(Input::ClientInformation(client));
        assert!(sender.try_send(input).is_ok());
    }
    assert!(listed(&players));
    players.receive();
    assert!(!listed(&players));
    players.close();
    std::fs::remove_dir_all(path).unwrap();
}

/// `processPacketsAndTick`: a turn of the server takes what arrived before it plays the tick,
/// which so acknowledges an action in the turn that received it.
#[test]
fn a_turn_of_the_server_answers_what_had_arrived() {
    let (path, _world, mut players, requests) = flat("players-turn", "max-players=2");
    let (sender, mut queue) = connect(&mut players, &requests, 1);
    settle(&mut players);
    for input in [
        Input::Loaded,
        Input::UseItem {
            sequence: 7,
            offhand: false,
            rotation: [0.0, 0.0],
        },
    ] {
        assert!(sender.try_send(Inbound::Input(input)).is_ok());
    }
    while queue.try_next().is_some() {}
    let players = RefCell::new(Some(players));
    let mut ticks = TickLoop::new(crate::tick::System::new(), 0);
    crate::server::turn(&mut ticks, &players, |_| {}, |_| {});
    let ack = blazerod_data::packets::play::clientbound::BLOCK_CHANGED_ACK;
    let mut acknowledged = false;
    while let Some(batch) = queue.try_next() {
        acknowledged |= batch.iter().any(|message| {
            matches!(message, ToClient::Game(Out::Packet(body)) if i32::from(body[0]) == ack)
        });
    }
    assert!(acknowledged);
    players.into_inner().unwrap().close();
    std::fs::remove_dir_all(path).unwrap();
}

/// `processQueuedPackets`: a closed connection's packets are ignored, its entry included.
#[test]
fn what_a_closed_connection_left_queued_is_ignored() {
    let (path, _world, mut players, requests) = flat("players-closed", "max-players=2");
    let (sender, mut queue) = connect(&mut players, &requests, 1);
    settle(&mut players);
    let invalid = Input::Move {
        position: Some([f64::NAN; 3]),
        rotation: None,
        on_ground: true,
    };
    assert!(sender.try_send(Inbound::Input(invalid)).is_ok());
    drop(sender);
    players.receive();
    // Handled, the movement would have had it told why it is put out.
    assert_eq!(kicked(&mut queue), None);
    assert_eq!(players.game.len(), 0);
    let (sender, _queue, join) = configured(&mut players, &requests, 2);
    assert!(sender.try_send(join).is_ok());
    drop(sender);
    players.receive();
    assert!(players.entering.is_empty() && players.sessions.is_empty());
    players.close();
    std::fs::remove_dir_all(path).unwrap();
}

#[test]
fn a_player_whose_placing_panics_is_taken_out() {
    journal::keep_traces();
    let (path, _world, mut players, requests) = flat("players-place", "max-players=2");
    let (_sender, _queue) = connect(&mut players, &requests, 1);
    settle(&mut players);
    let placed = players.place(1, |_| -> Result<i32, String> { panic!("half placed") });
    assert_eq!(placed, None);
    assert_eq!(players.game.len(), 0);
    players.close();
    std::fs::remove_dir_all(path).unwrap();
}

#[test]
fn a_login_puts_the_player_out_of_the_world_first() {
    let (path, world, mut players, requests) = flat("players-dupe", "max-players=2");
    let (_first, mut queue) = connect(&mut players, &requests, 7);
    // It is about to enter: the login waits for it.
    let mut answer = admit(&mut players, 7);
    assert!(answer.try_recv().is_err());
    assert_eq!(players.waiting.len(), 1);
    let deadline = patient();
    while players.waiting.len() == 1 {
        waited(deadline);
        players.receive();
    }
    assert_eq!(answer.try_recv(), Ok(Ok(())));
    assert_eq!(players.game.len(), 0);
    assert!(players.sessions.is_empty());
    let duplicate = Text::translatable("multiplayer.disconnect.duplicate_login");
    assert_eq!(kicked(&mut queue), Some(duplicate));
    players.close();
    assert!(saved(&world.dir, 7));
    std::fs::remove_dir_all(path).unwrap();
}

/// `handleConfigurationFinished`: the second to finish is refused, then the limit holds for
/// those who logged in while there was room.
#[test]
fn what_changed_during_the_configuration_is_checked_again() {
    let (path, _world, mut players, requests) = flat("players-late", "max-players=2");
    let mut admitted: Vec<_> = [1, 2, 3].map(|uuid| admit(&mut players, uuid)).into();
    assert!(admitted.iter_mut().all(|a| a.try_recv() == Ok(Ok(()))));
    let (_first, mut first) = connect(&mut players, &requests, 1);
    // While the first is still entering.
    let (_again, mut again) = connect(&mut players, &requests, 1);
    let duplicate = Text::translatable("multiplayer.disconnect.duplicate_login");
    assert_eq!(kicked(&mut again), Some(duplicate.clone()));
    settle(&mut players);
    let (_later, mut later) = connect(&mut players, &requests, 1);
    assert_eq!(kicked(&mut later), Some(duplicate));
    let (_second, mut second) = connect(&mut players, &requests, 2);
    let (_third, mut third) = connect(&mut players, &requests, 3);
    let full = Text::translatable("multiplayer.disconnect.server_full");
    assert_eq!(kicked(&mut third), Some(full.clone()));
    settle(&mut players);
    assert_eq!(players.game.len(), 2);
    assert_eq!(kicked(&mut first), None);
    assert_eq!(kicked(&mut second), None);
    assert_eq!(admit(&mut players, 4).try_recv(), Ok(Err(full)));
    players.close();
    std::fs::remove_dir_all(path).unwrap();
}

#[test]
fn a_connection_gone_while_entering_leaves_room() {
    let (path, _world, mut players, requests) = flat("players-gone-early", "max-players=1");
    let (first, _queue) = connect(&mut players, &requests, 1);
    drop(first);
    let deadline = patient();
    while !players.sessions.is_empty() {
        waited(deadline);
        players.receive();
    }
    assert!(players.entering.is_empty());
    assert_eq!(admit(&mut players, 2).try_recv(), Ok(Ok(())));
    players.close();
    std::fs::remove_dir_all(path).unwrap();
}

/// A panic in the tick can leave a player in the world without its session.
#[test]
fn a_player_without_a_session_is_saved_at_the_stop() {
    let (path, world, mut players, _inboxes) = entered("players-orphan");
    players.sessions.clear();
    players.close();
    assert!((0..ENTERED).all(|uuid| saved(&world.dir, uuid)));
    std::fs::remove_dir_all(path).unwrap();
}

/// Its login is over before the player is put out: it puts nobody out.
#[test]
fn a_login_given_up_leaves_the_player_in() {
    let (path, _world, mut players, requests) = flat("players-given-up", "max-players=2");
    let (_first, mut queue) = connect(&mut players, &requests, 7);
    drop(admit(&mut players, 7));
    settle(&mut players);
    players.receive();
    assert_eq!(players.game.len(), 1);
    assert!(players.waiting.is_empty());
    assert_eq!(kicked(&mut queue), None);
    players.close();
    std::fs::remove_dir_all(path).unwrap();
}

/// Both acknowledgements in one tick: the first player is not in the world yet, and counts.
#[test]
fn a_player_about_to_enter_counts_as_in_the_world() {
    for (uuid, reason) in [
        (1, "multiplayer.disconnect.duplicate_login"),
        (2, "multiplayer.disconnect.server_full"),
    ] {
        let (path, _world, mut players, requests) = flat("players-entering", "max-players=1");
        let (one, mut first, join) = configured(&mut players, &requests, 1);
        let (two, mut second, late) = configured(&mut players, &requests, uuid);
        assert!(one.try_send(join).is_ok() && two.try_send(late).is_ok());
        players.receive();
        assert_eq!(kicked(&mut second), Some(Text::translatable(reason)));
        assert_eq!(kicked(&mut first), None);
        settle(&mut players);
        assert_eq!(players.game.len(), 1);
        players.close();
        std::fs::remove_dir_all(path).unwrap();
    }
}

#[test]
fn a_stop_tells_who_is_about_to_enter() {
    let (path, _world, mut players, requests) = flat("players-stop-entering", "max-players=2");
    let (_first, mut queue) = connect(&mut players, &requests, 1);
    assert_eq!(players.entering.len(), 1);
    players.close();
    let shutdown = Text::translatable("multiplayer.disconnect.server_shutdown");
    assert_eq!(kicked(&mut queue), Some(shutdown));
    std::fs::remove_dir_all(path).unwrap();
}

/// NET-0387: the chunks are held until the player enters, however long it takes.
#[test]
fn a_slow_acknowledgement_still_enters() {
    let (path, _world, mut players, requests) = flat("slow-ack", "");
    let (one, _queue, join) = configured(&mut players, &requests, 1);
    for _ in 0..60 {
        players.receive();
        players.tick();
    }
    assert!(one.try_send(join).is_ok());
    let deadline = Instant::now() + Duration::from_secs(5);
    while players.game.is_empty() {
        assert!(Instant::now() < deadline, "never entered");
        players.receive();
        players.tick();
        std::thread::sleep(Duration::from_millis(5));
    }
    players.close();
    std::fs::remove_dir_all(path).unwrap();
}

/// A file which cannot be read leaves no chunks prepared: were it readable again by the
/// acknowledgement, the player could not enter, and must be told rather than wait.
#[test]
fn a_file_readable_only_at_the_acknowledgement_does_not_wait_for_ever() {
    let (path, world, mut players, requests) = flat("late-file", "");
    let mut data = Compound::new();
    let position = [f64::NAN, 0.0, 0.0].map(Tag::Double).to_vec();
    data.insert("Pos", Tag::List(position));
    world.dir.save_player(1, data).unwrap();
    let (sender, inbox) = mpsc::channel(INBOX);
    let (reply, prepared) = oneshot::channel();
    let prepare = Request::Prepare(Prepare {
        uuid: 1,
        inbox,
        reply,
    });
    assert!(requests.try_send(prepare).is_ok());
    assert!(matches!(
        answered(&mut players, prepared),
        Err(Refusal::Invalid(_))
    ));
    world.dir.save_player(1, Compound::new()).unwrap();
    // The same connection goes on, as after invalid data.
    let (_other, _queue, join) = configured(&mut players, &requests, 2);
    assert!(sender.try_send(join).is_ok());
    let deadline = Instant::now() + Duration::from_secs(5);
    players.receive();
    while !players.entering.is_empty() {
        assert!(Instant::now() < deadline, "waits for ever");
        players.receive();
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(players.game.is_empty());
    players.close();
    std::fs::remove_dir_all(path).unwrap();
}

/// What could not be loaded for a connection is tried again for the next one, even while the
/// failure is still held: here no tick passes.
#[cfg(any(windows, unix))]
#[test]
fn a_new_connection_tries_a_failed_chunk_again() {
    let (path, world, mut players, requests) = flat("retry", "");
    let region = world.dir.dimension_dir("minecraft:overworld").unwrap();
    let region = region.join("region").join("r.0.0.mca");
    std::fs::create_dir_all(region.parent().unwrap()).unwrap();
    // An empty region file, which the system then refuses to open.
    std::fs::write(&region, [0; 8192]).unwrap();
    #[cfg(windows)]
    let held = {
        use std::os::windows::fs::OpenOptionsExt;
        let mut options = std::fs::OpenOptions::new();
        options.read(true).share_mode(0).open(&region).unwrap()
    };
    #[cfg(unix)]
    let held = {
        use std::os::unix::fs::PermissionsExt;
        let none = std::fs::Permissions::from_mode(0o000);
        std::fs::set_permissions(&region, none).unwrap();
        // Root opens it all the same: nothing to test then.
        if std::fs::File::open(&region).is_ok() {
            return;
        }
        std::fs::Permissions::from_mode(0o644)
    };
    // The connections stay open: a session whose connection is gone is dropped.
    let mut connections = Vec::new();
    let mut prepare = || {
        let (sender, inbox) = mpsc::channel(INBOX);
        connections.push(sender);
        let (reply, prepared) = oneshot::channel();
        let prepare = Request::Prepare(Prepare {
            uuid: 1,
            inbox,
            reply,
        });
        assert!(requests.try_send(prepare).is_ok());
        answered(&mut players, prepared)
    };
    assert!(matches!(prepare(), Err(Refusal::Terrain(_))));
    #[cfg(windows)]
    drop(held);
    #[cfg(unix)]
    std::fs::set_permissions(&region, held).unwrap();
    assert!(prepare().is_ok());
    players.close();
    std::fs::remove_dir_all(path).unwrap();
}

/// The failures still on their way when a new connection arrives do not refuse it: the race
/// of #392, the answers being given here in the order which lost it.
#[test]
fn a_late_failure_does_not_refuse_the_next_connection() {
    let (path, _world, mut players, requests) = flat("retry-late", "");
    let (light, commands, answers) = Light::scripted();
    std::mem::replace(&mut players.light, light).close();
    let mut connections = Vec::new();
    let mut prepare = || {
        let (sender, inbox) = mpsc::channel(INBOX);
        connections.push(sender);
        let (reply, prepared) = oneshot::channel();
        let prepare = Request::Prepare(Prepare {
            uuid: 1,
            inbox,
            reply,
        });
        assert!(requests.try_send(prepare).is_ok());
        prepared
    };
    let deadline = patient();
    let asked = |players: &mut Players| loop {
        waited(deadline);
        players.receive();
        if let Ok(command) = commands.try_recv() {
            let wanted = command.changes.into_iter();
            break wanted
                .filter_map(|(pos, n)| Some((pos, n?)))
                .collect::<Vec<_>>();
        }
        std::thread::yield_now();
    };
    let failure = || Err::<Arc<LoadedChunk>, Arc<str>>("unreadable".into());

    let first = prepare();
    let old = asked(&mut players);
    assert_eq!(old.len(), 49);
    let (pos, request) = old[0];
    let answer = |pos, request, loading| {
        let answer = Answer {
            pos,
            request,
            loading,
            sendable: true,
            whole: true,
            changed: Default::default(),
            outdated: false,
        };
        assert!(answers.send(answer).is_ok());
    };
    answer(pos, request, failure());
    assert!(matches!(
        answered(&mut players, first),
        Err(Refusal::Terrain(_))
    ));

    let second = prepare();
    let new = asked(&mut players);
    for &(pos, request) in &old[1..] {
        answer(pos, request, failure());
    }
    let plains = WORLDGEN_BIOME.registry.id("minecraft:plains").unwrap();
    let flat = world::flat_generator(&FlatSettings::default_with(plains));
    let light = Arc::new(flat.light(true));
    for (pos, request) in new {
        let chunk = LoadedChunk::new(flat.generate(pos), light.clone());
        answer(pos, request, Ok(Arc::new(chunk)));
    }
    assert!(answered(&mut players, second).is_ok());
    players.close();
    std::fs::remove_dir_all(path).unwrap();
}

/// What the game lets go of, arrived or not, the light thread is told: it would keep it for ever.
#[test]
fn every_released_chunk_reaches_the_light_thread() {
    let (path, _world, mut players, _requests) = flat("released", "");
    let (light, commands, _answers) = Light::scripted();
    std::mem::replace(&mut players.light, light).close();
    let center = ChunkPos { x: 40, z: 40 };
    let mut told = HashMap::new();
    let mut kept = Vec::new();
    let mut follow = |players: &mut Players| {
        players.receive();
        for command in commands.try_iter() {
            kept.extend(command.released);
            for (pos, request) in command.changes {
                told.insert(pos, request.is_some());
            }
        }
        told.values().filter(|&&wanted| wanted).count()
    };
    players.game.hold_spawn(center);
    assert_eq!(follow(&mut players), 49);
    let plains = WORLDGEN_BIOME.registry.id("minecraft:plains").unwrap();
    let flat = world::flat_generator(&FlatSettings::default_with(plains));
    let light = Arc::new(flat.light(true));
    for x in 37..=43 {
        for z in 37..=43 {
            let pos = ChunkPos { x, z };
            let chunk = LoadedChunk::new(flat.generate(pos), light.clone());
            players.game.chunk_loaded(pos, Ok(Arc::new(chunk)));
        }
    }
    // Changed and already saved: what the light thread holds is older all the same.
    let glass = Block::GLASS.default_state();
    assert!(
        players
            .game
            .set_block(center, (0, world::MIN_Y, 0), glass)
            .is_some()
    );
    players.game.take_written_blocks();
    players.game.light_applied(u64::MAX);
    for chunk in players.game.take_changed_chunks(Instant::now()).0 {
        chunk.mark_saved();
    }
    // The ticket lasts 20 ticks.
    for _ in 0..21 {
        players.game.tick();
    }
    assert_eq!(follow(&mut players), 0);
    let changed = kept
        .iter()
        .find(|chunk| chunk.chunk.pos() == center)
        .unwrap();
    assert!(!changed.is_unsaved());
    assert_eq!(changed.chunk.block(0, world::MIN_Y, 0), glass);
    players.close();
    std::fs::remove_dir_all(path).unwrap();
}

#[test]
fn the_settings_of_the_administrator_reach_the_game() {
    let settings = "allow-flight=true\nplayer-idle-timeout=5\nmax-world-size=1000";
    let (_dir, _, players, _) = flat("settings-rules", settings);
    let rules = &players.game.rules;
    assert!(rules.allow_flight);
    assert_eq!(rules.player_idle_timeout, 5);
    assert_eq!(rules.max_world_size, 1000);
}

/// Loads the chunks around `center`, as for a player who is about to enter.
fn hold(players: &mut Players, center: ChunkPos) {
    let deadline = std::time::Instant::now() + Duration::from_secs(30);
    loop {
        players.game.hold_spawn(center);
        players.receive();
        if players.game.spawn_ready(center) == Some(Ok(())) {
            break;
        }
        assert!(std::time::Instant::now() < deadline);
        sleep(Duration::from_millis(1));
    }
}

/// The block at the bottom of the corner of `pos` in the region files, if it is stored.
fn stored(dir: &WorldDir, pos: ChunkPos) -> Option<Block> {
    let folder = dir.dimension_dir("minecraft:overworld").unwrap();
    let nbt = RegionStorage::read_only(folder.join("region"))
        .read(pos)
        .ok()??;
    let (root, _) = read_named(&nbt, u64::MAX).unwrap();
    let dimension = Dimension {
        min_y: world::MIN_Y,
        height: world::HEIGHT,
        sky_light: true,
        biomes: &WORLDGEN_BIOME.registry,
    };
    let saved = saved_chunk::read(&root, pos, &dimension).unwrap();
    Some(saved.chunk().block(0, world::MIN_Y, 0).block())
}

/// `saveEverything` and `sendLowDiskSpaceWarning`: after an autosave on a nearly full disk, the
/// operators of level 3 are warned, once.
#[test]
fn an_autosave_on_a_low_disk_warns_the_administrators() {
    let (path, _world, mut players, requests) = flat("players-low-disk", "max-players=2");
    players.game.set_command_rules(CommandRules {
        operators: HashMap::from([(1, 3), (2, 2)]),
        ..CommandRules::default()
    });
    // An autosave as the server pauses: nobody is there to be told, and nobody is told later.
    players.disk.left.store(0, Ordering::Relaxed);
    players.save();
    let (_admin_in, mut admin) = connect(&mut players, &requests, 1);
    players.disk.left.store(u64::MAX, Ordering::Relaxed);
    let (_other_in, mut other) = connect(&mut players, &requests, 2);
    settle(&mut players);
    let warnings = |players: &mut Players, queue: &mut Queue| {
        players.tick();
        players.flush();
        let sent = std::iter::from_fn(|| queue.try_next()).flatten();
        let id = blazerod_data::packets::play::clientbound::LOW_DISK_SPACE_WARNING;
        let warning = |to: &ToClient| matches!(to, ToClient::Game(Out::Packet(body)) if i32::from(body[0]) == id);
        sent.filter(warning).count()
    };
    players.save();
    assert_eq!(warnings(&mut players, &mut admin), 0);
    players.disk.left.store(0, Ordering::Relaxed);
    // Two reports before the tick: one packet.
    players.save();
    players.save();
    assert_eq!(warnings(&mut players, &mut admin), 1);
    assert_eq!(warnings(&mut players, &mut admin), 0);
    assert_eq!(warnings(&mut players, &mut other), 0);
    players.close();
    std::fs::remove_dir_all(path).unwrap();
}

/// `sync-chunk-writes`, up to the region files; what they do with it is `blazerod-world`'s.
#[test]
fn chunk_writes_wait_for_the_disk_unless_the_setting_says_otherwise() {
    for (settings, syncs) in [("", true), ("sync-chunk-writes=false", false)] {
        let (path, _world, players, _requests) = flat("players-sync", settings);
        assert_eq!(players.saver.syncs, syncs, "{settings}");
        assert_eq!(players.entity_files.syncs, syncs, "{settings}");
        players.close();
        std::fs::remove_dir_all(path).unwrap();
    }
}

#[test]
fn changed_chunks_are_written_when_unloaded_and_at_the_stop() {
    let settings = "region-file-compression=none\nsync-chunk-writes=false\n";
    let (_dir, world, mut players, _requests) = flat("players-chunks", settings);
    assert!(!players.saver.syncs);
    // Far from the spawn, so that nothing else holds it.
    let at = ChunkPos { x: 20, z: 20 };
    let bottom = (0, world::MIN_Y, 0);
    hold(&mut players, at);
    let glass = Block::GLASS.default_state();
    assert!(players.game.set_block(at, bottom, glass).is_some());
    assert_eq!(stored(&world.dir, at), None);
    // Its ticket expires, then the next tick lets it go.
    for _ in 0..25 {
        players.tick();
    }
    players.receive();
    let deadline = std::time::Instant::now() + Duration::from_secs(30);
    while stored(&world.dir, at) != Some(Block::GLASS) {
        assert!(std::time::Instant::now() < deadline, "not written");
        sleep(Duration::from_millis(5));
    }
    let region = world.dir.dimension_dir("minecraft:overworld").unwrap();
    let bytes = std::fs::read(region.join("region/r.0.0.mca")).unwrap();
    // The compression of the entry of the chunk: 3 is none.
    let entry = (at.x as usize + at.z as usize * 32) * 4;
    let sector = u32::from_be_bytes(bytes[entry..entry + 4].try_into().unwrap()) >> 8;
    assert_eq!(bytes[sector as usize * 4096 + 4], 3);

    // Still loaded at the stop, which returns once the writes are done.
    hold(&mut players, at);
    let stone = Block::STONE.default_state();
    assert!(players.game.set_block(at, bottom, stone).is_some());
    players.saver.hold_writes(Duration::from_millis(300));
    players.close();
    assert_eq!(stored(&world.dir, at), Some(Block::STONE));
}

/// Long moves of one player are read over several ticks, none lost: a lost `client_tick_end`
/// would make the next position a second one of its tick, which puts the player out.
#[test]
fn packets_that_cost_too_much_wait_for_the_next_tick() {
    let (path, _world, mut players, requests) = flat("players-flood", "");
    let (sender, mut queue) = connect(&mut players, &requests, 1);
    settle(&mut players);
    players.flush();
    let deadline = patient();
    let spawn = loop {
        waited(deadline);
        let batch = queue.try_next().expect("the position of the player");
        let position = batch.iter().find_map(|message| match message {
            ToClient::Game(Out::Packet(body)) => match Clientbound::decode(body) {
                Ok(Clientbound::PlayerPosition(p)) => Some(p.position),
                _ => None,
            },
            _ => None,
        });
        if let Some(position) = position {
            break [position.x, position.y, position.z];
        }
    };
    let send = |input| assert!(sender.try_send(Inbound::Input(input)).is_ok());
    send(Input::AcceptTeleport {
        id: 1,
        position: spawn,
        rotation: [0.0; 2],
    });
    send(Input::Loaded);
    for step in 0..60 {
        let [x, y, z] = spawn;
        send(Input::Move {
            position: Some([x + f64::from(step % 2) * 8.0, y, z]),
            rotation: None,
            on_ground: true,
        });
        send(Input::TickEnd);
    }
    players.receive();
    assert!(
        sender.capacity() < INBOX,
        "read at once: {}",
        sender.capacity()
    );
    for _ in 0..10 {
        players.tick();
        players.receive();
    }
    assert_eq!(sender.capacity(), INBOX);
    assert_eq!(players.game.len(), 1);
    players.close();
    std::fs::remove_dir_all(path).unwrap();
}

#[test]
fn the_rules_of_chat_are_those_of_the_settings() {
    let rules = |settings: &str| {
        let config = Config::load(&mut Properties::parse(settings).unwrap()).unwrap();
        command_rules(&config, HashMap::new())
    };
    for online in [false, true] {
        for enforce in [false, true] {
            let settings = format!("online-mode={online}\nenforce-secure-profile={enforce}");
            let enforced = rules(&settings).enforces_secure_profile;
            assert_eq!(enforced, online && enforce, "{settings}");
        }
    }
    let set = rules("command-spam-threshold-seconds=3\nchat-spam-threshold-seconds=4");
    let thresholds = (set.spam_threshold_seconds, set.chat_spam_threshold_seconds);
    assert_eq!(thresholds, (3, 4));
}

#[test]
fn the_game_starts_with_the_game_rules_of_its_world() {
    let (dir, world, players, _) = flat("game-rules-start", "");
    assert!(players.game.block_drops() && players.game.natural_regeneration());
    assert!(players.game.movement_check());
    assert_eq!(players.game.source_conversion(), (true, false));
    let mut rules = Compound::new();
    rules.insert("minecraft:water_source_conversion", Tag::Byte(0));
    rules.insert("minecraft:lava_source_conversion", Tag::Byte(1));
    rules.insert("minecraft:block_drops", Tag::Byte(0));
    rules.insert("minecraft:natural_health_regeneration", Tag::Byte(0));
    rules.insert("minecraft:player_movement_check", Tag::Byte(0));
    rules.insert("minecraft:random_tick_speed", Tag::Int(7));
    rules.insert("minecraft:spread_vines", Tag::Byte(0));
    rules.insert("minecraft:fire_spread_radius_around_player", Tag::Int(12));
    let rules = Tag::Compound(rules);
    world
        .dir
        .save_saved_data(None, "minecraft:game_rules", rules)
        .unwrap();
    players.close();
    drop(world);
    let (_world, players, _) = reopen(&dir, "");
    assert!(!players.game.block_drops() && !players.game.natural_regeneration());
    assert!(!players.game.movement_check());
    assert_eq!(players.game.random_tick_speed(), 7);
    assert_eq!(players.game.fire_spread_radius(), 12);
    assert!(!players.game.vine_spread());
    assert_eq!(players.game.source_conversion(), (false, true));
}

/// A rule changed by `/gamerule` is in `game_rules.dat` for the next start, and a file which
/// cannot be read leaves the defaults.
#[test]
fn a_game_rule_changed_by_command_is_kept() {
    let (dir, world, mut players, _) = flat("game-rules-kept", "");
    players
        .game
        .run_console("gamerule random_tick_speed 8", true);
    players.close();
    drop(world);
    let (world, players, _) = reopen(&dir, "");
    assert_eq!(players.game.random_tick_speed(), 8);
    players.close();
    let not_rules = Tag::Int(1);
    world
        .dir
        .save_saved_data(None, "minecraft:game_rules", not_rules)
        .unwrap();
    drop(world);
    let (world, players, _) = reopen(&dir, "");
    assert_eq!(players.game.random_tick_speed(), 3);
    players.close();
    drop(world);
    std::fs::remove_dir_all(dir).unwrap();
}

/// `world_border.dat` is the overworld's: read at the start, written with what was not run
/// of it, set aside when it cannot be read.
#[test]
fn the_world_border_is_read_and_saved() {
    let (dir, world, players, _) = flat("border-file", "");
    players.close();
    let written = world
        .dir
        .load_saved_data(Some(OVERWORLD), "minecraft:world_border")
        .unwrap();
    let Some(Tag::Compound(mut data)) = written else {
        panic!("a new world is given its border");
    };
    data.insert("center_x", Tag::Double(12.5));
    data.insert("of_somebody_else", Tag::Int(7));
    let data = Tag::Compound(data);
    world
        .dir
        .save_saved_data(Some(OVERWORLD), "minecraft:world_border", data.clone())
        .unwrap();
    drop(world);
    let (world, players, _) = reopen(&dir, "");
    players.close();
    let saved = world
        .dir
        .load_saved_data(Some(OVERWORLD), "minecraft:world_border")
        .unwrap();
    assert_eq!(saved, Some(data));

    world
        .dir
        .save_saved_data(Some(OVERWORLD), "minecraft:world_border", Tag::Int(1))
        .unwrap();
    drop(world);
    let (world, players, _) = reopen(&dir, "");
    players.close();
    let saved = world
        .dir
        .load_saved_data(Some(OVERWORLD), "minecraft:world_border")
        .unwrap();
    assert!(matches!(saved, Some(Tag::Compound(_))));
    std::fs::remove_dir_all(dir).unwrap();
}

/// As for the light thread: the tick panics, so that the server stops, and what was to be
/// saved is written all the same.
#[test]
fn the_death_of_the_file_thread_stops_the_server_and_saves_the_players() {
    journal::keep_traces();
    let (path, world, mut players, requests) = flat("players-io-dead", "max-players=2");
    let (_sender, _queue) = connect(&mut players, &requests, 1);
    settle(&mut players);
    players.storage.faults.lock().unwrap().push("thread");
    // To wake it.
    drop(players.storage.done());
    let deadline = patient();
    while players.storage.is_alive() {
        waited(deadline);
    }
    let stopped = journal::catch(|| {
        players.receive();
    });
    assert!(
        stopped
            .unwrap_err()
            .contains("A player file thread stopped")
    );
    players.close();
    assert!(saved(&world.dir, 1));
    std::fs::remove_dir_all(path).unwrap();
}

/// Its place is found when the spawn is prepared: the file read again at the entry searches
/// nothing.
#[test]
fn a_new_player_has_its_spawn_searched_once() {
    let (path, _world, mut players, requests) = flat("players-one-search", "max-players=2");
    let (_sender, _queue) = connect(&mut players, &requests, 1);
    settle(&mut players);
    assert_eq!(players.game.len(), 1);
    let made = &players.storage.searches.made;
    assert_eq!(made.load(Ordering::SeqCst), 1);
    players.close();
    std::fs::remove_dir_all(path).unwrap();
}

/// The maps sent to the client of `queue`, by id, with whether colours came with them.
fn maps_sent(queue: &mut Queue) -> Vec<i32> {
    let mut maps = Vec::new();
    while let Some(batch) = queue.try_next() {
        for message in batch {
            let ToClient::Game(Out::Packet(body)) = message else {
                continue;
            };
            if let Ok(Clientbound::MapItemData(data)) = Clientbound::decode(&body) {
                maps.push(data.map.0);
            }
        }
    }
    maps
}

/// Uses what `id` holds in a hand, as a client which has loaded.
fn used(players: &mut Players, id: i32) {
    for input in [
        Input::Loaded,
        Input::UseItem {
            sequence: 1,
            offhand: false,
            rotation: [0.0; 2],
        },
    ] {
        players.game.input(id, input).unwrap();
    }
    players.tick();
}

/// A map made before a stop is read back after it, and the next one has the next id.
#[test]
fn maps_and_their_ids_survive_a_stop_of_the_server() {
    let (path, world, mut players, requests) = flat("players-maps", "");
    let (_sender, _queue) = connect(&mut players, &requests, 1);
    settle(&mut players);
    let id = players.game.entity_id(1).unwrap();
    players.run_console("give p1 minecraft:map", true);
    used(&mut players, id);
    players.close();
    let saved = |id| world.dir.load_saved_data(None, &file_id(id)).unwrap();
    assert!(saved(0).is_some() && saved(1).is_none());
    assert!(world.dir.load_saved_data(None, COUNTER).unwrap().is_some());
    drop(world);

    let (world, mut players, requests) = reopen(&path, "");
    let (_sender, mut queue) = connect(&mut players, &requests, 1);
    settle(&mut players);
    let id = players.game.entity_id(1).unwrap();
    // The one still in hand is asked for, read and sent.
    let deadline = patient();
    while !maps_sent(&mut queue).contains(&0) {
        waited(deadline);
        players.receive();
        players.tick();
        players.flush();
    }
    // A second one, which goes beside the first: in the next slot of the hotbar.
    players.run_console("give p1 minecraft:map", true);
    players.game.input(id, Input::HeldSlot(1)).unwrap();
    used(&mut players, id);
    players.close();
    let saved = |id| world.dir.load_saved_data(None, &file_id(id)).unwrap();
    assert!(saved(1).is_some() && saved(2).is_none());
    std::fs::remove_dir_all(path).unwrap();
}

/// The chest of a map whose chunk arrives is searched for by the same thread, and its
/// answer told to the game: a flat world has no structure, so the answer is of nothing.
#[test]
fn a_chest_of_a_map_has_its_search_made_when_its_chunk_arrives() {
    let (path, world, mut players, _requests) = flat("locate-chart", "");
    let chunk = blazerod_world::ChunkPos { x: 0, z: 0 };
    hold(&mut players, chunk);
    let at = [5, 100, 5];
    players
        .game
        .set_loot_chest(at, "minecraft:chests/shipwreck_map");
    // Nothing is asked until the chunk arrives or the chest is clicked.
    assert!(!players.game.is_hunt(1));
    players.close();
    drop(world);

    let (_world, mut players, _requests) = reopen(&path, "");
    hold(&mut players, chunk);
    assert!(players.game.is_hunt(1));
    let deadline = std::time::Instant::now() + Duration::from_secs(60);
    while players.game.is_hunt(1) {
        assert!(std::time::Instant::now() < deadline, "no answer");
        assert!(
            players
                .located()
                .iter()
                .all(|output| output.lines.is_empty())
        );
        sleep(Duration::from_millis(1));
    }
    players.close();
    std::fs::remove_dir_all(path).unwrap();
}

/// `scoreboard.dat` is read at the start and written only once changed; one which cannot be
/// read is copied aside before anything takes its place.
#[test]
fn the_scoreboard_of_a_world_is_read_and_saved() {
    let (dir, world, players, _) = flat("scoreboard-file", "");
    let load = |world: &crate::world::World| {
        world
            .dir
            .load_saved_data(None, "minecraft:scoreboard")
            .unwrap()
    };
    players.close();
    assert_eq!(load(&world), None, "nothing changed, nothing written");
    let mut objective = blazerod_nbt::Compound::default();
    objective.insert("Name", Tag::String("a".into()));
    objective.insert("DisplayName", Tag::String("A".into()));
    let mut data = blazerod_nbt::Compound::default();
    data.insert("Objectives", Tag::List(vec![Tag::Compound(objective)]));
    data.insert("of_somebody_else", Tag::Int(7));
    let data = Tag::Compound(data);
    let save = |world: &crate::world::World, data: Tag| {
        world
            .dir
            .save_saved_data(None, "minecraft:scoreboard", data)
            .unwrap();
    };
    save(&world, data.clone());
    drop(world);
    let (world, players, _) = reopen(&dir, "");
    players.close();
    assert_eq!(load(&world), Some(data.clone()), "not written again");
    drop(world);
    let (world, mut players, _) = reopen(&dir, "");
    players
        .game
        .run_console("scoreboard objectives add b dummy", false);
    players.close();
    drop(world);
    let (world, mut players, _) = reopen(&dir, "");
    let listed = players
        .game
        .run_console("scoreboard objectives list", false);
    assert_eq!(listed.result, Some(2), "{:?}", listed.lines);
    players.close();
    let Some(Tag::Compound(written)) = load(&world) else {
        panic!("written");
    };
    assert_eq!(written.get("of_somebody_else"), Some(&Tag::Int(7)));

    save(&world, Tag::Int(1));
    drop(world);
    let (world, players, _) = reopen(&dir, "");
    players.close();
    let data_dir = dir.join("data/minecraft");
    let copies = std::fs::read_dir(&data_dir).unwrap().filter_map(Result::ok);
    let copies = copies.filter(|entry| {
        let name = entry.file_name();
        name.to_string_lossy()
            .starts_with("scoreboard.dat_corrupted")
    });
    assert_eq!(copies.count(), 1, "{data_dir:?}");
    drop(world);
    std::fs::remove_dir_all(dir).unwrap();
}

const NETHER: &str = "minecraft:the_nether";

/// Far from the spawn, so that nothing else holds it.
const HELD: ChunkPos = ChunkPos { x: 20, z: 20 };
/// The block at the bottom of the corner of [`HELD`].
const BOTTOM: (i32, i32, i32) = (0, world::MIN_Y, 0);

/// The terrain of the nether of these tests, told apart from the overworld's.
fn netherrack() -> FlatGenerator {
    let settings = FlatSettings {
        layers: vec![Layer {
            height: 4,
            block: Block::NETHERRACK,
        }],
        biome: 0,
    };
    world::flat_generator(&settings)
}

/// A Nether of noise, as a world opens it.
fn nether_of_noise() -> Arc<NoiseGenerator> {
    let settings = "level-type=minecraft:normal\nexperimental-noise-terrain=true\nlevel-seed=1";
    let (path, world, players, _requests) = flat("nether-generator", settings);
    let nether = world.nether.clone().unwrap();
    drop((players, world));
    std::fs::remove_dir_all(path).unwrap();
    nether
}

/// The chunk of [`HELD`] of the Nether, as its file has it.
fn nether_chunk(dir: &WorldDir) -> blazerod_world::saved_chunk::SavedChunk {
    let folder = dir.dimension_dir(NETHER).unwrap();
    let read = RegionStorage::read_only(folder.join("region")).read(HELD);
    let (root, _) = read_named(&read.unwrap().unwrap(), u64::MAX).unwrap();
    let shape = Dimension {
        min_y: 0,
        height: 256,
        // Read with a sky, to see that none was written.
        sky_light: true,
        biomes: &WORLDGEN_BIOME.registry,
    };
    saved_chunk::read(&root, HELD, &shape).unwrap()
}

/// Who goes to a Nether of noise is told its sea of lava, and not that it is flat.
#[test]
fn the_nether_tells_its_sea_level() {
    let noise = nether_of_noise();
    let (dir, world, mut players, requests) = flat("nether-sea", "");
    let (_sender, mut queue) = connect(&mut players, &requests, 1);
    settle(&mut players);
    let name = within(&mut players, OVERWORLD, |game| {
        let (_, name, _) = game.players().next().unwrap();
        name.to_string()
    });
    // Closed as soon as nothing is in it: the player goes at once.
    players.open_noise_dimension(NETHER, noise).unwrap();
    let command = format!("execute in {NETHER} run tp {name} 8 100 8");
    players.run_console(&command, true);
    let deadline = patient();
    let spawn = loop {
        waited(deadline);
        players.receive();
        players.flush();
        let sent = std::iter::from_fn(|| queue.try_next()).flatten();
        let mut sent = sent.filter_map(|message| match message {
            ToClient::Game(Out::Packet(body)) => match Clientbound::decode(&body) {
                Ok(Clientbound::Respawn(respawn)) => Some(respawn.spawn),
                _ => None,
            },
            _ => None,
        });
        if let Some(spawn) = sent.next() {
            break spawn;
        }
    };
    assert_eq!(spawn.dimension.as_str(), NETHER);
    assert_eq!((spawn.sea_level.0, spawn.is_flat), (32, false));
    players.close();
    drop(world);
    std::fs::remove_dir_all(dir).unwrap();
}

/// The chunks of a Nether of noise are made, lit without a sky, saved 256 high from 0 and
/// read back.
#[test]
fn a_nether_of_noise_is_lit_saved_and_read_back() {
    let noise = nether_of_noise();
    let (dir, world, mut players, _requests) = flat("nether-noise", "");
    let source = Source::of_dimension(&world.dir, NETHER, noise.clone(), players.disk.clone());
    assert!(!source.unwrap().has_sky());
    players.open_noise_dimension(NETHER, noise.clone()).unwrap();
    hold_in(&mut players, NETHER);
    // The floor of bedrock, and a light put in the land.
    let set = |players: &mut Players, y: i32, block: Block| {
        let state = block.default_state();
        let was = within(players, NETHER, |game| {
            game.set_block(HELD, (0, y, 0), state)
        });
        was.map(BlockState::block)
    };
    assert_eq!(
        set(&mut players, 0, Block::GOLD_BLOCK),
        Some(Block::BEDROCK)
    );
    assert!(set(&mut players, 100, Block::GLOWSTONE).is_some());
    players.close();

    let saved = nether_chunk(&world.dir);
    let chunk = saved.chunk();
    assert_eq!((chunk.min_y(), chunk.sections().len()), (0, 16));
    assert_eq!(chunk.block(0, 0, 0).block(), Block::GOLD_BLOCK);
    assert_eq!(chunk.block(0, 127, 0).block(), Block::BEDROCK);
    assert!(saved.light.sky.iter().all(|s| *s == SectionLight::Absent));
    // Decorated and lit: by the glowstone, if by nothing else.
    assert!(saved.light_correct);
    assert!(saved.light.block.iter().any(|s| *s != SectionLight::Absent));
    drop(world);

    let (world, mut players, _requests) = reopen(&dir, "");
    players.open_noise_dimension(NETHER, noise).unwrap();
    hold_in(&mut players, NETHER);
    let was = within(&mut players, NETHER, |game| {
        game.set_block(HELD, (0, 0, 0), Block::GLASS.default_state())
    });
    assert_eq!(was.map(BlockState::block), Some(Block::GOLD_BLOCK));
    players.close();
    drop(world);
    std::fs::remove_dir_all(dir).unwrap();
}

/// Runs `run` with the dimension of this name in the fields of the game.
fn within<T>(players: &mut Players, name: &str, run: impl FnOnce(&mut Game) -> T) -> T {
    players.game.in_dimension(name, run).expect("open")
}

/// Loads the chunks around [`HELD`] in the dimension of this name, for as long as a ticket of
/// a spawn lasts.
fn hold_in(players: &mut Players, name: &str) {
    let deadline = patient();
    loop {
        within(players, name, |game| game.hold_spawn(HELD));
        players.receive();
        if within(players, name, |game| game.spawn_ready(HELD)) == Some(Ok(())) {
            break;
        }
        waited(deadline);
    }
}

/// Puts `block` at [`BOTTOM`] of the dimension, and returns what was there.
fn put(players: &mut Players, name: &str, block: Block) -> Option<Block> {
    let state = block.default_state();
    let was = within(players, name, |game| game.set_block(HELD, BOTTOM, state));
    was.map(BlockState::block)
}

/// The block at [`BOTTOM`] in the region files of the dimension, if it is stored.
fn stored_in(dir: &WorldDir, name: &str) -> Option<Block> {
    let folder = dir.dimension_dir(name).unwrap();
    let nbt = RegionStorage::read_only(folder.join("region"))
        .read(HELD)
        .ok()??;
    let (root, _) = read_named(&nbt, u64::MAX).unwrap();
    let dimension = Dimension {
        min_y: world::MIN_Y,
        height: world::HEIGHT,
        sky_light: true,
        biomes: &WORLDGEN_BIOME.registry,
    };
    let saved = saved_chunk::read(&root, HELD, &dimension).unwrap();
    Some(saved.chunk().block(0, world::MIN_Y, 0).block())
}

/// Ticks until no dimension but the overworld is open.
fn until_closed(players: &mut Players) {
    let deadline = patient();
    while !players.dimensions.is_empty() {
        players.tick();
        players.receive();
        waited(deadline);
    }
}

/// An item which stays where it is put, in the chunk of [`HELD`].
fn drop_stick(players: &mut Players, name: &str) {
    let item = "{Item:{id:\"minecraft:stick\",count:1},NoGravity:1b}";
    let lines = within(players, name, |game| {
        let command = format!("summon item 328 -50 328 {item}");
        game.run_console(&command, true).lines
    });
    assert!(format!("{lines:?}").contains("Summoned"), "{lines:?}");
}

/// How many entities the files of the dimension hold for the chunk of [`HELD`].
fn entities_in(dir: &WorldDir, name: &str) -> usize {
    let folder = dir.dimension_dir(name).unwrap();
    let read = RegionStorage::read_only(folder.join("entities")).read(HELD);
    let Some(nbt) = read.ok().flatten() else {
        return 0;
    };
    let (root, _) = read_named(&nbt, u64::MAX).unwrap();
    match root.get("Entities") {
        Some(Tag::List(entities)) => entities.len(),
        _ => 0,
    }
}

fn border_size(players: &mut Players, name: &str) -> String {
    within(players, name, |game| {
        format!("{:?}", game.run_console("worldborder get", true).lines)
    })
}

/// Nothing of a dimension lands in the files of another, the stop writes all of it, and it is
/// read back.
#[test]
fn a_dimension_has_its_own_files_and_is_read_back() {
    let (dir, world, mut players, _requests) = flat("dimension-files", "");
    hold(&mut players, HELD);
    assert!(put(&mut players, OVERWORLD, Block::GLASS).is_some());
    players.open_dimension(NETHER, netherrack()).unwrap();
    hold_in(&mut players, NETHER);
    assert_eq!(
        put(&mut players, NETHER, Block::GOLD_BLOCK),
        Some(Block::NETHERRACK)
    );
    drop_stick(&mut players, NETHER);
    // An entity is written once the file of its chunk has been read.
    let deadline = patient();
    while within(&mut players, NETHER, |game| game.entities_held_back()) {
        players.receive();
        waited(deadline);
    }
    let default = border_size(&mut players, OVERWORLD);
    within(&mut players, NETHER, |game| {
        game.run_console("worldborder set 1000", true);
    });
    let narrowed = border_size(&mut players, NETHER);
    assert_ne!(narrowed, default);
    assert_eq!(border_size(&mut players, OVERWORLD), default);
    players.close();

    assert_eq!(stored_in(&world.dir, OVERWORLD), Some(Block::GLASS));
    assert_eq!(stored_in(&world.dir, NETHER), Some(Block::GOLD_BLOCK));
    assert_eq!(entities_in(&world.dir, NETHER), 1);
    assert_eq!(entities_in(&world.dir, OVERWORLD), 0);
    drop(world);

    let (world, mut players, _requests) = reopen(&dir, "");
    players.open_dimension(NETHER, netherrack()).unwrap();
    hold_in(&mut players, NETHER);
    // Another block says what was there.
    assert_eq!(
        put(&mut players, NETHER, Block::GLASS),
        Some(Block::GOLD_BLOCK)
    );
    // Its file is read by another thread.
    let deadline = patient();
    while within(&mut players, NETHER, |game| game.items().is_empty()) {
        players.receive();
        waited(deadline);
    }
    let kept = within(&mut players, NETHER, |game| {
        game.run_console("kill @e[type=item]", true).lines
    });
    assert!(format!("{kept:?}").contains("Stick"), "{kept:?}");
    assert_eq!(border_size(&mut players, NETHER), narrowed);
    assert_eq!(border_size(&mut players, OVERWORLD), default);
    players.close();
    drop(world);
    std::fs::remove_dir_all(dir).unwrap();
}

/// What holds nothing is written and forgotten while the server runs, and opened again is as
/// it was left.
#[test]
fn an_idle_dimension_is_closed_and_read_back_in_the_same_run() {
    let (dir, world, mut players, _requests) = flat("dimension-idle", "");
    players.open_dimension(NETHER, netherrack()).unwrap();
    hold_in(&mut players, NETHER);
    assert!(put(&mut players, NETHER, Block::GOLD_BLOCK).is_some());
    within(&mut players, NETHER, |game| {
        game.run_console("worldborder set 500", true);
    });
    let narrowed = border_size(&mut players, NETHER);
    // Open twice is open once.
    players.open_dimension(NETHER, netherrack()).unwrap();
    assert_eq!(players.dimensions.len(), 1);
    // While its chunk is not on disk yet, it stays.
    players.dimensions[0]
        .saver()
        .hold_writes(Duration::from_secs(3));
    let held = std::time::Instant::now();
    for _ in 0..40 {
        players.tick();
        players.receive();
    }
    assert!(held.elapsed() < Duration::from_secs(3), "the tick waited");
    assert_eq!(players.dimensions.len(), 1);
    until_closed(&mut players);
    assert_eq!(players.game.in_dimension(NETHER, |_| ()), None);
    // Written by the time it is closed, the server running on.
    assert_eq!(stored_in(&world.dir, NETHER), Some(Block::GOLD_BLOCK));
    players.open_dimension(NETHER, netherrack()).unwrap();
    // Written at the close, and read again.
    assert_eq!(border_size(&mut players, NETHER), narrowed);
    hold_in(&mut players, NETHER);
    // Another block says what was there.
    assert_eq!(
        put(&mut players, NETHER, Block::GLASS),
        Some(Block::GOLD_BLOCK)
    );
    players.close();
    std::fs::remove_dir_all(dir).unwrap();
}

/// `save-off` keeps what it holds back, and `save-all` writes every dimension.
#[test]
fn saving_off_and_on_reaches_every_dimension() {
    let (dir, world, mut players, _requests) = flat("dimension-save-off", "");
    players.open_dimension(NETHER, netherrack()).unwrap();
    hold_in(&mut players, NETHER);
    players.run_console("save-off", true);
    assert!(put(&mut players, NETHER, Block::GOLD_BLOCK).is_some());
    // Well past the ticket: the chunk leaves, and stays unwritten.
    for _ in 0..100 {
        players.tick();
        players.receive();
    }
    assert_eq!(players.dimensions.len(), 1);
    // A writer which was not told would have written by now.
    sleep(Duration::from_millis(500));
    assert_eq!(stored_in(&world.dir, NETHER), None);
    players.run_console("save-all flush", true);
    players.tick();
    assert_eq!(stored_in(&world.dir, NETHER), Some(Block::GOLD_BLOCK));
    players.run_console("save-on", true);
    until_closed(&mut players);
    players.close();
    std::fs::remove_dir_all(dir).unwrap();
}

/// A dimension which nobody opens has no thread and no file.
#[test]
fn a_dimension_which_is_not_opened_costs_nothing() {
    let (dir, world, mut players, _requests) = flat("dimension-unopened", "");
    hold(&mut players, HELD);
    players.tick();
    assert!(players.dimensions.is_empty());
    players.close();
    for name in [NETHER, "minecraft:the_end"] {
        let folder = world.dir.dimension_dir(name).unwrap();
        assert!(!folder.exists(), "{name}");
    }
    std::fs::remove_dir_all(dir).unwrap();
}

/// With saving off nothing is closed, even with nothing changed: closing writes the border.
#[test]
fn saving_off_closes_no_dimension() {
    let (dir, _world, mut players, _requests) = flat("dimension-save-off-idle", "");
    players.run_console("save-off", true);
    players.open_dimension(NETHER, netherrack()).unwrap();
    // No ticket at all, so nothing is in it from the start.
    for _ in 0..5 {
        players.tick();
        players.receive();
    }
    assert_eq!(players.dimensions.len(), 1);
    players.run_console("save-on", true);
    until_closed(&mut players);
    players.close();
    std::fs::remove_dir_all(dir).unwrap();
}

/// `data/<namespace>/command_storage.dat` is written only once something was stored, and read
/// at the start, of every namespace.
#[test]
fn the_command_storage_of_a_world_is_read_and_saved() {
    let (dir, world, mut players, _) = flat("command-storage-file", "");
    let files = [
        "data/minecraft/command_storage.dat",
        "data/my/command_storage.dat",
    ];
    players
        .game
        .run_console("data get storage my:nothing", false);
    players.close();
    assert!(files.iter().all(|file| !dir.join(file).exists()));
    drop(world);
    let (world, mut players, _) = reopen(&dir, "");
    for line in [
        "data merge storage a {x:1}",
        "data merge storage my:b/c {y:2}",
        "data merge storage my:d {z:3}",
        "data remove storage my:d z",
    ] {
        let output = players.game.run_console(line, false);
        assert!(output.result.is_some(), "{line}: {:?}", output.lines);
    }
    players.close();
    assert!(files.iter().all(|file| dir.join(file).is_file()));
    drop(world);
    let (world, mut players, _) = reopen(&dir, "");
    for (line, result) in [
        ("data get storage a x", Some(1)),
        ("data get storage my:b/c y", Some(2)),
        // Emptied, it is gone.
        ("data get storage my:d z", None),
    ] {
        let output = players.game.run_console(line, false);
        assert_eq!(output.result, result, "{line}: {:?}", output.lines);
    }
    players.close();
    drop(world);
    std::fs::remove_dir_all(dir).unwrap();
}

/// A namespace whose file cannot be written costs itself alone: those before and after it in
/// order are written, that of a dot too.
#[test]
fn a_command_storage_which_cannot_be_written_does_not_hold_the_others() {
    let (dir, world, mut players, _) = flat("command-storage-blocked", "");
    // A file where the folder of the namespace `b` has to be.
    std::fs::create_dir_all(dir.join("data")).unwrap();
    std::fs::write(dir.join("data/b"), b"").unwrap();
    for line in [
        "data merge storage .:a {x:1}",
        "data merge storage b:a {x:2}",
        "data merge storage c:a {x:3}",
        "data merge storage a {x:4}",
    ] {
        let output = players.game.run_console(line, false);
        assert!(output.result.is_some(), "{line}: {:?}", output.lines);
    }
    players.close();
    assert!(dir.join("data/command_storage.dat").is_file());
    drop(world);
    let (world, mut players, _) = reopen(&dir, "");
    for (line, result) in [
        ("data get storage .:a x", Some(1)),
        ("data get storage b:a x", None),
        ("data get storage c:a x", Some(3)),
        ("data get storage a x", Some(4)),
    ] {
        let output = players.game.run_console(line, false);
        assert_eq!(output.result, result, "{line}: {:?}", output.lines);
    }
    players.close();
    drop(world);
    std::fs::remove_dir_all(dir).unwrap();
}

/// Puts a directory where the dimension writes `file`: the disk refuses what is written
/// there until it is taken away.
fn block(dir: &WorldDir, name: &str, file: &str) -> std::path::PathBuf {
    let path = dir.dimension_dir(name).unwrap().join(file);
    std::fs::create_dir_all(path.join("in_the_way")).unwrap();
    path
}

const ENTITY_FILE: &str = "entities/r.0.0.mca";
const BORDER_FILE: &str = "data/minecraft/world_border.dat";

/// An item in the nether whose file then refuses it.
fn refused_item(players: &mut Players, dir: &WorldDir) -> std::path::PathBuf {
    players.open_dimension(NETHER, netherrack()).unwrap();
    hold_in(players, NETHER);
    drop_stick(players, NETHER);
    let deadline = patient();
    while within(players, NETHER, |game| game.entities_held_back()) {
        players.receive();
        waited(deadline);
    }
    block(dir, NETHER, ENTITY_FILE)
}

/// Long enough for its tickets to end and for the writes to be tried.
fn let_it_be_tried(players: &mut Players) {
    for _ in 0..40 {
        players.tick();
        players.receive();
        sleep(Duration::from_millis(5));
    }
}

/// How many items there are in the nether, once their file is read.
fn items_back(players: &mut Players) -> usize {
    players.open_dimension(NETHER, netherrack()).unwrap();
    hold_in(players, NETHER);
    let deadline = patient();
    while within(players, NETHER, |game| game.items().is_empty()) {
        players.receive();
        waited(deadline);
    }
    within(players, NETHER, |game| game.items().len())
}

#[test]
fn a_dimension_whose_entities_are_refused_stays_open() {
    let (dir, world, mut players, _requests) = flat("dimension-refused-entities", "");
    let blocked = refused_item(&mut players, &world.dir);
    let_it_be_tried(&mut players);
    assert_eq!(players.dimensions.len(), 1);
    std::fs::remove_dir_all(blocked).unwrap();
    until_closed(&mut players);
    assert_eq!(items_back(&mut players), 1);
    players.close();
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_dimension_whose_border_is_refused_stays_open() {
    let (dir, world, mut players, _requests) = flat("dimension-refused-border", "");
    players.open_dimension(NETHER, netherrack()).unwrap();
    let blocked = block(&world.dir, NETHER, BORDER_FILE);
    within(&mut players, NETHER, |game| {
        game.run_console("worldborder set 500", true);
    });
    let narrowed = border_size(&mut players, NETHER);
    let_it_be_tried(&mut players);
    assert_eq!(players.dimensions.len(), 1);
    std::fs::remove_dir_all(blocked).unwrap();
    until_closed(&mut players);
    // Opened again at once.
    players.open_dimension(NETHER, netherrack()).unwrap();
    assert_eq!(border_size(&mut players, NETHER), narrowed);
    players.close();
    std::fs::remove_dir_all(dir).unwrap();
}

/// A stop while a dimension waits for its disk writes all of it.
#[test]
fn a_stop_writes_what_a_dimension_still_waits_for() {
    let (dir, world, mut players, _requests) = flat("dimension-refused-stop", "");
    let entities = refused_item(&mut players, &world.dir);
    let border = block(&world.dir, NETHER, BORDER_FILE);
    within(&mut players, NETHER, |game| {
        game.run_console("worldborder set 500", true);
    });
    let narrowed = border_size(&mut players, NETHER);
    let_it_be_tried(&mut players);
    assert_eq!(players.dimensions.len(), 1);
    std::fs::remove_dir_all(entities).unwrap();
    std::fs::remove_dir_all(border).unwrap();
    players.close();
    drop(world);
    let (_world, mut players, _requests) = reopen(&dir, "");
    assert_eq!(items_back(&mut players), 1);
    assert_eq!(border_size(&mut players, NETHER), narrowed);
    players.close();
    std::fs::remove_dir_all(dir).unwrap();
}

/// A server which can open the nether, made of netherrack.
fn offering(players: &mut Players) {
    players.flat_nether = Some(FlatSettings {
        layers: vec![Layer {
            height: 4,
            block: Block::NETHERRACK,
        }],
        biome: 0,
    });
    players.offer_nether(None);
}

/// Ticks, taking what is sent, until `done` says so; returns the chunks received.
#[track_caller]
fn run_until(
    players: &mut Players,
    queue: &mut Queue,
    mut done: impl FnMut(&mut Players, usize) -> bool,
) {
    let deadline = patient();
    let mut chunks = 0;
    loop {
        players.receive();
        players.tick();
        players.flush();
        while let Some(batch) = queue.try_next() {
            let sent = batch
                .iter()
                .filter(|to| matches!(to, ToClient::Game(Out::Chunk(_))));
            chunks += sent.count();
        }
        if done(players, chunks) {
            return;
        }
        waited(deadline);
    }
}

const GO: &str = "execute in minecraft:the_nether run tp p1 8 5 8";

/// The nether is opened for who goes there, who is sent its chunks; they are saved there, and
/// enter there again.
#[test]
fn a_dimension_is_opened_for_who_goes_there_and_who_was_saved_there() {
    let (dir, world, mut players, requests) = flat("dimension-on-demand", "");
    offering(&mut players);
    let (_sender, mut queue) = connect(&mut players, &requests, 1);
    settle(&mut players);
    players.flush();
    while queue.try_next().is_some() {}
    assert!(players.dimensions.is_empty());
    players.run_console(GO, true);
    let mut before = None;
    run_until(&mut players, &mut queue, |players, chunks| {
        let from = *before.get_or_insert(chunks);
        let loaded = players
            .game
            .in_dimension(NETHER, |nether| nether.has_chunk(ChunkPos { x: 0, z: 0 }));
        loaded == Some(true) && chunks > from
    });
    assert_eq!(players.dimensions.len(), 1);
    players.close();
    drop(world);

    let (world, mut players, requests) = reopen(&dir, "");
    offering(&mut players);
    let (_sender, mut queue) = connect(&mut players, &requests, 1);
    run_until(&mut players, &mut queue, |players, chunks| {
        players.entering.is_empty() && chunks > 0
    });
    let at = players.game.in_dimension(NETHER, |nether| {
        (
            nether.entity_id(1).is_some(),
            nether.has_chunk(ChunkPos { x: 0, z: 0 }),
        )
    });
    assert_eq!(at, Some((true, true)));
    // Back in the overworld, the nether is left and closed.
    // Selectors find the players of the dimension they run in.
    players.game.in_dimension(NETHER, |nether| {
        nether.run_console("execute in minecraft:overworld run tp p1 8 5 8", true);
    });
    assert_eq!(players.game.open_dimensions(), [NETHER], "until it is idle");
    run_until(&mut players, &mut queue, |players, _| {
        players.dimensions.is_empty()
    });
    players.close();
    drop(world);
    std::fs::remove_dir_all(dir).unwrap();
}

/// While the nether is not open, nobody goes there. Who was saved there is set down at the
/// spawn and is of the overworld from then on: opening it brings nobody back by itself.
#[test]
fn a_closed_dimension_takes_nobody_and_who_was_there_is_of_the_overworld() {
    let (dir, world, mut players, requests) = flat("dimension-closed", "");
    offering(&mut players);
    let (_sender, mut queue) = connect(&mut players, &requests, 1);
    settle(&mut players);
    players.run_console(GO, true);
    run_until(&mut players, &mut queue, |players, chunks| {
        players.dimensions.len() == 1 && chunks > 0
    });
    players.close();
    let saved = |world: &World| world.dir.load_player(1).unwrap().value.unwrap();
    let dimension = |world: &World| saved(world).get("Dimension").cloned();
    assert_eq!(dimension(&world), Some(Tag::String(NETHER.into())));
    drop(world);

    let mut left = None;
    for login in 0..2 {
        let (world, mut players, requests) = reopen(&dir, "");
        let (_sender, mut queue) = connect(&mut players, &requests, 1);
        run_until(&mut players, &mut queue, |players, chunks| {
            players.entering.is_empty() && chunks > 0
        });
        let id = players.game.entity_id(1).unwrap();
        assert!(players.game.open_dimensions().is_empty());
        if login == 0 {
            let told = format!("{:?}", players.run_console(GO, true).lines);
            assert!(told.contains("not open on this server yet"), "{told}");
            // They dig, die and come back.
            let dug = ChunkPos { x: 0, z: 0 };
            players
                .game
                .set_block(dug, (0, -61, 0), Block::AIR.default_state());
            players.run_console("kill p1", true);
            run_until(&mut players, &mut queue, |players, _| {
                let input = Input::ClientCommand(0);
                players.game.input(id, input).unwrap();
                let file = players.game.save_players().next().unwrap().2;
                file.health > 0.0
            });
        } else {
            // Where they left from, not set down again.
            let at = players.game.save_players().next().unwrap().2;
            assert_eq!(Some(at.position), left);
        }
        left = Some(players.game.save_players().next().unwrap().2.position);
        players.close();
        assert_eq!(dimension(&world), Some(Tag::String(OVERWORLD.into())));
        drop(world);
    }

    let (world, mut players, requests) = reopen(&dir, "");
    offering(&mut players);
    let (_sender, mut queue) = connect(&mut players, &requests, 1);
    run_until(&mut players, &mut queue, |players, chunks| {
        players.entering.is_empty() && chunks > 0
    });
    assert!(players.game.entity_id(1).is_some());
    let at = players.game.save_players().next().unwrap().2;
    assert_eq!(at.dimension.as_str(), OVERWORLD);
    assert_eq!(Some(at.position), left);
    players.close();
    drop(world);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn the_nether_is_open_only_when_its_land_lacks_nothing() {
    assert!(super::dimensions::nether_is_open(&[]));
    assert!(!super::dimensions::nether_is_open(&[
        "minecraft:fortress".to_owned()
    ]));
}

/// The server's own Nether: every structure of vanilla which may start in it does, or is said
/// to be missing, so that it cannot open with one switched off.
#[test]
fn nothing_of_the_servers_nether_is_switched_off_without_saying_so() {
    let dir = test_dir("nether-unaccounted");
    let settings = "level-type=minecraft:normal\nexperimental-noise-terrain=true\nlevel-seed=1";
    let properties = format!("view-distance=2\n{settings}");
    let config = Config::load(&mut Properties::parse(&properties).unwrap()).unwrap();
    let world = world::open(&config, &dir).unwrap().unwrap();
    let nether = world.nether.as_ref().expect("a nether");
    assert_eq!(nether.unaccounted(), Vec::<String>::new());
    assert!(nether.missing().is_empty(), "{:?}", nether.missing());
    drop(world);
    std::fs::remove_dir_all(dir).unwrap();
}

/// A Nether whose folder cannot be made is not opened: who asks stays, who was saved there
/// waits at the spawn with their place kept in the file, and it opens once the disk is mended.
#[test]
fn a_dimension_whose_files_cannot_be_opened_is_not_opened() {
    let (dir, world, mut players, requests) = flat("dimension-fault", "");
    offering(&mut players);
    let (_sender, mut queue) = connect(&mut players, &requests, 1);
    settle(&mut players);
    let folder = world.dir.dimension_dir(NETHER).unwrap();
    let broken = || {
        std::fs::remove_dir_all(&folder).ok();
        std::fs::create_dir_all(folder.parent().unwrap()).unwrap();
        std::fs::write(&folder, [0]).unwrap();
    };
    broken();
    let before = players.game.save_players().next().unwrap().2.position;
    let told = format!("{:?}", players.run_console(GO, true).lines);
    assert!(told.contains("cannot be opened"), "{told}");
    assert!(players.game.open_dimensions().is_empty());
    let at = players.game.save_players().next().unwrap().2;
    assert_eq!((at.dimension.as_str(), at.position), (OVERWORLD, before));
    // Mended: the next try opens it.
    std::fs::remove_file(&folder).unwrap();
    players.run_console(GO, true);
    run_until(&mut players, &mut queue, |players, chunks| {
        players.dimensions.len() == 1 && chunks > 0
    });
    players.close();
    let saved = |world: &World| world.dir.load_player(1).unwrap().value.unwrap();
    let kept = saved(&world);
    assert_eq!(kept.get("Dimension"), Some(&Tag::String(NETHER.into())));
    drop(world);

    broken();
    for _ in 0..2 {
        let (world, mut players, requests) = reopen(&dir, "");
        offering(&mut players);
        let (_sender, mut queue) = connect(&mut players, &requests, 1);
        run_until(&mut players, &mut queue, |players, chunks| {
            players.entering.is_empty() && chunks > 0
        });
        assert!(players.game.open_dimensions().is_empty());
        let now = players.game.save_players().next().unwrap().2;
        assert_eq!(now.dimension.as_str(), OVERWORLD);
        players.close();
        let file = saved(&world);
        assert_eq!(file.get("Dimension"), kept.get("Dimension"));
        assert_eq!(file.get("Pos"), kept.get("Pos"));
        drop(world);
    }

    std::fs::remove_file(&folder).unwrap();
    let (world, mut players, requests) = reopen(&dir, "");
    offering(&mut players);
    let (_sender, mut queue) = connect(&mut players, &requests, 1);
    run_until(&mut players, &mut queue, |players, chunks| {
        players.entering.is_empty() && players.dimensions.len() == 1 && chunks > 0
    });
    let now = players.game.in_dimension(NETHER, |game| {
        game.save_players().next().map(|p| p.2.position)
    });
    let Some(Tag::List(pos)) = kept.get("Pos") else {
        panic!("no position");
    };
    let now = now.flatten().expect("in the nether").map(Tag::Double);
    assert_eq!(now.to_vec(), *pos);
    players.close();
    drop(world);
    std::fs::remove_dir_all(dir).unwrap();
}

/// A command which takes a player across is answered with the border of where they arrive,
/// as its file says, and not with the default one.
#[test]
fn who_arrives_is_told_the_border_of_the_dimension() {
    let (dir, world, players, _requests) = flat("dimension-border", "");
    players.close();
    let numbers = [
        ("center_x", 0.0),
        ("center_z", 0.0),
        ("damage_per_block", 0.2),
        ("safe_zone", 5.0),
        ("size", 1234.0),
        ("lerp_target", 0.0),
    ];
    let mut border = blazerod_nbt::Compound::new();
    for (key, value) in numbers {
        border.insert(key, Tag::Double(value));
    }
    border.insert("warning_blocks", Tag::Int(5));
    border.insert("warning_time", Tag::Int(300));
    border.insert("lerp_time", Tag::Long(0));
    let id = crate::storage::WORLD_BORDER;
    world
        .dir
        .save_saved_data(Some(NETHER), id, Tag::Compound(border))
        .unwrap();
    drop(world);

    let (world, mut players, requests) = reopen(&dir, "");
    offering(&mut players);
    let (_sender, mut queue) = connect(&mut players, &requests, 1);
    // The join, with the overworld's border, is over.
    run_until(&mut players, &mut queue, |players, chunks| {
        players.entering.is_empty() && chunks > 0
    });
    while queue.try_next().is_some() {}
    players.run_console(GO, true);
    players.flush();
    let mut told = Vec::new();
    while let Some(batch) = queue.try_next() {
        for message in batch {
            let ToClient::Game(Out::Packet(body)) = message else {
                continue;
            };
            if let Ok(Clientbound::InitializeBorder(border)) = Clientbound::decode(&body) {
                told.push(border.new_size);
            }
        }
    }
    players.tick();
    players.flush();
    while let Some(batch) = queue.try_next() {
        for message in batch {
            let ToClient::Game(Out::Packet(body)) = message else {
                continue;
            };
            if let Ok(Clientbound::InitializeBorder(border)) = Clientbound::decode(&body) {
                told.push(border.new_size);
            }
        }
    }
    assert_eq!(told, [1234.0]);
    players.close();
    drop(world);
    std::fs::remove_dir_all(dir).unwrap();
}

/// The server's own Nether, as it is offered outside the tests, by its generator of noise: a
/// command opens it and its chunks come.
#[test]
fn a_nether_offered_with_its_generator_is_opened() {
    let dir = test_dir("nether-offered");
    let settings = "level-type=minecraft:normal\nexperimental-noise-terrain=true\nlevel-seed=1";
    let properties = format!("view-distance=2\n{settings}");
    let config = Config::load(&mut Properties::parse(&properties).unwrap()).unwrap();
    let noise = {
        let world = world::open(&config, &dir).unwrap().unwrap();
        world.nether.clone().expect("a nether")
    };
    let (other, _world, mut players, requests) = flat("nether-offered-flat", "");
    players.offer_nether(Some(noise));
    let (_sender, mut queue) = connect(&mut players, &requests, 1);
    settle(&mut players);
    players.run_console(GO, true);
    assert_eq!(players.game.open_dimensions(), [NETHER]);
    // That its land arrives is for the end to end tests: a chunk of it takes long to make.
    run_until(&mut players, &mut queue, |players, _| {
        players.dimensions.len() == 1
    });
    players.close();
    std::fs::remove_dir_all(dir).unwrap();
    std::fs::remove_dir_all(other).unwrap();
}

/// A search asked of the nether is made in its terrain: the fortress which the overworld
/// has none of.
#[test]
fn a_search_of_the_nether_finds_a_fortress() {
    let settings = "level-type=minecraft:normal\nexperimental-noise-terrain=true\nlevel-seed=1";
    let (path, world, players, _requests) = flat("locate-nether", settings);
    let locator = super::locator(&world, &players.source, &Default::default()).unwrap();
    let search = |request, dimension| {
        locator.ask(blazerod_game::game::LocateJob {
            request,
            dimension,
            origin: [0, 70, 0],
            asked: "minecraft:fortress".to_owned(),
            wanted: blazerod_game::game::Wanted::Structures(vec!["minecraft:fortress"]),
        });
        let deadline = std::time::Instant::now() + Duration::from_secs(120);
        loop {
            if let Some((_, answer)) = locator.found().next() {
                return answer.unwrap();
            }
            assert!(std::time::Instant::now() < deadline, "no answer");
            std::thread::sleep(Duration::from_millis(1));
        }
    };
    let there = search(1, "minecraft:the_nether");
    let blazerod_game::game::Answer::Place(Some((_, name))) = there else {
        panic!("{there:?}");
    };
    assert_eq!(name, "minecraft:fortress");
    let here = search(2, "minecraft:overworld");
    assert_eq!(here, blazerod_game::game::Answer::Place(None));
    players.close();
    std::fs::remove_dir_all(path).unwrap();
}

/// What a player is told of the creatures of a bastion: their ids and kinds, and the
/// chunks sent to them and the time it took.
type Seen = (
    std::collections::HashMap<u128, EntityType>,
    std::collections::BTreeSet<(i32, i32)>,
    Duration,
);

/// The piglins and brutes of the Nether's entity files around the `units` bastion of seed
/// 2: id, kind and place.
fn piglins_saved(dir: &WorldDir) -> Vec<(u128, String, Vec<Tag>)> {
    let folder = dir.dimension_dir(NETHER).unwrap();
    let mut files = RegionStorage::read_only(folder.join("entities"));
    let mut found = Vec::new();
    for (x, z) in (-32..=-16).flat_map(|x| (13..=29).map(move |z| (x, z))) {
        let Some(read) = files.read(ChunkPos { x, z }).unwrap() else {
            continue;
        };
        let file = read_named(&read, u64::MAX).unwrap().0;
        let Some(Tag::List(held)) = file.get("Entities") else {
            continue;
        };
        for tag in held {
            let Tag::Compound(entity) = tag else {
                panic!("{tag:?}");
            };
            let Some(Tag::String(id)) = entity.get("id") else {
                panic!("{entity:?}");
            };
            let id = id.to_string_lossy();
            if !id.contains("piglin") {
                continue;
            }
            let Some(Tag::IntArray(words)) = entity.get("UUID") else {
                panic!("{entity:?}");
            };
            let uuid = words.iter().fold(0, |all, &word| {
                (all << 32) | u128::from(word.cast_unsigned())
            });
            let Some(Tag::List(at)) = entity.get("Pos") else {
                panic!("{entity:?}");
            };
            found.push((uuid, id, at.clone()));
        }
    }
    found
}

/// A player who goes by command to the Nether of a world of noise, which nothing keeps
/// closed, sees the 31 piglins and brutes of a bastion, each once; after a restart the
/// files hold as many, each once, and the chests of vanilla's.
#[test]
fn a_player_sees_the_creatures_of_a_bastion_once_and_after_a_restart() {
    use crate::chunks::vanilla_lines::block_line;

    // The `units` bastion of seed 2, of vanilla's world: 22 piglins and 9 brutes.
    const GO: &str = "execute in minecraft:the_nether run tp p1 -384 100 344";
    // Several times what a visit needs.
    const DEADLINE: u64 = 90;
    // A creature is told to who has it within the view distance, and they walk: further
    // after the restart, where only the Nether is loaded.
    let settings = |view: u8| {
        format!(
            "level-type=minecraft:normal\nexperimental-noise-terrain=true\nlevel-seed=2\n\
             gamemode=creative\nview-distance={view}"
        )
    };
    let (dir, world, mut players, requests) = flat("bastion-creatures", &settings(3));
    assert!(world.nether.as_ref().unwrap().missing().is_empty());
    // The Nether makes piglins of its own, which are none of the bastion's. The rule is
    // saved with the world.
    players.run_console("gamerule minecraft:spawn_mobs false", false);
    let (_sender, mut queue) = connect(&mut players, &requests, 1);
    settle(&mut players);
    players.run_console(GO, true);

    // As a client does: the chunks come in batches which it acknowledges, a teleport is
    // accepted, and its position is told every 20 turns even when it does not change. A
    // creature whose chunk was still to be sent when it came is told at the next of those
    // (`ChunkMap.move`). The piglins and brutes which `players` tells of, by their id,
    // until there are as many as the bastion has.
    // On giving up: how many and which chunks were sent, and the piglins of the files
    // which were not seen, with where they stand.
    let see = |players: &mut Players, queue: &mut Queue| {
        let mut seen = std::collections::HashMap::new();
        let mut sent = std::collections::BTreeSet::new();
        let (mut at, mut turns) = (None, 0_u32);
        // The land of two dimensions is made on the way, slowly in a debug build.
        let started = std::time::Instant::now();
        while seen.len() < 31 && started.elapsed() < Duration::from_secs(DEADLINE) {
            players.receive();
            turns += 1;
            if let Some(id) = players.game.entity_id(1) {
                let mut inputs = vec![Input::ChunkBatch(64.0)];
                if let Some(position) = at.filter(|_| turns % 20 == 0) {
                    inputs.push(Input::Move {
                        position: Some(position),
                        rotation: None,
                        on_ground: false,
                    });
                }
                // The end of the client's tick, which a second movement waits for.
                inputs.push(Input::TickEnd);
                for input in inputs {
                    players.game.input(id, input).unwrap();
                }
            }
            players.tick();
            players.flush();
            for message in std::iter::from_fn(|| queue.try_next()).flatten() {
                if let ToClient::Game(Out::Chunk(chunk)) = &message {
                    let pos = chunk.chunk.pos();
                    sent.insert((pos.x, pos.z));
                }
                let ToClient::Game(Out::Packet(body)) = message else {
                    continue;
                };
                match Clientbound::decode(&body) {
                    Ok(Clientbound::PlayerPosition(told)) => {
                        let position = [told.position.x, told.position.y, told.position.z];
                        at = Some(position);
                        let accept = Input::AcceptTeleport {
                            id: told.teleport_id.0,
                            position,
                            rotation: [0.0; 2],
                        };
                        let id = players.game.entity_id(1).unwrap();
                        players.game.input(id, accept).unwrap();
                        players.game.input(id, Input::Loaded).unwrap();
                    }
                    Ok(Clientbound::AddEntity(added))
                        if [EntityType::PIGLIN, EntityType::PIGLIN_BRUTE]
                            .contains(&added.kind.0) =>
                    {
                        seen.insert(added.uuid.0, added.kind.0);
                    }
                    _ => {}
                }
            }
        }
        (seen, sent, started.elapsed())
    };
    let check = |visit: &str, dir: &WorldDir, (seen, sent, took): Seen| {
        let brutes = seen
            .values()
            .filter(|&&kind| kind == EntityType::PIGLIN_BRUTE);
        let found = (seen.len(), brutes.count());
        if found != (31, 9) {
            let unseen = piglins_saved(dir).into_iter();
            let unseen: Vec<_> = unseen
                .filter(|piglin| !seen.contains_key(&piglin.0))
                .collect();
            panic!(
                "{visit}: {found:?} seen of (31, 9) in {took:?}, chunks {sent:?}, \
                 not seen {unseen:?}"
            );
        }
    };
    let first = see(&mut players, &mut queue);
    players.close();
    check("entering", &world.dir, first);
    drop(world);

    // The player was saved there, and enters there.
    let (world, mut players, requests) = reopen(&dir, &settings(4));
    let (_sender, mut queue) = connect(&mut players, &requests, 1);
    let second = see(&mut players, &mut queue);
    players.close();
    check("after the restart", &world.dir, second);

    // The files: every creature once, wherever it has walked to, and vanilla's chests.
    let units = crate::chunks::vanilla_lines::bastions().remove(0);
    assert_eq!(units.kind, "units");
    let folder = world.dir.dimension_dir(NETHER).unwrap();
    let mut blocks = RegionStorage::read_only(folder.join("region"));
    let root = |files: &mut RegionStorage, pos| {
        let read = files.read(pos).unwrap()?;
        Some(read_named(&read, u64::MAX).unwrap().0)
    };
    let mut found = Vec::new();
    for &pos in &units.chunks {
        let shape = Dimension {
            min_y: 0,
            height: 256,
            sky_light: false,
            biomes: &WORLDGEN_BIOME.registry,
        };
        let saved = saved_chunk::read(&root(&mut blocks, pos).unwrap(), pos, &shape).unwrap();
        found.extend(saved.block_entities().map(block_line));
    }
    let saved = piglins_saved(&world.dir);
    let uuids: std::collections::HashSet<u128> = saved.iter().map(|piglin| piglin.0).collect();
    let brutes = saved.iter().filter(|piglin| piglin.1.ends_with("brute"));
    assert_eq!((saved.len(), brutes.count(), uuids.len()), (31, 9, 31));
    units.chests_and_spawners().holds(found);
    drop(world);
    std::fs::remove_dir_all(dir).unwrap();
}

/// What `/forceload` holds is written when the server closes and held again at its next
/// start, the file being where vanilla has it.
#[test]
fn forced_chunks_are_saved_and_forced_again() {
    let (path, world, mut players, _requests) = flat("forceload", "");
    players.run_console("forceload add 100 -100", true);
    players.close();
    let data = world
        .dir
        .load_saved_data(Some("minecraft:overworld"), "minecraft:chunk_tickets");
    assert!(data.unwrap().is_some());
    drop(world);
    let (_world, mut players, _requests) = reopen(&path, "");
    let output = players.run_console("forceload query 100 -100", true);
    assert_eq!(output.result, Some(1), "{:?}", output.lines);
    players.close();
    std::fs::remove_dir_all(path).unwrap();
}

/// The nether is opened at start for the chunks forced there, with nobody going to it.
#[test]
fn a_nether_with_forced_chunks_is_opened_at_start() {
    let (path, world, mut players, _requests) = flat("forceload-nether", "");
    offering(&mut players);
    assert!(players.game.open_dimensions().is_empty());
    let output = players.run_console("execute in the_nether run forceload add 100 100", true);
    assert_eq!(output.result, Some(1), "{:?}", output.lines);
    players.tick();
    players.close();
    drop(world);
    let (_world, mut players, _requests) = reopen(&path, "");
    assert!(players.game.open_dimensions().is_empty());
    offering(&mut players);
    assert_eq!(players.game.open_dimensions(), [NETHER]);
    players.tick();
    let output = players.run_console("execute in the_nether run forceload query 100 100", true);
    assert_eq!(output.result, Some(1), "{:?}", output.lines);
    players.close();
    std::fs::remove_dir_all(path).unwrap();
}
