//! The configuration state, as in `ServerConfigurationPacketListenerImpl` and
//! `ServerCommonPacketListenerImpl`. Nothing wakes a connection here but what it sends, its
//! two deadlines and the player being prepared.

mod content;
mod settings;

#[cfg(test)]
mod tests;

use std::borrow::Cow;
use std::net::SocketAddr;
use std::sync::{Arc, OnceLock};

use blazerod_data::packets::configuration::serverbound::NAMES;
use blazerod_protocol::common::KeepAlive;
use blazerod_protocol::common::serverbound::{
    ChatVisibility, ClientInformation, MainHand, ParticleStatus, ResourcePackAction,
};
use blazerod_protocol::configuration::{Clientbound, Serverbound, synchronization};
use blazerod_protocol::profile::GameProfile;
use blazerod_protocol::{FrameDecoder, McString, Uuid};
use blazerod_text::Text;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite};
use tokio::sync::{mpsc, oneshot};
use tokio::time::{Instant, sleep_until, timeout_at};

use super::connection::{
    READ_SIZE, READ_TIMEOUT, close, decoder_exception, disconnect_reason, frame, generic_reason,
    hyphenated, send,
};
use super::keep_alive::{INTERVAL, KeepAliveState};
use super::play;
use super::rate::{self, Meter};
use super::status::ServerList;
use crate::bridge::{Gate, INBOX, Inbound, Prepare, Prepared, Refusal, Request};
pub use content::Content;
use content::Unsendable;
pub use settings::codes_of_conduct;

/// A player whose login is acknowledged: what the configuration state starts from.
pub struct Accepted<S> {
    pub stream: S,
    /// May already hold packets: the client does not wait to send them.
    pub decoder: FrameDecoder,
    /// In force in both directions from now on.
    pub compression: Option<usize>,
    pub profile: GameProfile<'static>,
    pub transferred: bool,
    pub peer: SocketAddr,
    pub list: Arc<ServerList>,
    /// Held as long as the connection is open.
    pub session: Arc<OnceLock<Uuid>>,
    pub meter: Meter,
}

/// The `ConfigurationTask` being waited for, the queue being their order here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Task {
    SynchronizeRegistries,
    CodeOfConduct,
    /// Lasts until the client says what became of the pack.
    ResourcePack,
    /// Lasts until the tick has reserved the player and its file is read.
    PrepareSpawn,
    /// `finish_configuration` is sent: nothing else can be, not even why it is closed.
    JoinWorld,
}

impl Task {
    /// `ConfigurationTask.Type`.
    fn id(self) -> &'static str {
        match self {
            Self::SynchronizeRegistries => "synchronize_registries",
            Self::CodeOfConduct => "server_code_of_conduct",
            Self::ResourcePack => "server_resource_pack",
            Self::PrepareSpawn => "prepare_spawn",
            Self::JoinWorld => "join_world",
        }
    }
}

/// Why the exchange is over.
enum End {
    /// `ServerCommonPacketListenerImpl.disconnect`.
    Kick(Text),
    /// An exception: `Connection.exceptionCaught` sends it to the client.
    Fault(String),
    /// Nothing can or must be sent.
    Lost(Text),
    /// The client declined a required pack.
    PackDeclined(Uuid),
    /// The client acknowledged `finish_configuration`.
    Finished,
}

struct Configuration<'a> {
    list: &'a ServerList,
    task: Task,
    client: ClientInformation<'static>,
    alive: KeepAliveState,
    /// When `finish_configuration` was sent.
    closed: Option<Instant>,
    /// Frames to send; the ones shared by all players are not copied.
    out: Vec<Cow<'a, [u8]>>,
}

/// `ClientInformation.createDefault`.
fn default_client() -> ClientInformation<'static> {
    ClientInformation {
        language: McString("en_us".into()),
        view_distance: 2,
        chat_visibility: ChatVisibility::Full,
        chat_colors: true,
        model_customisation: 0,
        main_hand: MainHand::Right,
        text_filtering: false,
        allows_listing: false,
        particle_status: ParticleStatus::All,
    }
}

impl<'a> Configuration<'a> {
    fn new(list: &'a ServerList) -> Self {
        Self {
            list,
            task: Task::SynchronizeRegistries,
            client: default_client(),
            alive: KeepAliveState::new(0),
            closed: None,
            out: vec![Cow::Borrowed(&list.configuration.start)],
        }
    }

    /// `finishCurrentTask`'s check, whose exception `onPacketError` turns into a kick.
    fn expect(&self, task: Task) -> Result<(), End> {
        if self.task == task {
            return Ok(());
        }
        self.unexpected(task.id())
    }

    fn unexpected(&self, requested: &str) -> Result<(), End> {
        log::error!(
            "Failed to handle packet, suppressing error: Unexpected request for task finish, \
             current task: {}, requested: {requested}",
            self.task.id()
        );
        Err(End::Kick(Text::translatable("disconnect.packetError")))
    }

    /// `startNextTask`: after the registries, the code of conduct if there is one for the
    /// language the client has by now, the resource pack if there is one, then
    /// `PrepareSpawnTask`.
    fn start_next_task(&mut self) -> Result<(), End> {
        if self.task == Task::SynchronizeRegistries
            && let Some(frame) = self
                .list
                .configuration
                .code_of_conduct(&self.client.language.0)
        {
            self.task = Task::CodeOfConduct;
            let frame = frame.as_ref().ok_or_else(|| {
                End::Fault(
                    "io.netty.handler.codec.EncoderException: Failed to encode packet \
                     'clientbound/minecraft:code_of_conduct'"
                        .to_owned(),
                )
            })?;
            self.out.push(Cow::Borrowed(frame));
            return Ok(());
        }
        if matches!(self.task, Task::SynchronizeRegistries | Task::CodeOfConduct)
            && let Some(pack) = &self.list.configuration.resource_pack
        {
            self.task = Task::ResourcePack;
            let frame = pack.frame.as_ref().map_err(|why| match why {
                Unsendable::Hash => {
                    let task = self.task.id();
                    log::error!("Failed to start configuration task {task}: Hash is too long");
                    configuration_error()
                }
                Unsendable::Packet => End::Fault(
                    "io.netty.handler.codec.EncoderException: Failed to encode packet \
                     'clientbound/minecraft:resource_pack_push'"
                        .to_owned(),
                ),
            })?;
            self.out.push(Cow::Borrowed(frame));
            return Ok(());
        }
        self.task = Task::PrepareSpawn;
        Ok(())
    }

    /// Ends `PrepareSpawnTask`, so that `JoinWorldTask` starts.
    fn spawn_prepared(&mut self) {
        self.task = Task::JoinWorld;
        self.closed = Some(Instant::now());
        let finish = &self.list.configuration.finish;
        self.out.push(Cow::Borrowed(finish));
    }

    fn receive(&mut self, body: &[u8], compression: Option<usize>) -> Result<(), End> {
        let packet = Serverbound::decode(body).map_err(|error| {
            End::Fault(decoder_exception(
                "configuration",
                NAMES,
                body,
                &error,
                compression,
            ))
        })?;
        match packet {
            Serverbound::ClientInformation(information) => {
                self.client = ClientInformation {
                    language: McString(information.language.0.into_owned().into()),
                    ..information
                };
            }
            Serverbound::SelectKnownPacks(reply) => {
                // Checked before anything is sent: vanilla sends the registries again
                // to a client that asks again, then kicks it.
                self.expect(Task::SynchronizeRegistries)?;
                let content = &self.list.configuration;
                self.out.push(Cow::Borrowed(
                    if synchronization::knows_packs(&reply.known_packs.0) {
                        &content.known
                    } else {
                        &content.full
                    },
                ));
                self.start_next_task()?;
            }
            Serverbound::FinishConfiguration(_) => {
                self.expect(Task::JoinWorld)?;
                return Err(End::Finished);
            }
            Serverbound::AcceptCodeOfConduct(_) => {
                self.expect(Task::CodeOfConduct)?;
                self.start_next_task()?;
            }
            // Which pack it is about is not looked at.
            Serverbound::ResourcePack(response) => {
                let pack = self.list.configuration.resource_pack.as_ref();
                match response.action {
                    ResourcePackAction::Declined if pack.is_some_and(|pack| pack.required) => {
                        return Err(End::PackDeclined(response.id));
                    }
                    // The pack is on its way: the task goes on.
                    ResourcePackAction::Accepted | ResourcePackAction::Downloaded => {}
                    _ => {
                        self.expect(Task::ResourcePack)?;
                        self.start_next_task()?;
                    }
                }
            }
            Serverbound::KeepAlive(answer) => {
                if !self.alive.answer(answer.id) {
                    return Err(End::Kick(Text::translatable("disconnect.timeout")));
                }
            }
            Serverbound::CookieResponse(_) => {
                return Err(End::Kick(Text::translatable(
                    "multiplayer.disconnect.unexpected_query_response",
                )));
            }
            // Only kept for debug reports, or for mods.
            Serverbound::Pong(_)
            | Serverbound::CustomPayload(_)
            | Serverbound::CustomClickAction(_) => {}
        }
        Ok(())
    }

    /// When [`Self::keep_alive`] has something to do.
    fn deadline(&self) -> Instant {
        let next = self.alive.last + INTERVAL;
        match self.closed {
            Some(closed) if self.alive.pending.is_none() => next.max(closed + INTERVAL),
            _ => next,
        }
    }

    /// `keepConnectionAlive`, at its deadline rather than at every tick.
    fn keep_alive(&mut self, compression: Option<usize>) -> Result<(), End> {
        let timed_out = || End::Kick(Text::translatable("disconnect.timeout"));
        if self.alive.pending.is_some() || self.closed.is_some() {
            return Err(timed_out());
        }
        let id = self.alive.send(self.list.started);
        let packet = Clientbound::KeepAlive(KeepAlive { id });
        let bytes = frame(&packet, compression).ok_or_else(timed_out)?;
        self.out.push(Cow::Owned(bytes));
        Ok(())
    }
}

/// The player being prepared, then prepared.
struct Spawn {
    /// What the play state sends to the tick. Dropping it frees the player.
    inbox: mpsc::Sender<Inbound>,
    reply: oneshot::Receiver<Prepared>,
    /// Whether the player may be told it can finish.
    ready: bool,
}

/// Asks the tick to reserve the player and have it read.
fn prepare_spawn(gate: &Gate, id: Uuid) -> Result<Spawn, End> {
    let requests = match gate {
        Gate::Open { requests, .. } => requests,
        Gate::Closed(why) => return Err(End::Kick(Text::literal(*why))),
    };
    let (inbox, queue) = mpsc::channel(INBOX);
    let (reply, receiver) = oneshot::channel();
    let request = Prepare {
        uuid: id.0,
        inbox: queue,
        reply,
    };
    requests
        .try_send(Request::Prepare(request))
        .map_err(|_| configuration_error())?;
    Ok(Spawn {
        inbox,
        reply: receiver,
        ready: false,
    })
}

fn configuration_error() -> End {
    End::Kick(Text::translatable(
        "multiplayer.disconnect.configuration_error",
    ))
}

fn refused(refusal: Refusal) -> End {
    match refusal {
        Refusal::Dimension(dimension) => End::Kick(Refusal::elsewhere(&dimension)),
        Refusal::Terrain(reason) => End::Kick(reason),
        Refusal::Unreadable | Refusal::Invalid(_) => configuration_error(),
    }
}

/// Runs the configuration until the connection closes, or hands it to the play state.
pub async fn serve<S: AsyncRead + AsyncWrite + Unpin>(accepted: Accepted<S>) {
    let Accepted {
        mut stream,
        mut decoder,
        compression,
        profile,
        transferred,
        peer,
        list,
        session,
        mut meter,
    } = accepted;
    let mut phase = Configuration::new(&list);
    let mut buffer = [0; READ_SIZE];
    let mut received = Instant::now();
    let mut spawn: Option<Spawn> = None;
    let mut held = list.room.held();
    let end = 'exchange: loop {
        loop {
            match decoder.next_packet(compression) {
                Ok(Some(body)) => {
                    meter.count();
                    if let Err(end) = phase.receive(&body, compression) {
                        break 'exchange end;
                    }
                }
                Ok(None) => break,
                Err(error) => {
                    break 'exchange End::Fault(decoder_exception(
                        "configuration",
                        NAMES,
                        &[],
                        &error,
                        compression,
                    ));
                }
            }
        }
        if phase.task == Task::PrepareSpawn && spawn.is_none() {
            match prepare_spawn(&list.gate, profile.id) {
                Ok(prepared) => spawn = Some(prepared),
                Err(end) => break end,
            }
        }
        // `finish_configuration`, once the player is there. Not before the end of a frame
        // already begun: it was sent before the client could have seen it.
        if decoder.buffered() == 0
            && phase.task == Task::PrepareSpawn
            && spawn.as_ref().is_some_and(|spawn| spawn.ready)
        {
            phase.spawn_prepared();
        }
        // A frame is at most 2 MiB, and only takes what has been received of it.
        decoder.release();
        if !held.keep(decoder.capacity()) {
            // Closed without a packet, as `ReadTimeoutHandler` does: only the log says why.
            break End::Lost(Text::literal("No room left for an unfinished packet"));
        }
        for bytes in phase.out.drain(..) {
            if !send(&mut stream, &bytes).await {
                break 'exchange End::Lost(generic_reason("java.io.IOException"));
            }
        }
        let preparing = spawn.as_mut().filter(|spawn| !spawn.ready);
        let waiting = preparing.is_some();
        let reply = async {
            match preparing {
                Some(spawn) => (&mut spawn.reply).await,
                None => std::future::pending().await,
            }
        };
        tokio::select! {
            biased;
            // First, or a client which never stops sending would hold it back.
            () = sleep_until(phase.deadline()) => {
                if received.elapsed() >= READ_TIMEOUT {
                    break End::Lost(Text::translatable("disconnect.timeout"));
                }
                if let Err(end) = phase.keep_alive(compression) {
                    break end;
                }
            }
            () = meter.exceeded() => break End::Kick(rate::reason()),
            prepared = reply, if waiting => {
                match prepared {
                    // Invalid data is refused as in vanilla, once the client has left the
                    // configuration.
                    Ok(Ok(_) | Err(Refusal::Invalid(_))) => {}
                    Ok(Err(refusal)) => break refused(refusal),
                    Err(_) => break configuration_error(),
                }
                if let Some(spawn) = &mut spawn {
                    spawn.ready = true;
                }
            }
            read = timeout_at(received + READ_TIMEOUT, stream.read(&mut buffer)) => match read {
                Ok(Ok(length @ 1..)) => {
                    received = Instant::now();
                    decoder.push(&buffer[..length]);
                }
                Ok(Ok(0)) => break End::Lost(Text::translatable("disconnect.endOfStream")),
                Ok(Err(error)) => break End::Lost(generic_reason(&error.to_string())),
                // `ReadTimeoutHandler` closes without a packet.
                Err(_) => break End::Lost(Text::translatable("disconnect.timeout")),
            },
        }
    };

    // A closing connection keeps nothing of what it received, however long it takes, and
    // the play state has no such bound.
    if !matches!(end, End::Finished) {
        decoder = FrameDecoder::default();
    }
    // What is left, until the connection is closed.
    let _ = held.keep(decoder.capacity());
    // What was queued before the end, from the same read.
    for bytes in phase.out.drain(..) {
        if !send(&mut stream, &bytes).await {
            break;
        }
    }
    let (reason, tell) = match end {
        End::PackDeclined(pack) => (play::declined(&profile.name.0, pack), true),
        End::Finished => {
            // Only acknowledged once sent, which is after the preparation.
            let Some(Spawn {
                inbox, ready: true, ..
            }) = spawn
            else {
                return;
            };
            // Nothing of it is bounded in the play state.
            drop(held);
            let player = play::Joining {
                stream,
                decoder,
                compression,
                profile,
                client: phase.client,
                latency: phase.alive.latency,
                transferred,
                peer,
                list,
                session,
                inbox,
                meter,
            };
            return play::serve(player).await;
        }
        End::Kick(reason) => (reason, true),
        End::Fault(error) => (generic_reason(&error), true),
        End::Lost(reason) => (reason, false),
    };
    let name = &profile.name.0;
    log::info!(
        "{name} ({}) lost connection: {}",
        hyphenated(profile.id),
        reason.plain()
    );
    // After `finish_configuration`, vanilla has no encoder left for the state.
    let message = (tell && phase.closed.is_none())
        .then(|| disconnect_reason(&reason))
        .flatten()
        .and_then(|reason| {
            use blazerod_protocol::common::clientbound::Disconnect;
            let reason = blazerod_protocol::RawNbt(&reason);
            frame(&Clientbound::Disconnect(Disconnect { reason }), compression)
        });
    // The player is free again before the client has finished reading.
    drop(spawn);
    close(stream, message).await;
    drop(held);
}
