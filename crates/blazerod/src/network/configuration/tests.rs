//! The deadlines and the closing of the configuration state, on an in-memory stream with a
//! paused clock: tokio moves it on when every task waits.

use std::time::Duration;

use blazerod_game::player::{JoinRules, Player};
use blazerod_world::save::{GameType, Spawn};
use tokio::sync::mpsc;

use crate::bridge::{Gate, Inbound, Request};
use tokio::io::{AsyncWriteExt, DuplexStream, duplex};
use tokio::task::JoinHandle;
use tokio::time::{sleep, timeout};

use blazerod_protocol::Encode;

use blazerod_protocol::common::serverbound::Pong;
use blazerod_protocol::configuration::serverbound::{FinishConfiguration, SelectKnownPacks};
use blazerod_protocol::cookie::CookieResponse;

use super::*;

struct Client {
    stream: DuplexStream,
    decoder: FrameDecoder,
    serve: JoinHandle<()>,
    started: Instant,
    inboxes: mpsc::UnboundedReceiver<mpsc::Receiver<Inbound>>,
}

/// Releasing the buffer before the last message: the client may take long to close.
#[tokio::test(start_paused = true)]
async fn a_closing_connection_keeps_nothing_of_what_it_received() {
    let (list, inboxes) = list();
    let list = Arc::new(list);
    let room = || list.room.held().keep(crate::network::room::SHARED);
    let mut client = Client::on(list.clone(), inboxes);
    client.take(3).await;
    let mut begun = vec![0xff, 0xff, 0x7f];
    begun.resize(1_000_000, 0);
    client.stream.write_all(&begun).await.unwrap();
    // Not mute, so that the unanswered keep alive is what puts it out.
    sleep(Duration::from_secs(20)).await;
    assert!(!room());
    client.stream.write_all(&[0]).await.unwrap();
    keep_alive_id(&client.next().await.unwrap());
    assert_kicked(&client.next().await.unwrap(), "disconnect.timeout");
    sleep(Duration::from_secs(1)).await;
    assert!(!client.serve.is_finished());
    assert!(room());
}

/// A server whose tick answers at once, with a new player, and hands the inbox over.
fn list() -> (ServerList, mpsc::UnboundedReceiver<mpsc::Receiver<Inbound>>) {
    let (requests, mut prepare) = mpsc::channel(1);
    let (inboxes, received) = mpsc::unbounded_channel();
    tokio::spawn(async move {
        while let Some(Request::Prepare(request)) = prepare.recv().await {
            let rules = JoinRules {
                default_game_mode: GameType::Survival,
                forced_game_mode: None,
                dimensions: &[],
                spawn: &Spawn::default(),
                random_yaw: 0.0,
            };
            let player = Player::join(None, &rules, |_, _| [0.0; 3]).unwrap();
            let _ = request.reply.send(Ok(Box::new(player)));
            let _ = inboxes.send(request.inbox);
        }
    });
    let mut list = ServerList::for_test();
    list.gate = Gate::Open { requests };
    (list, received)
}

impl Client {
    fn start() -> Self {
        let (list, inboxes) = list();
        Self::on(Arc::new(list), inboxes)
    }

    fn on(
        list: Arc<ServerList>,
        inboxes: mpsc::UnboundedReceiver<mpsc::Receiver<Inbound>>,
    ) -> Self {
        let (server, stream) = duplex(4 * 1024 * 1024);
        let accepted = Accepted {
            stream: server,
            decoder: FrameDecoder::default(),
            compression: None,
            profile: GameProfile {
                id: Uuid(1),
                name: McString("a".into()),
                properties: Default::default(),
            },
            transferred: false,
            peer: SocketAddr::from(([127, 0, 0, 1], 1)),
            list,
            session: Arc::default(),
            meter: Default::default(),
        };
        Self {
            stream,
            decoder: FrameDecoder::default(),
            serve: tokio::spawn(super::serve(accepted)),
            started: Instant::now(),
            inboxes,
        }
    }

    async fn send(&mut self, packet: Serverbound<'_>) {
        let bytes = frame(&packet, None).unwrap();
        self.stream.write_all(&bytes).await.unwrap();
    }

    /// The next packet, `None` once the server has closed.
    async fn next(&mut self) -> Option<Vec<u8>> {
        let mut buffer = [0; 65536];
        loop {
            if let Some(body) = self.decoder.next_packet(None).unwrap() {
                return Some(body.into_owned());
            }
            let length = self.stream.read(&mut buffer).await.unwrap();
            if length == 0 {
                return None;
            }
            self.decoder.push(&buffer[..length]);
        }
    }

    /// Reads and returns the `count` next packets.
    async fn take(&mut self, count: usize) -> Vec<u8> {
        let mut last = Vec::new();
        for _ in 0..count {
            last = self.next().await.expect("closed");
        }
        last
    }

    /// Answers the known packs question, up to `finish_configuration`.
    async fn select_packs(&mut self) {
        self.take(3).await;
        let known_packs =
            blazerod_protocol::List(synchronization::select_known_packs().known_packs.0);
        self.send(Serverbound::SelectKnownPacks(SelectKnownPacks {
            known_packs,
        }))
        .await;
        let registries = blazerod_data::synced::REGISTRIES.len();
        let last = self.take(registries + 2).await;
        assert!(matches!(
            Clientbound::decode(&last),
            Ok(Clientbound::FinishConfiguration(_))
        ));
    }

    /// Sends something every 10 seconds, so that only the keep alive can give up.
    async fn chatter(&mut self) -> Vec<u8> {
        let mut buffer = [0; 65536];
        loop {
            if let Some(body) = self.decoder.next_packet(None).unwrap() {
                return body.into_owned();
            }
            match timeout(Duration::from_secs(10), self.stream.read(&mut buffer)).await {
                Ok(length) => {
                    let length = length.unwrap();
                    assert!(length > 0, "closed without a message");
                    self.decoder.push(&buffer[..length]);
                }
                Err(_) => self.send(Serverbound::Pong(Pong { id: 0 })).await,
            }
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

#[tokio::test(start_paused = true)]
async fn keep_alives_go_every_15_seconds_and_must_be_answered() {
    let mut client = Client::start();
    client.take(3).await;
    for expected in [15, 30, 45] {
        let id = keep_alive_id(&client.chatter().await);
        assert_eq!(client.elapsed(), expected);
        assert_eq!(id, expected as i64 * 1000);
        client.send(Serverbound::KeepAlive(KeepAlive { id })).await;
    }
    keep_alive_id(&client.chatter().await);
    let last = client.chatter().await;
    assert_eq!(client.elapsed(), 75);
    assert_kicked(&last, "disconnect.timeout");
    assert_eq!(client.next().await, None);
}

#[tokio::test(start_paused = true)]
async fn a_keep_alive_nobody_asked_for_is_a_timeout() {
    for wrong_id in [false, true] {
        let mut client = Client::start();
        client.take(3).await;
        let id = if wrong_id {
            keep_alive_id(&client.chatter().await) + 1
        } else {
            0
        };
        client.send(Serverbound::KeepAlive(KeepAlive { id })).await;
        assert_kicked(&client.next().await.unwrap(), "disconnect.timeout");
    }
}

#[tokio::test(start_paused = true)]
async fn a_mute_client_is_closed_after_30_seconds_without_a_word() {
    let mut client = Client::start();
    client.take(3).await;
    keep_alive_id(&client.next().await.unwrap());
    assert_eq!(client.next().await, None);
    assert_eq!(client.elapsed(), 30);
}

#[tokio::test(start_paused = true)]
async fn finish_must_be_acknowledged_within_15_seconds() {
    let mut client = Client::start();
    sleep(Duration::from_secs(12)).await;
    client.select_packs().await;
    // No keep alive any more, and no message.
    assert_eq!(client.next().await, None);
    assert_eq!(client.elapsed(), 27);
}

#[tokio::test(start_paused = true)]
async fn nothing_is_said_after_finish_configuration() {
    let mut client = Client::start();
    client.select_packs().await;
    client
        .send(Serverbound::CookieResponse(CookieResponse {
            key: blazerod_protocol::Identifier::parse("a:b").unwrap(),
            payload: None,
        }))
        .await;
    assert_eq!(client.next().await, None);
}

/// A keep alive left unanswered still counts once `finish_configuration` is sent.
#[tokio::test(start_paused = true)]
async fn a_pending_keep_alive_counts_after_finish() {
    let mut client = Client::start();
    keep_alive_id(&{
        client.take(3).await;
        client.chatter().await
    });
    sleep(Duration::from_secs(10)).await;
    let known_packs = Vec::new();
    client
        .send(Serverbound::SelectKnownPacks(SelectKnownPacks {
            known_packs: blazerod_protocol::List(known_packs),
        }))
        .await;
    client
        .take(blazerod_data::synced::REGISTRIES.len() + 2)
        .await;
    assert_eq!(client.next().await, None);
    assert_eq!(client.elapsed(), 30);
}

#[tokio::test(start_paused = true)]
async fn acknowledging_hands_over_to_the_play_state() {
    let mut client = Client::start();
    client.select_packs().await;
    client
        .send(Serverbound::FinishConfiguration(FinishConfiguration {}))
        .await;
    let mut inbox = client.inboxes.recv().await.unwrap();
    let Some(Inbound::Join(join)) = inbox.recv().await else {
        panic!("no join");
    };
    assert_eq!(join.name, "a");
}

/// The client sent that frame before it could have seen `finish_configuration`.
#[tokio::test(start_paused = true)]
async fn finish_configuration_waits_for_the_end_of_a_frame_begun() {
    let mut client = Client::start();
    client.take(3).await;
    let known_packs = blazerod_protocol::List(synchronization::select_known_packs().known_packs.0);
    let packs = Serverbound::SelectKnownPacks(SelectKnownPacks { known_packs });
    let next = Serverbound::FinishConfiguration(FinishConfiguration {});
    let [packs, next] = [packs, next].map(|p| frame(&p, None).unwrap());
    let begun = [&packs[..], &next[..1]].concat();
    client.stream.write_all(&begun).await.unwrap();
    client
        .take(blazerod_data::synced::REGISTRIES.len() + 1)
        .await;
    let more = timeout(Duration::from_secs(1), client.next()).await;
    assert!(more.is_err(), "{more:?}");
    client.stream.write_all(&next[1..]).await.unwrap();
    assert_kicked(&client.next().await.unwrap(), "disconnect.packetError");
}

/// `(latency * 3 + time) / 4`.
#[tokio::test(start_paused = true)]
async fn the_latency_is_smoothed() {
    let list = ServerList::for_test();
    let mut phase = Configuration::new(&list);
    for (delay, latency) in [(1000, 250), (200, 237), (0, 177)] {
        assert!(phase.keep_alive(None).is_ok());
        let id = phase.alive.pending.expect("no keep alive sent");
        sleep(Duration::from_millis(delay)).await;
        let mut body = Vec::new();
        let answer = Serverbound::KeepAlive(KeepAlive { id });
        answer.encode(&mut body).unwrap();
        assert!(phase.receive(&body, None).is_ok());
        assert_eq!(phase.alive.latency, latency);
    }
}

/// Closing with bytes unread would reset the connection and could lose the message.
#[tokio::test(start_paused = true)]
async fn what_the_client_still_sends_is_read_after_a_disconnect() {
    for linger in [false, true] {
        let mut client = Client::start();
        client.take(3).await;
        client
            .send(Serverbound::KeepAlive(KeepAlive { id: 1 }))
            .await;
        assert_kicked(&client.next().await.unwrap(), "disconnect.timeout");
        assert_eq!(client.next().await, None);
        client.stream.write_all(&[0; 100_000]).await.unwrap();
        sleep(Duration::from_secs(4)).await;
        assert!(!client.serve.is_finished());
        client.stream.write_all(&[0; 10]).await.unwrap();
        if linger {
            // It does not wait for a client which never closes.
            sleep(Duration::from_secs(2)).await;
            assert!(client.serve.is_finished());
        } else {
            drop(client.stream);
            client.serve.await.unwrap();
        }
    }
}

/// Once the shared room is taken, a connection which needs some is closed; one which does
/// not, as the vanilla client, is served as before.
#[tokio::test(start_paused = true)]
async fn unfinished_frames_beyond_the_shared_room_close_their_connection() {
    let (list, inboxes) = list();
    let list = Arc::new(list);
    let mut taken = list.room.held();
    assert!(taken.keep(crate::network::room::SHARED));
    // The header of a frame of 2 MiB, and 100 KiB of it.
    let mut begun = vec![0xff, 0xff, 0x7f];
    begun.resize(100_000, 0);
    let mut client = Client::on(list.clone(), inboxes);
    client.take(3).await;
    client.stream.write_all(&begun).await.unwrap();
    assert_eq!(client.next().await, None);
    client.serve.await.unwrap();

    let (other, inboxes) = self::list();
    let mut client = Client::on(Arc::new(other), inboxes);
    client.select_packs().await;

    // With room again, the frame is waited for.
    drop(taken);
    let (_, inboxes) = mpsc::unbounded_channel();
    let mut client = Client::on(list.clone(), inboxes);
    client.take(3).await;
    client.stream.write_all(&begun).await.unwrap();
    sleep(Duration::from_secs(1)).await;
    assert!(!client.serve.is_finished());
    assert!(!list.room.held().keep(crate::network::room::SHARED));
    drop(client.stream);
    client.serve.await.unwrap();
    assert!(list.room.held().keep(crate::network::room::SHARED));
}
