use crate::bridge::Outbox;
use blazerod_protocol::List;
use blazerod_protocol::play::serverbound::{ArgumentSignature, ChatCommandSigned};
use std::net::SocketAddr;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use blazerod_data::Item;
use blazerod_protocol::common::serverbound::{ChatVisibility, MainHand, ParticleStatus};
use blazerod_protocol::cookie::CookieResponse;
use blazerod_protocol::ping::PingRequest;
use blazerod_protocol::play::LpVec3;
use blazerod_protocol::play::clientbound::SignSide;
use blazerod_protocol::play::item::UntrustedStack;
use blazerod_protocol::play::serverbound::SignUpdate;
use blazerod_protocol::play::serverbound::{
    ClientTickEnd, Interact, InteractionHand, Punch, SetCreativeModeSlot, UseItem,
};
use blazerod_protocol::profile::GameProfile;
use blazerod_protocol::{BlockPos, McString};
use blazerod_protocol::{Encode, FrameEncoder, Identifier, VarInt};
use tokio::io::{AsyncWriteExt, DuplexStream, duplex};
use tokio::task::JoinHandle;
use tokio::time::{sleep, timeout};

use super::super::connection::frame;
use super::*;
use crate::bridge::{Gate, INBOX, OUTBOUND_LIMIT};

/// The play state on an in-memory stream, the test being the client and the tick. The clock
/// is paused: tokio moves it on when every task waits.
struct Play {
    client: DuplexStream,
    decoder: FrameDecoder,
    inbox: mpsc::Receiver<Inbound>,
    outbox: Option<crate::bridge::Outbox>,
    serve: JoinHandle<()>,
    started: Instant,
}

impl Play {
    async fn start(capacity: usize) -> Self {
        Self::with_meter(capacity, Meter::default()).await
    }

    async fn with_meter(capacity: usize, meter: Meter) -> Self {
        let (server, client) = duplex(capacity);
        let mut list = ServerList::for_test();
        let (requests, _) = mpsc::channel(1);
        list.gate = Gate::Open { requests };
        let (inbox, mut received) = mpsc::channel(INBOX);
        let joining = Joining {
            stream: server,
            decoder: FrameDecoder::default(),
            compression: None,
            profile: GameProfile {
                id: Uuid(1),
                name: McString("a".into()),
                properties: Default::default(),
            },
            client: ClientInformation {
                language: McString("en_us".into()),
                view_distance: 2,
                chat_visibility: ChatVisibility::Full,
                chat_colors: true,
                model_customisation: 0,
                main_hand: MainHand::Right,
                text_filtering: false,
                allows_listing: true,
                particle_status: ParticleStatus::All,
            },
            latency: 0,
            transferred: false,
            peer: SocketAddr::from(([127, 0, 0, 1], 1)),
            list: Arc::new(list),
            session: Arc::default(),
            inbox,
            meter,
        };
        let serve = tokio::spawn(super::serve(joining));
        let Some(Inbound::Join(join)) = received.recv().await else {
            panic!("no join");
        };
        Self {
            client,
            decoder: FrameDecoder::default(),
            inbox: received,
            outbox: Some(join.outbox),
            serve,
            started: Instant::now(),
        }
    }

    async fn send(&mut self, packet: &impl Encode) {
        let bytes = frame(packet, None).unwrap();
        self.client.write_all(&bytes).await.unwrap();
    }

    fn push(&mut self, batch: Vec<ToClient>) {
        if !self
            .outbox
            .as_mut()
            .is_some_and(|outbox| outbox.send(batch))
        {
            self.outbox = None;
        }
    }

    /// The next packet, `None` once the server has closed.
    async fn next(&mut self) -> Option<Vec<u8>> {
        let mut buffer = [0; 4096];
        loop {
            if let Some(body) = self.decoder.next_packet(None).unwrap() {
                return Some(body.into_owned());
            }
            let length = self.client.read(&mut buffer).await.unwrap();
            if length == 0 {
                return None;
            }
            self.decoder.push(&buffer[..length]);
        }
    }

    /// The next input the tick gets, `None` once the player has left.
    async fn input(&mut self) -> Option<Input> {
        match self.inbox.recv().await? {
            Inbound::Input(input) => Some(input),
            Inbound::Heavy(input, _) => Some(input),
            Inbound::Join(_) => panic!("joined twice"),
        }
    }

    fn elapsed(&self) -> u64 {
        self.started.elapsed().as_secs()
    }
}

fn keep_alive_id(body: &[u8]) -> i64 {
    let Ok(Clientbound::KeepAlive(packet)) = Clientbound::decode(body) else {
        panic!("not a keep alive: {body:?}");
    };
    packet.id
}

fn assert_kicked(body: &[u8], key: &str) {
    let Ok(Clientbound::Disconnect(packet)) = Clientbound::decode(body) else {
        panic!("not a disconnect: {body:?}");
    };
    let reason = String::from_utf8_lossy(packet.reason.0);
    assert!(reason.contains(key), "{reason}");
}

fn answer(id: i64) -> Serverbound<'static> {
    Serverbound::KeepAlive(KeepAlive { id })
}

#[tokio::test(start_paused = true)]
async fn a_mute_client_leaves_after_30_seconds() {
    let mut play = Play::start(4096).await;
    keep_alive_id(&play.next().await.unwrap());
    assert_eq!(play.elapsed(), 15);
    assert!(play.input().await.is_none());
    assert_eq!(play.elapsed(), 30);
    assert_eq!(play.next().await, None);
}

#[tokio::test(start_paused = true)]
async fn an_answered_keep_alive_gives_a_latency_and_a_wrong_one_kicks() {
    let mut play = Play::start(4096).await;
    let id = keep_alive_id(&play.next().await.unwrap());
    sleep(Duration::from_secs(2)).await;
    play.send(&answer(id)).await;
    assert!(matches!(play.input().await, Some(Input::Latency(500))));
    play.send(&answer(id)).await;
    assert_kicked(&play.next().await.unwrap(), "disconnect.timeout");
    assert!(play.input().await.is_none());
}

#[tokio::test(start_paused = true)]
async fn a_client_that_does_not_read_is_given_up() {
    let mut play = Play::start(64).await;
    play.push(vec![ToClient::Game(Out::Packet(vec![1; 1024].into()))]);
    assert!(play.input().await.is_none());
    assert_eq!(play.elapsed(), 30);
}

/// Without waiting for the write timeout.
#[tokio::test(start_paused = true)]
async fn too_much_waiting_for_a_client_drops_it_at_once() {
    let mut play = Play::start(64).await;
    let big = || vec![ToClient::Game(Out::Packet(vec![1; 1024].into()))];
    play.push(big());
    sleep(Duration::from_secs(1)).await;
    let flood = vec![1; OUTBOUND_LIMIT].into();
    play.push(vec![ToClient::Game(Out::Packet(flood))]);
    assert!(play.outbox.is_none());
    assert!(play.input().await.is_none());
    assert_eq!(play.elapsed(), 1);
}

/// A full inbox stops the reading: nothing is lost, and the time it takes is not the
/// client's.
#[tokio::test(start_paused = true)]
async fn a_full_inbox_holds_the_client_back() {
    let mut play = Play::start(1 << 20).await;
    for _ in 0..INBOX + 50 {
        play.send(&Serverbound::ClientTickEnd(ClientTickEnd {}))
            .await;
    }
    sleep(Duration::from_secs(14)).await;
    for _ in 0..INBOX + 50 {
        let input = timeout(Duration::from_secs(1), play.input()).await;
        assert!(matches!(input, Ok(Some(Input::TickEnd))));
    }
    assert!(!play.serve.is_finished());
}

/// The tick lets go of the queue while the client is still reading it.
#[tokio::test(start_paused = true)]
async fn nothing_is_read_while_a_heavy_stack_waits_for_the_tick() {
    let mut play = Play::start(1 << 20).await;
    // A byte array of 5000 bytes in `custom_data`.
    let mut data = vec![10, 7, 0, 1, b'a', 0, 0, 0x13, 0x88];
    data.resize(data.len() + 5001, 0);
    let mut components = vec![0];
    VarInt(data.len() as i32).encode(&mut components).unwrap();
    components.extend(data);
    play.send(&Serverbound::SetCreativeModeSlot(SetCreativeModeSlot {
        slot: 36,
        item: UntrustedStack {
            count: 1,
            item: Item::from_name("minecraft:stone").unwrap(),
            added: 1,
            removed: 0,
            components: &components,
        },
    }))
    .await;
    play.send(&Serverbound::ClientTickEnd(ClientTickEnd {}))
        .await;
    let Some(Inbound::Heavy(Input::CreativeSlot(36, _), done)) = play.inbox.recv().await else {
        panic!("not the stack");
    };
    let next = timeout(Duration::from_secs(1), play.inbox.recv()).await;
    assert!(next.is_err(), "read before the tick was done");
    drop(done);
    assert!(matches!(
        play.inbox.recv().await,
        Some(Inbound::Input(Input::TickEnd))
    ));
}

#[tokio::test(start_paused = true)]
async fn what_was_queued_is_sent_once_the_tick_is_done_with_the_client() {
    let mut play = Play::start(64).await;
    let big = |byte| ToClient::Game(Out::Packet(vec![byte; 1024].into()));
    play.push(vec![big(1)]);
    play.push(vec![
        big(2),
        ToClient::Disconnect(Text::translatable("multiplayer.disconnect.server_shutdown")),
    ]);
    play.outbox = None;
    assert_eq!(play.next().await.unwrap(), [1; 1024]);
    assert_eq!(play.next().await.unwrap(), [2; 1024]);
    assert_kicked(&play.next().await.unwrap(), "server_shutdown");
    assert_eq!(play.next().await, None);
}

/// Both sides write at once, and neither waits for the other.
#[tokio::test(start_paused = true)]
async fn a_client_is_heard_while_a_write_to_it_waits() {
    let mut play = Play::start(64).await;
    let keep_alive = keep_alive_id(&play.next().await.unwrap());
    play.push(vec![ToClient::Game(Out::Packet(vec![1; 4096].into()))]);
    for _ in 0..50 {
        play.send(&Serverbound::ClientTickEnd(ClientTickEnd {}))
            .await;
    }
    play.send(&answer(keep_alive)).await;
    for _ in 0..50 {
        assert!(matches!(play.input().await, Some(Input::TickEnd)));
    }
    assert!(matches!(play.input().await, Some(Input::Latency(0))));
    assert_eq!(play.elapsed(), 15);
    // Its answer counts: the next check, while the write still waits, does not kick.
    sleep(Duration::from_secs(20)).await;
    assert_eq!(play.next().await.unwrap(), [1; 4096]);
    let keep_alive = keep_alive_id(&play.next().await.unwrap());
    play.send(&answer(keep_alive)).await;
    assert!(matches!(play.input().await, Some(Input::Latency(_))));
}

/// What had already gone of the frame being written does not go again.
#[tokio::test(start_paused = true)]
async fn a_kick_during_a_write_leaves_the_stream_whole() {
    let mut play = Play::start(64).await;
    play.push(vec![ToClient::Game(Out::Packet(vec![1; 4096].into()))]);
    sleep(Duration::from_secs(1)).await;
    let mut unknown = Vec::new();
    FrameEncoder::default()
        .encode(&[0x7f], None, &mut unknown)
        .unwrap();
    play.client.write_all(&unknown).await.unwrap();
    assert_eq!(play.next().await.unwrap(), [1; 4096]);
    assert_kicked(&play.next().await.unwrap(), "DecoderException");
}

/// Pings cost the server memory while the client does not read the pongs.
#[tokio::test(start_paused = true)]
async fn unread_answers_are_bounded() {
    let mut play = Play::start(64).await;
    play.push(vec![ToClient::Game(Out::Packet(vec![1; 1024].into()))]);
    let ping = frame(&Serverbound::PingRequest(PingRequest { time: 3 }), None).unwrap();
    for _ in 0..REPLY_LIMIT / 10 + 100 {
        if play.client.write_all(&ping).await.is_err() {
            break;
        }
    }
    assert!(play.input().await.is_none());
    assert_eq!(play.elapsed(), 0);
}

#[tokio::test(start_paused = true)]
async fn the_last_message_follows_what_was_queued() {
    let mut play = Play::start(4096).await;
    let time = Clientbound::PongResponse(PongResponse { time: 3 });
    let mut body = Vec::new();
    time.encode(&mut body).unwrap();
    play.push(vec![
        ToClient::Game(Out::Packet(body.clone().into())),
        ToClient::Disconnect(Text::translatable("multiplayer.disconnect.server_shutdown")),
    ]);
    assert_eq!(play.next().await.unwrap(), body);
    assert_kicked(&play.next().await.unwrap(), "server_shutdown");
}

#[tokio::test(start_paused = true)]
async fn what_vanilla_answers_or_refuses_on_the_network_thread() {
    let mut play = Play::start(4096).await;
    play.send(&Serverbound::PingRequest(PingRequest { time: 3 }))
        .await;
    let pong = play.next().await.unwrap();
    assert!(matches!(
        Clientbound::decode(&pong),
        Ok(Clientbound::PongResponse(_))
    ));
    // A cookie nobody asked for, after what is ignored.
    play.send(&Serverbound::Punch(Punch {})).await;
    play.send(&Serverbound::CookieResponse(CookieResponse {
        key: Identifier::parse("a:b").unwrap(),
        payload: None,
    }))
    .await;
    assert_kicked(&play.next().await.unwrap(), "unexpected_query_response");
}

#[tokio::test(start_paused = true)]
async fn an_unknown_packet_is_refused() {
    let mut play = Play::start(4096).await;
    // A known packet nothing handles yet is ignored, an unknown id is not.
    play.send(&Serverbound::Punch(Punch {})).await;
    let mut unknown = Vec::new();
    FrameEncoder::default()
        .encode(&[0x7f], None, &mut unknown)
        .unwrap();
    play.client.write_all(&unknown).await.unwrap();
    assert_kicked(&play.next().await.unwrap(), "DecoderException");
}

#[tokio::test(start_paused = true)]
async fn a_client_over_the_rate_limit_is_put_out() {
    let ticks = Arc::new(AtomicU64::new(0));
    let mut play = Play::with_meter(65536, Meter::new(10, ticks.clone())).await;
    // A quarter of 41 is over 10 packets a second.
    for _ in 0..41 {
        play.send(&Serverbound::Punch(Punch {})).await;
    }
    sleep(Duration::from_millis(10)).await;
    ticks.fetch_add(1, Ordering::Relaxed);
    assert_kicked(
        &play.next().await.unwrap(),
        "disconnect.exceeded_packet_rate",
    );
    assert_eq!(play.next().await, None);
    assert_eq!(play.elapsed(), 0);
}

/// Vanilla stops reading after a disconnection: here what follows is read, and ignored.
#[tokio::test(start_paused = true)]
async fn nothing_after_a_kick_reaches_the_tick() {
    let mut play = Play::start(4096).await;
    let punch = frame(&Serverbound::Punch(Punch {}), None).unwrap();
    let mut bytes = frame(&answer(1), None).unwrap();
    bytes.extend(&punch);
    play.client.write_all(&bytes).await.unwrap();
    assert_kicked(&play.next().await.unwrap(), "disconnect.timeout");
    play.client.write_all(&punch).await.unwrap();
    assert!(play.input().await.is_none());
}

/// A connection nothing runs yet, what the tick writes to it, and the client's end.
fn idle() -> (Connection<DuplexStream>, Outbox, DuplexStream) {
    let (server, client) = duplex(4 * 1024 * 1024);
    let (reader, writer) = io::split(server);
    let (outbox, queue, overflow) = outbound();
    let (inbox, _) = mpsc::channel(INBOX);
    let connection = Connection {
        reader,
        writer,
        compression: None,
        pack_required: false,
        inbox,
        queue,
        overflow,
        alive: KeepAliveState::new(0),
        meter: Default::default(),
        started: Instant::now(),
        stalled: None,
        sessions: ServerList::for_test().sessions,
        player: 0,
        name: String::new(),
        chat_key: None,
        chain: None,
        last_seen: Default::default(),
        signatures: Default::default(),
        hidden_chat: false,
        handled: None,
        out: Vec::new(),
        sent: 0,
        replies: 0,
        framed: 0,
    };
    (connection, outbox, client)
}

#[test]
fn a_client_which_acknowledges_nothing_is_kicked_past_4096_signed_messages() {
    let (mut connection, ..) = idle();
    let mut send = |i: u32| {
        let mut signature = Box::new([0; 256]);
        signature[..4].copy_from_slice(&i.to_le_bytes());
        let message = Out::Signed(vec![0].into(), signature);
        connection.take(vec![ToClient::Game(message)])
    };
    // The window of twenty comes on top of what waits behind it.
    for i in 0..4096 - 20 {
        assert!(send(i).is_ok());
    }
    let Err(End::Kick(reason)) = send(4096) else {
        panic!("not kicked");
    };
    let expected = Text::translatable("multiplayer.disconnect.too_many_pending_chats");
    assert_eq!(reason, expected);
}

fn signed_command<'a>(command: &'a str, argument: Option<&'a str>) -> ChatCommandSigned<'a> {
    let signature = |name: &'a str| ArgumentSignature {
        name: McString(name.into()),
        signature: [1; 256],
    };
    ChatCommandSigned {
        command: McString(command.into()),
        timestamp: 0,
        salt: 0,
        signatures: List(argument.map(signature).into_iter().collect()),
        offset: VarInt(0),
        acknowledged: [0; 3],
        checksum: 0,
    }
}

/// `collectSignedArguments`: with a chat session, `say` is signed or not run, and a
/// signature of anything else breaks the chain.
#[test]
fn signed_commands_must_sign_exactly_what_a_client_signs() {
    let (mut connection, ..) = idle();
    let run = |connection: &mut Connection<_>, command, argument| {
        connection.signed_command(signed_command(command, argument), &[])
    };
    // Without a session, the tick decides.
    let input = run(&mut connection, "say hi", None);
    assert!(matches!(input, Input::SignedCommand(c) if c == "say hi"));

    let key = ChatKey {
        session_id: 1,
        expires_at: i64::MAX,
        public_key: Vec::new(),
        key_signature: Vec::new(),
    };
    connection.chain = Some(Chain::new(0, &key));
    let input = run(&mut connection, "say hi", None);
    assert!(matches!(
        input,
        Input::RefusedCommand("chat.disabled.missingProfileKey")
    ));
    // A command with nothing to sign does not need one.
    let input = run(&mut connection, "list", None);
    assert!(matches!(input, Input::SignedCommand(_)));
    let mismatch = "chat.disabled.invalid_command_signature";
    for (command, argument) in [("list", "message"), ("say hi", "target")] {
        connection.chain = Some(Chain::new(0, &key));
        let input = run(&mut connection, command, Some(argument));
        assert!(matches!(input, Input::RefusedCommand(reason) if reason == mismatch));
        let input = run(&mut connection, "say hi", Some("message"));
        assert!(matches!(
            input,
            Input::RefusedCommand("chat.disabled.chain_broken")
        ));
    }
}

/// A batch of chunks must not stay for as long as the player does.
#[tokio::test(start_paused = true)]
async fn the_buffer_of_a_large_batch_is_given_back() {
    let (mut connection, mut outbox, mut client) = idle();
    let body: Vec<u8> = vec![1; 1_000_000];
    assert!(outbox.send(vec![ToClient::Game(Out::Packet(body.into()))]));
    let run = connection.exchange(FrameDecoder::default());
    assert!(timeout(Duration::from_secs(1), run).await.is_err());
    assert!(connection.out.capacity() <= blazerod_protocol::KEPT_CAPACITY);
    let mut wire = vec![0; 1_000_003];
    client.read_exact(&mut wire).await.unwrap();
}

#[tokio::test]
async fn unread_packets_that_are_an_action_reach_the_tick() {
    let mut play = Play::start(4096).await;
    // `chat_ack` is read by nothing and is no action.
    for name in ["chat_ack", "spectator_action"] {
        let id = id_named(name);
        play.client.write_all(&unread(id)).await.unwrap();
    }
    let read = play.input().await;
    assert!(matches!(
        read,
        Some(Input::Unread("minecraft:spectator_action"))
    ));
}

/// A packet the server does not read: only its identifier counts.
fn unread(id: i32) -> Vec<u8> {
    let mut framed = Vec::new();
    FrameEncoder::default()
        .encode(&[id as u8, 0], None, &mut framed)
        .unwrap();
    framed
}

fn id_named(name: &str) -> i32 {
    let name = format!("minecraft:{name}");
    NAMES.iter().position(|&n| n == name).unwrap() as i32
}

#[test]
fn an_interaction_carries_its_target_and_its_hand() {
    for (hand, off) in [
        (InteractionHand::MainHand, false),
        (InteractionHand::OffHand, true),
    ] {
        let used = Serverbound::Interact(Interact {
            entity_id: VarInt(41),
            hand,
            location: LpVec3::default(),
            using_secondary_action: false,
        });
        assert!(matches!(
            input(used),
            Some(Input::Interact { target: 41, offhand, .. }) if offhand == off
        ));
    }
}

#[test]
fn predicted_actions_carry_what_the_game_checks() {
    let used = Serverbound::UseItem(UseItem {
        hand: InteractionHand::OffHand,
        sequence: VarInt(9),
        y_rot: 0.0,
        x_rot: 0.0,
    });
    let read = input(used);
    assert!(matches!(
        read,
        Some(Input::UseItem {
            sequence: 9,
            offhand: true,
            rotation: [0.0, 0.0],
        })
    ));
}

#[test]
fn a_sign_s_text_reaches_the_game_as_it_was_sent() {
    for (side, front) in [(SignSide::Front, true), (SignSide::Back, false)] {
        let line = |text: &'static str| McString(text.into());
        let packet = Serverbound::SignUpdate(SignUpdate {
            position: BlockPos { x: 1, y: 2, z: -3 },
            first: line("a"),
            second: line("b"),
            third: line("c"),
            fourth: line("d"),
            side,
        });
        let Some(Input::SignUpdate {
            position,
            lines,
            front: read,
        }) = input(packet)
        else {
            panic!("not taken");
        };
        assert_eq!(position, BlockPos { x: 1, y: 2, z: -3 });
        assert_eq!(*lines, ["a", "b", "c", "d"]);
        assert_eq!(read, front);
    }
}
