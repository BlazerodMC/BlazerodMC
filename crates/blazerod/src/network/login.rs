//! The login state, as in `ServerLoginPacketListenerImpl`: with `online-mode=true`,
//! `hello`, `key`, the verification of the session, `apply_options`, `options_applied`, and
//! only then `login_finished`, encrypted. Bans, the white list, a full server and a second
//! connection of a player come with the player list.

use std::future::{Future, pending};
use std::net::SocketAddr;
use std::pin::Pin;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock, PoisonError};
use std::time::Duration;

use blazerod_data::packets::login::serverbound::NAMES;
use blazerod_protocol::crypto::{
    CryptoError, Decryptor, Encryptor, KeyExchange, SERVER_NAME, SessionKeys, is_public_key,
};
use blazerod_protocol::login::clientbound::{
    ApplyOptions, Key, LoginDisconnect, LoginFinished, SetupCompression,
};
use blazerod_protocol::login::{Clientbound, OPTION_COMPRESSION, OPTION_ENCRYPTION, Serverbound};
use blazerod_protocol::profile::{GameProfile, Properties};
use blazerod_protocol::{
    ByteArray, Error, FrameDecoder, McString, PROTOCOL_VERSION, Uuid, VERSION_NAME, VarInt,
};
use blazerod_text::Text;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::sync::oneshot;
use tokio::time::{Instant, sleep, timeout_at};

use super::cipher::Encrypted;
use super::configuration::{self, Accepted};
use super::connection::{
    READ_SIZE, READ_TIMEOUT, decoder_exception, frame, generic_reason, loggable_address, send,
};
use super::rate::Meter;
use super::session::{Profile, Verdict};
use super::status::ServerList;
use crate::bridge::{Admit, Gate, Request};
use crate::resource_pack::name_uuid;
use crate::tick::NANOS_PER_TICK;

#[cfg(test)]
mod tests;

/// `tick++ == 600`, so the 601st tick of the login is the one that disconnects.
const SLOW_LOGIN_TICKS: u64 = 601;
/// Bytes of an unfinished frame from which the connection is closed. The server asks the
/// client nothing in this state, so no packet it may send reaches 1 KiB; the room left
/// holds a full cookie. To raise with the first custom query, whose answer may take 1 MiB.
const MAX_PENDING: usize = 8192;
/// Why the exchange is over.
enum End {
    /// `ServerLoginPacketListenerImpl.disconnect`.
    Kick(Text),
    /// An exception: `Connection.exceptionCaught` sends it to the client.
    Fault(String),
    /// Nothing can or must be sent.
    Lost(Text),
    /// `login_acknowledged` arrived.
    Acknowledged,
}

/// The refusals of `ServerHandshakePacketListenerImpl`, before the login state.
pub fn refusal(list: &ServerList, protocol: i32, transfer: bool) -> Option<Text> {
    if transfer && !list.accepts_transfers {
        return Some(Text::translatable(
            "multiplayer.disconnect.transfers_disabled",
        ));
    }
    if protocol == PROTOCOL_VERSION {
        return None;
    }
    let key = if protocol < 754 {
        "multiplayer.disconnect.outdated_client"
    } else {
        "multiplayer.disconnect.incompatible"
    };
    Some(Text::translatable(key).arg(VERSION_NAME))
}

/// The frame of a `login_disconnect`, in the format in force.
pub fn disconnect(reason: &Text, compression: Option<usize>) -> Option<Vec<u8>> {
    let reason = McString(reason.to_json().into());
    let packet = Clientbound::LoginDisconnect(LoginDisconnect { reason });
    frame(&packet, compression)
}

/// Waits for the server to have run `deadline` ticks. It sleeps as long as the ticks left
/// take at full speed, then counts again, so that a tick wakes nobody.
pub(super) async fn ticks_reach(ticks: &AtomicU64, deadline: u64) {
    loop {
        let left = deadline.saturating_sub(ticks.load(Ordering::Relaxed));
        if left == 0 {
            return;
        }
        // At most `SLOW_LOGIN_TICKS`.
        sleep(Duration::from_nanos(left * NANOS_PER_TICK as u64)).await;
    }
}

pub(crate) fn offline_uuid(name: &str) -> Uuid {
    name_uuid(format!("OfflinePlayer:{name}").as_bytes())
}

/// The answer to [`Admit`], `None` once the server stops.
type Admission = Option<Result<(), Text>>;

/// `StringUtil.isValidPlayerName`. An empty name passes, as in vanilla.
fn is_valid_name(name: &str) -> bool {
    name.len() <= 16 && name.bytes().all(|b| (33..127).contains(&b))
}

/// Each state of vanilla is one of these fields being set; after `hello`, none but one is.
struct Login<'a> {
    list: &'a ServerList,
    /// `ServerConnectionListener.getSessionId`, shared with the connections now open.
    session: &'a OnceLock<Uuid>,
    /// Set by a valid `hello`.
    name: Option<String>,
    /// `KEY`.
    exchange: Option<KeyExchange>,
    /// `AUTHENTICATING`: the keys, and the hash to verify until the question is asked.
    authenticating: Option<SessionKeys>,
    ask: Option<String>,
    /// `APPLYING_ENCRYPTION`.
    applying: Option<SessionKeys>,
    /// To be put on the stream, right after `options_applied`.
    ciphers: Option<(Decryptor, Encryptor)>,
    /// Who the player is, once known.
    profile: Option<Profile>,
    /// `VERIFYING`: vanilla finishes at its next tick, we once what came with the packet
    /// is read, so that the same packets are refused.
    verifying: bool,
    /// `login_finished` is queued.
    finished: bool,
    /// Vanilla only turns compression on when `login_acknowledged` arrives.
    compression: Option<usize>,
    /// Frames to send.
    out: Vec<u8>,
}

fn illegal(what: &str) -> End {
    End::Fault(format!("java.lang.IllegalStateException: {what}"))
}

impl Login<'_> {
    fn queue(&mut self, packet: &Clientbound) -> Result<(), End> {
        let bytes = frame(packet, self.compression)
            .ok_or_else(|| End::Fault("io.netty.handler.codec.EncoderException".to_owned()))?;
        self.out.extend(bytes);
        Ok(())
    }

    fn receive(&mut self, body: &[u8]) -> Result<(), End> {
        let undecodable =
            |error: &Error| End::Fault(decoder_exception("login", NAMES, body, error, None));
        let packet = Serverbound::decode(body).map_err(|error| undecodable(&error))?;
        match packet {
            Serverbound::Hello(hello) => {
                if self.name.is_some() {
                    return Err(illegal("Unexpected hello packet"));
                }
                // Checked before the name can reach the log.
                if !is_valid_name(&hello.name.0) {
                    return Err(illegal("Invalid characters in username"));
                }
                let name = self.name.insert(hello.name.0.into_owned());
                if self.list.online.is_some() {
                    return self.send_key();
                }
                self.profile = Some(Profile {
                    id: offline_uuid(name),
                    properties: Properties::default(),
                });
                self.verifying = true;
                Ok(())
            }
            Serverbound::LoginAcknowledged(_) => {
                // Before the state is checked, as in `handleLoginAcknowledgement`.
                self.compression = self.list.compression;
                if self.finished {
                    Err(End::Acknowledged)
                } else {
                    Err(illegal("Unexpected login acknowledgement packet"))
                }
            }
            Serverbound::Key(key) => {
                // Vanilla's codec reads the key, before any look at the state.
                if !is_public_key(key.public_key.0) {
                    // Only the name of the packet is in the message.
                    return Err(undecodable(&Error::UnexpectedEnd));
                }
                let (Some(exchange), Some(name)) = (self.exchange.take(), &self.name) else {
                    return Err(illegal("Unexpected key packet"));
                };
                let keys = exchange
                    .finish(key.public_key.0, name, &key.signature)
                    .map_err(|error| {
                        if error == CryptoError::IntegrityMismatch {
                            log::warn!("Signature mismatch, potential tampering detected!");
                        }
                        illegal("Protocol error")
                    })?;
                self.ask = Some(keys.server_hash().to_owned());
                self.authenticating = Some(keys);
                Ok(())
            }
            Serverbound::OptionsApplied(_) => {
                let Some(keys) = self.applying.take() else {
                    return Err(illegal("Unexpected acknowledgement packet"));
                };
                self.ciphers = Some(keys.ciphers());
                self.verifying = true;
                Ok(())
            }
            Serverbound::CustomQueryAnswer(_) | Serverbound::CookieResponse(_) => Err(End::Kick(
                Text::translatable("multiplayer.disconnect.unexpected_query_response"),
            )),
        }
    }

    /// `handleHello` with authentication.
    fn send_key(&mut self) -> Result<(), End> {
        let Some(online) = &self.list.online else {
            return Ok(());
        };
        let exchange = online
            .keys
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .exchange(PROTOCOL_VERSION, true)
            .map_err(|error| {
                log::error!("Cannot start a key exchange: {error:?}");
                End::Fault("java.lang.InternalError".to_owned())
            })?;
        self.queue(&Clientbound::Key(Key {
            salt: exchange.salt(),
            server_id: McString(SERVER_NAME.into()),
            public_key: ByteArray(exchange.public_key()),
            should_authenticate: true,
        }))?;
        self.exchange = Some(exchange);
        Ok(())
    }

    /// The answer of the session service: `applyConnectionEncryption`, or the refusal.
    fn verified(&mut self, verdict: Verdict) -> Result<(), End> {
        let refusal = |key| Err(End::Kick(Text::translatable(key)));
        match verdict {
            Verdict::Joined(profile) => {
                self.profile = Some(profile);
                self.applying = self.authenticating.take();
                self.queue(&Clientbound::ApplyOptions(ApplyOptions {
                    options: OPTION_ENCRYPTION,
                }))
            }
            Verdict::Refused => refusal("multiplayer.disconnect.unverified_username"),
            Verdict::Unavailable => refusal("multiplayer.disconnect.authservers_down"),
        }
    }

    /// The profile as `login_finished` and the next state carry it.
    fn game_profile(&self) -> Option<GameProfile<'static>> {
        let (profile, name) = (self.profile.as_ref()?, self.name.clone()?);
        Some(GameProfile {
            id: profile.id,
            name: McString(name.into()),
            properties: profile.properties.clone(),
        })
    }

    /// `verifyLoginAndFinishConnectionSetup`.
    fn finish(&mut self) -> Result<(), End> {
        let mut options = 0;
        if let Some(threshold) = self.list.compression {
            // It comes from an `i32`.
            let threshold = VarInt(threshold as i32);
            self.queue(&Clientbound::SetupCompression(SetupCompression {
                threshold,
            }))?;
            options = OPTION_COMPRESSION;
        }
        let mut random = [0; 16];
        getrandom::fill(&mut random).map_err(|error| {
            log::error!("Cannot draw a session id: {error}");
            End::Fault("java.lang.InternalError".to_owned())
        })?;
        // A version 4 UUID, as `UUID.randomUUID`.
        let random = u128::from_be_bytes(random) & !(0xf << 76) & !(0x3 << 62);
        let session_id = *self
            .session
            .get_or_init(|| Uuid(random | 0x4 << 76 | 0x2 << 62));
        // Both are set whenever `verifying` is.
        let Some(profile) = self.game_profile() else {
            return Err(illegal("Player not known"));
        };
        self.queue(&Clientbound::LoginFinished(LoginFinished {
            profile,
            session_id,
            options,
        }))?;
        self.finished = true;
        Ok(())
    }
}

/// Runs the login until the connection closes. `decoder` holds what came after the intention.
pub async fn serve<S: AsyncRead + AsyncWrite + Unpin>(
    stream: S,
    mut decoder: FrameDecoder,
    list: Arc<ServerList>,
    session: Arc<OnceLock<Uuid>>,
    mut meter: Meter,
    peer: SocketAddr,
    transferred: bool,
) {
    let ticks = meter.ticks.clone();
    // Ticks of the server, not seconds: a lagging server waits longer, as vanilla.
    let deadline = ticks.load(Ordering::Relaxed) + SLOW_LOGIN_TICKS;
    let slow = ticks_reach(&ticks, deadline);
    tokio::pin!(slow);
    let mut login = Login {
        list: &list,
        session: &session,
        name: None,
        exchange: None,
        authenticating: None,
        ask: None,
        applying: None,
        ciphers: None,
        profile: None,
        verifying: false,
        finished: false,
        compression: None,
        out: Vec::new(),
    };
    let mut stream = Encrypted::new(stream);
    // The question asked to the session service, while it is not answered.
    let mut verification: Option<Pin<Box<dyn Future<Output = Verdict> + Send>>> = None;
    // What the game says of the player, while it has not: `None` if the server stops.
    let mut admission: Option<Pin<Box<dyn Future<Output = Admission> + Send>>> = None;
    let mut buffer = [0; READ_SIZE];
    let mut received = Instant::now();
    let end = 'exchange: loop {
        loop {
            // The client sends nothing compressed before `login_acknowledged`.
            match decoder.next_packet(None) {
                Ok(Some(body)) => {
                    meter.count();
                    if let Err(end) = login.receive(&body) {
                        break 'exchange end;
                    }
                    // What was received before stays as it is, as in Netty's pipeline.
                    if let Some(ciphers) = login.ciphers.take() {
                        stream.enable(ciphers);
                    }
                }
                Ok(None) => break,
                Err(error) => {
                    let fault = decoder_exception("login", NAMES, &[], &error, None);
                    break 'exchange End::Fault(fault);
                }
            }
        }
        if std::mem::take(&mut login.verifying) {
            match (&list.gate, &login.profile) {
                (Gate::Open { requests, .. }, Some(profile)) => {
                    let (reply, answer) = oneshot::channel();
                    let request = Request::Admit(Admit {
                        uuid: profile.id.0,
                        ip: peer.ip(),
                        reply,
                    });
                    let requests = requests.clone();
                    admission = Some(Box::pin(async move {
                        requests.send(request).await.ok()?;
                        answer.await.ok()
                    }));
                }
                // Nobody can enter: there is nothing to check.
                _ => {
                    if let Err(end) = login.finish() {
                        break end;
                    }
                }
            }
        }
        if let (Some(hash), Some(online), Some(name)) =
            (login.ask.take(), &list.online, &login.name)
        {
            let ip = online.prevent_proxy.then(|| peer.ip().to_canonical());
            let sessions = online.sessions.clone();
            verification = Some(Box::pin(sessions.verify(name.clone(), hash, ip)));
        }
        if !login.out.is_empty() && !send(&mut stream, &std::mem::take(&mut login.out)).await {
            break End::Lost(generic_reason("java.io.IOException"));
        }
        if decoder.buffered() > MAX_PENDING {
            let error = "io.netty.handler.codec.TooLongFrameException";
            break End::Fault(error.to_owned());
        }
        tokio::select! {
            biased;
            () = &mut slow => {
                // A mute client times out first, and hears nothing, even if both
                // deadlines have passed by now.
                break if received.elapsed() >= READ_TIMEOUT {
                    End::Lost(Text::translatable("disconnect.timeout"))
                } else {
                    End::Kick(Text::translatable("multiplayer.disconnect.slow_login"))
                };
            }
            verdict = async {
                match &mut verification {
                    Some(verification) => verification.await,
                    None => pending().await,
                }
            } => {
                verification = None;
                if let Err(end) = login.verified(verdict) {
                    break end;
                }
            }
            answer = async {
                match &mut admission {
                    Some(admission) => admission.await,
                    None => pending().await,
                }
            } => {
                admission = None;
                match answer {
                    Some(Ok(())) => {
                        if let Err(end) = login.finish() {
                            break end;
                        }
                    }
                    Some(Err(reason)) => break End::Kick(reason),
                    None => break End::Lost(Text::translatable("disconnect.endOfStream")),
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

    // `getUserName`.
    let address = loggable_address(peer, list.log_ips);
    let user = match &login.name {
        Some(name) => format!("{name} ({address})"),
        None => address,
    };
    let (reason, tell) = match end {
        End::Acknowledged => {
            // The replies queued before it, in the same read.
            let profile = login.game_profile();
            if let Some(profile) = profile
                && send(&mut stream, &login.out).await
            {
                let accepted = Accepted {
                    stream,
                    decoder,
                    compression: login.compression,
                    profile,
                    transferred,
                    peer,
                    list,
                    session,
                    meter,
                };
                // Boxed, or every pending login would carry its state.
                Box::pin(configuration::serve(accepted)).await;
            }
            return;
        }
        End::Kick(reason) => {
            log::info!("Disconnecting {user}: {}", reason.plain());
            (reason, true)
        }
        End::Fault(error) => (generic_reason(&error), true),
        End::Lost(reason) => (reason, false),
    };
    if tell {
        // After `login_finished` the client has left the login state, and vanilla no longer
        // has an encoder for it: only what was already queued goes.
        if !login.finished
            && let Some(packet) = disconnect(&reason, login.compression)
        {
            login.out.extend(packet);
        }
        send(&mut stream, &login.out).await;
    }
    let _ = stream.shutdown().await;
    log::info!("{user} lost connection: {}", reason.plain());
}
