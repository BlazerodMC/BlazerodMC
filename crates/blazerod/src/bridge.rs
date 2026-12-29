//! What a connection and the tick thread say to each other. The tick owns the game, a
//! connection owns its stream; they share no lock, only these messages.

use std::net::IpAddr;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use blazerod_game::game::{Input, Out};
use blazerod_game::player::{InvalidPlayer, Player};
use blazerod_protocol::common::serverbound::ClientInformation;
use blazerod_protocol::profile::Properties;
use blazerod_text::Text;
use tokio::sync::{mpsc, oneshot};

/// Packets of one player waiting for the tick. Beyond, its connection stops reading, as
/// TCP would make it. A client sends about five a tick.
pub const INBOX: usize = 128;
/// Connections waiting for the tick to reserve their player.
pub const REQUESTS: usize = 1024;
/// Bytes queued for a client from which it is given up, so that one that stops reading does
/// not fill the memory. Vanilla queues without limit.
pub const OUTBOUND_LIMIT: usize = 8 * 1024 * 1024;
/// What a queued chunk counts for: its frame is shared, and built by the connection.
const CHUNK_COST: usize = 4096;

/// How a connection reaches the game.
pub enum Gate {
    Open {
        requests: mpsc::Sender<Request>,
    },
    /// Why nobody can enter.
    Closed(&'static str),
}

/// What a connection asks of the tick before its player is in the world.
pub enum Request {
    Admit(Admit),
    Prepare(Prepare),
}

/// `verifyLoginAndFinishConnectionSetup`: may this player log in? Answered once no other
/// connection plays it, or with why not.
pub struct Admit {
    pub uuid: u128,
    pub ip: IpAddr,
    pub reply: oneshot::Sender<Result<(), Text>>,
}

/// `PrepareSpawnTask.start`: the file of the player is read, to refuse here what cannot
/// enter. It is read again when the player enters.
pub struct Prepare {
    pub uuid: u128,
    pub inbox: mpsc::Receiver<Inbound>,
    pub reply: oneshot::Sender<Prepared>,
}

pub type Prepared = Result<Box<Player>, Refusal>;

/// Why a player cannot be prepared. Its file is left as it was.
#[derive(Debug)]
pub enum Refusal {
    /// It was saved in a dimension that does not exist yet.
    Dimension(String),
    /// A chunk where it would appear cannot be loaded: what it is told.
    Terrain(Text),
    /// Its file cannot be read: a system error or another version, already logged.
    Unreadable,
    /// Read, but vanilla refuses it when it places the player.
    Invalid(InvalidPlayer),
}

impl Refusal {
    /// What a player saved in a dimension that does not exist yet is told.
    pub fn elsewhere(dimension: &str) -> Text {
        Text::literal(format!(
            "You were saved in {dimension}, which this server cannot load yet. \
             Your data is left untouched."
        ))
    }
}

pub enum Inbound {
    /// `finish_configuration` is acknowledged: always first.
    Join(Box<Join>),
    Input(Input),
    /// An input that takes much memory: its connection reads nothing more until the tick has
    /// handled it, and dropped the sender.
    Heavy(Input, oneshot::Sender<()>),
}

pub struct Join {
    pub name: String,
    pub properties: Properties<'static>,
    pub client: ClientInformation<'static>,
    pub latency: i32,
    pub transferred: bool,
    pub ip: IpAddr,
    /// For the line that says it logged in.
    pub address: String,
    pub outbox: Outbox,
}

pub enum ToClient {
    Game(Out),
    /// The last one: the player is no longer in the world.
    Disconnect(Text),
}

/// What a batch counts for in the limit.
pub fn weight(batch: &[ToClient]) -> usize {
    let weigh = |message: &ToClient| match message {
        ToClient::Game(Out::Packet(body) | Out::Signed(body, _)) => body.len(),
        ToClient::Game(Out::Chunk(_)) => CHUNK_COST,
        ToClient::Disconnect(_) => 0,
    };
    batch.iter().map(weigh).sum()
}

/// The tick's side of what goes to a client. It never waits.
pub struct Outbox {
    batches: mpsc::UnboundedSender<Vec<ToClient>>,
    queued: Arc<AtomicUsize>,
    /// Sent once, to give the client up whatever its connection is writing.
    overflow: Option<oneshot::Sender<()>>,
}

/// The connection's side.
pub struct Queue {
    batches: mpsc::UnboundedReceiver<Vec<ToClient>>,
    queued: Arc<AtomicUsize>,
}

pub fn outbound() -> (Outbox, Queue, oneshot::Receiver<()>) {
    let (sender, receiver) = mpsc::unbounded_channel();
    let (overflow, overflowed) = oneshot::channel();
    let queued = Arc::new(AtomicUsize::new(0));
    let outbox = Outbox {
        batches: sender,
        queued: queued.clone(),
        overflow: Some(overflow),
    };
    let queue = Queue {
        batches: receiver,
        queued,
    };
    (outbox, queue, overflowed)
}

impl Outbox {
    /// Whether the connection is over.
    pub fn is_closed(&self) -> bool {
        self.batches.is_closed()
    }

    /// Queues one batch. `false` when the client has too much waiting: it is given up.
    pub fn send(&mut self, batch: Vec<ToClient>) -> bool {
        let added = weight(&batch);
        if self.queued.fetch_add(added, Ordering::Relaxed) + added > OUTBOUND_LIMIT {
            if let Some(overflow) = self.overflow.take() {
                let _ = overflow.send(());
            }
            return false;
        }
        // A closed connection is noticed by its inbox.
        let _ = self.batches.send(batch);
        true
    }
}

impl Queue {
    /// The next batch, `None` once the tick is done with the client. Cancel safe.
    pub async fn next(&mut self) -> Option<Vec<ToClient>> {
        self.batches.recv().await
    }

    /// What waits, without waiting for more.
    #[cfg(test)]
    pub fn try_next(&mut self) -> Option<Vec<ToClient>> {
        self.batches.try_recv().ok()
    }

    /// Call it once what a batch [`weighs`](weight) is written.
    pub fn written(&self, weight: usize) {
        self.queued.fetch_sub(weight, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_client_with_too_much_waiting_is_given_up() {
        let (mut outbox, _queue, mut overflow) = outbound();
        let packet = |bytes: usize| ToClient::Game(Out::Packet(vec![0; bytes].into()));
        assert!(outbox.send(vec![packet(OUTBOUND_LIMIT)]));
        assert!(overflow.try_recv().is_err());
        assert!(!outbox.send(vec![packet(1)]));
        assert_eq!(overflow.try_recv(), Ok(()));
    }

    /// What the tick sends before the connection looks waits, and leaves in order.
    #[tokio::test]
    async fn batches_queued_before_they_are_read_leave_in_order() {
        let (mut outbox, mut queue, _overflow) = outbound();
        for byte in 0..3 {
            let packet = ToClient::Game(Out::Packet(vec![byte].into()));
            assert!(outbox.send(vec![packet]));
        }
        drop(outbox);
        let mut read = Vec::new();
        while let Some(batch) = queue.next().await {
            for message in batch {
                if let ToClient::Game(Out::Packet(body)) = message {
                    read.extend_from_slice(&body);
                }
            }
        }
        assert_eq!(read, [0, 1, 2]);
    }

    #[tokio::test]
    async fn what_is_written_no_longer_counts() {
        let (mut outbox, mut queue, _overflow) = outbound();
        for _ in 0..3 {
            let bytes = vec![0; OUTBOUND_LIMIT].into();
            assert!(outbox.send(vec![ToClient::Game(Out::Packet(bytes))]));
            let batch = queue.next().await.unwrap();
            queue.written(weight(&batch));
        }
    }
}
