//! Mojang's session service, as authlib 13.0.85 (`MinecraftServicesSessionService`,
//! `MinecraftServicesDiscoveryService`, `RetryableFetch`, `MinecraftClient`) asks it
//! whether a player has joined. A player is let in by a profile read in full, and by
//! nothing else.

use std::net::IpAddr;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, mpsc};
use std::time::{Duration, Instant};

use aws_lc_rs::rsa::PublicEncryptingKey;
use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use blazerod_protocol::profile::{Properties, Property};
use blazerod_protocol::{McString, Uuid, VERSION_NAME};
use serde_json::Value;
use tokio::sync::{Semaphore, oneshot};

use super::connection::hyphenated;

/// `MinecraftServicesEnvironment.PROD`: where the address of the service is read.
const DISCOVERY_URL: &str = "https://discovery.minecraftservices.com/minecraft/client";
/// Names the services of a debug or test build, which asks none without it, so that no test
/// reaches Mojang by forgetting something. In a release build it names nobody: set, whatever
/// its value, no service is asked, and so nobody is let in by one. No client can set it.
const DISCOVERY_OVERRIDE: &str = "BLAZEROD_TEST_DISCOVERY_URL";
/// Questions asked at once; the next ones wait, at most as long as their login lasts.
const IN_FLIGHT: usize = 64;
/// Authlib's connect and read timeouts, and a bound on a whole request, which it lacks.
const TIMEOUT: Duration = Duration::from_secs(5);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(10);
/// Far above a profile with its textures.
const MAX_BODY: u64 = 64 * 1024;
/// Java's `http.maxRedirects`.
const MAX_REDIRECTS: usize = 20;
/// `RetryableFetch`: how long an address is kept, and the first wait after a failure.
const REFRESH: Duration = Duration::from_secs(24 * 3600);
const RETRY: Duration = Duration::from_secs(5 * 60);
/// How long no name is asked after the service failed to answer one.
const NAME_SILENCE: Duration = Duration::from_secs(5);

/// A player the service vouches for. The name stays the one of `hello`.
#[derive(Debug, Clone, PartialEq)]
pub struct Profile {
    pub id: Uuid,
    pub properties: Properties<'static>,
}

#[derive(Debug, PartialEq)]
pub enum Verdict {
    Joined(Profile),
    /// The service does not know of this session, or its answer cannot be trusted.
    Refused,
    Unavailable,
}

/// The address of `hasJoined`, and when to ask for it again.
#[derive(Default)]
struct Discovery {
    verify: Option<String>,
    due: Option<Instant>,
    failures: u32,
}

/// The service gave no answer for a name, which is not to say that nobody has it.
struct Unanswered;

pub struct Sessions {
    /// The keys which sign profile keys (`MinecraftServicesKeyInfo`), once they were read.
    keys: Mutex<Option<Arc<Vec<Vec<u8>>>>>,
    /// Whether there is one, for the game to follow.
    keys_read: Arc<AtomicBool>,
    discovery_url: String,
    agent: ureq::Agent,
    discovery: Mutex<Discovery>,
    /// Where a profile is asked by name, and when it was read.
    profiles: Mutex<Option<(String, Instant)>>,
    /// When the service last failed to answer for a name.
    name_failed: Mutex<Option<Instant>>,
    in_flight: Arc<Semaphore>,
}

/// The client of the services, which follows no redirect by itself.
fn agent(discovery_url: &str, each: Duration, whole: Duration) -> ureq::Agent {
    let config = ureq::Agent::config_builder()
        .https_only(discovery_url.starts_with("https:"))
        // `Proxy.NO_PROXY`, whatever the environment says.
        .proxy(None)
        .http_status_as_error(false)
        // Followed by hand, as Java does.
        .max_redirects(0)
        .timeout_connect(Some(each))
        .timeout_recv_response(Some(each))
        .timeout_global(Some(whole))
        .build();
    config.into()
}

impl Sessions {
    pub fn new() -> Self {
        let asked = std::env::var(DISCOVERY_OVERRIDE).ok();
        Self::at(discovery_url(asked, cfg!(any(debug_assertions, test))))
    }

    pub fn at(discovery_url: String) -> Self {
        Self {
            agent: agent(&discovery_url, TIMEOUT, REQUEST_TIMEOUT),
            discovery_url,
            discovery: Mutex::default(),
            profiles: Mutex::default(),
            name_failed: Mutex::default(),
            keys: Mutex::default(),
            keys_read: Arc::default(),
            in_flight: Arc::new(Semaphore::new(IN_FLIGHT)),
        }
    }

    /// `hasJoinedServer`, on its own thread as vanilla's. Dropping the future gives up.
    pub async fn verify(
        self: Arc<Self>,
        name: String,
        server_hash: String,
        ip: Option<IpAddr>,
    ) -> Verdict {
        static THREADS: AtomicUsize = AtomicUsize::new(1);
        let Ok(permit) = self.in_flight.clone().acquire_owned().await else {
            return Verdict::Unavailable;
        };
        let (sender, receiver) = oneshot::channel();
        let number = THREADS.fetch_add(1, Ordering::Relaxed);
        let thread = std::thread::Builder::new().name(format!("User Authenticator #{number}"));
        let spawned = thread.spawn(move || {
            let _permit = permit;
            let verdict = self.has_joined(&name, &server_hash, ip);
            match &verdict {
                Verdict::Joined(profile) => {
                    log::info!("UUID of player {name} is {}", hyphenated(profile.id));
                }
                Verdict::Refused => {
                    log::error!("Username '{name}' tried to join with an invalid session");
                }
                Verdict::Unavailable => {
                    log::error!("Couldn't verify username because servers are unavailable");
                }
            }
            // The login may be over.
            let _ = sender.send(verdict);
        });
        if let Err(error) = spawned {
            log::error!("Cannot start an authenticator thread: {error}");
        }
        receiver.await.unwrap_or(Verdict::Unavailable)
    }

    fn has_joined(self: &Arc<Self>, name: &str, server_hash: &str, ip: Option<IpAddr>) -> Verdict {
        let Some(mut url) = self.verify_url() else {
            return Verdict::Unavailable;
        };
        url.push(if url.contains('?') { '&' } else { '?' });
        // The order of authlib's `HashMap`.
        if let Some(ip) = ip {
            url += &format!("ip={}&", url_encode(&host_address(ip)));
        }
        url += &format!(
            "serverId={}&username={}",
            url_encode(server_hash),
            url_encode(name)
        );
        match self.get(url) {
            Some((500.., _)) | None => Verdict::Unavailable,
            // The body of a 4xx is not read, so it is refused like any other empty one.
            Some((_, body)) => profile(&body).map_or(Verdict::Refused, Verdict::Joined),
        }
    }

    /// The status and the body, which is only read under 400. `None` when the service
    /// cannot be reached or says too much.
    fn get(&self, mut url: String) -> Option<(u16, Vec<u8>)> {
        for _ in 0..=MAX_REDIRECTS {
            let send = || {
                let request = self.agent.get(&url);
                request.header("X-Client-Version", VERSION_NAME).call()
            };
            // One more try when the connection closes without an answer, as Java's
            // `HttpURLConnection` does with a `GET`: a kept connection may be closed by the
            // service just as it is used again.
            let mut response = send()
                .or_else(|error| if hung_up(&error) { send() } else { Err(error) })
                .inspect_err(|error| {
                    log::debug!("Cannot reach the services: {error}");
                    // A test has no logger: the reason of its `Unavailable` shows here.
                    #[cfg(test)]
                    #[allow(clippy::print_stderr)]
                    {
                        eprintln!("Cannot reach the services: {error}");
                    }
                })
                .ok()?;
            let status = response.status().as_u16();
            let location = response.headers().get("location");
            if matches!(status, 300..=303 | 307)
                && let Some(next) = location
                    .and_then(|location| location.to_str().ok())
                    .and_then(|location| redirect(&url, location))
            {
                url = next;
                continue;
            }
            if status >= 400 {
                return Some((status, Vec::new()));
            }
            let body = response.body_mut().with_config().limit(MAX_BODY);
            return Some((status, body.read_to_vec().ok()?));
        }
        None
    }

    fn verify_url(self: &Arc<Self>) -> Option<String> {
        let mut discovery = self.discovery();
        if discovery.due.is_some_and(|due| Instant::now() < due) {
            return discovery.verify.clone();
        }
        // An address once known is kept, and refreshed behind the logins, as authlib does.
        if let Some(known) = discovery.verify.clone() {
            discovery.due = Some(Instant::now() + REFRESH);
            drop(discovery);
            let sessions = self.clone();
            let thread = std::thread::Builder::new().name("Services refresh".to_owned());
            let spawned = thread.spawn(move || match sessions.discover() {
                Some(url) => sessions.discovery().verify = Some(url),
                None => log::warn!("Failed to connect"),
            });
            if let Err(error) = spawned {
                log::warn!("Cannot refresh the address of the services: {error}");
            }
            return Some(known);
        }
        // Held while asking: the other threads want the same answer.
        match self.discover() {
            Some(url) => {
                discovery.verify = Some(url);
                discovery.due = Some(Instant::now() + REFRESH);
            }
            None => {
                log::warn!("Failed to connect");
                discovery.due = Some(Instant::now() + RETRY * (1 << discovery.failures.min(6)));
                discovery.failures = discovery.failures.saturating_add(1);
            }
        }
        discovery.verify.clone()
    }

    /// `findProfileByName`: the profile of this name. Vanilla asks on its server thread,
    /// as the command which needs it does here. A service which failed to answer is left
    /// alone for a while, so that commands handled together wait for it once.
    pub fn profile_by_name(&self, name: &str) -> Option<(u128, String)> {
        let failed = *self.name_failed();
        if failed.is_some_and(|at| at.elapsed() < NAME_SILENCE) {
            return None;
        }
        self.ask_profile(name).unwrap_or_else(|Unanswered| {
            let silence = NAME_SILENCE.as_secs();
            log::warn!("The services did not answer: no name is asked for {silence} seconds");
            *self.name_failed() = Some(Instant::now());
            None
        })
    }

    fn ask_profile(&self, name: &str) -> Result<Option<(u128, String)>, Unanswered> {
        let url = self.profiles_url().ok_or(Unanswered)?;
        let url = url.replace("{name}", &url_encode(&name.to_lowercase()));
        let (status, body) = self.get(url).ok_or(Unanswered)?;
        if status == 429 || status >= 500 {
            return Err(Unanswered);
        }
        let found = || {
            let response: Value = serde_json::from_slice(&body).ok()?;
            let id = uuid(response.get("id")?.as_str()?)?;
            let name = response.get("name")?.as_str()?.to_owned();
            Some((id.0, name))
        };
        Ok(found())
    }

    fn name_failed(&self) -> MutexGuard<'_, Option<Instant>> {
        self.name_failed
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    fn profiles_url(&self) -> Option<String> {
        let mut known = self.profiles.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((url, read)) = known.as_ref()
            && read.elapsed() < REFRESH
        {
            return Some(url.clone());
        }
        let (_, body) = self.get(self.discovery_url.clone())?;
        let response: Value = serde_json::from_slice(&body).ok()?;
        let uri = response.pointer("/discovery/profiles/endpoints/getByName/uri")?;
        let url = uri.as_str()?.to_owned();
        *known = Some((url.clone(), Instant::now()));
        Some(url)
    }

    /// What the last fetch which succeeded gave: empty before one. Never waits for one.
    pub fn profile_keys(&self) -> Arc<Vec<Vec<u8>>> {
        self.keys().clone().unwrap_or_default()
    }

    /// `canValidateProfileKeys`, kept up to date by the fetches.
    pub fn keys_read(&self) -> Arc<AtomicBool> {
        self.keys_read.clone()
    }

    fn keys(&self) -> MutexGuard<'_, Option<Arc<Vec<Vec<u8>>>>> {
        self.keys.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// `RetryableFetch`: asks for the keys at once, on its own thread, and again for as
    /// long as the server runs. The receiver hears of the end of the first attempt.
    pub fn start_key_fetch(self: &Arc<Self>) -> mpsc::Receiver<()> {
        let (first, ready) = mpsc::channel();
        let sessions = self.clone();
        let thread = std::thread::Builder::new().name("Services keys".to_owned());
        let spawned = thread.spawn(move || {
            let mut failures = 0;
            loop {
                sessions.refresh_keys();
                // Nobody may be listening.
                let _ = first.send(());
                let read = sessions.keys().is_some();
                std::thread::sleep(next_fetch(read, &mut failures));
            }
        });
        if let Err(error) = spawned {
            log::error!("Cannot start fetching the keys of the services: {error}");
        }
        ready
    }

    /// One attempt. A failure keeps the keys read before.
    fn refresh_keys(&self) {
        let Some(found) = self.fetch_keys() else {
            log::warn!("Failed to request Minecraft Services public key");
            return;
        };
        let read = !found.is_empty();
        *self.keys() = Some(Arc::new(found));
        self.keys_read.store(read, Ordering::Release);
    }

    /// `getPublicKeys`. One key which does not read spoils the answer, as in authlib.
    fn fetch_keys(&self) -> Option<Vec<Vec<u8>>> {
        let json = |url| serde_json::from_slice::<Value>(&self.get(url)?.1).ok();
        let discovery = json(self.discovery_url.clone())?;
        let uri = discovery.pointer("/discovery/authentication/endpoints/getPublicKeys/uri")?;
        let set = json(uri.as_str()?.to_owned())?;
        let listed = match set.get("playerCertificateKeys") {
            Some(Value::Array(listed)) => listed.as_slice(),
            _ => &[],
        };
        let key = |entry: &Value| {
            let der = BASE64.decode(entry.get("publicKey")?.as_str()?).ok()?;
            PublicEncryptingKey::from_der(&der).ok()?;
            Some(der)
        };
        listed.iter().map(key).collect()
    }

    fn discovery(&self) -> MutexGuard<'_, Discovery> {
        self.discovery
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    fn discover(&self) -> Option<String> {
        // Empty from 400 on, and so without an address.
        let (_, body) = self.get(self.discovery_url.clone())?;
        let response: Value = serde_json::from_slice(&body).ok()?;
        let uri = response.pointer("/discovery/session/endpoints/verify/uri")?;
        uri.as_str().map(str::to_owned)
    }
}

/// Once read, the keys are refreshed daily, whether that succeeds or not. Until then each
/// failure doubles the wait, up to 320 minutes.
fn next_fetch(read: bool, failures: &mut u32) -> Duration {
    if read {
        return REFRESH;
    }
    let wait = RETRY * (1 << (*failures).min(6));
    *failures = failures.saturating_add(1);
    wait
}

/// Only a release build asks Mojang of its own.
fn discovery_url(asked: Option<String>, debug: bool) -> String {
    match asked {
        Some(url) if debug => url,
        None if !debug => DISCOVERY_URL.to_owned(),
        _ => String::new(),
    }
}

/// Whether the other side closed the connection instead of answering.
fn hung_up(error: &ureq::Error) -> bool {
    use std::io::ErrorKind::{BrokenPipe, ConnectionAborted, ConnectionReset, UnexpectedEof};
    matches!(error, ureq::Error::Io(error) if matches!(
        error.kind(),
        BrokenPipe | ConnectionAborted | ConnectionReset | UnexpectedEof
    ))
}

/// Where a redirection leads, resolved as Java does: the protocol must not change. Unlike
/// Java, "." and ".." segments are left for the service to read.
fn redirect(from: &str, location: &str) -> Option<String> {
    let (scheme, rest) = from.split_once("://")?;
    // A protocol is what comes before a ':' met before any '/', '?' or '#'.
    if let Some(end) = location.find([':', '/', '?', '#'])
        && location[end..].starts_with(':')
    {
        let same = location[..end].eq_ignore_ascii_case(scheme);
        let rest = &location[end..];
        return (same && rest.starts_with("://")).then(|| format!("{scheme}{rest}"));
    }
    if location.starts_with("//") {
        return Some(format!("{scheme}:{location}"));
    }
    let path = rest.split('?').next()?;
    let (host, directory) = match (path.find('/'), path.rfind('/')) {
        (Some(first), Some(last)) => (&path[..first], &path[..=last]),
        _ => (path, path),
    };
    Some(if location.starts_with('/') {
        format!("{scheme}://{host}{location}")
    } else {
        let slash = if directory.ends_with('/') { "" } else { "/" };
        format!("{scheme}://{directory}{slash}{location}")
    })
}

/// Java's `URLEncoder.encode` in UTF-8.
fn url_encode(text: &str) -> String {
    let mut encoded = String::new();
    for byte in text.bytes() {
        match byte {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'.' | b'-' | b'*' | b'_' => {
                encoded.push(char::from(byte));
            }
            b' ' => encoded.push('+'),
            _ => encoded += &format!("%{byte:02X}"),
        }
    }
    encoded
}

/// Java's `InetAddress.getHostAddress`, which does not shorten IPv6.
fn host_address(ip: IpAddr) -> String {
    match ip {
        IpAddr::V4(ip) => ip.to_string(),
        IpAddr::V6(ip) => ip.segments().map(|group| format!("{group:x}")).join(":"),
    }
}

/// The answer of `hasJoined`. `None` for an empty one, one without an id, and anything
/// that does not read as a profile.
fn profile(body: &[u8]) -> Option<Profile> {
    let body = body.strip_prefix(b"\xef\xbb\xbf").unwrap_or(body);
    let response: Value = serde_json::from_slice(body).ok()?;
    Some(Profile {
        id: uuid(response.get("id")?.as_str()?)?,
        properties: properties(response.get("properties"))?,
    })
}

/// 32 hexadecimal digits, hyphenated or not. Authlib also takes shorter groups.
fn uuid(text: &str) -> Option<Uuid> {
    let hyphens = [8, 13, 18, 23];
    let digits: String = match text.len() {
        36 if hyphens.iter().all(|&i| text.as_bytes()[i] == b'-') => text.split('-').collect(),
        _ => text.to_owned(),
    };
    if digits.len() != 32 || !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    u128::from_str_radix(&digits, 16).ok().map(Uuid)
}

/// `PropertyMap.Serializer`: a list of properties, or an object of lists of values. The
/// protocol's limits are checked when the profile is sent.
fn properties(json: Option<&Value>) -> Option<Properties<'static>> {
    let text = |value: &Value| value.as_str().map(str::to_owned);
    let mut found: Vec<Property<'static>> = Vec::new();
    // `PropertyMap` is a multimap: those of one name stay together.
    let mut add = |property: Property<'static>| {
        let after = found.iter().rposition(|other| other.name == property.name);
        found.insert(after.map_or(found.len(), |i| i + 1), property);
    };
    match json {
        Some(Value::Array(list)) => {
            for property in list.iter().filter(|property| property.is_object()) {
                let signature = match property.get("signature") {
                    Some(signature) => Some(McString(text(signature)?.into())),
                    None => None,
                };
                add(Property {
                    name: McString(text(property.get("name")?)?.into()),
                    value: McString(text(property.get("value")?)?.into()),
                    signature,
                });
            }
        }
        Some(Value::Object(names)) => {
            for (name, values) in names {
                for value in values.as_array().into_iter().flatten() {
                    add(Property {
                        name: McString(name.clone().into()),
                        value: McString(text(value)?.into()),
                        signature: None,
                    });
                }
            }
        }
        _ => {}
    }
    Some(Properties(found))
}

#[cfg(test)]
mod tests;
