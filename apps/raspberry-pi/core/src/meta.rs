//! Facebook Pages and Instagram share one sign-in from Meta.

use crate::models::*;
use crate::rules::Platform;
use crate::store::Store;
use crate::web::*;
use crate::{POLL, sleep};
use regex::Regex;
use serde_json::{Value, json};

const FB: Platform = Platform::Facebook;
const IG: Platform = Platform::Instagram;

/// Where a post ended up.
pub struct Published {
    pub id: String,
    pub url: String,
    pub video: bool,
}

#[derive(Clone, Debug)]
pub struct Page {
    pub id: String,
    pub name: String,
    pub token: String,
    pub instagram_id: Option<String>,
    pub instagram_name: Option<String>,
}

fn graph() -> String {
    endpoints().graph.clone()
}
async fn get(p: Platform, path: &str, q: &[(&str, &str)]) -> Res<Value> {
    Request::new(p, "GET", format!("{}/{path}?{}", graph(), query(q)), Body::None).call().await
}
/// The Page's id and its token.
fn page(s: &Store) -> Res<(String, String)> {
    let db = s.db();
    let a = db.accounts.get(FB.id()).ok_or_else(|| Problem::reconnect("Reconnect Facebook in Accounts."))?;
    Ok((a.page_id.clone().unwrap_or_default(), a.token.clone().unwrap_or_default()))
}
pub(crate) fn whole(s: &Store, m: &MediaItem) -> Slice {
    Slice { path: s.source_of(m), from: 0, size: m.size }
}
fn items(s: &Store, post: &Post) -> Vec<MediaItem> {
    s.db().items(post).cloned().collect()
}

/// Upload a photo to the Page without showing it. Facebook posts attach it, and Instagram uses its web address.
async fn hidden_photo(s: &Store, p: Platform, m: &MediaItem) -> Res<String> {
    let (page, token) = page(s)?;
    let body = parts(&[("access_token", &token), ("published", "false"), ("temporary", "true")], "source", &m.file, &m.mime, whole(s, m));
    Request::new(p, "POST", format!("{}/{page}/photos", graph()), body).call().await?.need("id")
}

/// With `publish_at`, gives the post to Facebook's own scheduler instead of publishing it now.
pub async fn publish_facebook(s: &Store, post: &Post, publish_at: Option<i64>) -> Res<Published> {
    let message = post.text_for(FB).to_string();
    let items = items(s, post);
    let (page, token) = page(s)?;
    let time = publish_at.map(|t| (t / 1000).to_string());
    let mut fields = vec![];
    if let Some(t) = &time {
        fields.extend([("published", "false"), ("scheduled_publish_time", t.as_str())]);
    }
    let last = |url: String, body: Body| {
        let mut r = Request::new(FB, "POST", url, body).publishes();
        r.warn = publish_at.map(|_| "The connection dropped while Facebook was taking this post. Look at the planner in Meta Business Suite first, and only try again if the post isn't there.".into());
        r
    };

    if let Some(m) = items.first().filter(|m| m.is_video()) {
        fields.extend([("access_token", token.as_str()), ("description", message.as_str())]);
        let body = parts(&fields, "source", &m.file, &m.mime, whole(s, m));
        let id = last(format!("{}/{page}/videos", endpoints().graph_video), body).call().await?.need("id")?;
        return Ok(Published { url: format!("https://www.facebook.com/{id}"), id, video: true });
    }
    let mut attached = vec![];
    for (i, m) in items.iter().enumerate() {
        attached.push((format!("attached_media[{i}]"), json!({ "media_fbid": hidden_photo(s, FB, m).await? }).to_string()));
    }
    fields.extend([("message", message.as_str()), ("access_token", token.as_str())]);
    fields.extend(attached.iter().map(|(k, v)| (k.as_str(), v.as_str())));
    let link = Regex::new(r"https?://\S+").unwrap().find(&message).map(|m| m.as_str().to_string()).filter(|_| items.is_empty());
    if let Some(l) = &link {
        fields.push(("link", l));
    }
    let id = last(format!("{}/{page}/feed", graph()), form(&fields)).call().await?.need("id")?;
    Ok(Published { url: format!("https://www.facebook.com/{id}"), id, video: false })
}

// ---------- posts that Facebook's scheduler is holding ----------

pub async fn is_live(s: &Store, t: &Target) -> Res<bool> {
    let field = if t.video { "published" } else { "is_published" };
    let r = get(FB, t.remote_id.as_deref().unwrap_or(""), &[("fields", field), ("access_token", &page(s)?.1)]).await?;
    Ok(r.at(field).as_bool() == Some(true))
}
pub async fn move_scheduled(s: &Store, t: &Target, time: i64) -> Res<()> {
    let body = form(&[("scheduled_publish_time", &(time / 1000).to_string()), ("access_token", &page(s)?.1)]);
    Request::new(FB, "POST", format!("{}/{}", graph(), t.remote_id.as_deref().unwrap_or("")), body).call().await?;
    Ok(())
}
pub async fn unschedule(s: &Store, t: &Target) -> Res<()> {
    // Never delete something people can already see.
    if is_live(s, t).await? {
        return Err(Problem { live: true, ..Problem::new("Facebook has already published this post.") });
    }
    let url = format!("{}/{}?{}", graph(), t.remote_id.as_deref().unwrap_or(""), query(&[("access_token", &page(s)?.1)]));
    Request::new(FB, "DELETE", url, Body::None).call().await?;
    Ok(())
}

// ---------- Instagram ----------

struct Instagram<'a> {
    s: &'a Store,
    id: String,
    token: String,
}
impl Instagram<'_> {
    async fn make(&self, fields: &[(&str, &str)]) -> Res<Value> {
        let mut f = fields.to_vec();
        f.push(("access_token", &self.token));
        Request::new(IG, "POST", format!("{}/{}/media", graph(), self.id), form(&f)).call().await
    }

    async fn container(&self, m: &MediaItem, extra: (&str, &str), child: bool) -> Res<String> {
        if !m.is_video() {
            let photo = hidden_photo(self.s, IG, m).await?;
            let r = get(IG, &photo, &[("fields", "images"), ("access_token", &self.token)]).await?;
            let best = r.at("images").as_array().and_then(|a| a.iter().max_by_key(|i| i.at("width").as_i64().unwrap_or(0))).ok_or_else(|| Problem::retry("Instagram couldn't load the photo."))?;
            return self.make(&[("image_url", &best.need("source")?), extra]).await?.need("id");
        }
        let c = self.make(&[("media_type", if child { "VIDEO" } else { "REELS" }), ("upload_type", "resumable"), ("share_to_feed", if child { "" } else { "true" }), extra]).await?;
        let id = c.need("id")?;
        let to = c.at("uri").text().unwrap_or_else(|| format!("{}/ig-api-upload/v25.0/{id}", endpoints().rupload));
        let body = Body::File { mime: m.mime.clone(), before: vec![], file: whole(self.s, m), after: vec![] };
        Request::new(IG, "POST", to, body).header("Authorization", format!("OAuth {}", self.token)).header("offset", "0").header("file_size", m.size.to_string()).call().await?;
        Ok(id)
    }

    async fn ready(&self, id: &str) -> Res<()> {
        let until = now() + 15 * MINUTE;
        while now() < until {
            let r = get(IG, id, &[("fields", "status_code,status"), ("access_token", &self.token)]).await?;
            match r.at("status_code").as_str() {
                Some("FINISHED") => return Ok(()),
                Some("ERROR" | "EXPIRED") => return fail(format!("Instagram couldn't process the file. {}", r.at("status").text().unwrap_or_default()).trim()),
                _ => sleep(POLL.get()).await,
            }
        }
        Err(Problem::retry("Instagram is taking too long to process the file."))
    }
}

pub async fn publish_instagram(s: &Store, post: &Post) -> Res<Published> {
    let i = {
        let db = s.db();
        let a = db.accounts.get(IG.id()).ok_or_else(|| Problem::reconnect("Reconnect Instagram in Accounts."))?;
        Instagram { s, id: a.ig_id.clone().unwrap_or_default(), token: a.token.clone().unwrap_or_default() }
    };
    let caption = post.text_for(IG);
    let items = items(s, post);
    let creation = if let [one] = items.as_slice() {
        i.container(one, ("caption", caption), false).await?
    } else {
        let mut children = vec![];
        for m in &items {
            children.push(i.container(m, ("is_carousel_item", "true"), true).await?);
        }
        for c in &children {
            i.ready(c).await?;
        }
        i.make(&[("media_type", "CAROUSEL"), ("caption", caption), ("children", &children.join(","))]).await?.need("id")?
    };
    i.ready(&creation).await?;
    let id = Request::new(IG, "POST", format!("{}/{}/media_publish", graph(), i.id), form(&[("creation_id", &creation), ("access_token", &i.token)])).publishes().call().await?.need("id")?;
    let link = get(IG, &id, &[("fields", "permalink"), ("access_token", &i.token)]).await.ok().and_then(|r| r.at("permalink").text());
    Ok(Published { id, url: link.unwrap_or_else(|| "https://www.instagram.com/".into()), video: false })
}

/// Swap the short token for a long one, then list the Pages it can post to. The app secret is used once and never saved.
pub async fn pages_for(app_id: &str, app_secret: &str, token: &str) -> Res<Vec<Page>> {
    let longer =
        get(FB, "oauth/access_token", &[("grant_type", "fb_exchange_token"), ("client_id", app_id), ("client_secret", app_secret), ("fb_exchange_token", token)]).await?.need("access_token")?;
    let r = get(FB, "me/accounts", &[("fields", "id,name,access_token,instagram_business_account{id,username}"), ("limit", "100"), ("access_token", &longer)]).await?;
    let mut pages = vec![];
    for g in r.at("data").as_array().into_iter().flatten() {
        let ig = g.at("instagram_business_account");
        pages.push(Page { id: g.need("id")?, name: g.need("name")?, token: g.need("access_token")?, instagram_id: ig.at("id").text(), instagram_name: ig.at("username").text() });
    }
    if pages.is_empty() { fail("That token has no Facebook Pages. When you generate it, tick your Page in the Facebook window.") } else { Ok(pages) }
}
