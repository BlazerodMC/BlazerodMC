//! One connection: the legacy ping, then the handshake and the status exchange, as in
//! `LegacyQueryHandler`, `ServerHandshakePacketListenerImpl` and
//! `ServerStatusPacketListenerImpl`. Any error closes the connection, as vanilla does
//! before the login state, where there is no packet to say why.

use std::cell::RefCell;
use std::net::{IpAddr, SocketAddr};
use std::sync::atomic::AtomicU64;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use blazerod_protocol::handshake::{self, ClientIntent};
use blazerod_protocol::legacy::LegacyPing;
use blazerod_protocol::ping::PongResponse;
use blazerod_protocol::{
    Encode, Error, FrameDecoder, FrameEncoder, MAX_UNCOMPRESSED_LENGTH, Reader, Uuid, VERSION_NAME,
    status,
};
use blazerod_text::Text;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::time::timeout;

use super::login;
use super::rate::Meter;
use super::status::ServerList;

/// `ReadTimeoutHandler(30)`: time without a single byte received.
pub(super) const READ_TIMEOUT: Duration = Duration::from_secs(30);
/// Netty's first read, the only one the legacy handler looks at.
pub(super) const READ_SIZE: usize = 2048;
/// Bytes of an unfinished frame from which the connection is closed before the login
/// state, which has its own limit. The largest packet
/// before login, an intention with a 1024 character host, takes less than 3100. Vanilla
/// waits for up to 2 MiB before failing to decode it: stopping early bounds the memory.
const MAX_PENDING: usize = 4096;
/// Time left to a client to close after its last message.
const LINGER: Duration = Duration::from_secs(5);

enum State {
    Handshake,
    Status { requested: bool },
}

/// Returns, and so closes the connection, on the first reason vanilla would close it.
pub async fn serve(
    mut stream: TcpStream,
    peer: SocketAddr,
    list: Arc<ServerList>,
    session: Arc<OnceLock<Uuid>>,
    ticks: Arc<AtomicU64>,
) {
    let mut buffer = [0; READ_SIZE];
    let mut decoder = FrameDecoder::default();
    let mut state = State::Handshake;
    let mut first = list.legacy;
    let mut meter = Meter::new(list.rate_limit, ticks.clone());
    loop {
        let read = timeout(READ_TIMEOUT, stream.read(&mut buffer)).await;
        let Ok(Ok(length @ 1..)) = read else {
            return;
        };
        let received = &buffer[..length];
        // A first read that is not a legacy ping goes on to the decoder untouched.
        if std::mem::take(&mut first)
            && let Some(ping) = LegacyPing::parse(received)
        {
            let host = match &ping {
                LegacyPing::V1_6 { host, .. } => host,
                LegacyPing::Beta | LegacyPing::V1_4 => "",
            };
            // Vanilla lets an undecodable host go on to the decoder.
            if let Some(accepted) = accepts(&list.allowed_connection_ids, host) {
                let online = list
                    .status
                    .borrow()
                    .as_ref()
                    .map_or(0, |status| status.online);
                let online = i32::try_from(online).unwrap_or(i32::MAX);
                let response = ping.response(&list.motd, VERSION_NAME, online, list.max_players);
                if let (true, Ok(response)) = (accepted, response) {
                    send(&mut stream, &response).await;
                }
                return;
            }
        }
        decoder.push(received);
        loop {
            let body = match decoder.next_packet(None) {
                Ok(Some(body)) => body,
                Ok(None) => break,
                Err(_) => return,
            };
            meter.count();
            match state {
                State::Handshake => {
                    let Ok(handshake::Serverbound::Intention(intention)) =
                        handshake::Serverbound::decode(&body)
                    else {
                        return;
                    };
                    let allowed = &list.allowed_connection_ids;
                    if accepts(allowed, &intention.host_name.0) != Some(true) {
                        return;
                    }
                    let transfer = intention.intent == ClientIntent::Transfer;
                    if intention.intent == ClientIntent::Status {
                        if list.status.borrow().is_none() {
                            return;
                        }
                        state = State::Status { requested: false };
                        continue;
                    }
                    let protocol = intention.protocol_version.0;
                    if let Some(reason) = login::refusal(&list, protocol, transfer) {
                        if let Some(packet) = login::disconnect(&reason, None) {
                            send(&mut stream, &packet).await;
                        }
                        return;
                    }
                    drop(body);
                    return login::serve(stream, decoder, list, session, meter, peer, transfer)
                        .await;
                }
                State::Status { requested } => match status::Serverbound::decode(&body) {
                    Ok(status::Serverbound::StatusRequest(_)) if !requested => {
                        // Empty when the status is too long to be sent.
                        let response = list.status.borrow().as_ref().map(|s| s.response.clone());
                        let response = response.unwrap_or_default();
                        if response.is_empty() || !send(&mut stream, &response).await {
                            return;
                        }
                        state = State::Status { requested: true };
                    }
                    Ok(status::Serverbound::PingRequest(ping)) => {
                        let pong = PongResponse { time: ping.time };
                        let pong = status::Clientbound::PongResponse(pong);
                        if let Some(frame) = frame(&pong, None) {
                            send(&mut stream, &frame).await;
                        }
                        return;
                    }
                    // A second request, or a packet that does not decode.
                    _ => return,
                },
            }
        }
        if decoder.buffered() > MAX_PENDING {
            return;
        }
    }
}

/// `ServerConnectionListener`'s `acceptsConnection` with `allowed-connection-ids`: whether
/// the `_id` property of the host name, `host?_id=x&..`, is one of them. `None` when a
/// property cannot be decoded, which vanilla only finds out with a non empty list.
fn accepts(allowed: &str, host: &str) -> Option<bool> {
    if allowed.is_empty() {
        return Some(true);
    }
    let mut id = None;
    let properties = host
        .split_once('?')
        .map_or("", |(_, properties)| properties);
    for property in properties.split('&') {
        let (key, value) = property.split_once('=').unwrap_or((property, ""));
        let (key, value) = (url_decode(key)?, url_decode(value)?);
        if key == "_id" {
            id = Some(value);
        }
    }
    let mut allowed = allowed.split(',').map(str::trim).filter(|s| !s.is_empty());
    Some(id.is_some_and(|id| allowed.any(|allowed| allowed == id)))
}

/// Java's `URLDecoder.decode` in UTF-8.
fn url_decode(text: &str) -> Option<String> {
    let mut bytes = text.bytes();
    let mut decoded = Vec::with_capacity(text.len());
    while let Some(byte) = bytes.next() {
        decoded.push(match byte {
            b'+' => b' ',
            b'%' => {
                let digits = [bytes.next()?, bytes.next()?];
                u8::from_str_radix(std::str::from_utf8(&digits).ok()?, 16).ok()?
            }
            byte => byte,
        });
    }
    Some(String::from_utf8_lossy(&decoded).into_owned())
}

/// `Connection.getLoggableAddress`, written as Java's `InetSocketAddress.toString`.
pub(super) fn loggable_address(address: SocketAddr, log_ips: bool) -> String {
    if !log_ips {
        return "IP hidden".to_owned();
    }
    let port = address.port();
    // A dual stack socket sees IPv4 clients as mapped addresses, which Java unmaps.
    match address.ip().to_canonical() {
        IpAddr::V4(ip) => format!("/{ip}:{port}"),
        IpAddr::V6(ip) => {
            let groups = ip.segments().map(|group| format!("{group:x}"));
            format!("/[{}]:{port}", groups.join(":"))
        }
    }
}

thread_local! {
    /// One compressor per network thread rather than per connection (#272).
    static ENCODER: RefCell<FrameEncoder> = RefCell::default();
}

/// Appends the frame of a packet, identifier included in `body`.
pub(super) fn frame_body(
    body: &[u8],
    compression: Option<usize>,
    out: &mut Vec<u8>,
) -> Result<(), Error> {
    ENCODER.with_borrow_mut(|encoder| encoder.encode(body, compression, out))
}

/// The frame of a packet.
pub(super) fn frame(packet: &impl Encode, compression: Option<usize>) -> Option<Vec<u8>> {
    let mut body = Vec::new();
    packet.encode(&mut body).ok()?;
    let mut frame = Vec::new();
    frame_body(&body, compression, &mut frame).ok()?;
    Some(frame)
}

/// Whether the bytes left, giving up on a client that does not read them.
pub(super) async fn send(stream: &mut (impl AsyncWrite + Unpin), bytes: &[u8]) -> bool {
    // The flush sends what an encrypted stream has not yet.
    let write = async {
        stream.write_all(bytes).await?;
        stream.flush().await
    };
    matches!(timeout(READ_TIMEOUT, write).await, Ok(Ok(())))
}

/// Sends the last message of a connection, then reads until the client closes: closing
/// with bytes unread would reset the connection, and could lose the message.
pub(super) async fn close(mut stream: impl AsyncRead + AsyncWrite + Unpin, last: Option<Vec<u8>>) {
    let Some(last) = last else {
        // An encrypted stream still has bytes to write, which the client may not read.
        let _ = timeout(LINGER, stream.shutdown()).await;
        return;
    };
    if !send(&mut stream, &last).await {
        return;
    }
    let _ = timeout(LINGER, stream.shutdown()).await;
    let mut buffer = [0; READ_SIZE];
    let drain = async { while matches!(stream.read(&mut buffer).await, Ok(1..)) {} };
    let _ = timeout(LINGER, drain).await;
}

/// `disconnect.genericReason` for an exception.
pub(super) fn generic_reason(error: &str) -> Text {
    Text::translatable("disconnect.genericReason").arg(format!("Internal Exception: {error}"))
}

/// The network NBT of a text component, as the `disconnect` packets carry it.
pub(super) fn disconnect_reason(reason: &Text) -> Option<Vec<u8>> {
    let mut nbt = Vec::new();
    blazerod_nbt::write_network(Some(&reason.to_nbt()), &mut nbt).ok()?;
    Some(nbt)
}

/// `UUID.toString`.
pub fn hyphenated(id: Uuid) -> String {
    let id = format!("{:032x}", id.0);
    let parts = [&id[..8], &id[8..12], &id[12..16], &id[16..20], &id[20..]];
    parts.join("-")
}

/// What vanilla would say of a frame or a packet of `state` that does not decode. `body`
/// is the packet, if the frame was read, and `names` those of the state's packets. Our own
/// detail only goes to the debug log.
pub(super) fn decoder_exception(
    state: &str,
    names: &[&str],
    body: &[u8],
    error: &Error,
    compression: Option<usize>,
) -> String {
    log::debug!("Cannot decode a {state} packet: {error:?}");
    let decoder = "io.netty.handler.codec.DecoderException";
    let corrupted = "io.netty.handler.codec.CorruptedFrameException";
    let badly = "Badly compressed packet -";
    let id = Reader::new(body).var_int().ok();
    let name = id.and_then(|id| names.get(usize::try_from(id).ok()?));
    match (error, name) {
        (Error::EmptyFrame, _) => format!("{corrupted}: Frame length cannot be zero"),
        (Error::FrameLengthTooWide, _) => format!("{corrupted}: length wider than 21-bit"),
        (Error::UnknownPacket(id), _) => format!("{decoder}: Received unknown packet id {id}"),
        // The packet id itself: `VarInt.read` throws before a packet is chosen.
        (Error::VarIntTooBig, None) => {
            format!("{decoder}: java.lang.RuntimeException: VarInt too big")
        }
        // Without zlib's own message, not carried by `Error::Zlib`.
        (Error::Zlib, _) => format!("{decoder}: java.util.zip.DataFormatException"),
        (Error::BelowThreshold(size), _) => format!(
            "{decoder}: {badly} size of {size} is below server threshold of {}",
            compression.unwrap_or_default()
        ),
        (Error::TooLong { len, max }, None) if *max == MAX_UNCOMPRESSED_LENGTH => {
            format!("{decoder}: {badly} size of {len} is larger than protocol maximum of {max}")
        }
        (Error::SizeMismatch { declared, actual }, _) => format!(
            "{decoder}: {badly} actual length of uncompressed payload {actual} is does not \
             match declared size {declared}"
        ),
        (Error::TrailingBytes(extra), Some(name)) => {
            // The Java class of the packet: `Serverbound<Name>Packet`, but for the four
            // nested in `ServerboundMovePlayerPacket` and for two others.
            let words: String = name
                .trim_start_matches("minecraft:")
                .split('_')
                .flat_map(|word| {
                    let mut letters = word.chars();
                    let first = letters.next().map(|c| c.to_ascii_uppercase());
                    first.into_iter().chain(letters)
                })
                .collect();
            let class = match words.strip_prefix("MovePlayer") {
                Some(nested) => nested.to_owned(),
                None if words == "SelectKnownPacks" => format!("Serverbound{words}"),
                None if words == "BundleItemSelected" => {
                    "ServerboundSelectBundleItemPacket".to_owned()
                }
                None => format!("Serverbound{words}Packet"),
            };
            format!(
                "{decoder}: java.io.IOException: Packet {state}/serverbound/{name} \
                 ({class}) was larger than I expected, found {extra} bytes \
                 extra whilst reading packet serverbound/{name}"
            )
        }
        (_, Some(name)) => format!("{decoder}: Failed to decode packet 'serverbound/{name}'"),
        (_, None) => decoder.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn connection_ids_are_read_from_the_host_name() {
        for (allowed, host) in [
            ("", "%"),
            ("a", "h?_id=a"),
            ("x, a ,y", "h?_o=b%3A1&_id=a"),
            ("a b&c", "h?_id=a+b%26c"),
            ("a", "h?_id=b&_id=a"),
        ] {
            assert_eq!(accepts(allowed, host), Some(true), "{allowed} {host}");
        }
        for (allowed, host) in [
            ("a", ""),
            ("a", "a"),
            ("a", "h?_id=A"),
            ("a", "h?id=a"),
            ("a", "h?_id=a&_id=b"),
            ("a", "h?_id=a%20"),
            (",", "h?_id="),
        ] {
            assert_eq!(accepts(allowed, host), Some(false), "{allowed} {host}");
        }
        for host in ["h?_id=%", "h?_id=%2", "h?_id=%zz", "h?_id=a&x=%\u{e9}"] {
            assert_eq!(accepts("a", host), None, "{host}");
        }
    }

    #[test]
    fn addresses_are_written_as_java_does_or_hidden() {
        for (address, expected) in [
            ("127.0.0.1:5", "/127.0.0.1:5"),
            ("[::ffff:10.0.0.1]:6", "/10.0.0.1:6"),
            ("[::1]:7", "/[0:0:0:0:0:0:0:1]:7"),
        ] {
            let address: SocketAddr = address.parse().unwrap();
            assert_eq!(loggable_address(address, true), expected);
            assert_eq!(loggable_address(address, false), "IP hidden");
        }
    }

    /// Printed by `PacketDecoder` of the 26.4.1 server jar, given a byte too many.
    #[test]
    fn a_packet_too_long_is_named_after_its_java_class() {
        use blazerod_data::packets::play::serverbound::NAMES;
        for (name, class) in [
            ("move_player_pos", "Pos"),
            ("move_player_pos_rot", "PosRot"),
            ("move_player_rot", "Rot"),
            ("move_player_status_only", "StatusOnly"),
            ("bundle_item_selected", "ServerboundSelectBundleItemPacket"),
            ("keep_alive", "ServerboundKeepAlivePacket"),
            (
                "accept_teleportation",
                "ServerboundAcceptTeleportationPacket",
            ),
        ] {
            let name = format!("minecraft:{name}");
            let id = NAMES.iter().position(|n| *n == name).unwrap();
            let body = [u8::try_from(id).unwrap()];
            let error = Error::TrailingBytes(1);
            let expected = format!(
                "io.netty.handler.codec.DecoderException: java.io.IOException: Packet \
                 play/serverbound/{name} ({class}) was larger than I expected, found 1 bytes \
                 extra whilst reading packet serverbound/{name}"
            );
            assert_eq!(
                decoder_exception("play", NAMES, &body, &error, None),
                expected
            );
        }
    }

    /// The clock is paused: tokio moves it on to the deadline by itself.
    #[tokio::test(start_paused = true)]
    async fn a_client_that_does_not_read_is_given_up() {
        let (mut ours, _theirs) = tokio::io::duplex(16);
        let started = tokio::time::Instant::now();
        assert!(!send(&mut ours, &[0; 17]).await);
        assert_eq!(started.elapsed(), READ_TIMEOUT);
    }
}
