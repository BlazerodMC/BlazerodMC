//! A stand-in for Mojang's services, on the loopback.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

pub struct Service {
    /// The discovery address, for the server under test.
    pub url: String,
    /// The head of every request received.
    pub requests: Arc<Mutex<Vec<String>>>,
}

/// A response with `status` and `body`, which closes the connection.
pub fn response(status: u16, body: &str) -> String {
    format!(
        "HTTP/1.1 {status} X\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    )
}

/// What the discovery answers for a service at `base`.
pub fn discovery(base: &str) -> String {
    response(200, &address(base))
}

/// The body of that answer.
pub fn address(base: &str) -> String {
    format!(
        r#"{{"environment":"prod","product":"minecraft","discovery":{{"session":{{"endpoints":{{"verify":{{"uri":"{base}/hasJoined"}}}}}}}}}}"#
    )
}

impl Service {
    /// Answers the discovery, then every other request with what `answer` makes of its
    /// request line. An empty answer keeps the connection open and says nothing; `close`
    /// closes it without a byte.
    pub fn start(answer: impl Fn(&str) -> String + Send + Sync + 'static) -> Self {
        Self::raw(
            move |base, line| match line.starts_with("GET /discovery ") {
                true => discovery(base),
                false => answer(line),
            },
        )
    }

    pub fn raw(answer: impl Fn(&str, &str) -> String + Send + Sync + 'static) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let url = format!("{base}/discovery");
        let requests = Arc::new(Mutex::new(Vec::new()));
        let (seen, answer) = (requests.clone(), Arc::new(answer));
        thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let (seen, answer, base) = (seen.clone(), answer.clone(), base.clone());
                thread::spawn(move || {
                    let mut head = Vec::new();
                    let mut byte = [0];
                    while !head.ends_with(b"\r\n\r\n") {
                        if stream.read(&mut byte).unwrap_or(0) == 0 {
                            return;
                        }
                        head.push(byte[0]);
                    }
                    let head = String::from_utf8(head).unwrap();
                    seen.lock().unwrap().push(head.clone());
                    let reply = answer(&base, head.lines().next().unwrap());
                    if reply.is_empty() {
                        thread::sleep(Duration::from_secs(60));
                    }
                    if reply != "close" {
                        let _ = stream.write_all(reply.as_bytes());
                    }
                });
            }
        });
        Self { url, requests }
    }

    /// The request lines received.
    pub fn lines(&self) -> Vec<String> {
        let requests = self.requests.lock().unwrap();
        requests
            .iter()
            .map(|head| head.lines().next().unwrap().to_owned())
            .collect()
    }
}
