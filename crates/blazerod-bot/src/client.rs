//! A bot: offline login, configuration, and what an official client answers in game.

use std::fmt::Debug;
use std::io::{ErrorKind, Read, Write};
use std::net::{Shutdown, TcpStream};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::thread;
use std::time::{Duration, Instant};

use blazerod_data::packets;
use blazerod_nbt::Tag;
use blazerod_protocol::common::serverbound as common_in;
use blazerod_protocol::cookie::CookieResponse;
use blazerod_protocol::handshake::{self, ClientIntent, Intention};
use blazerod_protocol::ping::PingRequest;
use blazerod_protocol::play::serverbound::{AcceptTeleportation, ChunkBatchReceived, PlayerLoaded};
use blazerod_protocol::play::{self, Vec3};
use blazerod_protocol::{
    Decode, Encode, Error, FrameDecoder, FrameEncoder, List, McString, PROTOCOL_VERSION, Reader,
    Uuid, VarInt, configuration, login, status,
};

use crate::{Local, Result, canonical};

pub(crate) const TICK: Duration = Duration::from_millis(50);
const PATIENCE: Duration = Duration::from_secs(30);
/// Beyond that, a list of numbers (bytes of a chunk, light) is summarized by a fingerprint.
const NUMBERS: usize = 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    Login,
    Configuration,
    Play,
}

/// What a bot counts, with or without a trace.
#[derive(Debug, Default)]
pub struct Stats {
    pub chunks: usize,
    pub keep_alives: usize,
    /// Positions imposed by the server after the first one.
    pub corrections: usize,
    /// The longest silence between two `set_time`: a stalled tick.
    pub silence: Duration,
    /// Round trips of the `ping_request`.
    pub pings: Vec<Duration>,
}

/// One read from the wire, and its arrival time.
type Arrival = (Instant, std::io::Result<Vec<u8>>);

/// The time given to a chunk batch in progress to finish before leaving.
const BATCH_END: Duration = Duration::from_secs(5);

pub struct Bot {
    stream: TcpStream,
    /// What the reader thread reads.
    incoming: Receiver<Arrival>,
    /// When the reader thread received the last bytes: a time in the trace does not depend on how
    /// late the bot processes them.
    arrived: Instant,
    decoder: FrameDecoder,
    compression: Option<usize>,
    /// Announced by `set_compression`.
    threshold: Option<usize>,
    state: State,
    start: Instant,
    /// Entry into the game, the origin of the trace times.
    entered: Instant,
    last_time: Option<Instant>,
    /// One line per packet received, only if requested: it costs decoding everything.
    pub trace: Option<Vec<String>>,
    pub stats: Stats,
    pub entity_id: i32,
    /// `None` until the server has placed the player.
    pub position: Option<Vec3>,
    pub rotation: (f32, f32),
    pub loaded: bool,
    /// Between `chunk_batch_start` and `chunk_batch_finished`.
    in_batch: bool,
    /// The open window and its last state.
    pub(crate) window: i32,
    pub(crate) state_id: i32,
    /// The entities added, with their kind.
    pub(crate) entities: Vec<(i32, String)>,
}

/// What the status says, after checking the JSON.
pub fn status(address: Local) -> Result<serde_json::Value> {
    let mut bot = Bot::connect(address, ClientIntent::Status)?;
    bot.send(&status::Serverbound::StatusRequest(
        status::StatusRequest {},
    ))?;
    let body = bot.wait()?;
    let Ok(status::Clientbound::StatusResponse(response)) = status::Clientbound::decode(&body)
    else {
        return Err("unreadable status response".into());
    };
    let json: serde_json::Value = serde_json::from_str(&response.json.0)
        .map_err(|error| format!("status: invalid JSON ({error})"))?;
    let protocol = json.pointer("/version/protocol").and_then(|v| v.as_i64());
    if protocol != Some(PROTOCOL_VERSION.into()) {
        return Err(format!("status: protocol {protocol:?}"));
    }
    bot.send(&status::Serverbound::PingRequest(PingRequest { time: 1 }))?;
    bot.wait()?;
    Ok(json)
}

/// The translation key or the text of a JSON component, as during login.
fn json_reason(json: &str) -> String {
    let value: serde_json::Value = serde_json::from_str(json).unwrap_or_default();
    [&value["translate"], &value["text"], &value]
        .into_iter()
        .find_map(|v| v.as_str().filter(|s| !s.is_empty()))
        .unwrap_or(json)
        .to_owned()
}

/// The same thing in NBT, as after login.
fn nbt_reason(nbt: &[u8]) -> String {
    let text = |tag: Option<&Tag>| match tag {
        Some(Tag::String(text)) if !text.is_empty() => Some(text.to_string_lossy()),
        _ => None,
    };
    let tag = blazerod_nbt::read_network(nbt, u64::MAX)
        .ok()
        .and_then(|r| r.0);
    match &tag {
        Some(Tag::Compound(c)) => text(c.get("translate")).or_else(|| text(c.get("text"))),
        tag => text(tag.as_ref()),
    }
    .unwrap_or_else(|| format!("{tag:?}"))
}

impl Bot {
    fn connect(address: Local, intent: ClientIntent) -> Result<Self> {
        let stream = TcpStream::connect_timeout(&address.address(), PATIENCE).map_err(text)?;
        stream.set_nodelay(true).map_err(text)?;
        stream.set_write_timeout(Some(PATIENCE)).map_err(text)?;
        let incoming = reader(stream.try_clone().map_err(text)?)?;
        let mut bot = Self {
            stream,
            incoming,
            arrived: Instant::now(),
            decoder: FrameDecoder::default(),
            compression: None,
            threshold: None,
            state: State::Login,
            start: Instant::now(),
            entered: Instant::now(),
            last_time: None,
            trace: None,
            stats: Stats::default(),
            entity_id: 0,
            position: None,
            rotation: (0.0, 0.0),
            loaded: false,
            in_batch: false,
            window: 0,
            state_id: 0,
            entities: Vec::new(),
        };
        bot.send(&handshake::Serverbound::Intention(Intention {
            protocol_version: VarInt(PROTOCOL_VERSION),
            host_name: McString(address.address().ip().to_string().into()),
            port: address.address().port(),
            intent,
        }))?;
        Ok(bot)
    }

    /// Connects and goes through to the end of configuration.
    pub fn join(address: Local, name: &str, record: bool) -> Result<Self> {
        let mut bot = Self::connect(address, ClientIntent::Login)?;
        bot.trace = record.then(Vec::new);
        bot.send(&login::Serverbound::Hello(login::serverbound::Hello {
            name: McString(name.into()),
            profile_id: Uuid(0),
        }))?;
        while bot.state != State::Play {
            let body = bot.wait()?;
            bot.receive(&body)?;
        }
        Ok(bot)
    }

    pub fn send(&mut self, packet: &impl Encode) -> Result {
        let mut body = Vec::new();
        packet.encode(&mut body).map_err(text)?;
        let mut frame = Vec::new();
        FrameEncoder::default()
            .encode(&body, self.compression, &mut frame)
            .map_err(text)?;
        self.stream.write_all(&frame).map_err(text)
    }

    pub fn play(&mut self, packet: play::Serverbound) -> Result {
        self.send(&packet)
    }

    pub fn ping(&mut self) -> Result {
        let time = self.start.elapsed().as_micros() as i64;
        self.play(play::Serverbound::PingRequest(PingRequest { time }))
    }

    /// The next packet, or `None` if it does not arrive within the timeout.
    fn read(&mut self, patience: Duration) -> Result<Option<Vec<u8>>> {
        loop {
            if let Some(body) = self.decoder.next_packet(self.compression).map_err(text)? {
                return Ok(Some(body.into_owned()));
            }
            match self.incoming.recv_timeout(patience) {
                Ok((arrived, data)) => {
                    self.arrived = arrived;
                    self.decoder.push(&data.map_err(text)?);
                }
                Err(RecvTimeoutError::Timeout) => return Ok(None),
                Err(RecvTimeoutError::Disconnected) => {
                    return Err("connection closed by the server".into());
                }
            }
        }
    }

    fn wait(&mut self) -> Result<Vec<u8>> {
        self.read(PATIENCE)?
            .ok_or_else(|| "the server no longer responds".into())
    }

    /// Processes packets as they arrive until `until`, and at least those already there.
    pub fn pump(&mut self, until: Instant) -> Result {
        while let Some(body) = self.read(until.saturating_duration_since(Instant::now()))? {
            self.receive(&body)?;
            // A server that is never silent does not block the tick.
            if Instant::now() >= until + TICK {
                break;
            }
        }
        Ok(())
    }

    /// The longest silence of the tick, including the current one: the whole session if the time
    /// never arrived.
    pub fn silence(&self) -> Duration {
        let current = self.last_time.map_or(self.played(), |last| last.elapsed());
        self.stats.silence.max(current)
    }

    /// Since entering the game.
    pub fn played(&self) -> Duration {
        self.entered.elapsed()
    }

    /// Closes cleanly: shuts down writing, then reads until the server closes.
    pub fn leave(&mut self) -> Result {
        self.leave_within(BATCH_END)
    }

    /// [`Self::leave`], giving the batch in progress `patience`.
    fn leave_within(&mut self, patience: Duration) -> Result {
        self.finish_batch(patience)?;
        let end = self.entered.elapsed().as_millis();
        self.record(|| format!("play end - @{end}"));
        self.stream.shutdown(Shutdown::Write).map_err(text)?;
        loop {
            match self.incoming.recv_timeout(PATIENCE) {
                Ok((_, Ok(_))) => {}
                Ok((_, Err(e))) if e.kind() == ErrorKind::ConnectionReset => return Ok(()),
                Ok((_, Err(e))) => return Err(text(e)),
                Err(RecvTimeoutError::Disconnected) => return Ok(()),
                Err(RecvTimeoutError::Timeout) => return Err("the server does not close".into()),
            }
        }
    }

    /// A trace does not stop in the middle of a batch because the bot leaves. A batch that does not
    /// finish in time stays open in the trace, and [`crate::rules`] reports it.
    fn finish_batch(&mut self, patience: Duration) -> Result {
        let deadline = Instant::now() + patience;
        while self.trace.is_some() && self.in_batch && Instant::now() < deadline {
            if let Some(body) = self.read(deadline.saturating_duration_since(Instant::now()))? {
                self.receive(&body)?;
            }
        }
        Ok(())
    }

    fn record(&mut self, line: impl FnOnce() -> String) {
        if let Some(trace) = &mut self.trace {
            trace.push(line());
        }
    }

    fn receive(&mut self, body: &[u8]) -> Result {
        match self.state {
            State::Login => self.receive_login(body),
            State::Configuration => self.receive_configuration(body),
            State::Play => self.receive_play(body),
        }
    }

    fn receive_login(&mut self, body: &[u8]) -> Result {
        use login::{Clientbound as In, Serverbound as Out};
        let names = packets::login::clientbound::NAMES;
        let packet = In::decode(body);
        self.record(|| describe("login", names, body, &packet));
        match packet.map_err(|e| format!("login: {e}"))? {
            In::LoginDisconnect(p) => {
                return Err(format!("rejected: {}", json_reason(&p.reason.0)));
            }
            In::Key(_) | In::ApplyOptions(_) => {
                return Err("the server is in online mode".into());
            }
            In::SetupCompression(p) => self.threshold = usize::try_from(p.threshold.0).ok(),
            In::CookieRequest(p) => {
                self.send(&Out::CookieResponse(CookieResponse {
                    key: p.key,
                    payload: None,
                }))?;
            }
            In::CustomQuery(p) => {
                return Err(format!("unknown login request: {:?}", p.channel));
            }
            In::LoginFinished(_) => {
                self.send(&Out::LoginAcknowledged(
                    login::serverbound::LoginAcknowledged {},
                ))?;
                // Compression only starts after the acknowledgment, as in vanilla.
                self.compression = self.threshold;
                self.state = State::Configuration;
                self.introduce()?;
            }
        }
        Ok(())
    }

    /// The brand and the settings, which the official client sends on entry.
    fn introduce(&mut self) -> Result {
        use configuration::Serverbound as Out;
        self.send(&Out::CustomPayload(common_in::CustomPayload::Brand(
            McString("vanilla".into()),
        )))?;
        self.send(&Out::ClientInformation(common_in::ClientInformation {
            language: McString("en_us".into()),
            view_distance: 12,
            chat_visibility: common_in::ChatVisibility::Full,
            chat_colors: true,
            model_customisation: 0x7f,
            main_hand: common_in::MainHand::Right,
            text_filtering: false,
            allows_listing: true,
            particle_status: common_in::ParticleStatus::All,
        }))
    }

    fn receive_configuration(&mut self, body: &[u8]) -> Result {
        use configuration::{Clientbound as In, Serverbound as Out, serverbound};
        let names = packets::configuration::clientbound::NAMES;
        let mut packet = In::decode(body);
        // Tags are a table: their order on the wire means nothing.
        if let Ok(In::UpdateTags(p)) = &mut packet {
            sort_tags(&mut p.registries.0);
        }
        self.record(|| describe("configuration", names, body, &packet));
        // A packet that our crate does not read is noted in the trace and then ignored.
        let Ok(packet) = packet else { return Ok(()) };
        match packet {
            In::Disconnect(p) => return Err(format!("kicked: {}", nbt_reason(p.reason.0))),
            In::KeepAlive(p) => self.send(&Out::KeepAlive(p))?,
            In::Ping(p) => self.send(&Out::Pong(common_in::Pong { id: p.id }))?,
            In::CookieRequest(p) => self.send(&Out::CookieResponse(CookieResponse {
                key: p.key,
                payload: None,
            }))?,
            In::ResourcePackPush(p) => {
                self.send(&Out::ResourcePack(common_in::ResourcePack {
                    id: p.id,
                    action: common_in::ResourcePackAction::Declined,
                }))?;
            }
            In::CodeOfConduct(_) => self.send(&Out::AcceptCodeOfConduct(
                serverbound::AcceptCodeOfConduct {},
            ))?,
            In::SelectKnownPacks(p) => {
                // The client knows the `minecraft:core` pack of its version.
                let known = p.known_packs.0.into_iter();
                let known = known
                    .filter(|p| p.namespace.0 == "minecraft" && p.id.0 == "core")
                    .collect();
                self.send(&Out::SelectKnownPacks(serverbound::SelectKnownPacks {
                    known_packs: List(known),
                }))?;
            }
            In::FinishConfiguration(_) => {
                self.send(&Out::FinishConfiguration(
                    serverbound::FinishConfiguration {},
                ))?;
                self.state = State::Play;
                self.entered = self.arrived;
            }
            _ => {}
        }
        Ok(())
    }

    fn receive_play(&mut self, body: &[u8]) -> Result {
        use packets::play::clientbound as id;
        use play::{Clientbound as In, Serverbound as Out};
        let packet_id = id_of(body);
        match packet_id {
            Some(id::CHUNK_BATCH_START) => self.in_batch = true,
            Some(id::CHUNK_BATCH_FINISHED) => self.in_batch = false,
            _ => {}
        }
        if packet_id == Some(id::LEVEL_CHUNK_WITH_LIGHT) {
            self.stats.chunks += 1;
        }
        // Without a trace, only packets that require a response are decoded.
        let answered = [
            id::LOGIN,
            id::PLAYER_POSITION,
            id::CHUNK_BATCH_FINISHED,
            id::KEEP_ALIVE,
            id::PING,
            id::PONG_RESPONSE,
            id::DISCONNECT,
            id::COOKIE_REQUEST,
            id::RESOURCE_PACK_PUSH,
            id::SET_TIME,
        ];
        if self.trace.is_none() && !packet_id.is_some_and(|i| answered.contains(&i)) {
            return Ok(());
        }
        let packet = In::decode(body);
        if self.trace.is_some() {
            if let Ok(In::Commands(tree)) = &packet {
                for line in canonical::commands(tree) {
                    self.record(|| line);
                }
            } else {
                let mut line = play_line(body);
                if matches!(packet_id, Some(id::SET_TIME | id::KEEP_ALIVE)) {
                    let at = self.arrived.saturating_duration_since(self.entered);
                    line += &format!(" @{}", at.as_millis());
                }
                self.record(|| line);
            }
        }
        let packet = match packet {
            Ok(packet) => packet,
            Err(e) if packet_id.is_some_and(|i| answered.contains(&i)) => {
                return Err(format!("required packet unreadable: {e}"));
            }
            Err(_) => return Ok(()),
        };
        match packet {
            In::OpenScreen(p) => self.window = p.container_id.0,
            In::ContainerSetContent(p) if p.container_id.0 == self.window => {
                self.state_id = p.state_id.0;
            }
            In::ContainerSetSlot(p) if p.container_id.0 == self.window => {
                self.state_id = p.state_id.0;
            }
            In::AddEntity(p) => {
                self.entities.push((p.entity_id.0, format!("{:?}", p.kind)));
            }
            In::Disconnect(p) => return Err(format!("kicked: {}", nbt_reason(p.reason.0))),
            In::Login(p) => self.entity_id = p.entity_id,
            In::KeepAlive(p) => {
                self.stats.keep_alives += 1;
                self.play(Out::KeepAlive(p))?;
            }
            In::Ping(p) => self.play(Out::Pong(common_in::Pong { id: p.id }))?,
            In::PongResponse(p) => {
                let sent = Duration::from_micros(p.time as u64);
                let received = self.arrived.saturating_duration_since(self.start);
                self.stats.pings.push(received.saturating_sub(sent));
            }
            In::CookieRequest(p) => self.play(Out::CookieResponse(CookieResponse {
                key: p.key,
                payload: None,
            }))?,
            In::ResourcePackPush(p) => {
                self.play(Out::ResourcePack(common_in::ResourcePack {
                    id: p.id,
                    action: common_in::ResourcePackAction::Declined,
                }))?;
            }
            In::SetTime(_) => {
                if let Some(last) = self.last_time.replace(self.arrived) {
                    let silence = self.arrived.saturating_duration_since(last);
                    self.stats.silence = self.stats.silence.max(silence);
                }
            }
            In::PlayerPosition(p) => {
                self.stats.corrections += usize::from(self.position.is_some());
                // Bits of `Relative`: x, y, z, yaw, pitch.
                let from = self.position.unwrap_or(Vec3 {
                    x: 0.0,
                    y: 0.0,
                    z: 0.0,
                });
                let (y_rot, x_rot) = self.rotation;
                let add = |bit: u16, base: f64| {
                    if p.relatives.0 & bit == 0 { 0.0 } else { base }
                };
                let turn = |bit: u16, base: f32| {
                    if p.relatives.0 & bit == 0 { 0.0 } else { base }
                };
                let position = Vec3 {
                    x: p.position.x + add(1, from.x),
                    y: p.position.y + add(2, from.y),
                    z: p.position.z + add(4, from.z),
                };
                self.position = Some(position);
                self.rotation = (p.y_rot + turn(8, y_rot), p.x_rot + turn(16, x_rot));
                self.play(Out::AcceptTeleportation(AcceptTeleportation {
                    teleport_id: p.teleport_id,
                    position,
                    y_rot: self.rotation.0,
                    x_rot: self.rotation.1,
                }))?;
            }
            In::ChunkBatchFinished(_) => {
                self.play(Out::ChunkBatchReceived(ChunkBatchReceived {
                    desired_chunks_per_tick: 25.0,
                }))?;
                if !self.loaded && self.position.is_some() {
                    self.loaded = true;
                    self.play(Out::PlayerLoaded(PlayerLoaded {}))?;
                }
            }
            _ => {}
        }
        Ok(())
    }
}

impl Drop for Bot {
    fn drop(&mut self) {
        // Frees the reader thread.
        let _ = self.stream.shutdown(Shutdown::Both);
    }
}

/// Reads on a separate thread: on Windows a socket whose read timed out is no longer safe, so the
/// timeout is taken on the channel. A bot that cannot keep up stops the reading.
fn reader(mut stream: TcpStream) -> Result<Receiver<Arrival>> {
    let (sender, incoming) = mpsc::sync_channel(64);
    let read = move || {
        let mut buffer = [0; 16 * 1024];
        loop {
            let data = match stream.read(&mut buffer) {
                Ok(0) => break,
                Ok(length) => Ok(buffer[..length].to_vec()),
                Err(error) => Err(error),
            };
            let failed = data.is_err();
            if sender.send((Instant::now(), data)).is_err() || failed {
                break;
            }
        }
    };
    let thread = thread::Builder::new().stack_size(64 * 1024);
    thread.spawn(read).map_err(text)?;
    Ok(incoming)
}

fn text(error: impl std::fmt::Display) -> String {
    error.to_string()
}

/// The number at the head of a body, `None` if it is truncated.
fn id_of(body: &[u8]) -> Option<i32> {
    VarInt::decode(&mut Reader::new(body)).ok().map(|id| id.0)
}

fn sort_tags(registries: &mut [blazerod_protocol::common::clientbound::RegistryTags]) {
    registries.sort_by(|a, b| a.registry.as_str().cmp(b.registry.as_str()));
    for registry in registries {
        registry
            .tags
            .0
            .sort_by(|a, b| a.0.as_str().cmp(b.0.as_str()));
    }
}

/// FNV-1a: a fingerprint that is stable from one run to the next.
fn hash(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |hash, &byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3)
    })
}

/// The trace line of a play packet, with the wire tables sorted: their order means nothing. The
/// dimensions of `login` are read into a `HashSet`, and for palettes see [`crate::canonical`].
pub(crate) fn play_line(body: &[u8]) -> String {
    use play::Clientbound as In;
    let palettes;
    let mut packet = In::decode(body);
    match &mut packet {
        Ok(In::LevelChunkWithLight(p)) => {
            p.chunk.heightmaps.sort_by_key(|h| h.0);
            palettes = canonical::sorted(p.chunk.sections);
            if let Some(sorted) = &palettes {
                p.chunk.sections = sorted;
            }
        }
        // Vanilla iterates a map keyed by identity: the order changes from one run to the next.
        Ok(In::UpdateAttributes(p)) => p.attributes.0.sort_by_key(|a| a.attribute.0.id()),
        Ok(In::Login(p)) => p.levels.0.sort_by(|a, b| a.as_str().cmp(b.as_str())),
        Ok(In::UpdateTags(p)) => sort_tags(&mut p.registries.0),
        Ok(In::SetTime(p)) => p.clocks.0.sort_by_key(|clock| clock.0.0),
        _ => {}
    }
    describe("play", packets::play::clientbound::NAMES, body, &packet)
}

/// Summarizes each long list of numbers. The other values stay readable: the comparison masks and
/// renumbers them.
fn compact(text: &str) -> String {
    let mut parts = text.split('[');
    let mut out = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        out.push('[');
        let number = |word: &str| word.trim().parse::<i128>().is_ok();
        match part.split_once(']') {
            Some((list, rest))
                if list.split(',').count() > NUMBERS && list.split(',').all(number) =>
            {
                let count = list.split(',').count();
                out += &format!(
                    "{count} numbers, hash {:016x}]{rest}",
                    hash(list.as_bytes())
                );
            }
            _ => out += part,
        }
    }
    out
}

/// `state name content`. An unreadable packet keeps its name, size and a fingerprint.
fn describe<T: Debug>(
    state: &str,
    names: &[&str],
    body: &[u8],
    packet: &std::result::Result<T, Error>,
) -> String {
    let id = id_of(body);
    let name = id
        .and_then(|id| names.get(usize::try_from(id).ok()?))
        .map_or("?", |name| name.trim_start_matches("minecraft:"));
    match packet {
        Ok(packet) => format!("{state} {name} {}", compact(&format!("{packet:?}"))),
        Err(error) => format!(
            "{state} {name} NOT DECODED ({error:?}), {} bytes, hash {:016x}, hex {}",
            body.len(),
            hash(body),
            body.iter()
                .take(96)
                .map(|b| format!("{b:02x}"))
                .collect::<String>()
        ),
    }
}

#[cfg(test)]
mod tests {
    use std::net::TcpListener;

    use super::*;

    #[test]
    fn a_packet_the_crate_cannot_read_is_named_with_its_size() {
        let names = packets::play::clientbound::NAMES;
        // `level_particles`: a vanilla packet that the crate does not describe.
        let id = names
            .iter()
            .position(|n| *n == "minecraft:level_particles")
            .unwrap();
        let mut body = Vec::new();
        VarInt(id as i32).encode(&mut body).unwrap();
        body.extend([1, 2, 3]);
        let line = describe("play", names, &body, &play::Clientbound::decode(&body));
        assert!(
            line.starts_with("play level_particles NOT DECODED"),
            "{line}"
        );
        assert!(line.contains(&format!("{} bytes", body.len())), "{line}");
    }

    /// The line of a flat chunk in which `change` modified one byte or one field.
    fn chunk(sections: &[u8], light: &[u8]) -> String {
        let chunk = play::Clientbound::LevelChunkWithLight(play::LevelChunkWithLight {
            x: 0,
            z: 0,
            chunk: play::ChunkData {
                heightmaps: vec![(1, vec![7; 37].into())],
                sections,
                block_entities: Vec::new().into(),
            },
            light: play::LightData::from_sections([Some(play::LightArray::Bytes(light))], []),
        });
        let mut body = Vec::new();
        chunk.encode(&mut body).unwrap();
        format!(
            "Alice play chunk_batch_start S\nAlice {}\nAlice play chunk_batch_finished \
             F {{ batch_size: VarInt(1) }}",
            play_line(&body)
        )
    }

    #[test]
    fn one_block_biome_or_light_byte_of_a_chunk_is_a_difference() {
        let sections = [1; 400];
        let good = chunk(&sections, &[15; 2048]);
        assert!(good.len() < 1000, "{good}");
        assert!(crate::diff(&good, &good).is_empty());
        // One byte of the block palette, then one of the biome palette, then of the light.
        for at in [3, 399] {
            let mut other = sections;
            other[at] = 2;
            assert!(!crate::diff(&good, &chunk(&other, &[15; 2048])).is_empty());
        }
        let mut light = [15; 2048];
        light[100] = 14;
        assert!(!crate::diff(&good, &chunk(&sections, &light)).is_empty());
    }

    #[test]
    fn a_reason_reads_the_same_before_and_after_the_login() {
        use blazerod_nbt::JavaString;
        let key = "multiplayer.disconnect.server_full";
        let mut compound = blazerod_nbt::Compound::new();
        compound.insert("translate", Tag::String(JavaString::from(key)));
        let mut nbt = Vec::new();
        blazerod_nbt::write_network(Some(&Tag::Compound(compound)), &mut nbt).unwrap();
        assert_eq!(nbt_reason(&nbt), key);
        assert_eq!(json_reason(&format!(r#"{{"translate":"{key}"}}"#)), key);
        assert_eq!(json_reason(r#""Bye""#), "Bye");
    }

    /// A bot in game facing a server that opens a batch, then finishes it once the bot is about to
    /// leave, or never. No step relies on how long a loaded machine takes.
    fn leaving_mid_batch(finishes: bool) -> String {
        use blazerod_protocol::play::Clientbound;
        use blazerod_protocol::play::clientbound::{ChunkBatchFinished, ChunkBatchStart};
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = Local::new(listener.local_addr().unwrap()).unwrap();
        let mut bot = Bot::connect(address, ClientIntent::Login).unwrap();
        let (mut server, _) = listener.accept().unwrap();
        bot.state = State::Play;
        bot.trace = Some(Vec::new());
        let (leaving, told) = std::sync::mpsc::channel();
        let playing = thread::spawn(move || {
            let mut send = |packet: Clientbound| {
                let (mut body, mut frame) = (Vec::new(), Vec::new());
                packet.encode(&mut body).unwrap();
                FrameEncoder::default()
                    .encode(&body, None, &mut frame)
                    .unwrap();
                server.write_all(&frame).unwrap();
            };
            send(Clientbound::ChunkBatchStart(ChunkBatchStart {}));
            if finishes {
                // Only now, so that the bot cannot have read the end before it leaves.
                told.recv().unwrap();
                send(Clientbound::ChunkBatchFinished(ChunkBatchFinished {
                    batch_size: VarInt(0),
                }));
            }
            // Until the bot closes.
            server.read_to_end(&mut Vec::new()).unwrap();
        });
        let deadline = Instant::now() + PATIENCE;
        while !bot.in_batch {
            assert!(Instant::now() < deadline, "the batch never started");
            bot.pump(Instant::now() + TICK).unwrap();
        }
        // A batch which finishes ends the wait at once, so this one can be long.
        let patience = if finishes {
            leaving.send(()).unwrap();
            PATIENCE
        } else {
            Duration::from_millis(100)
        };
        bot.leave_within(patience).unwrap();
        playing.join().unwrap();
        let trace = bot.trace.take().unwrap();
        trace.iter().map(|line| format!("A {line}\n")).collect()
    }

    #[test]
    fn a_bot_leaves_after_the_batch_and_a_batch_never_finished_still_shows() {
        let open = |trace: &str| {
            let broken = crate::diff(trace, trace);
            broken
                .iter()
                .any(|b| b.contains("last batch never finished"))
        };
        let finished = leaving_mid_batch(true);
        assert!(!open(&finished), "{finished}");
        let never = leaving_mid_batch(false);
        assert!(open(&never), "{never}");
    }
}
