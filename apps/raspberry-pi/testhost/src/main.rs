//! For tests only. Puts the same web interface as the Linux app around the Rust engine,
//! so the shared behavior tests can run against it. See shared/tests.

use core_engine::meta::{self, Page};
use core_engine::signin::{SignIn, decoded};
use core_engine::*;
use serde_json::{Map, Value, json};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::Duration;

fn env(k: &str) -> String {
    std::env::var(k).unwrap_or_default()
}
fn number(k: &str, or: f64) -> f64 {
    env(k).parse().unwrap_or(or)
}

/// Shows alerts with notify-send, which the tests replace with a stand-in.
struct Notify {
    engine: Engine,
    working: Rc<Cell<bool>>,
    open: Rc<RefCell<HashMap<AlertKind, Arc<Mutex<Child>>>>>,
}
impl AlertView for Notify {
    fn close(&self, kind: AlertKind) {
        if let Some(c) = self.open.borrow_mut().remove(&kind) {
            let _ = Command::new("kill").arg(c.lock().unwrap().id().to_string()).status();
        }
    }
    fn show(&self, a: Alert) {
        self.close(a.kind);
        if a.kind == AlertKind::Failed {
            return; // the Linux app doesn't have this one
        }
        let (engine, working, open) = (self.engine.clone(), self.working.clone(), self.open.clone());
        spawn(async move {
            for _ in 0..18 {
                let mut c = Command::new("notify-send");
                match a.action {
                    Some(t) => c.args([&format!("--action=post={t}"), "--action=open=Choose"]),
                    None => c.arg("--action=open=Open"),
                };
                let body = a.body.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
                let Ok(mut child) = c.args(["--", &a.title, &body]).stdout(Stdio::piped()).spawn() else { return };
                let mut out = child.stdout.take().unwrap();
                let child = Arc::new(Mutex::new(child));
                open.borrow_mut().insert(a.kind, child.clone());
                let (c, w) = (child.clone(), working.clone());
                spawn(async move {
                    sleep(1000.0).await;
                    if matches!(c.lock().unwrap().try_wait(), Ok(None)) {
                        w.set(true);
                    }
                });
                let c = child.clone();
                let (choice, ok) = unblock(move || {
                    let mut s = String::new();
                    let _ = out.read_to_string(&mut s);
                    (s.trim().to_string(), c.lock().unwrap().wait().is_ok_and(|s| s.success()))
                })
                .await;
                if !open.borrow().get(&a.kind).is_some_and(|c| Arc::ptr_eq(c, &child)) {
                    return;
                }
                if ok {
                    match choice.as_str() {
                        "post" => engine.post_late(&a.posts),
                        "open" => drop(Command::new("xdg-open").arg("app").status()),
                        _ => {}
                    }
                    return;
                }
                sleep(scaled(10_000) as f64).await;
            }
        });
    }
}

struct Ask {
    method: String,
    path: String,
    headers: HashMap<String, String>,
    body: Vec<u8>,
    answer: async_channel::Sender<(u16, String, Vec<u8>)>,
}
enum Wrong {
    Problem(Problem),
    NotFound,
}
impl From<Problem> for Wrong {
    fn from(p: Problem) -> Self {
        Wrong::Problem(p)
    }
}

struct Host {
    engine: Engine,
    working: Rc<Cell<bool>>,
    pages: RefCell<Vec<Page>>,
}

impl Host {
    async fn route(&self, a: &Ask) -> Result<Value, Wrong> {
        let e = &self.engine;
        let b: Value = serde_json::from_slice(&a.body).unwrap_or(Value::Null);
        let text = |v: &Value, k: &str| v[k].as_str().unwrap_or("").to_string();
        let whole = |v: &Value| v.as_f64().map(|n| n as i64);
        let edit = || -> Res<PostEdit> {
            Ok(PostEdit {
                caption: text(&b, "caption"),
                media: serde_json::from_value(b["media"].clone()).unwrap_or_default(),
                targets: serde_json::from_value(b["targets"].clone()).map_err(|e| Problem::new(e.to_string()))?,
                time: whole(&b["when"]),
                draft: b["draft"] == true,
            })
        };
        let platform = |s: &str| Platform::of(s).ok_or(Wrong::NotFound);
        let parts: Vec<&str> = a.path.trim_matches('/').split('/').skip(1).collect();
        let shape = |v: &Value| (v["w"].as_u64().map(|n| n as u32), v["h"].as_u64().map(|n| n as u32), v["duration"].as_f64());

        Ok(match (a.method.as_str(), parts.as_slice()) {
            ("GET", ["state"]) => {
                let db = e.db();
                let accounts: Map<String, Value> =
                    db.accounts.iter().map(|(k, a)| (k.clone(), if let Some(p) = &a.problem { json!({ "label": a.label, "problem": p }) } else { json!({ "label": a.label }) })).collect();
                json!({ "posts": db.posts, "media": db.media, "settings": db.settings, "accounts": accounts, "offline": e.net.is_offline(), "alerts": self.working.get() })
            }
            ("POST", ["posts"]) => json!({ "id": e.create(edit()?).await? }),
            ("PUT", ["posts", id]) => json!(e.update(id, edit()?).await?),
            ("DELETE", ["posts", id]) => json!(e.delete(id).await?),
            ("POST", ["posts", id, "now"]) => json!(e.post_now(id)?),
            ("POST", ["posts", id, what, p]) => {
                let p = platform(p)?;
                json!(match *what {
                    "retry" => e.try_again(id, p)?,
                    "done" => e.mark_posted(id, p)?,
                    "placed" => e.mark_placed(id, p)?,
                    "unplaced" => e.mark_not_placed(id, p)?,
                    _ => return Err(Wrong::NotFound),
                })
            }
            ("POST", ["reschedule"]) => {
                let moves: Vec<(String, i64)> = b["moves"].as_array().into_iter().flatten().map(|m| (text(m, "id"), whole(&m["when"]).unwrap_or(0))).collect();
                json!(e.reschedule(&moves)?)
            }
            ("POST", ["late"]) => json!(e.post_late(&serde_json::from_value::<Vec<String>>(b["ids"].clone()).unwrap_or_default())),
            ("POST", ["clean"]) => json!({ "deleted": e.store.delete_spent(Some(0.0)) }),
            ("POST", ["alert-test"]) => json!({ "shown": true }),
            ("POST", ["media"]) => {
                let h: Value = a.headers.get("x-media").and_then(|h| serde_json::from_str(&decoded(h)).ok()).unwrap_or(Value::Null);
                let mut m = Store::item(&text(&h, "name"), a.headers.get("content-type").map_or("", String::as_str))?;
                (m.w, m.h, m.duration) = shape(&h);
                m.size = a.body.len() as u64;
                std::fs::write(e.store.copy_of(&m), &a.body).map_err(|e| Problem::new(e.to_string()))?;
                e.store.add(m.clone());
                e.store.save();
                json!(m)
            }
            ("POST", ["media", "link"]) => {
                let (name, sig, size) = (text(&b, "name"), text(&b, "sig"), b["size"].as_u64());
                let (Some(size), false) = (size, name.is_empty() || name.contains('/') || sig.is_empty()) else { return Err(Problem::new("Unreadable request.").into()) };
                let s = files::Search {
                    name: name.clone(),
                    size,
                    sig: sig.clone(),
                    renamed: false,
                    limit: Duration::from_secs(8),
                    start: files::places(&e.db(), &e.store.home),
                    skip: e.store.folder.clone(),
                };
                let Some(hit) = unblock(move || files::find(&s)).await else { return Ok(json!({ "found": false })) };
                let mut m = Store::item(&name, &text(&b, "type"))?;
                (m.w, m.h, m.duration) = shape(&b);
                (m.size, m.sig, m.mtime, m.path) = (size, Some(sig), files::facts(&hit).map_or(0.0, |f| f.mtime), Some(hit.to_string_lossy().into_owned()));
                e.store.add(m.clone());
                e.store.save();
                json!(m)
            }
            ("POST", ["media", id, "thumb"]) => {
                std::fs::write(e.store.thumb_of(id), &a.body).map_err(|e| Problem::new(e.to_string()))?;
                if let Some(m) = e.store.edit().media.get_mut(*id) {
                    m.thumb = true;
                }
                e.store.save();
                json!(null)
            }
            ("POST", ["media", id, "reveal"]) => {
                let path = e.db().media.get(*id).and_then(|m| m.path.clone()).unwrap_or_default();
                let _ = std::fs::write("gdbus.log", glib::filename_to_uri(path, None).map(|u| u.to_string()).unwrap_or_default());
                json!({ "shown": true })
            }
            ("PUT", ["settings"]) => {
                e.change_settings(|s| {
                    if let Some(v) = b["whenOffline"].as_str() {
                        s.when_offline = v.into();
                    }
                    if let Some(v) = whole(&b["graceMinutes"]) {
                        s.grace_minutes = v;
                    }
                    if let Some(v) = b["beyond"].as_str() {
                        s.beyond = v.into();
                    }
                    for (k, v) in b["via"].as_object().into_iter().flatten() {
                        s.via.insert(k.clone(), v.as_str().unwrap_or("").into());
                    }
                    for (k, v) in b["days"].as_object().into_iter().flatten() {
                        s.days.insert(k.clone(), whole(v).unwrap_or(0));
                    }
                    if let Some(v) = b.get("deleteAfterHours") {
                        s.delete_after_hours = v.as_f64();
                    }
                });
                json!(null)
            }
            ("POST", ["connect", "meta"]) => {
                let pages = meta::pages_for(&text(&b, "appId"), &text(&b, "appSecret"), &text(&b, "token")).await?;
                let list: Vec<Value> = pages.iter().map(|g| json!({ "id": g.id, "name": g.name })).collect();
                *self.pages.borrow_mut() = pages;
                json!({ "pages": list })
            }
            ("DELETE", ["connect", p]) => json!(e.disconnect(platform(p)?)),
            ("POST", ["meta", "page"]) => {
                let g = self.pages.borrow().iter().find(|g| b["pageId"] == g.id.as_str()).cloned().ok_or(Wrong::NotFound)?;
                json!(e.use_page(&g))
            }
            _ => return Err(Wrong::NotFound),
        })
    }

    async fn answer(&self, a: &Ask) -> (u16, String, Vec<u8>) {
        let page = |code: u16| (code, "text/plain".to_string(), vec![]);
        if a.method != "GET" && a.headers.get("origin").map(String::as_str) != Some("http://127.0.0.1:4680") {
            return page(403);
        }
        if let ["media", id, small @ ..] = a.path.trim_matches('/').split('/').collect::<Vec<_>>().as_slice() {
            let Some(m) = self.engine.db().media.get(*id).cloned() else { return page(404) };
            let file = if small.is_empty() { self.engine.store.source_of(&m) } else { self.engine.store.thumb_of(&m.id) };
            return match std::fs::read(file) {
                Ok(d) if a.headers.contains_key("range") => (206, m.mime, d[..d.len().min(10)].to_vec()),
                Ok(d) => (200, m.mime, d),
                Err(_) => page(404),
            };
        }
        let (code, v) = match self.route(a).await {
            Ok(v) => (200, if v.is_null() { json!({}) } else { v }),
            Err(Wrong::Problem(p)) => (400, json!({ "error": p.message })),
            Err(Wrong::NotFound) => (404, json!({ "error": "Not found." })),
        };
        (code, "application/json".into(), v.to_string().into_bytes())
    }
}

fn serve(c: TcpStream, to: &async_channel::Sender<Ask>) -> Option<()> {
    let mut r = BufReader::new(c);
    let mut line = String::new();
    r.read_line(&mut line).ok()?;
    let mut words = line.split_whitespace();
    let (method, path) = (words.next()?.to_string(), words.next()?.to_string());
    let mut headers = HashMap::new();
    loop {
        let mut h = String::new();
        r.read_line(&mut h).ok()?;
        match h.trim().split_once(':') {
            Some((k, v)) => headers.insert(k.to_lowercase(), v.trim().to_string()),
            None => break,
        };
    }
    let mut body = vec![0; headers.get("content-length").and_then(|n| n.parse().ok()).unwrap_or(0)];
    r.read_exact(&mut body).ok()?;
    let (tx, rx) = async_channel::bounded(1);
    to.send_blocking(Ask { method, path, headers, body, answer: tx }).ok()?;
    let (code, mime, data) = rx.recv_blocking().ok()?;
    let mut c = r.into_inner();
    write!(c, "HTTP/1.1 {code} -\r\nContent-Type: {mime}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", data.len()).ok()?;
    c.write_all(&data).ok()
}

/// Plays the browser during a sign-in, with some visitors that must be turned away.
async fn sign_ins() {
    async fn visit(path: String) -> String {
        unblock(move || {
            let mut c = TcpStream::connect("127.0.0.1:4680").expect("nobody answers");
            write!(c, "GET {path} HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n").unwrap();
            let mut s = String::new();
            let _ = c.read_to_string(&mut s);
            format!("{} {}", s.split(' ').nth(1).unwrap_or(""), s.rsplit('>').next().unwrap_or(""))
        })
        .await
    }
    for p in [Platform::X, Platform::YouTube] {
        for ok in [true, false] {
            let r = SignIn::new()
                .run(p, "my-id", "my-secret", |url| {
                    let q: HashMap<String, String> = url.split_once('?').unwrap().1.split('&').filter_map(|f| f.split_once('=')).map(|(k, v)| (k.into(), decoded(v))).collect();
                    println!("{}: opens {}, asks for {}, {}, back to {}", p.id(), url.split('/').nth(2).unwrap(), q["scope"], q["code_challenge_method"], q["redirect_uri"]);
                    spawn(async move {
                        let at = format!("/auth/{}/callback", p.id());
                        println!("  stranger: {}", visit(format!("{at}?code=evil&state=guess")).await);
                        println!("  other page: {}", visit("/favicon.ico".into()).await);
                        println!("  real: {}", visit(format!("{at}?state={}&{}", q["state"], if ok { "code=good" } else { "error=access_denied" })).await);
                    });
                })
                .await;
            sleep(300.0).await;
            match r {
                Ok(a) => println!("  signed in as {}", a.label),
                Err(e) => println!("  stopped: {e}"),
            }
        }
    }
    let (one, two) = (SignIn::new(), SignIn::new());
    let first = one.clone();
    spawn(async move { println!("first: {}", first.run(Platform::X, "i", "s", |_| ()).await.err().unwrap()) });
    sleep(300.0).await;
    one.stop();
    let second = two.clone();
    spawn(async move { println!("second: {}", second.run(Platform::X, "i", "s", |_| println!("second sign-in opened")).await.err().unwrap()) });
    sleep(800.0).await;
    two.stop();
    sleep(300.0).await;
}

fn main() {
    let base = env("GRAPH_BASE");
    let probe = Some(env("NET_URL")).filter(|p| !p.is_empty());
    let e = web::Endpoints {
        google: env("GOOGLE_BASE"),
        google_token: env("GOOGLE_TOKEN_URL"),
        graph: format!("{base}/v25.0"),
        graph_video: format!("{base}/v25.0"),
        rupload: base,
        x: env("X_BASE"),
        probe,
    };
    web::ENDPOINTS.with_borrow_mut(|x| *x = Rc::new(e));
    SCALE.set(number("RETRY_SCALE", 1.0));
    POLL.set(number("POLL_MS", 5000.0));
    let main = glib::MainLoop::new(None, false);

    if std::env::args().nth(1).as_deref() == Some("signin") {
        glib::MainContext::default().block_on(sign_ins());
        return;
    }

    let store = Store::open(&PathBuf::from(env("DATA_DIR")), Path::new(&env("FIND_HOME"))).expect("the store opens");
    let engine = Engine::new(store);
    let working = Rc::new(Cell::new(false));
    if env("ALERTS") != "off" {
        let alerts = Alerts::new(engine.clone(), Notify { engine: engine.clone(), working: working.clone(), open: Rc::default() });
        engine.on_tick(move || alerts.update());
    }
    let (tx, rx) = async_channel::unbounded();
    let listener = TcpListener::bind("127.0.0.1:4680").expect("port 4680 is free");
    std::thread::spawn(move || {
        for c in listener.incoming().flatten() {
            let tx = tx.clone();
            std::thread::spawn(move || serve(c, &tx));
        }
    });
    let host = Rc::new(Host { engine: engine.clone(), working, pages: RefCell::default() });
    glib::MainContext::default().spawn_local(async move {
        engine.start();
        let (a, b) = (engine.clone(), engine.clone());
        glib::timeout_add_local(Duration::from_secs_f64(number("TICK_MS", 5000.0) / 1000.0), move || {
            a.tick();
            glib::ControlFlow::Continue
        });
        glib::timeout_add_local(Duration::from_millis(scaled(MINUTE).max(1) as u64), move || {
            b.housekeeping();
            glib::ControlFlow::Continue
        });
        println!("running");
        while let Ok(ask) = rx.recv().await {
            let host = host.clone();
            spawn(async move {
                let answer = host.answer(&ask).await;
                let _ = ask.answer.send(answer).await;
            });
        }
    });
    main.run();
}
