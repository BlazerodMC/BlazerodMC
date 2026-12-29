//! The answers are those authlib 13.0.85 gave a fake service for the same responses.

use super::*;
use std::io::{BufRead, BufReader};
use std::net::TcpListener;
use std::sync::atomic::{AtomicUsize, Ordering};

#[path = "../../../tests/common/service.rs"]
mod service;

use service::{Service, address, discovery, response};

const ID: u128 = 0xb50ad385_829d_3141_a216_7e7d7539ba7f;
const OK: &str = r#"{"id":"b50ad385829d3141a2167e7d7539ba7f","name":"Other","properties":[{"name":"textures","value":"dg==","signature":"cw=="}]}"#;

fn joined(properties: &[(&str, &str, Option<&str>)]) -> Verdict {
    let properties = properties.iter().map(|&(name, value, signature)| Property {
        name: McString(name.to_owned().into()),
        value: McString(value.to_owned().into()),
        signature: signature.map(|s| McString(s.to_owned().into())),
    });
    Verdict::Joined(Profile {
        id: Uuid(ID),
        properties: Properties(properties.collect()),
    })
}

async fn ask(sessions: &Arc<Sessions>) -> Verdict {
    let verify = sessions.clone().verify("a".into(), "H".into(), None);
    verify.await
}

async fn answered(reply: String) -> Verdict {
    let service = Service::start(move |_| reply.clone());
    ask(&Arc::new(Sessions::at(service.url))).await
}

#[tokio::test]
async fn the_request_is_authlib_s() {
    let service = Service::start(|_| response(200, OK));
    let sessions = Arc::new(Sessions::at(service.url.clone()));
    let ip = Some("::1".parse().unwrap());
    let name = "req 1&=+%~*.".to_owned();
    let verdict = sessions.clone().verify(name, "-HASH".into(), ip).await;
    assert_eq!(verdict, joined(&[("textures", "dg==", Some("cw=="))]));
    let ip = Some("10.0.0.1".parse().unwrap());
    sessions.clone().verify("a".into(), "H".into(), ip).await;
    ask(&sessions).await;
    assert_eq!(
        service.lines(),
        [
            "GET /discovery HTTP/1.1",
            "GET /hasJoined?ip=0%3A0%3A0%3A0%3A0%3A0%3A0%3A1&serverId=-HASH&username=req+1%26%3D%2B%25%7E*. HTTP/1.1",
            "GET /hasJoined?ip=10.0.0.1&serverId=H&username=a HTTP/1.1",
            "GET /hasJoined?serverId=H&username=a HTTP/1.1",
        ]
    );
    for request in service.requests.lock().unwrap().iter() {
        let request = request.to_ascii_lowercase();
        assert!(
            request.contains("x-client-version: 26.4.1\r\n"),
            "{request}"
        );
    }
}

#[tokio::test]
async fn only_a_whole_profile_lets_a_player_in() {
    let with = |rest: &str| format!(r#"{{"id":"b50ad385829d3141a2167e7d7539ba7f"{rest}}}"#);
    for (body, expected) in [
        (with(""), joined(&[])),
        (with(r#","properties":null"#), joined(&[])),
        (with(r#","properties":"x""#), joined(&[])),
        (with(r#","properties":[1]"#), joined(&[])),
        (
            format!("\u{feff}{OK}"),
            joined(&[("textures", "dg==", Some("cw=="))]),
        ),
        (
            r#"{"id":"B50AD385-829D-3141-A216-7E7D7539BA7F"}"#.to_owned(),
            joined(&[]),
        ),
        // As `PropertyMap`, a multimap: by name, in the order of the first.
        (
            with(
                r#","properties":[{"name":"a","value":"1"},{"name":"b","value":"2"},{"name":"a","value":"3"}]"#,
            ),
            joined(&[("a", "1", None), ("a", "3", None), ("b", "2", None)]),
        ),
        (
            with(r#","properties":{"a":["b","c"]}"#),
            joined(&[("a", "b", None), ("a", "c", None)]),
        ),
    ] {
        assert_eq!(answered(response(200, &body)).await, expected, "{body}");
    }
    for body in [
        "",
        " ",
        "null",
        "[]",
        "{}",
        "<html>",
        r#"{"id":"#,
        r#"{"id":null}"#,
        r#"{"id":5}"#,
        r#"{"id":"zz"}"#,
        // Authlib pads the groups; refused here.
        r#"{"id":"1-2-3-4-5"}"#,
        r#"{"id":"b50ad385829d3141a2167e7d7539ba7"}"#,
        r#"{"id":"b50ad385829d3141a2167e7d7539ba7f0"}"#,
        r#"{"id":"+50ad385829d3141a2167e7d7539ba7f"}"#,
        r#"{"id":"b50ad38-5829d-3141-a216-7e7d7539ba7f"}"#,
        r#"{"ID":"b50ad385829d3141a2167e7d7539ba7f"}"#,
        &with(r#","properties":[{"name":"a"}]"#),
        &with(r#","properties":[{"name":"a","value":1}]"#),
        &with(r#","properties":[{"name":"a","value":"b","signature":1}]"#),
        &format!("{OK} x"),
    ] {
        let verdict = answered(response(200, body)).await;
        assert_eq!(verdict, Verdict::Refused, "{body}");
    }
}

#[tokio::test]
async fn statuses_are_read_as_authlib_does() {
    for (status, body, expected) in [
        (201, OK, joined(&[("textures", "dg==", Some("cw=="))])),
        (204, "", Verdict::Refused),
        (304, "", Verdict::Refused),
        (308, "", Verdict::Refused),
        (400, OK, Verdict::Refused),
        (401, OK, Verdict::Refused),
        (403, OK, Verdict::Refused),
        (404, OK, Verdict::Refused),
        (429, OK, Verdict::Refused),
        (500, OK, Verdict::Unavailable),
        (503, OK, Verdict::Unavailable),
        (599, OK, Verdict::Unavailable),
    ] {
        assert_eq!(answered(response(status, body)).await, expected, "{status}");
    }
}

fn redirection(status: u16, location: &str) -> String {
    format!(
        "HTTP/1.1 {status} X\r\nConnection: close\r\nContent-Length: 0\r\nLocation: {location}\r\n\r\n"
    )
}

#[tokio::test]
async fn redirections_are_followed_as_java_does() {
    let textures = joined(&[("textures", "dg==", Some("cw=="))]);
    for (status, followed) in [
        (300, true),
        (301, true),
        (302, true),
        (303, true),
        (307, true),
        (308, false),
    ] {
        let service = Service::start(move |line| {
            if line.starts_with("GET /hasJoined") {
                redirection(status, "/target")
            } else {
                response(200, OK)
            }
        });
        let verdict = ask(&Arc::new(Sessions::at(service.url.clone()))).await;
        let expected = if followed {
            &textures
        } else {
            &Verdict::Refused
        };
        assert_eq!(&verdict, expected, "{status}");
    }
    // For ever: given up.
    let service = Service::start(|_| redirection(302, "/again"));
    let verdict = ask(&Arc::new(Sessions::at(service.url.clone()))).await;
    assert_eq!(verdict, Verdict::Unavailable);
    assert_eq!(service.lines().len(), 2 + MAX_REDIRECTS);
}

#[test]
fn the_protocol_of_a_redirection_cannot_change() {
    let from = "https://a.example/d/b?c=1/2";
    for (location, expected) in [
        ("https://d.example/e", Some("https://d.example/e")),
        ("/e", Some("https://a.example/e")),
        ("http://a.example/e", None),
        ("HTTPS://d.example/e", Some("https://d.example/e")),
        ("//d.example/e", Some("https://d.example/e")),
        ("e", Some("https://a.example/d/e")),
        ("?q=2", Some("https://a.example/d/?q=2")),
        ("f/g:h", Some("https://a.example/d/f/g:h")),
        ("Https:e", None),
        ("mailto:e", None),
    ] {
        assert_eq!(redirect(from, location).as_deref(), expected, "{location}");
    }
    let bare = redirect("http://a.example", "e");
    assert_eq!(bare.as_deref(), Some("http://a.example/e"));
}

#[tokio::test]
async fn an_answer_that_is_too_big_or_too_slow_is_given_up() {
    // 64 KiB exactly, then one byte more.
    let spaces = " ".repeat(65_536 - OK.len());
    let fits = response(200, &format!("{OK}{spaces}"));
    assert_eq!(
        answered(fits).await,
        joined(&[("textures", "dg==", Some("cw=="))])
    );
    let big = response(200, &format!("{OK}{spaces} "));
    assert_eq!(answered(big).await, Verdict::Unavailable);
    let started = Instant::now();
    assert_eq!(answered(String::new()).await, Verdict::Unavailable);
    let elapsed = started.elapsed();
    assert!(
        (TIMEOUT..TIMEOUT + Duration::from_secs(4)).contains(&elapsed),
        "{elapsed:?}"
    );
    // Cut short.
    let cut = "HTTP/1.1 200 X\r\nConnection: close\r\nContent-Length: 500\r\n\r\n{}";
    assert_eq!(answered(cut.to_owned()).await, Verdict::Unavailable);
    let nobody = Arc::new(Sessions::at("http://127.0.0.1:9/".to_owned()));
    assert_eq!(ask(&nobody).await, Verdict::Unavailable);
}

#[tokio::test]
async fn a_connection_closed_without_an_answer_is_tried_once_more() {
    for (closed, expected) in [(1, joined(&[])), (2, Verdict::Unavailable)] {
        let asked = AtomicUsize::new(0);
        let service = Service::start(move |_| {
            if asked.fetch_add(1, Ordering::Relaxed) < closed {
                "close".to_owned()
            } else {
                response(200, r#"{"id":"b50ad385829d3141a2167e7d7539ba7f"}"#)
            }
        });
        let verdict = ask(&Arc::new(Sessions::at(service.url.clone()))).await;
        assert_eq!(verdict, expected, "{closed}");
        assert_eq!(service.lines().len(), 3);
    }
}

#[tokio::test]
async fn no_more_than_64_questions_are_asked_at_once() {
    let service = Service::start(|_| String::new());
    let mut sessions = Sessions::at(service.url.clone());
    // No time limit: a question given up would let the next one in, however slow the
    // machine is at asking them all.
    let patient = ureq::Agent::config_builder().proxy(None).build();
    sessions.agent = patient.into();
    let sessions = Arc::new(sessions);
    let questions: Vec<_> = (0..70)
        .map(|_| {
            let sessions = sessions.clone();
            tokio::spawn(sessions.verify("a".into(), "H".into(), None))
        })
        .collect();
    // The discovery, then 64 questions.
    let asked = async {
        while service.lines().len() < 1 + 64 {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    };
    tokio::time::timeout(Duration::from_secs(30), asked)
        .await
        .unwrap();
    // Time for one too many to arrive.
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert_eq!(service.lines().len(), 1 + 64);
    for question in questions {
        question.abort();
    }
}

#[tokio::test]
async fn a_refresh_holds_no_login_back() {
    // The discovery answers only when the test lets it; the known address does at once.
    let service = Service::start(|_| response(204, ""));
    let (release, held) = std::sync::mpsc::channel::<()>();
    let held = std::sync::Mutex::new(held);
    let slow = Service::raw(move |_, _| {
        let _ = held.lock().unwrap().recv();
        response(500, "")
    });
    let mut sessions = Sessions::at(slow.url.clone());
    // No time limit, so that the refresh cannot end while it is held.
    let patient = ureq::Agent::config_builder().proxy(None).build();
    sessions.agent = patient.into();
    let sessions = Arc::new(sessions);
    let known = service.url.replace("/discovery", "/hasJoined");
    *sessions.discovery.lock().unwrap() = Discovery {
        verify: Some(known.clone()),
        due: Some(Instant::now()),
        failures: 0,
    };
    let logins = async {
        for _ in 0..2 {
            assert_eq!(ask(&sessions).await, Verdict::Refused);
        }
    };
    tokio::time::timeout(Duration::from_secs(30), logins)
        .await
        .expect("a login waits for the refresh");
    // One refresh, whose failure leaves the address. A refresh holds the sessions until it
    // is over.
    drop(release);
    let refreshed = async {
        while Arc::strong_count(&sessions) > 1 {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    };
    tokio::time::timeout(Duration::from_secs(30), refreshed)
        .await
        .expect("the refresh never ends");
    assert_eq!(slow.lines().len(), 1);
    assert_eq!(sessions.discovery.lock().unwrap().verify, Some(known));
}

#[tokio::test]
async fn a_refresh_brings_the_new_address() {
    let service = Service::start(|_| response(204, ""));
    let sessions = Arc::new(Sessions::at(service.url.clone()));
    let old = service.url.replace("/discovery", "/old");
    *sessions.discovery.lock().unwrap() = Discovery {
        verify: Some(old.clone()),
        due: Some(Instant::now()),
        failures: 0,
    };
    assert_eq!(ask(&sessions).await, Verdict::Refused);
    let new = service.url.replace("/discovery", "/hasJoined");
    let replaced = async {
        while sessions.discovery.lock().unwrap().verify != Some(new.clone()) {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    };
    tokio::time::timeout(TIMEOUT, replaced).await.unwrap();
}

#[tokio::test]
async fn the_address_is_asked_once_a_day_and_not_again_at_once_after_a_failure() {
    let service = Service::start(|_| response(204, ""));
    let sessions = Arc::new(Sessions::at(service.url.clone()));
    for _ in 0..3 {
        assert_eq!(ask(&sessions).await, Verdict::Refused);
    }
    assert_eq!(service.lines().len(), 4);
    let due = sessions.discovery.lock().unwrap().due.unwrap();
    assert!(due > Instant::now() + REFRESH - Duration::from_secs(60));
    for reply in [
        response(500, ""),
        response(200, "{}"),
        response(404, &address("http://127.0.0.1:1")),
    ] {
        let service = Service::raw(move |_, _| reply.clone());
        let sessions = Arc::new(Sessions::at(service.url.clone()));
        // 5 minutes, then twice as long each time, up to 320.
        for minutes in [5, 10, 20, 40, 80, 160, 320, 320] {
            for _ in 0..2 {
                assert_eq!(ask(&sessions).await, Verdict::Unavailable);
            }
            let mut discovery = sessions.discovery.lock().unwrap();
            let wait = discovery.due.unwrap() - Instant::now();
            let expected = Duration::from_secs(minutes * 60);
            assert!(wait <= expected && wait > expected - Duration::from_secs(30));
            discovery.due = Some(Instant::now());
        }
        assert_eq!(service.lines().len(), 8);
    }
}

#[tokio::test]
async fn an_https_service_is_never_asked_in_the_clear() {
    let service = Service::raw(|base, _| discovery(base));
    let url = service.url.replace("http:", "https:");
    // The stand-in does not speak TLS: the handshake fails.
    let sessions = Arc::new(Sessions::at(url));
    assert_eq!(ask(&sessions).await, Verdict::Unavailable);
    assert!(service.lines().is_empty());
    assert!(sessions.agent.config().https_only());
    assert!(
        Sessions::at(DISCOVERY_URL.to_owned())
            .agent
            .config()
            .https_only()
    );
    assert!(sessions.agent.config().proxy().is_none());
}

/// `RetryableFetch$1.reschedule`.
#[test]
fn keys_never_read_are_retried_later_and_later_then_daily() {
    let mut failures = 0;
    let mut minutes = |read| next_fetch(read, &mut failures).as_secs() / 60;
    let waits: Vec<u64> = (0..8).map(|_| minutes(false)).collect();
    assert_eq!(waits, [5, 10, 20, 40, 80, 160, 320, 320]);
    assert_eq!(minutes(true), 24 * 60);
}

#[test]
fn a_test_build_asks_nobody_of_its_own() {
    assert_eq!(discovery_url(None, true), "");
    // Whatever the environment of the run says, short of naming Mojang.
    assert_ne!(Sessions::new().discovery_url, DISCOVERY_URL);
}

/// The override disables the services in a release build too, whatever it says: it cannot
/// send the server to other ones, nor a test which names a stand-in to those of Mojang.
#[test]
fn a_release_build_only_lets_the_services_be_disabled() {
    let other = || Some("http://127.0.0.1:9/".to_owned());
    assert_eq!(discovery_url(other(), false), "");
    assert_eq!(discovery_url(None, false), DISCOVERY_URL);
    assert_eq!(discovery_url(Some(String::new()), false), "");
    assert_eq!(discovery_url(other(), true), "http://127.0.0.1:9/");
}

#[test]
fn keys_which_come_late_are_followed_and_a_failure_keeps_them() {
    let vectors = include_str!("../../../tests/chat_sessions.txt");
    let hex = vectors.lines().find_map(|l| l.strip_prefix("services "));
    let hex = hex.unwrap().trim().as_bytes();
    let byte = |pair: &[u8]| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap();
    let key: Vec<u8> = hex.chunks(2).map(byte).collect();
    let listed = |key: &str| format!(r#"{{"playerCertificateKeys":[{{"publicKey":"{key}"}}]}}"#);
    let (good, garbage) = (listed(&BASE64.encode(&key)), listed("AAAA"));
    // What the key endpoint says next.
    let replies = Mutex::new(vec![
        response(503, ""),
        response(200, &garbage),
        response(200, &good),
        response(503, ""),
        response(200, &garbage),
    ]);
    let service = Service::raw(move |base, line| {
        if line.starts_with("GET /publickeys ") {
            replies.lock().unwrap().remove(0)
        } else {
            let endpoints = format!(
                r#"{{"discovery":{{"authentication":{{"endpoints":{{"getPublicKeys":{{"uri":"{base}/publickeys"}}}}}}}}}}"#
            );
            response(200, &endpoints)
        }
    });
    let sessions = Sessions::at(service.url.clone());
    let read = sessions.keys_read();
    for expected in [false, false, true, true, true] {
        sessions.refresh_keys();
        assert_eq!(read.load(Ordering::Acquire), expected);
    }
    assert_eq!(*sessions.profile_keys(), [key]);
}

/// `findProfileByName`: the address of the discovery, with the name in lower case.
#[test]
fn a_profile_is_asked_by_name() {
    let service = Service::raw(|base, line| {
        if line.starts_with("GET /discovery ") {
            let uri = format!("{base}/name/{{name}}");
            let endpoint = format!(r#"{{"getByName":{{"uri":"{uri}"}}}}"#);
            let body = format!(r#"{{"discovery":{{"profiles":{{"endpoints":{endpoint}}}}}}}"#);
            return response(200, &body);
        }
        match line.starts_with("GET /name/notch ") {
            true => response(
                200,
                r#"{"id":"b50ad385829d3141a2167e7d7539ba7f","name":"Notch"}"#,
            ),
            false => response(404, ""),
        }
    });
    let sessions = Sessions::at(service.url.clone());
    assert_eq!(
        sessions.profile_by_name("NOTCH"),
        Some((ID, "Notch".to_owned()))
    );
    assert_eq!(sessions.profile_by_name("no body"), None);
    assert_eq!(
        service.lines(),
        [
            "GET /discovery HTTP/1.1",
            "GET /name/notch HTTP/1.1",
            "GET /name/no+body HTTP/1.1",
        ]
    );
    // Without services, nobody.
    assert_eq!(Sessions::at(String::new()).profile_by_name("Notch"), None);
}

#[test]
fn a_service_which_does_not_answer_is_waited_for_once() {
    // It accepts nothing: each connection stays queued, with what was sent on it, to be
    // counted afterwards, and none is answered.
    let silent = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/discovery", silent.local_addr().unwrap());
    let mut sessions = Sessions::at(url);
    // Only the wait for the answer is bounded, which starts once the request is sent: a
    // busy machine cannot make the client give up before it has asked.
    let config = ureq::Agent::config_builder()
        .proxy(None)
        .timeout_recv_response(Some(Duration::from_millis(200)));
    sessions.agent = config.build().into();
    for name in ["one", "two", "three"] {
        assert_eq!(sessions.profile_by_name(name), None);
    }
    silent.set_nonblocking(true).unwrap();
    let asked: Vec<String> = std::iter::from_fn(|| silent.accept().ok())
        .map(|(stream, _)| {
            stream.set_nonblocking(false).unwrap();
            BufReader::new(stream).lines().next().unwrap().unwrap()
        })
        .collect();
    assert_eq!(asked, ["GET /discovery HTTP/1.1"]);

    // A service in trouble is no more asked again at once; a name it does not know is.
    for (status, asked) in [(503, 1), (429, 1), (404, 2), (204, 2)] {
        let service = Service::raw(move |base, line| {
            if line.starts_with("GET /discovery ") {
                let uri = format!(r#"{{"getByName":{{"uri":"{base}/name/{{name}}"}}}}"#);
                let body = format!(r#"{{"discovery":{{"profiles":{{"endpoints":{uri}}}}}}}"#);
                return response(200, &body);
            }
            response(status, "")
        });
        let sessions = Sessions::at(service.url.clone());
        assert_eq!(sessions.profile_by_name("one"), None);
        assert_eq!(sessions.profile_by_name("two"), None);
        assert_eq!(service.lines().len(), 1 + asked, "{status}");
    }
}
