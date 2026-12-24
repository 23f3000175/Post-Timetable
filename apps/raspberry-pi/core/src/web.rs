//! Requests to the platforms. Every failure says whether trying again is safe, so nothing is posted twice.

use crate::models::*;
use crate::rules::Platform;
use crate::{spawn, unblock};
use regex::Regex;
use serde_json::{Map, Value};
use std::cell::{Cell, RefCell};
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::{Arc, LazyLock, Mutex};
use std::time::Duration;
use ureq::{Agent, SendBody};

/// Where the platforms live. Tests point these at stand-ins.
#[derive(Clone)]
pub struct Endpoints {
    pub google: String,
    pub google_token: String,
    pub graph: String,
    pub graph_video: String,
    pub rupload: String,
    pub x: String,
    pub probe: Option<String>,
}
impl Default for Endpoints {
    fn default() -> Self {
        Endpoints {
            google: "https://www.googleapis.com".into(),
            google_token: "https://oauth2.googleapis.com/token".into(),
            graph: "https://graph.facebook.com/v25.0".into(),
            graph_video: "https://graph-video.facebook.com/v25.0".into(),
            rupload: "https://rupload.facebook.com".into(),
            x: "https://api.x.com".into(),
            probe: None,
        }
    }
}
pub const GOOGLE_AUTH: &str = "https://accounts.google.com/o/oauth2/v2/auth";
pub const X_AUTH: &str = "https://x.com/i/oauth2/authorize";

thread_local! {
    pub static ENDPOINTS: RefCell<Rc<Endpoints>> = RefCell::default();
}
pub fn endpoints() -> Rc<Endpoints> {
    ENDPOINTS.with_borrow(Rc::clone)
}

// ---------- reading answers ----------

pub trait Json {
    fn at(&self, key: &str) -> &Value;
    fn first(&self) -> &Value;
    /// Text, numbers and yes or no, all as text.
    fn text(&self) -> Option<String>;
    fn need(&self, key: &str) -> Res<String>;
}
impl Json for Value {
    fn at(&self, key: &str) -> &Value {
        self.get(key).unwrap_or(&Value::Null)
    }
    fn first(&self) -> &Value {
        self.get(0).unwrap_or(&Value::Null)
    }
    fn text(&self) -> Option<String> {
        match self {
            Value::String(s) => Some(s.clone()),
            Value::Number(n) => Some(n.to_string()),
            Value::Bool(b) => Some(b.to_string()),
            _ => None,
        }
    }
    fn need(&self, key: &str) -> Res<String> {
        self.at(key).text().ok_or_else(|| Problem::new(format!("The answer was missing \"{key}\".")))
    }
}

pub struct Reply {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Value,
}
impl Reply {
    pub fn ok(&self) -> bool {
        (200..300).contains(&self.status)
    }
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str())
    }
}

// ---------- what to send ----------

/// Part of a file, sent straight from the disk.
pub struct Slice {
    pub path: PathBuf,
    pub from: u64,
    pub size: u64,
}
#[derive(Default)]
pub enum Body {
    #[default]
    None,
    Bytes(&'static str, Vec<u8>),
    /// A file, with anything that goes before and after it.
    File {
        mime: String,
        before: Vec<u8>,
        file: Slice,
        after: Vec<u8>,
    },
}

pub fn encoded(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-._~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}
pub fn query(fields: &[(&str, &str)]) -> String {
    fields.iter().map(|(k, v)| format!("{}={}", encoded(k), encoded(v))).collect::<Vec<_>>().join("&")
}
/// Leaves empty fields out.
pub fn form(fields: &[(&str, &str)]) -> Body {
    let full: Vec<_> = fields.iter().filter(|(_, v)| !v.is_empty()).copied().collect();
    Body::Bytes("application/x-www-form-urlencoded", query(&full).replace("%20", "+").into_bytes())
}
pub fn json(v: &Value) -> Body {
    Body::Bytes("application/json; charset=utf-8", v.to_string().into_bytes())
}
pub fn nothing() -> Body {
    Body::Bytes("application/octet-stream", vec![])
}
/// A form with one file in it.
pub fn parts(fields: &[(&str, &str)], name: &str, filename: &str, mime: &str, file: Slice) -> Body {
    let mark: String = crate::random(16).iter().map(|b| format!("{b:02x}")).collect();
    let mut before = String::new();
    for (k, v) in fields {
        before += &format!("--{mark}\r\nContent-Disposition: form-data; name=\"{k}\"\r\n\r\n{v}\r\n");
    }
    before += &format!("--{mark}\r\nContent-Disposition: form-data; name=\"{name}\"; filename=\"{filename}\"\r\nContent-Type: {mime}\r\n\r\n");
    Body::File { mime: format!("multipart/form-data; boundary={mark}"), before: before.into_bytes(), file, after: format!("\r\n--{mark}--\r\n").into_bytes() }
}

/// Reads the file while it is being sent, and remembers if that went wrong.
struct Source {
    file: File,
    left: u64,
    broken: Arc<Mutex<Option<String>>>,
}
impl Read for Source {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = buf.len().min(self.left as usize);
        if n == 0 {
            return Ok(0);
        }
        let got = self.file.read(&mut buf[..n]).and_then(|n| if n == 0 { Err(io::Error::other("The file changed while it was being sent.")) } else { Ok(n) });
        match got {
            Ok(n) => self.left -= n as u64,
            Err(ref e) => *self.broken.lock().unwrap() = Some(e.to_string()),
        }
        got
    }
}

pub struct Request {
    pub to: Platform,
    pub method: &'static str,
    pub url: String,
    pub body: Body,
    pub bearer: Option<String>,
    pub headers: Vec<(&'static str, String)>,
    /// This request makes the post public. If the connection drops here, nobody can know whether it worked.
    pub publishes: bool,
    /// What to say in that case.
    pub warn: Option<String>,
}
impl Request {
    pub fn new(to: Platform, method: &'static str, url: String, body: Body) -> Self {
        Request { to, method, url, body, bearer: None, headers: vec![], publishes: false, warn: None }
    }
    pub fn bearer(mut self, token: String) -> Self {
        self.bearer = Some(token);
        self
    }
    pub fn header(mut self, name: &'static str, value: impl Into<String>) -> Self {
        self.headers.push((name, value.into()));
        self
    }
    pub fn publishes(mut self) -> Self {
        self.publishes = true;
        self
    }
    fn unsure(&self) -> Problem {
        let name = self.to.title();
        Problem::new(self.warn.clone().unwrap_or_else(|| format!("The connection dropped while {name} was publishing. Look on {name} first, and only try again if the post isn't there.")))
    }

    pub async fn send(self) -> Res<Reply> {
        unblock(move || self.run()).await
    }

    /// Sends it and returns the answer, or explains what the platform had against it.
    pub async fn call(self) -> Res<Value> {
        let (p, publishes, unsure) = (self.to, self.publishes, self.unsure());
        let r = self.send().await?;
        let empty = r.body.as_object().is_none_or(Map::is_empty);
        if publishes && r.ok() && empty {
            return Err(unsure);
        }
        if r.ok() && r.body.at("error").is_null() {
            return Ok(r.body);
        }
        Err(explain(p, &r, publishes.then_some(unsure)))
    }

    fn run(mut self) -> Res<Reply> {
        let cant = |e: &dyn std::fmt::Display| Problem::new(format!("A file in this post can't be opened: {e}"));
        let broken = Arc::new(Mutex::new(None));

        let mut b = ureq::http::Request::builder().method(self.method).uri(&self.url);
        for (k, v) in self.headers.iter().map(|(k, v)| (*k, v.clone())).chain(self.bearer.iter().map(|t| ("Authorization", format!("Bearer {t}")))) {
            b = b.header(k, v);
        }
        let (mime, len, reader): (Option<String>, u64, Box<dyn Read>) = match std::mem::take(&mut self.body) {
            Body::None => (None, 0, Box::new(io::empty())),
            Body::Bytes(mime, data) => (Some(mime.into()), data.len() as u64, Box::new(io::Cursor::new(data))),
            Body::File { mime, before, file, after } => {
                let mut f = File::open(&file.path).map_err(|e| cant(&e))?;
                f.seek(SeekFrom::Start(file.from)).map_err(|e| cant(&e))?;
                let len = (before.len() + after.len()) as u64 + file.size;
                let source = Source { file: f, left: file.size, broken: broken.clone() };
                (Some(mime), len, Box::new(io::Cursor::new(before).chain(source).chain(io::Cursor::new(after))))
            }
        };
        let has_body = mime.is_some();
        if let Some(m) = mime {
            b = b.header("Content-Type", m).header("Content-Length", len.to_string());
        }
        let body = if has_body { SendBody::from_owned_reader(reader) } else { SendBody::none() };
        let request = b.body(body).map_err(|e| Problem::new(format!("The request couldn't be made: {e}")))?;

        let answer = AGENT.run(request);
        if let Some(e) = broken.lock().unwrap().take() {
            // The platform never got the whole file, so nothing was published.
            return Err(cant(&e));
        }
        match answer {
            Ok(mut r) => {
                let headers = r.headers().iter().filter_map(|(k, v)| Some((k.to_string(), v.to_str().ok()?.to_string()))).collect();
                let text = r.body_mut().with_config().limit(20_000_000).read_to_string().unwrap_or_default();
                let body = serde_json::from_str::<Value>(&text).ok().filter(Value::is_object).unwrap_or_else(|| Value::Object(Map::new()));
                Ok(Reply { status: r.status().as_u16(), headers, body })
            }
            Err(e) => {
                // Only these are certain to happen before anything is sent. In every other case, assume it was.
                let before = matches!(
                    e,
                    ureq::Error::HostNotFound | ureq::Error::ConnectionFailed | ureq::Error::Tls(_) | ureq::Error::Rustls(_) | ureq::Error::Timeout(ureq::Timeout::Resolve | ureq::Timeout::Connect)
                ) || matches!(&e, ureq::Error::Io(e) if matches!(e.kind(), io::ErrorKind::ConnectionRefused | io::ErrorKind::HostUnreachable | io::ErrorKind::NetworkUnreachable | io::ErrorKind::NetworkDown));
                if self.publishes && !before {
                    return Err(self.unsure());
                }
                Err(Problem::retry(format!("Couldn't reach {}. Check the internet connection.", self.to.title())))
            }
        }
    }
}

/// Each request gets a connection of its own, never one that may have gone stale, and is never repeated.
static AGENT: LazyLock<Agent> = LazyLock::new(|| {
    Agent::config_builder()
        .user_agent("PostTimetable/1.0")
        .http_status_as_error(false)
        .max_redirects(0)
        .max_idle_connections(0)
        .timeout_resolve(Some(Duration::from_secs(20)))
        .timeout_connect(Some(Duration::from_secs(20)))
        .timeout_recv_response(Some(Duration::from_secs(600)))
        .timeout_recv_body(Some(Duration::from_secs(120)))
        .build()
        .into()
});

/// Turns a platform's answer into something the user can act on.
pub fn explain(p: Platform, r: &Reply, unsure: Option<Problem>) -> Problem {
    let (name, status, body) = (p.title(), r.status, &r.body);
    let error = body.at("error");
    let message = error.at("message").text();
    let code = || format!("error {status}");
    match p {
        Platform::Instagram | Platform::Facebook => {
            match error.at("code").as_i64() {
                Some(190) => return Problem::reconnect(format!("{name} no longer accepts the saved sign-in. Reconnect it in Accounts.")),
                Some(4 | 17 | 32 | 613) => return Problem::retry(format!("{name} says you've hit its posting limit for now.")),
                Some(10 | 200) => return Problem::reconnect(format!("{name} refused permission: {}. Make a new token with every permission ticked, then reconnect.", message.unwrap_or_default())),
                _ => {}
            }
            if let (Some(u), true) = (unsure, status >= 500) {
                return u;
            }
            let said = error.at("error_user_msg").text().or(message).or(body.at("debug_info").at("message").text()).unwrap_or_else(code);
            Problem { retry: error.at("is_transient").as_bool() == Some(true) || status >= 500, ..Problem::new(format!("{name} said: {said}")) }
        }
        Platform::YouTube => {
            if error.as_str() == Some("invalid_grant") {
                return Problem::reconnect("The Google sign-in has expired. Reconnect YouTube in Accounts. If this happens every week, your Google project is still in \"Testing\".");
            }
            if matches!(error.at("errors").first().at("reason").as_str(), Some("quotaExceeded" | "uploadLimitExceeded")) {
                return Problem::new("YouTube's daily upload limit is used up. Move this post to tomorrow.");
            }
            let said = message.or(body.at("error_description").text()).unwrap_or_else(code);
            let plain = Regex::new("<[^>]+>").unwrap().replace_all(&said, "").into_owned();
            Problem { retry: status >= 500 || status == 429, reconnect: status == 401, ..Problem::new(format!("YouTube said: {plain}")) }
        }
        Platform::X => {
            if status == 402 {
                return Problem::new("Your X developer account is out of credits. Add credits at console.x.com, then try again.");
            }
            if status == 401 || matches!(error.as_str(), Some("invalid_request" | "invalid_grant")) {
                return Problem::reconnect("X no longer accepts the saved sign-in. Reconnect it in Accounts.");
            }
            if let (Some(u), true) = (unsure, status >= 500) {
                return u;
            }
            let said = body.at("detail").text().or(body.at("errors").first().at("message").text()).or(body.at("title").text()).or(body.at("error_description").text()).unwrap_or_else(code);
            Problem { retry: status >= 500 || status == 429, ..Problem::new(format!("X said: {said}")) }
        }
    }
}

// ---------- is there internet? ----------

/// Only asked when a post needs sending.
pub struct Connectivity {
    last: Cell<Option<bool>>,
    at: Cell<i64>,
    waiting: RefCell<Option<Vec<async_channel::Sender<bool>>>>,
    changed: Box<dyn Fn()>,
}

impl Connectivity {
    pub fn new(changed: impl Fn() + 'static) -> Rc<Self> {
        Rc::new(Connectivity { last: None.into(), at: 0.into(), waiting: None.into(), changed: Box::new(changed) })
    }
    pub fn is_offline(&self) -> bool {
        self.last.get() == Some(false)
    }

    pub async fn check(self: &Rc<Self>) -> bool {
        let (tx, rx) = async_channel::bounded(1);
        let running = {
            let mut w = self.waiting.borrow_mut();
            let running = w.is_some();
            w.get_or_insert_default().push(tx);
            running
        };
        if !running {
            let me = self.clone();
            spawn(async move {
                let probe = endpoints().probe.clone();
                let ok = unblock(move || reachable(probe)).await;
                let different = me.last.replace(Some(ok)) != Some(ok);
                me.at.set(now());
                for tx in me.waiting.take().unwrap_or_default() {
                    let _ = tx.try_send(ok);
                }
                if different {
                    (me.changed)();
                }
            });
        }
        rx.recv().await.unwrap_or(false)
    }

    /// The Pi just connected or disconnected, so the last answer is out of date.
    pub fn forget(&self) {
        self.at.set(0);
    }

    /// The answer when it is known, or None while finding out. `then` runs once it is known.
    pub fn online(self: &Rc<Self>, then: impl FnOnce() + 'static) -> Option<bool> {
        let known = self.last.get();
        if let Some(k) = known
            && now() - self.at.get() < scaled(if k { 30_000 } else { 10_000 })
        {
            return known;
        }
        if self.waiting.borrow().is_none() {
            let me = self.clone();
            spawn(async move {
                me.check().await;
                then();
            });
        }
        known.filter(|k| !k)
    }
    pub async fn until_online(self: &Rc<Self>) {
        while !self.check().await {
            crate::sleep(scaled(10_000).max(1) as f64).await;
        }
    }
}

fn reachable(probe: Option<String>) -> bool {
    let status = |url: &str| AGENT.get(url).config().timeout_global(Some(Duration::from_secs(6))).build().call().ok().map(|r| r.status().as_u16());
    match probe {
        Some(url) => status(&url).is_some_and(|s| s < 300),
        // Wi-Fi sign-in pages answer too, so the first test looks for one exact reply.
        None => status("https://www.gstatic.com/generate_204") == Some(204) || status("https://graph.facebook.com/").is_some() || status("https://api.x.com/").is_some(),
    }
}
