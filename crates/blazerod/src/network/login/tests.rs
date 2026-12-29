use std::sync::atomic::{AtomicU64, Ordering};

use tokio::io::{DuplexStream, duplex};
use tokio::task::JoinHandle;
use tokio::time::timeout;

use blazerod_protocol::common::serverbound::Pong;
use blazerod_protocol::configuration;

use super::*;

#[test]
fn names_are_checked_as_vanilla_does() {
    for name in ["", "a", "Steve_123", "!~", "a.b-c", &"x".repeat(16)] {
        assert!(is_valid_name(name), "{name:?}");
    }
    for name in [
        "a b",
        "a\n",
        "a\r",
        "a\u{1b}",
        "a\0",
        "a\u{7}",
        "a\u{7f}",
        "é",
        "€",
        &"x".repeat(17),
    ] {
        assert!(!is_valid_name(name), "{name:?}");
    }
}

#[test]
fn offline_uuids_are_java_name_uuids() {
    // Printed by `UUIDUtil.createOfflinePlayerUUID` of the 26.4.1 server jar.
    for (name, id) in [
        ("Notch", 0xb50ad385_829d_3141_a216_7e7d7539ba7f_u128),
        ("jeb_", 0xa762f560_4fce_3236_812a_b80efff0b62b),
        ("", 0xfc5bc365_aedf_30a8_8b89_04e462e29bde),
    ] {
        assert_eq!(offline_uuid(name), Uuid(id), "{name}");
    }
}

/// A login on an in-memory stream, with a tick counter the test moves. The clock is paused:
/// tokio moves it on when every task waits.
async fn start(ticks: &Arc<AtomicU64>) -> (DuplexStream, JoinHandle<()>) {
    start_with(Meter::new(0, ticks.clone())).await
}

async fn start_with(meter: Meter) -> (DuplexStream, JoinHandle<()>) {
    let (server, client) = duplex(4096);
    let list = Arc::new(ServerList::for_test());
    let peer = SocketAddr::from(([127, 0, 0, 1], 1));
    let serve = serve(
        server,
        FrameDecoder::default(),
        list,
        Arc::default(),
        meter,
        peer,
        false,
    );
    let serve = tokio::spawn(serve);
    // Let it read the tick count it starts at.
    sleep(Duration::from_millis(1)).await;
    (client, serve)
}

/// What arrives before `limit`; `None` while the server says nothing.
async fn read(client: &mut DuplexStream, limit: Duration) -> Option<Vec<u8>> {
    let mut buffer = [0; 4096];
    let length = timeout(limit, client.read(&mut buffer)).await.ok()?;
    Some(buffer[..length.unwrap_or(0)].to_vec())
}

fn hello() -> Vec<u8> {
    let hello = Serverbound::Hello(blazerod_protocol::login::serverbound::Hello {
        name: McString("a".into()),
        profile_id: Uuid(0),
    });
    frame(&hello, None).unwrap()
}

/// Sends one byte of an unfinished frame every 10 seconds, so that the read timeout never
/// expires, and checks that nothing comes back.
async fn trickle(client: &mut DuplexStream, times: usize) {
    for _ in 0..times {
        client.write_all(&[0]).await.unwrap();
        assert_eq!(read(client, Duration::from_secs(10)).await, None);
    }
}

#[tokio::test(start_paused = true)]
async fn a_slow_login_is_given_up_after_601_ticks_however_long_they_take() {
    let ticks = Arc::new(AtomicU64::new(1000));
    let (mut client, _serve) = start(&ticks).await;
    client.write_all(&[100]).await.unwrap();
    // 200 seconds, one tick short.
    ticks.store(1600, Ordering::Relaxed);
    trickle(&mut client, 20).await;
    ticks.store(1601, Ordering::Relaxed);
    let reason = Text::translatable("multiplayer.disconnect.slow_login");
    let expected = disconnect(&reason, None).unwrap();
    assert_eq!(
        read(&mut client, Duration::from_millis(100)).await,
        Some(expected)
    );
}

#[tokio::test(start_paused = true)]
async fn a_server_on_time_gives_up_at_30_05_seconds() {
    let ticks = Arc::new(AtomicU64::new(0));
    let (mut client, _serve) = start(&ticks).await;
    let started = Instant::now();
    let server = ticks.clone();
    tokio::spawn(async move {
        loop {
            sleep(Duration::from_millis(50)).await;
            server.fetch_add(1, Ordering::Relaxed);
        }
    });
    client.write_all(&[100]).await.unwrap();
    trickle(&mut client, 3).await;
    assert!(read(&mut client, Duration::from_secs(1)).await.is_some());
    let elapsed = started.elapsed().as_millis();
    assert!((30_050..=30_110).contains(&elapsed), "{elapsed}");
}

#[tokio::test(start_paused = true)]
async fn a_mute_login_hears_nothing_even_when_both_deadlines_have_passed() {
    let ticks = Arc::new(AtomicU64::new(0));
    let (mut client, serve) = start(&ticks).await;
    // Both deadlines pass at once.
    ticks.store(601, Ordering::Relaxed);
    tokio::time::advance(Duration::from_secs(40)).await;
    serve.await.unwrap();
    assert_eq!(
        read(&mut client, Duration::from_secs(1)).await,
        Some(Vec::new())
    );
}

#[tokio::test(start_paused = true)]
async fn nothing_is_said_to_a_slow_client_after_login_finished() {
    let ticks = Arc::new(AtomicU64::new(0));
    let (mut client, _serve) = start(&ticks).await;
    client.write_all(&hello()).await.unwrap();
    assert!(read(&mut client, Duration::from_secs(1)).await.is_some());
    ticks.store(601, Ordering::Relaxed);
    client.write_all(&[100]).await.unwrap();
    assert_eq!(
        read(&mut client, Duration::from_secs(40)).await,
        Some(Vec::new())
    );
}

/// The packets of the login are in the average the next state is judged by.
#[tokio::test(start_paused = true)]
async fn the_packets_of_the_login_count_towards_the_rate_limit() {
    let ticks = Arc::new(AtomicU64::new(0));
    let (mut client, _serve) = start_with(Meter::new(1, ticks.clone())).await;
    client.write_all(&hello()).await.unwrap();
    assert!(read(&mut client, Duration::from_secs(1)).await.is_some());
    let acknowledged =
        Serverbound::LoginAcknowledged(blazerod_protocol::login::serverbound::LoginAcknowledged {});
    client
        .write_all(&frame(&acknowledged, None).unwrap())
        .await
        .unwrap();
    let pong = configuration::Serverbound::Pong(Pong { id: 0 });
    let pong = frame(&pong, None).unwrap();
    // Five packets in the second, over one a second on average: without the two of the
    // login, three would not be.
    client.write_all(&pong.repeat(3)).await.unwrap();
    while read(&mut client, Duration::from_secs(1)).await.is_some() {}
    ticks.store(1, Ordering::Relaxed);
    let reply = read(&mut client, Duration::from_secs(1)).await.unwrap();
    let reply = String::from_utf8_lossy(&reply);
    assert!(reply.contains("disconnect.exceeded_packet_rate"), "{reply}");
}
