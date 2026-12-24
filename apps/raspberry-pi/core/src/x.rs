use crate::meta::Published;
use crate::models::*;
use crate::rules::Platform;
use crate::store::Store;
use crate::web::*;
use crate::{POLL, sleep};
use base64::Engine as _;
use base64::prelude::BASE64_STANDARD;
use serde_json::{Value, json};

const P: Platform = Platform::X;
const CHUNK: u64 = 4 * 1024 * 1024;

fn at(path: &str) -> String {
    format!("{}/2/{path}", endpoints().x)
}

/// Asks for a new token, as an app with a secret or without one.
pub(crate) fn token_request(id: &str, secret: &str, fields: &[(&str, &str)]) -> Request {
    let r = Request::new(P, "POST", at("oauth2/token"), form(fields));
    if secret.is_empty() { r } else { r.header("Authorization", format!("Basic {}", BASE64_STANDARD.encode(format!("{}:{}", encoded(id), encoded(secret))))) }
}

pub async fn token(s: &Store) -> Res<String> {
    // X swaps the refresh token each time, so only one refresh may run at once.
    while REFRESHING.get() {
        sleep(20.0).await;
    }
    let a = s.db().accounts.get(P.id()).cloned().ok_or_else(|| Problem::reconnect("Reconnect X in Accounts."))?;
    if let Some(t) = a.access_token.filter(|_| a.expires_at > now() + 120_000) {
        return Ok(t);
    }
    REFRESHING.set(true);
    let (id, old) = (a.client_id.unwrap_or_default(), a.refresh_token.unwrap_or_default());
    let r = token_request(&id, a.client_secret.as_deref().unwrap_or(""), &[("grant_type", "refresh_token"), ("refresh_token", &old), ("client_id", &id)]).call().await;
    REFRESHING.set(false);
    let r = r?;
    let token = r.need("access_token")?;
    let expires = expiry(&r)?;
    if let Some(a) = s.edit().accounts.get_mut(P.id()) {
        a.access_token = Some(token.clone());
        a.refresh_token = r.at("refresh_token").text().or(Some(old));
        a.expires_at = expires;
    }
    s.save();
    Ok(token)
}
thread_local! {
    static REFRESHING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}
pub(crate) fn expiry(r: &Value) -> Res<i64> {
    Ok(now() + r.need("expires_in")?.parse::<i64>().map_err(|_| Problem::new("The answer had no valid end time."))? * 1000)
}

async fn upload(s: &Store, m: &MediaItem) -> Res<String> {
    let category = if m.is_video() {
        "tweet_video"
    } else if m.mime == "image/gif" {
        "tweet_gif"
    } else {
        "tweet_image"
    };
    let start = json!({ "media_type": m.mime, "total_bytes": m.size, "media_category": category });
    let id = Request::new(P, "POST", at("media/upload/initialize"), json(&start)).bearer(token(s).await?).call().await?.at("data").need("id")?;
    for (i, from) in (0..m.size).step_by(CHUNK as usize).enumerate() {
        let part = Slice { path: s.source_of(m), from, size: CHUNK.min(m.size - from) };
        let body = parts(&[("segment_index", &i.to_string())], "media", "chunk", "application/octet-stream", part);
        Request::new(P, "POST", at(&format!("media/upload/{id}/append")), body).bearer(token(s).await?).call().await?;
    }
    let mut info = Request::new(P, "POST", at(&format!("media/upload/{id}/finalize")), nothing()).bearer(token(s).await?).call().await?.at("data").at("processing_info").clone();
    let until = now() + 15 * MINUTE;
    while !info.is_null() && info.at("state").as_str() != Some("succeeded") {
        if info.at("state").as_str() == Some("failed") {
            return fail(format!("X couldn't process the file. {}", info.at("error").at("message").text().unwrap_or_default()).trim());
        }
        if now() > until {
            return Err(Problem::retry("X is taking too long to process the video."));
        }
        sleep(POLL.get().min(info.at("check_after_secs").as_f64().unwrap_or(5.0) * 1000.0)).await;
        info = Request::new(P, "GET", at(&format!("media/upload?command=STATUS&media_id={id}")), Body::None).bearer(token(s).await?).call().await?.at("data").at("processing_info").clone();
    }
    Ok(id)
}

pub async fn publish(s: &Store, post: &Post) -> Res<Published> {
    let items: Vec<MediaItem> = s.db().items(post).cloned().collect();
    let mut ids = vec![];
    for m in &items {
        ids.push(upload(s, m).await?);
    }
    let mut body = json!({ "text": post.text_for(P) });
    if !ids.is_empty() {
        body["media"] = json!({ "media_ids": ids });
    }
    let id = Request::new(P, "POST", at("tweets"), json(&body)).bearer(token(s).await?).publishes().call().await?.at("data").need("id")?;
    let who = s.db().accounts.get(P.id()).and_then(|a| a.username.clone()).unwrap_or_else(|| "i/web".into());
    Ok(Published { url: format!("https://x.com/{who}/status/{id}"), id, video: false })
}

pub async fn username(token: &str) -> Res<String> {
    Request::new(P, "GET", at("users/me"), Body::None).bearer(token.into()).call().await?.at("data").need("username")
}
