use crate::meta::Published;
use crate::models::*;
use crate::rules::Platform;
use crate::store::Store;
use crate::web::*;
use crate::x::expiry;
use crate::{POLL, sleep};
use serde_json::{Value, json};
use std::rc::Rc;

const P: Platform = Platform::YouTube;
const CHUNK: u64 = 16 * 1024 * 1024;

fn at(path: &str) -> String {
    format!("{}{path}", endpoints().google)
}

pub async fn token(s: &Store) -> Res<String> {
    let a = s.db().accounts.get(P.id()).cloned().ok_or_else(|| Problem::reconnect("Reconnect YouTube in Accounts."))?;
    if let Some(t) = a.access_token.filter(|_| a.expires_at > now() + 120_000) {
        return Ok(t);
    }
    let (id, secret, refresh) = (a.client_id.unwrap_or_default(), a.client_secret.unwrap_or_default(), a.refresh_token.unwrap_or_default());
    let r =
        Request::new(P, "POST", endpoints().google_token.clone(), form(&[("client_id", &id), ("client_secret", &secret), ("refresh_token", &refresh), ("grant_type", "refresh_token")])).call().await?;
    let token = r.need("access_token")?;
    let expires = expiry(&r)?;
    if let Some(a) = s.edit().accounts.get_mut(P.id()) {
        a.access_token = Some(token.clone());
        a.expires_at = expires;
    }
    s.save();
    Ok(token)
}

fn resource(post: &Post, publish_at: Option<i64>) -> Value {
    let t = post.on(P).cloned().unwrap_or_default();
    let tags: Vec<&str> = t.tags.as_deref().unwrap_or("").split(',').map(str::trim).filter(|s| !s.is_empty()).collect();
    let mut r = json!({
        "snippet": { "title": t.title.as_deref().unwrap_or("").trim(), "description": post.text_for(P), "tags": tags, "categoryId": t.category.as_deref().unwrap_or("22") },
        "status": { "privacyStatus": if publish_at.is_none() { t.visibility() } else { "private" }, "selfDeclaredMadeForKids": t.kids },
    });
    if let Some(time) = publish_at.and_then(chrono::DateTime::from_timestamp_millis) {
        r["status"]["publishAt"] = time.format("%Y-%m-%dT%H:%M:%S%.3fZ").to_string().into();
    }
    r
}

/// With `publish_at`, uploads now as private and lets YouTube make it public at that time.
pub async fn publish(s: &Store, net: &Rc<Connectivity>, post: &Post, publish_at: Option<i64>) -> Res<Published> {
    let m = s.db().items(post).next().cloned().ok_or_else(|| Problem::new("YouTube needs a video."))?;
    let start = Request::new(P, "POST", at("/upload/youtube/v3/videos?uploadType=resumable&part=snippet,status"), json(&resource(post, publish_at)))
        .bearer(token(s).await?)
        .header("X-Upload-Content-Length", m.size.to_string())
        .header("X-Upload-Content-Type", m.mime.clone())
        .send()
        .await?;
    if !start.ok() {
        return Err(explain(P, &start, None));
    }
    let session = start.header("Location").ok_or_else(|| Problem::retry("YouTube didn't say where to send the video."))?.to_string();

    let mut sent = 0;
    let mut stumbles = 0;
    let id = loop {
        match step(s, &session, &m, sent).await {
            Ok(Step::Done(id)) => break id,
            Ok(Step::Next(n)) => {
                sent = n;
                stumbles = 0;
            }
            Err(e) if !e.retry => return Err(e),
            // The upload session remembers its place, so ask it where to carry on from.
            Err(_) => {
                if !net.check().await {
                    net.until_online().await;
                } else {
                    stumbles += 1;
                    if stumbles > 5 {
                        return fail("The upload to YouTube kept dropping. Check YouTube Studio before trying again.");
                    }
                }
                sleep(POLL.get() * stumbles as f64).await;
                if let Ok(r) = put(s, &session, nothing(), format!("bytes */{}", m.size)).await {
                    if r.status == 308 {
                        sent = resume_at(&r);
                    } else if r.ok() {
                        break r.body.need("id")?;
                    }
                }
            }
        }
    };
    Ok(Published { url: format!("https://youtu.be/{id}"), id, video: false })
}

enum Step {
    Next(u64),
    Done(String),
}
async fn step(s: &Store, session: &str, m: &MediaItem, from: u64) -> Res<Step> {
    let n = CHUNK.min(m.size.saturating_sub(from));
    let r = if n > 0 {
        let body = Body::File { mime: m.mime.clone(), before: vec![], file: Slice { path: s.source_of(m), from, size: n }, after: vec![] };
        put(s, session, body, format!("bytes {from}-{}/{}", from + n - 1, m.size)).await?
    } else {
        put(s, session, nothing(), format!("bytes */{}", m.size)).await?
    };
    match r.status {
        308 => Ok(Step::Next(resume_at(&r))),
        200..=299 => Ok(Step::Done(r.body.need("id")?)),
        500.. => Err(Problem::retry(format!("YouTube had a problem (error {}).", r.status))),
        _ => Err(explain(P, &r, None)),
    }
}
async fn put(s: &Store, url: &str, body: Body, range: String) -> Res<Reply> {
    Request::new(P, "PUT", url.into(), body).bearer(token(s).await?).header("Content-Range", range).send().await
}
fn resume_at(r: &Reply) -> u64 {
    r.header("Range").and_then(|h| h.rsplit('-').next()?.parse::<u64>().ok()).map_or(0, |n| n + 1)
}

pub async fn privacy(s: &Store, id: &str) -> Res<Option<String>> {
    let r = Request::new(P, "GET", at(&format!("/youtube/v3/videos?part=status&id={}", encoded(id))), Body::None).bearer(token(s).await?).call().await?;
    Ok(r.at("items").first().at("status").at("privacyStatus").text())
}

/// Change the time or text of a video that YouTube already has.
pub async fn update(s: &Store, post: &Post, publish_at: Option<i64>) -> Res<()> {
    let mut body = resource(post, publish_at);
    body["id"] = post.on(P).and_then(|t| t.remote_id.clone()).into();
    Request::new(P, "PUT", at("/youtube/v3/videos?part=snippet,status"), json(&body)).bearer(token(s).await?).call().await?;
    Ok(())
}

/// Cancel the release. The video stays on the channel as private.
pub async fn hold(s: &Store, id: &str) -> Res<()> {
    let body = json!({ "id": id, "status": { "privacyStatus": "private" } });
    Request::new(P, "PUT", at("/youtube/v3/videos?part=status"), json(&body)).bearer(token(s).await?).call().await?;
    Ok(())
}

pub async fn channel(token: &str) -> Res<String> {
    let r = Request::new(P, "GET", at("/youtube/v3/channels?part=snippet&mine=true"), Body::None).bearer(token.into()).call().await?;
    r.at("items").first().at("snippet").at("title").text().ok_or_else(|| Problem::new("That Google account doesn't have a YouTube channel."))
}
