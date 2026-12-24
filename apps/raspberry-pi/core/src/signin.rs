//! Signs in to Google or X in the user's own browser. The browser comes back to a page this app serves for a moment.

use crate::models::*;
use crate::rules::Platform;
use crate::web::*;
use crate::{random, sleep, unblock, x, youtube};
use base64::Engine as _;
use base64::prelude::BASE64_URL_SAFE_NO_PAD;
use sha2::{Digest, Sha256};
use std::io::{ErrorKind, Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

pub const PORT: u16 = 4680;
const STOPPED: &str = "That sign-in was stopped or ran out of time. Start it again.";

pub fn callback(p: Platform) -> String {
    format!("http://127.0.0.1:{PORT}/auth/{}/callback", p.id())
}

#[derive(Default)]
pub struct SignIn {
    stopped: Arc<AtomicBool>,
}

impl SignIn {
    pub fn new() -> Rc<Self> {
        Rc::default()
    }
    /// Stops a sign-in that is still waiting. Safe to call more than once.
    pub fn stop(&self) {
        self.stopped.store(true, Ordering::Relaxed);
    }

    /// `open` opens a web address in the browser.
    pub async fn run(&self, p: Platform, id: &str, secret: &str, open: impl FnOnce(&str)) -> Res<Account> {
        let verifier = BASE64_URL_SAFE_NO_PAD.encode(random(32));
        let state = BASE64_URL_SAFE_NO_PAD.encode(random(24));
        let challenge = BASE64_URL_SAFE_NO_PAD.encode(Sha256::digest(&verifier));
        let back = callback(p);
        let mut q = vec![("response_type", "code"), ("client_id", id), ("redirect_uri", &back), ("state", &state), ("code_challenge", &challenge), ("code_challenge_method", "S256")];
        if p == Platform::X {
            q.push(("scope", "tweet.read tweet.write users.read media.write offline.access"));
        } else {
            q.extend([("scope", "https://www.googleapis.com/auth/youtube"), ("access_type", "offline"), ("prompt", "consent")]);
        }

        let listener = self.listen().await?;
        open(&format!("{}?{}", if p == Platform::X { X_AUTH } else { GOOGLE_AUTH }, query(&q)));
        let stopped = self.stopped.clone();
        let code = unblock(move || wait_for_code(&listener, p, &state, &stopped)).await?;

        let mut f = vec![("grant_type", "authorization_code"), ("code", code.as_str()), ("redirect_uri", &back), ("code_verifier", &verifier), ("client_id", id)];
        let r = if p == Platform::X {
            x::token_request(id, secret, &f).call().await?
        } else {
            f.push(("client_secret", secret));
            Request::new(p, "POST", endpoints().google_token.clone(), form(&f)).call().await?
        };
        let token = r.need("access_token")?;
        let expires_at = x::expiry(&r)?;
        let (label, username) = if p == Platform::X {
            let name = x::username(&token).await?;
            (format!("@{name}"), Some(name))
        } else {
            (youtube::channel(&token).await?, None)
        };
        Ok(Account {
            label,
            username,
            client_id: Some(id.into()),
            client_secret: Some(secret.into()),
            access_token: Some(token),
            refresh_token: r.at("refresh_token").text(),
            expires_at,
            connected_at: now(),
            ..Default::default()
        })
    }

    async fn listen(&self) -> Res<TcpListener> {
        // A sign-in that was just replaced may need a moment to let go of the port.
        for _ in 0..10 {
            match TcpListener::bind(("127.0.0.1", PORT)) {
                Ok(l) => {
                    l.set_nonblocking(true).map_err(|e| Problem::new(e.to_string()))?;
                    return Ok(l);
                }
                Err(e) if e.kind() == ErrorKind::AddrInUse => sleep(150.0).await,
                Err(e) => return fail(format!("The sign-in can't be started: {e}")),
            }
        }
        fail(format!("Another app is using port {PORT}, which the sign-in needs. Close it and try again."))
    }
}

fn wait_for_code(l: &TcpListener, p: Platform, state: &str, stopped: &AtomicBool) -> Res<String> {
    let until = Instant::now() + Duration::from_secs(15 * 60);
    while Instant::now() < until && !stopped.load(Ordering::Relaxed) {
        match l.accept() {
            Ok((c, _)) => {
                if let Some(answer) = visitor(c, p, state) {
                    return answer;
                }
            }
            Err(_) => std::thread::sleep(Duration::from_millis(50)),
        }
    }
    fail(STOPPED)
}

/// Returns the outcome of the sign-in, or None for a visitor that has nothing to do with it.
fn visitor(mut c: TcpStream, p: Platform, state: &str) -> Option<Res<String>> {
    c.set_nonblocking(false).ok()?;
    c.set_read_timeout(Some(Duration::from_secs(5))).ok()?;
    let mut line = vec![];
    let mut b = [0];
    while line.len() < 8192 && c.read(&mut b).ok()? == 1 && b[0] != b'\n' {
        line.push(b[0]);
    }
    let line = String::from_utf8_lossy(&line).into_owned();
    let mut words = line.split(' ');
    let (method, target) = (words.next()?, words.next().unwrap_or(""));
    let (path, q) = target.split_once('?').unwrap_or((target, ""));
    if method != "GET" || path != format!("/auth/{}/callback", p.id()) {
        reply(c, "404 Not Found", "Nothing here.");
        return None;
    }
    let get = |k: &str| q.split('&').find_map(|f| f.split_once('=').filter(|(n, _)| *n == k)).map(|(_, v)| decoded(v)).unwrap_or_default();
    // Only the answer to this sign-in counts.
    let given = get("state");
    if given.len() != state.len() || given.bytes().zip(state.bytes()).fold(0, |d, (a, b)| d | (a ^ b)) != 0 {
        reply(c, "400 Bad Request", "This sign-in has expired. Start it again in Post Timetable.");
        return None;
    }
    let code = get("code");
    if code.is_empty() {
        reply(c, "200 OK", "The sign-in was cancelled.");
        return Some(fail(format!("{} sign-in was cancelled.", p.title())));
    }
    reply(c, "200 OK", "You're signed in. Close this tab and go back to Post Timetable.");
    Some(Ok(code))
}

pub fn decoded(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = vec![];
    let mut i = 0;
    while i < b.len() {
        let hex = (b[i] == b'%').then(|| s.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok())).flatten();
        out.push(hex.unwrap_or(if b[i] == b'+' { b' ' } else { b[i] }));
        i += if hex.is_some() { 3 } else { 1 };
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn reply(mut c: TcpStream, status: &str, text: &str) {
    let body = format!(
        "<!doctype html><meta charset=utf-8><meta name=viewport content=\"width=device-width\"><title>Post Timetable</title><body style=\"font:18px system-ui;margin:15vh auto;max-width:30em;padding:0 1em\">{}",
        text.replace('\'', "&#39;")
    );
    let _ = write!(c, "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
    // Let the browser finish reading before the connection closes.
    let _ = c.shutdown(Shutdown::Write);
    let _ = c.set_read_timeout(Some(Duration::from_millis(500)));
    let mut rest = [0; 1024];
    while matches!(c.read(&mut rest), Ok(n) if n > 0) {}
}
