//! The play state, as far as a connection is concerned: what goes to the tick and back, and
//! what `ServerGamePacketListenerImpl` answers on the network thread (keep alive, ping,
//! cookie).

use std::net::SocketAddr;
use std::sync::{Arc, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

use blazerod_data::packets::play::serverbound::NAMES;
use blazerod_game::chunk_packet::encode_level_chunk;
use blazerod_game::game::{ChatKey, Input, Out, Seen, is_action, signable_argument};
use blazerod_game::inventory::creative_stack;
use blazerod_game::loaded_chunks::LoadedChunk;
use blazerod_protocol::common::KeepAlive;
use blazerod_protocol::common::clientbound::Disconnect;
use blazerod_protocol::common::serverbound::ChatVisibility;
use blazerod_protocol::common::serverbound::{ClientInformation, ResourcePackAction};
use blazerod_protocol::ping::PongResponse;
use blazerod_protocol::play::clientbound::SignSide;
use blazerod_protocol::play::serverbound;
use blazerod_protocol::play::serverbound::InteractionHand;
use blazerod_protocol::play::serverbound::MovementFlags;
use blazerod_protocol::play::{Clientbound, Incoming, Serverbound, Vec3};
use blazerod_protocol::profile::GameProfile;
use blazerod_protocol::signed_chat::{LastSeen, Signature};
use blazerod_protocol::{Encode, FrameDecoder, KEPT_CAPACITY, McString, RawNbt, Uuid};
use blazerod_text::Text;
use tokio::io::{self, AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, ReadHalf, WriteHalf};
use tokio::sync::mpsc::{self, error::TrySendError};
use tokio::sync::oneshot;
use tokio::time::{Instant, sleep_until, timeout_at};

use super::chain::{Chain, Sent};
use super::connection::{
    READ_SIZE, READ_TIMEOUT, close, decoder_exception, disconnect_reason, frame_body,
    generic_reason, hyphenated, loggable_address,
};
use super::keep_alive::{INTERVAL, KeepAliveState};
use super::profile_key::signed;
use super::rate::{self, Meter};
use super::session::Sessions;
use super::signature_cache::SignatureCache;
use super::status::ServerList;
use crate::bridge::{Inbound, Join, Queue, ToClient, outbound, weight};

/// A configured player: what the play state starts from.
pub struct Joining<S> {
    pub stream: S,
    /// May already hold packets of the play state.
    pub decoder: FrameDecoder,
    pub compression: Option<usize>,
    pub profile: GameProfile<'static>,
    /// The last the client sent.
    pub client: ClientInformation<'static>,
    /// In milliseconds, measured by the keep alives of the configuration.
    pub latency: i32,
    pub transferred: bool,
    pub peer: SocketAddr,
    pub list: Arc<ServerList>,
    /// Held as long as the connection is open.
    pub session: Arc<OnceLock<Uuid>>,
    /// Its player is reserved while this lives.
    pub inbox: mpsc::Sender<Inbound>,
    pub meter: Meter,
}

/// Bytes of pongs and keep alives that may wait behind a write before the client is given
/// up: the rest of what waits is bounded by the tick.
const REPLY_LIMIT: usize = 64 * 1024;

/// Why the player is leaving.
enum End {
    /// `ServerCommonPacketListenerImpl.disconnect`, or the tick's own.
    Kick(Text),
    /// An exception: `Connection.exceptionCaught` sends it to the client.
    Fault(String),
    /// Nothing can or must be sent.
    Lost(Text),
    /// The client declined a required pack.
    PackDeclined(Uuid),
}

/// Logs that a client which declines a required pack is disconnected, and gives the reason.
pub fn declined(name: &str, pack: Uuid) -> Text {
    let pack = hyphenated(pack);
    log::info!("Disconnecting {name} due to resource pack {pack} rejection");
    Text::translatable("multiplayer.requiredTexturePrompt.disconnect")
}

fn frame_packet(
    packet: &Clientbound,
    compression: Option<usize>,
    out: &mut Vec<u8>,
) -> Result<(), End> {
    let mut body = Vec::new();
    packet.encode(&mut body).map_err(|_| encoder_exception())?;
    frame_body(&body, compression, out).map_err(|_| encoder_exception())
}

fn encoder_exception() -> End {
    End::Fault("io.netty.handler.codec.EncoderException".to_owned())
}

/// The frame of a chunk, built by the first connection that sends it.
fn frame_chunk(loaded: &LoadedChunk, compression: Option<usize>) -> Result<&[u8], End> {
    let frame = loaded.frame.get_or_init(|| {
        let (mut body, mut frame) = (Vec::new(), Vec::new());
        let encoded = encode_level_chunk(&loaded.chunk, &loaded.light, loaded.saved(), &mut body);
        if encoded.is_err() || frame_body(&body, compression, &mut frame).is_err() {
            log::error!("Failed to encode chunk {:?}", loaded.chunk.pos());
            frame.clear();
        }
        frame.into_boxed_slice()
    });
    if frame.is_empty() {
        return Err(encoder_exception());
    }
    Ok(frame)
}

/// The signed messages a client may leave unacknowledged.
const MAX_PENDING_CHATS: usize = 4096;

/// Milliseconds since the epoch.
fn now() -> i64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    let millis = since.map_or(0, |since| since.as_millis());
    i64::try_from(millis).unwrap_or(i64::MAX)
}

/// The component bytes of a creative stack from which its connection waits for the tick: decoded,
/// they can take thirty times as much memory, and the inbox holds [`INBOX`] packets.
const HEAVY_STACK: usize = 4096;

/// Reading and writing go on side by side: a client slow to read is still heard.
struct Connection<S> {
    reader: ReadHalf<S>,
    writer: WriteHalf<S>,
    compression: Option<usize>,
    /// Whether declining the resource pack still disconnects.
    pack_required: bool,
    inbox: mpsc::Sender<Inbound>,
    queue: Queue,
    /// Fires when the client has too much waiting.
    overflow: oneshot::Receiver<()>,
    alive: KeepAliveState,
    meter: Meter,
    /// The origin of the keep alive ids.
    started: Instant,
    /// What did not fit in the inbox: nothing more is read until it does.
    stalled: Option<Inbound>,
    /// Over once the tick has handled a large stack: nothing more is read until then.
    handled: Option<oneshot::Receiver<()>>,
    sessions: Arc<Sessions>,
    player: u128,
    name: String,
    /// The last chat session accepted.
    chat_key: Option<Box<ChatKey>>,
    /// Its signed messages.
    chain: Option<Chain>,
    /// The signed messages the client was sent and may acknowledge.
    last_seen: LastSeen,
    /// Those the client keeps, to be named by their id.
    signatures: SignatureCache,
    /// The client shows no chat.
    hidden_chat: bool,
    /// Frames to write, from `sent` on. The next batch is taken once all are written.
    out: Vec<u8>,
    sent: usize,
    /// What of `out` answers the client, and weighs nothing in the tick's count.
    replies: usize,
    /// What the batches framed in `out` weigh.
    framed: usize,
}

impl<S: AsyncRead + AsyncWrite + Unpin> Connection<S> {
    /// Hands `input` to the tick, or keeps it until there is room.
    fn pass(&mut self, input: Input) {
        self.send(Inbound::Input(input));
    }

    fn send(&mut self, inbound: Inbound) {
        match self.inbox.try_send(inbound) {
            Ok(()) => {}
            Err(TrySendError::Full(inbound)) => self.stalled = Some(inbound),
            // The tick is done with this player: the queue says why.
            Err(_) => {}
        }
    }

    fn receive(&mut self, body: &[u8]) -> Result<(), End> {
        let packet = Incoming::decode(body).map_err(|error| {
            let compression = self.compression;
            End::Fault(decoder_exception("play", NAMES, body, &error, compression))
        })?;
        let packet = match packet {
            Incoming::Handled(packet) => packet,
            Incoming::Unhandled(name) => {
                if is_action(name) {
                    self.pass(Input::Unread(name));
                }
                return Ok(());
            }
        };
        // `unpackAndApplyLastSeen`, before anything else.
        let seen = match &packet {
            Serverbound::Chat(p) => self.last_seen.apply(p.offset.0, p.acknowledged, p.checksum),
            Serverbound::ChatCommandSigned(p) => {
                self.last_seen.apply(p.offset.0, p.acknowledged, p.checksum)
            }
            Serverbound::ChatAck(p) => self.last_seen.advance(p.offset.0).then(Vec::new),
            _ => Some(Vec::new()),
        };
        let Some(seen) = seen else {
            let reason = "multiplayer.disconnect.chat_validation_failed";
            return Err(End::Kick(Text::translatable(reason)));
        };
        // `isChatMessageIllegal`.
        let command = match &packet {
            Serverbound::Chat(p) => Some(&p.message.0[..]),
            Serverbound::ChatCommand(p) => Some(&p.command.0[..]),
            Serverbound::ChatCommandSigned(p) => Some(&p.command.0[..]),
            _ => None,
        };
        if command.is_some_and(|c| !c.chars().all(allowed_in_chat)) {
            let reason = "multiplayer.disconnect.illegal_characters";
            return Err(End::Kick(Text::translatable(reason)));
        }
        match packet {
            Serverbound::ChatSessionUpdate(p) => {
                let session = p.session;
                self.chat_session(Box::new(ChatKey {
                    session_id: session.session_id.0,
                    expires_at: session.expires_at,
                    public_key: session.public_key.0.to_vec(),
                    key_signature: session.key_signature.0.to_vec(),
                }))?;
            }
            // Applied above.
            Serverbound::ChatAck(_) => {}
            Serverbound::Chat(p) => {
                let input = self.chat(p, &seen);
                self.pass(input);
            }
            Serverbound::ChatCommandSigned(p) => {
                let input = self.signed_command(p, &seen);
                self.pass(input);
            }
            Serverbound::ClientInformation(p) => {
                self.hidden_chat = p.chat_visibility == ChatVisibility::Hidden;
                if let Some(input) = input(Serverbound::ClientInformation(p)) {
                    self.pass(input);
                }
            }
            Serverbound::KeepAlive(answer) => {
                if !self.alive.answer(answer.id) {
                    return Err(End::Kick(Text::translatable("disconnect.timeout")));
                }
                self.pass(Input::Latency(self.alive.latency));
            }
            Serverbound::PingRequest(ping) => {
                let pong = Clientbound::PongResponse(PongResponse { time: ping.time });
                self.reply(&pong)?;
            }
            Serverbound::CookieResponse(_) => {
                return Err(End::Kick(Text::translatable(
                    "multiplayer.disconnect.unexpected_query_response",
                )));
            }
            // Once in the game, only a refusal means something.
            Serverbound::ResourcePack(response) => {
                if response.action == ResourcePackAction::Declined && self.pack_required {
                    return Err(End::PackDeclined(response.id));
                }
            }
            // The stack is read here, off the game thread, and as in vanilla whatever the
            // game mode.
            Serverbound::SetCreativeModeSlot(p) => {
                let stack = creative_stack(&p.item).map_err(|error| {
                    let compression = self.compression;
                    End::Fault(decoder_exception("play", NAMES, body, &error, compression))
                })?;
                let input = Input::CreativeSlot(p.slot, stack);
                if p.item.components.len() <= HEAVY_STACK {
                    self.pass(input);
                } else {
                    let (done, handled) = oneshot::channel();
                    self.handled = Some(handled);
                    self.send(Inbound::Heavy(input, done));
                }
            }
            packet => {
                if let Some(input) = input(packet) {
                    self.pass(input);
                }
            }
        }
        Ok(())
    }

    /// `handleChatSessionUpdate`: the same key again changes nothing, and a key which
    /// expires before the present one is refused.
    fn chat_session(&mut self, new: Box<ChatKey>) -> Result<(), End> {
        if let Some(old) = &self.chat_key {
            let data = |k: &ChatKey| (k.expires_at, k.public_key.clone(), k.key_signature.clone());
            if data(old) == data(&new) {
                return Ok(());
            }
            if new.expires_at < old.expires_at {
                let reason = "multiplayer.disconnect.expired_public_key";
                return Err(End::Kick(Text::translatable(reason)));
            }
        }
        // What is at hand: a connection never waits for the services.
        let services = self.sessions.profile_keys();
        if services.is_empty() {
            let name = &self.name;
            log::warn!("Ignoring chat session from {name} due to missing Services public key");
        } else if signed(&services, self.player, &new) {
            self.chat_key = Some(new.clone());
            self.chain = Some(Chain::new(self.player, &new));
            self.pass(Input::ChatSession(new));
        } else {
            log::error!("Failed to validate profile key");
            let reason = "multiplayer.disconnect.invalid_public_key_signature";
            return Err(End::Kick(Text::translatable(reason)));
        }
        Ok(())
    }

    /// `getSignedMessage`. Without a chat session, or with the chat hidden, the tick
    /// decides.
    fn chat(&mut self, p: serverbound::Chat, last_seen: &[Signature]) -> Input {
        let chain = self.chain.as_mut().filter(|_| !self.hidden_chat);
        let Some(chain) = chain else {
            return Input::Chat(p.message.0.into_owned());
        };
        let sent = Sent {
            signature: p.signature.as_deref(),
            content: &p.message.0,
            timestamp: p.timestamp,
            salt: p.salt,
            last_seen,
        };
        match chain.unpack(&sent, now()) {
            Ok(chat) => Input::VerifiedChat(p.message.0.into_owned(), Box::new(chat)),
            Err(reason) => Input::RefusedChat(reason),
        }
    }

    /// `collectSignedArguments`: the signatures must be those of the arguments a client
    /// signs, which the chain reads one after the other.
    fn signed_command(
        &mut self,
        p: serverbound::ChatCommandSigned,
        last_seen: &[Signature],
    ) -> Input {
        let command = p.command.0.into_owned();
        let signable = signable_argument(&command);
        if p.signatures.0.is_empty() {
            return match signable {
                Some(_) if self.chain.is_some() => {
                    Input::RefusedCommand("chat.disabled.missingProfileKey")
                }
                _ => Input::SignedCommand(command),
            };
        }
        let mut verified = None;
        for argument in &p.signatures.0 {
            let Some((_, value)) = signable.as_ref().filter(|(n, _)| *n == &*argument.name.0)
            else {
                log::error!("Signed command mismatch between server and client ('{command}')");
                if let Some(chain) = &mut self.chain {
                    chain.break_off();
                }
                return Input::RefusedCommand("chat.disabled.invalid_command_signature");
            };
            if let Some(chain) = &mut self.chain {
                let sent = Sent {
                    signature: Some(&argument.signature),
                    content: value,
                    timestamp: p.timestamp,
                    salt: p.salt,
                    last_seen,
                };
                match chain.unpack(&sent, now()) {
                    Ok(chat) => verified = Some(Box::new(chat)),
                    Err(reason) => return Input::RefusedCommand(reason),
                }
            }
        }
        match verified {
            Some(chat) => Input::VerifiedCommand(command, chat),
            None => Input::SignedCommand(command),
        }
    }

    fn keep_alive(&mut self) -> Result<(), End> {
        if self.alive.pending.is_some() {
            return Err(End::Kick(Text::translatable("disconnect.timeout")));
        }
        let id = self.alive.send(self.started);
        self.reply(&Clientbound::KeepAlive(KeepAlive { id }))
    }

    /// Queues a packet the connection sends on its own, behind what waits.
    fn reply(&mut self, packet: &Clientbound) -> Result<(), End> {
        let before = self.out.len();
        frame_packet(packet, self.compression, &mut self.out)?;
        self.replies += self.out.len() - before;
        if self.replies > REPLY_LIMIT {
            return Err(End::Lost(Text::translatable("disconnect.overflow")));
        }
        Ok(())
    }

    /// Frames a batch from the tick. A disconnection ends it.
    fn take(&mut self, batch: Vec<ToClient>) -> Result<(), End> {
        self.framed += weight(&batch);
        for message in batch {
            match message {
                ToClient::Game(Out::Packet(body)) => {
                    frame_body(&body, self.compression, &mut self.out)
                        .map_err(|_| encoder_exception())?;
                }
                ToClient::Game(Out::Signed(body, signature)) => {
                    self.last_seen.add_pending(&signature);
                    let body = self.signatures.compact(&body, &signature);
                    let body = body.map_err(|_| encoder_exception())?;
                    frame_body(&body, self.compression, &mut self.out)
                        .map_err(|_| encoder_exception())?;
                    if self.last_seen.tracked() > MAX_PENDING_CHATS {
                        let reason = "multiplayer.disconnect.too_many_pending_chats";
                        return Err(End::Kick(Text::translatable(reason)));
                    }
                }
                ToClient::Game(Out::Chunk(loaded)) => {
                    let frame = frame_chunk(&loaded, self.compression)?;
                    self.out.extend_from_slice(frame);
                }
                ToClient::Disconnect(reason) => return Err(End::Kick(reason)),
            }
        }
        Ok(())
    }

    /// Runs until the player leaves.
    async fn run(&mut self, decoder: FrameDecoder) -> End {
        match self.exchange(decoder).await {
            Ok(end) | Err(end) => end,
        }
    }

    async fn exchange(&mut self, mut decoder: FrameDecoder) -> Result<End, End> {
        let mut buffer = [0; READ_SIZE];
        let mut received = Instant::now();
        // Its own handle, so that waiting for room does not hold the connection.
        let inbox = self.inbox.clone();
        loop {
            while self.stalled.is_none() && self.handled.is_none() {
                let body = match decoder.next_packet(self.compression) {
                    Ok(Some(body)) => body,
                    Ok(None) => break,
                    Err(error) => {
                        let compression = self.compression;
                        let fault = decoder_exception("play", NAMES, &[], &error, compression);
                        return Err(End::Fault(fault));
                    }
                };
                self.meter.count();
                self.receive(&body)?;
            }
            decoder.release();
            let reading = self.stalled.is_none() && self.handled.is_none();
            let writing = !self.out.is_empty();
            let watched = !self.overflow.is_terminated();
            tokio::select! {
                biased;
                () = sleep_until(self.alive.last + INTERVAL) => {
                    if reading && received.elapsed() >= READ_TIMEOUT {
                        return Ok(End::Lost(Text::translatable("disconnect.timeout")));
                    }
                    self.keep_alive()?;
                }
                () = self.meter.exceeded() => return Ok(End::Kick(rate::reason())),
                // A sender dropped without a word is not an overflow.
                overflow = &mut self.overflow, if watched => {
                    if overflow.is_ok() {
                        return Ok(End::Lost(Text::translatable("disconnect.overflow")));
                    }
                }
                written = write(&mut self.writer, &self.out, &mut self.sent), if writing => {
                    written.map_err(|_| End::Lost(generic_reason("java.io.IOException")))?;
                    self.out.clear();
                    // A batch of chunks would otherwise stay for as long as the player.
                    self.out.shrink_to(KEPT_CAPACITY);
                    (self.sent, self.replies) = (0, 0);
                    self.queue.written(std::mem::take(&mut self.framed));
                }
                batch = self.queue.next(), if !writing => match batch {
                    Some(batch) => self.take(batch)?,
                    // The server is stopping.
                    None => return Ok(End::Lost(Text::translatable("disconnect.endOfStream"))),
                },
                permit = inbox.reserve(), if self.stalled.is_some() => {
                    if let (Ok(permit), Some(inbound)) = (permit, self.stalled.take()) {
                        permit.send(inbound);
                    }
                    // The time spent not reading is not the client's.
                    received = Instant::now();
                }
                // Handled, or the player is gone: the queue says why.
                _ = async { self.handled.as_mut()?.await.ok() },
                    if self.stalled.is_none() && self.handled.is_some() => {
                    self.handled = None;
                    received = Instant::now();
                }
                read = timeout_at(received + READ_TIMEOUT, self.reader.read(&mut buffer)), if reading => {
                    match read {
                        Ok(Ok(length @ 1..)) => {
                            received = Instant::now();
                            decoder.push(&buffer[..length]);
                        }
                        Ok(Ok(0)) => {
                            return Ok(End::Lost(Text::translatable("disconnect.endOfStream")));
                        }
                        Ok(Err(error)) => {
                            return Ok(End::Lost(generic_reason(&error.to_string())));
                        }
                        // `ReadTimeoutHandler` closes without a packet.
                        Err(_) => {
                            return Ok(End::Lost(Text::translatable("disconnect.timeout")));
                        }
                    }
                }
            }
        }
    }
}

/// Writes what is left of `out`. Cancel safe: `sent` says where to resume, and there is no
/// time limit, as in vanilla, where the keep alive is what gives a client up.
async fn write(
    writer: &mut (impl AsyncWrite + Unpin),
    out: &[u8],
    sent: &mut usize,
) -> io::Result<()> {
    while *sent < out.len() {
        match writer.write(&out[*sent..]).await? {
            0 => return Err(io::ErrorKind::WriteZero.into()),
            written => *sent += written,
        }
    }
    writer.flush().await
}

/// What a packet asks of the game; `None` for those nothing listens to yet.
fn input(packet: Serverbound) -> Option<Input> {
    let vector = |v: Vec3| [v.x, v.y, v.z];
    let movement = |position, rotation, flags: MovementFlags| Input::Move {
        position,
        rotation,
        on_ground: flags.on_ground,
    };
    Some(match packet {
        Serverbound::MovePlayerPos(p) => movement(Some(vector(p.position)), None, p.flags),
        Serverbound::MovePlayerPosRot(p) => {
            let rotation = Some([p.y_rot, p.x_rot]);
            movement(Some(vector(p.position)), rotation, p.flags)
        }
        Serverbound::MovePlayerRot(p) => movement(None, Some([p.y_rot, p.x_rot]), p.flags),
        Serverbound::MovePlayerStatusOnly(p) => movement(None, None, p.flags),
        Serverbound::AcceptTeleportation(p) => Input::AcceptTeleport {
            id: p.teleport_id.0,
            position: vector(p.position),
            rotation: [p.y_rot, p.x_rot],
        },
        Serverbound::PlayerAbilities(p) => Input::Flying(p.flags.flying),
        Serverbound::PlayerInput(p) => Input::Sneak(p.input.shift),
        Serverbound::MoveVehicle(p) => Input::MoveVehicle {
            position: [p.x, p.y, p.z],
            rotation: [p.y_rot, p.x_rot],
            on_ground: p.on_ground,
        },
        Serverbound::PaddleBoat(p) => Input::Paddle([p.left, p.right]),
        Serverbound::PlayerCommand(p) => Input::Command(p.action),
        Serverbound::Punch(_) => Input::Punch,
        Serverbound::Attack(packet) => Input::Attack(packet.entity_id.0),
        Serverbound::Interact(p) => Input::Interact {
            target: p.entity_id.0,
            offhand: p.hand == InteractionHand::OffHand,
            location: [p.location.x, p.location.y, p.location.z],
        },
        Serverbound::SetCarriedItem(p) => Input::HeldSlot(p.slot),
        Serverbound::PlayerAction(p) => Input::Action {
            action: p.action,
            position: p.position,
            face: p.direction,
            sequence: p.sequence.0,
        },
        Serverbound::ContainerClick(p) => Input::Click {
            container: p.container_id.0,
            slot: p.slot,
            button: p.button,
            input: p.input,
            seen: Box::new(Seen {
                state_id: p.state_id.0,
                changed: p.changed.0,
                carried: p.carried,
            }),
        },
        Serverbound::ChatCommand(p) => Input::ChatCommand(p.command.0.into_owned()),
        Serverbound::CommandSuggestion(p) => Input::Suggest {
            id: p.id.0,
            command: p.command.0.into_owned(),
        },
        Serverbound::SelectTrade(p) => Input::SelectTrade(p.item.0),
        Serverbound::ContainerButtonClick(p) => Input::ContainerButton {
            container: p.container_id.0,
            button: p.button_id.0,
        },
        Serverbound::ContainerSlotStateChanged(p) => Input::SlotState {
            container: p.container_id.0,
            slot: p.slot_id.0,
            enabled: p.enabled,
        },
        Serverbound::PlaceRecipe(p) => Input::PlaceRecipe {
            container: p.container_id.0,
            display: p.display.0,
            most: p.use_max_items,
        },
        Serverbound::RecipeBookSeenRecipe(p) => Input::RecipeSeen(p.display.0),
        Serverbound::RecipeBookChangeSettings(p) => Input::BookSettings {
            book: p.book,
            open: p.open,
            filtering: p.filtering,
        },
        Serverbound::RenameItem(p) => Input::RenameItem(p.name.0.into_owned()),
        Serverbound::SetBeacon(p) => {
            Input::SetBeacon(p.primary.map(|id| id.0), p.secondary.map(|id| id.0))
        }
        Serverbound::SignUpdate(p) => Input::SignUpdate {
            position: p.position,
            lines: Box::new([p.first, p.second, p.third, p.fourth].map(|line| line.0.into_owned())),
            front: p.side == SignSide::Front,
        },
        // As in vanilla, the named window is not read.
        Serverbound::ContainerClose(_) => Input::CloseContainer,
        Serverbound::UseItemOn(p) => Input::UseItemOn {
            position: p.position,
            face: p.face,
            cursor: [p.cursor_x, p.cursor_y, p.cursor_z],
            sequence: p.sequence.0,
            offhand: p.hand == InteractionHand::OffHand,
        },
        Serverbound::UseItem(p) => Input::UseItem {
            offhand: p.hand == InteractionHand::OffHand,
            sequence: p.sequence.0,
            rotation: [p.y_rot, p.x_rot],
        },
        Serverbound::ChunkBatchReceived(p) => Input::ChunkBatch(p.desired_chunks_per_tick),
        Serverbound::ClientInformation(p) => Input::ClientInformation(ClientInformation {
            language: McString(p.language.0.into_owned().into()),
            ..p
        }),
        Serverbound::PlayerLoaded(_) => Input::Loaded,
        Serverbound::ClientCommand(p) => Input::ClientCommand(p.action.0),
        Serverbound::ClientTickEnd(_) => Input::TickEnd,
        _ => return None,
    })
}

/// `StringUtil.isAllowedChatCharacter`.
fn allowed_in_chat(c: char) -> bool {
    c != '\u{a7}' && c >= ' ' && c != '\u{7f}'
}

/// Plays until the player leaves, then closes. Dropping the inbox tells the tick.
pub async fn serve<S: AsyncRead + AsyncWrite + Unpin>(joining: Joining<S>) {
    let Joining {
        stream,
        decoder,
        compression,
        profile,
        client,
        latency,
        transferred,
        peer,
        list,
        session: _session,
        inbox,
        meter,
    } = joining;
    let name = profile.name.0.into_owned();
    let address = loggable_address(peer, list.log_ips);
    let (outbox, queue, overflow) = outbound();
    let (reader, writer) = io::split(stream);
    let mut connection = Connection {
        reader,
        writer,
        compression,
        pack_required: list
            .configuration
            .resource_pack
            .as_ref()
            .is_some_and(|p| p.required),
        inbox,
        queue,
        overflow,
        alive: KeepAliveState::new(latency),
        meter,
        started: list.started,
        stalled: None,
        sessions: list.sessions.clone(),
        player: profile.id.0,
        name: name.clone(),
        chat_key: None,
        chain: None,
        last_seen: LastSeen::default(),
        signatures: SignatureCache::default(),
        hidden_chat: client.chat_visibility == ChatVisibility::Hidden,
        handled: None,
        out: Vec::new(),
        sent: 0,
        replies: 0,
        framed: 0,
    };
    let join = Join {
        name: name.clone(),
        properties: profile.properties,
        client,
        latency,
        transferred,
        ip: peer.ip(),
        address,
        outbox,
    };
    // It fails when the server is stopping.
    if connection
        .inbox
        .send(Inbound::Join(Box::new(join)))
        .await
        .is_err()
    {
        return;
    }
    let end = connection.run(decoder).await;

    let (reason, tell) = match end {
        End::Kick(reason) => (reason, true),
        End::PackDeclined(pack) => (declined(&name, pack), true),
        End::Fault(error) => (generic_reason(&error), true),
        End::Lost(reason) => (reason, false),
    };
    log::info!("{name} lost connection: {}", reason.plain());
    // The last packet, behind what was framed before the end.
    let mut pending = std::mem::take(&mut connection.out);
    pending.drain(..connection.sent);
    let message = tell.then(|| {
        if let Some(reason) = disconnect_reason(&reason) {
            let reason = RawNbt(&reason);
            let packet = Clientbound::Disconnect(Disconnect { reason });
            // Without the message, the connection still closes.
            let _ = frame_packet(&packet, compression, &mut pending);
        }
        pending
    });
    let Connection {
        reader,
        writer,
        inbox,
        queue,
        ..
    } = connection;
    // The player leaves before the client has finished reading.
    drop(inbox);
    close(reader.unsplit(writer), message).await;
    // Held to the end: a stopping server waits for it.
    drop(queue);
}

#[cfg(test)]
mod tests;
