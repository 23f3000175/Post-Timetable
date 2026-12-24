import Foundation

struct Published { var remoteId: String; var url: String; var video = false }

@MainActor protocol HasStore { var store: Store { get } }
extension HasStore {
    func account(_ p: Platform) throws -> Account {
        guard let a = store.db.accounts[p.id] else { throw PublishError("Reconnect \(p.title) in Accounts, so the app can post there.") }
        return a
    }
    func item(_ id: String) throws -> MediaItem {
        guard let m = store.db.media[id] else { throw PublishError("A photo or video in this post is gone. Open the post and add it again.") }
        return m
    }
    func file(_ m: MediaItem) -> Body { .file(m.type, store.source(of: m), count: m.size) }
}

// MARK: YouTube

@MainActor final class YouTubeApi: HasStore {
    let store: Store
    private let net: Connectivity
    private let p = Platform.youtube
    private static let chunk: Int64 = 16 * 1024 * 1024
    init(_ store: Store, _ net: Connectivity) { self.store = store; self.net = net }

    private func token() async throws -> String {
        let a = try account(p)
        if let t = a.accessToken, a.expiresAt > Clock.now() + 120_000 { return t }
        let r = try await Web.call(p, "POST", Endpoints.googleToken, .form([("client_id", a.clientId), ("client_secret", a.clientSecret), ("refresh_token", a.refreshToken), ("grant_type", "refresh_token")]))
        let t = try r.need("access_token")
        store.db.accounts[p.id]?.accessToken = t
        store.db.accounts[p.id]?.expiresAt = Clock.now() + Int64(r["expires_in"].int ?? 3600) * 1000
        store.save()
        return t
    }

    private func resource(_ post: Post, _ publishAt: Int64?) -> [String: Any] {
        let t = post[p] ?? Target()
        var status: [String: Any] = ["privacyStatus": publishAt == nil ? t.visibility : "private", "selfDeclaredMadeForKids": t.kids]
        if let publishAt {
            // Whole seconds and milliseconds apart, so no rounding creeps in.
            status["publishAt"] = String(Date(timeIntervalSince1970: Double(publishAt / 1000)).formatted(.iso8601).dropLast()) + String(format: ".%03dZ", Int(publishAt % 1000))
        }
        return ["snippet": [
            "title": (t.title ?? "").trimmingCharacters(in: .whitespacesAndNewlines), "description": post.text(for: p), "categoryId": t.category ?? "22",
            "tags": (t.tags ?? "").split(separator: ",").map { $0.trimmingCharacters(in: .whitespaces) }.filter { !$0.isEmpty },
        ] as [String: Any], "status": status]
    }

    /// - Parameter publishAt: Upload now as private and let YouTube make it public at that time.
    func publish(_ post: Post, _ publishAt: Int64?) async throws -> Published {
        let m = try item(post.media[0])
        let start = try await Web.send(p, "POST", "\(Endpoints.google)/upload/youtube/v3/videos?uploadType=resumable&part=snippet,status", .json(resource(post, publishAt)), bearer: try await token(),
            headers: ["X-Upload-Content-Length": "\(m.size)", "X-Upload-Content-Type": m.type])
        guard start.ok else { throw Web.explain(p, start) }
        guard let session = start.headers["location"] else { throw PublishError("YouTube didn't say where to send the video.", retry: true) }

        var sent: Int64 = 0, stumbles: Int64 = 0, id: String?
        func put(_ body: Body, _ range: String) async throws -> Reply { try await Web.send(p, "PUT", session, body, bearer: try await token(), headers: ["Content-Range": range]) }
        func resumeAt(_ r: Reply) -> Int64 { r.headers["range"]?.split(separator: "-").last.flatMap { Int64($0) }.map { $0 + 1 } ?? 0 }
        while id == nil {
            do {
                let n = min(Self.chunk, m.size - sent)
                let r = try await put(.file(m.type, store.source(of: m), from: sent, count: n), n > 0 ? "bytes \(sent)-\(sent + n - 1)/\(m.size)" : "bytes */\(m.size)")
                if r.status == 308 { sent = resumeAt(r); stumbles = 0 }
                else if r.ok { id = try r.body.need("id") }
                else if r.status >= 500 { throw PublishError("YouTube had a problem (error \(r.status)).", retry: true) }
                else { throw Web.explain(p, r) }
            } catch let e as PublishError where e.retry {
                // The upload session remembers its place, so ask it where to carry on from.
                if !(await net.check()) { await net.untilOnline() }
                else {
                    stumbles += 1
                    if stumbles > 5 { throw PublishError("The upload to YouTube kept dropping. Check YouTube Studio before trying again.") }
                }
                await Clock.sleep(Clock.poll * stumbles)
                if let r = try? await put(.nothing, "bytes */\(m.size)") {
                    if r.status == 308 { sent = resumeAt(r) } else if r.ok { id = try r.body.need("id") }
                }
            }
        }
        return Published(remoteId: id!, url: "https://youtu.be/\(id!)")
    }

    func privacy(_ id: String) async throws -> String? {
        try await Web.call(p, "GET", "\(Endpoints.google)/youtube/v3/videos?part=status&id=\(id.encoded)", bearer: token())["items"].first["status"]["privacyStatus"].text
    }

    /// Changes the time or text of a video that YouTube already has.
    func update(_ post: Post, _ publishAt: Int64?) async throws {
        var body = resource(post, publishAt)
        body["id"] = post[p]?.remoteId ?? ""
        try await Web.call(p, "PUT", "\(Endpoints.google)/youtube/v3/videos?part=snippet,status", .json(body), bearer: token())
    }

    /// Cancels the release. The video stays on the channel as private.
    func hold(_ id: String) async throws {
        try await Web.call(p, "PUT", "\(Endpoints.google)/youtube/v3/videos?part=status", .json(["id": id, "status": ["privacyStatus": "private"]]), bearer: token())
    }

    static func channel(_ accessToken: String) async throws -> String {
        guard let name = try await Web.call(.youtube, "GET", "\(Endpoints.google)/youtube/v3/channels?part=snippet&mine=true", bearer: accessToken)["items"].first["snippet"]["title"].text else { throw PublishError("That Google account doesn't have a YouTube channel.") }
        return name
    }
}

// MARK: Facebook and Instagram

public struct MetaPage: Identifiable, Sendable { public let id, name: String; let token: String; let instagramId: String?; public let instagramName: String? }

/// Facebook Pages and Instagram share one sign-in from Meta.
@MainActor public final class MetaApi: HasStore {
    let store: Store
    private let fb = Platform.facebook, ig = Platform.instagram
    init(_ store: Store) { self.store = store }

    private func page() throws -> (id: String, token: String) {
        guard let id = try account(fb).pageId, let token = try account(fb).token else { throw PublishError("Reconnect Facebook in Accounts.", reconnect: true) }
        return (id, token)
    }

    /// Uploads a photo to the Page without showing it. Facebook posts attach it, and Instagram uses its web address.
    private func hiddenPhoto(_ p: Platform, _ m: MediaItem) async throws -> String {
        let page = try page()
        return try await Web.call(p, "POST", "\(Endpoints.graph)/\(page.id)/photos", .parts([("access_token", page.token), ("published", "false"), ("temporary", "true")], file: ("source", m.file, file(m)))).need("id")
    }

    /// - Parameter publishAt: Give the post to Facebook's own scheduler instead of publishing it now.
    func publishFacebook(_ post: Post, _ publishAt: Int64?) async throws -> Published {
        let page = try page(), message = post.text(for: fb), items = try post.media.map(item)
        let later = publishAt.map { [("published", "false"), ("scheduled_publish_time", "\($0 / 1000)")] } ?? []
        let warn = publishAt == nil ? nil : "The connection dropped while Facebook was taking this post. Look at the planner in Meta Business Suite first, and only try again if the post isn't there."
        if let m = items.first, m.isVideo {
            let id = try await Web.call(fb, "POST", "\(Endpoints.graphVideo)/\(page.id)/videos", .parts([("access_token", page.token), ("description", message)] + later, file: ("source", m.file, file(m))), final: true, warn: warn).need("id")
            return Published(remoteId: id, url: "https://www.facebook.com/\(id)", video: true)
        }
        var fields: [(String, String?)] = [("message", message), ("access_token", page.token)] + later.map { ($0.0, $0.1) }
        for (i, m) in items.enumerated() { fields.append(("attached_media[\(i)]", "{\"media_fbid\":\"\(try await hiddenPhoto(fb, m))\"}")) }
        if items.isEmpty, let r = message.range(of: #"https?://\S+"#, options: .regularExpression) { fields.append(("link", String(message[r]))) }
        let id = try await Web.call(fb, "POST", "\(Endpoints.graph)/\(page.id)/feed", .form(fields), final: true, warn: warn).need("id")
        return Published(remoteId: id, url: "https://www.facebook.com/\(id)")
    }

    // Posts that Facebook's scheduler is holding.
    func isLive(_ t: Target) async throws -> Bool {
        let field = t.video ? "published" : "is_published"
        return try await Self.get(fb, t.remoteId ?? "", [("fields", field), ("access_token", try page().token)])[field].text == "true"
    }
    func moveScheduled(_ t: Target, _ time: Int64) async throws {
        try await Web.call(fb, "POST", "\(Endpoints.graph)/\(t.remoteId ?? "")", .form([("scheduled_publish_time", "\(time / 1000)"), ("access_token", try page().token)]))
    }
    func unschedule(_ t: Target) async throws {
        // Never delete something people can already see.
        if try await isLive(t) { throw PublishError("Facebook has already published this post.", live: true) }
        try await Web.call(fb, "DELETE", "\(Endpoints.graph)/\(t.remoteId ?? "")?access_token=\(try page().token.encoded)")
    }

    func publishInstagram(_ post: Post) async throws -> Published {
        guard let me = try account(ig).igId, let token = try account(ig).token else { throw PublishError("Reconnect Instagram in Accounts.", reconnect: true) }
        let caption = post.text(for: ig), items = try post.media.map(item), ig = self.ig

        func make(_ f: [(String, String?)]) async throws -> JSON { try await Web.call(ig, "POST", "\(Endpoints.graph)/\(me)/media", .form(f + [("access_token", token)])) }

        func container(_ m: MediaItem, child: Bool) async throws -> String {
            let extra: (String, String?) = child ? ("is_carousel_item", "true") : ("caption", caption)
            if !m.isVideo {
                let images = try await Self.get(ig, try await hiddenPhoto(ig, m), [("fields", "images"), ("access_token", token)])["images"].array
                guard let best = images.max(by: { ($0["width"].int ?? 0) < ($1["width"].int ?? 0) }) else { throw PublishError("Instagram couldn't load the photo.", retry: true) }
                return try await make([("image_url", try best.need("source")), extra]).need("id")
            }
            let c = try await make([("media_type", child ? "VIDEO" : "REELS"), ("upload_type", "resumable"), ("share_to_feed", child ? nil : "true"), extra])
            let id = try c.need("id")
            try await Web.call(ig, "POST", c["uri"].text ?? "\(Endpoints.rupload)/ig-api-upload/v25.0/\(id)", file(m), headers: ["Authorization": "OAuth \(token)", "offset": "0", "file_size": "\(m.size)"])
            return id
        }

        func ready(_ id: String) async throws {
            let until = Clock.now() + 15 * Clock.minute
            while Clock.now() < until {
                let s = try await Self.get(ig, id, [("fields", "status_code,status"), ("access_token", token)])
                switch s["status_code"].text {
                case "FINISHED": return
                case "ERROR", "EXPIRED": throw PublishError("Instagram couldn't process the file. \(s["status"].text ?? "")".trimmingCharacters(in: .whitespaces))
                default: await Clock.sleep(Clock.poll)
                }
            }
            throw PublishError("Instagram is taking too long to process the file.", retry: true)
        }

        var creation = ""
        if items.count == 1 { creation = try await container(items[0], child: false) }
        else {
            var children: [String] = []
            for m in items { children.append(try await container(m, child: true)) }
            for c in children { try await ready(c) }
            creation = try await make([("media_type", "CAROUSEL"), ("caption", caption), ("children", children.joined(separator: ","))]).need("id")
        }
        try await ready(creation)
        let id = try await Web.call(ig, "POST", "\(Endpoints.graph)/\(me)/media_publish", .form([("creation_id", creation), ("access_token", token)]), final: true).need("id")
        let link = try? await Self.get(ig, id, [("fields", "permalink"), ("access_token", token)])["permalink"].text
        return Published(remoteId: id, url: (link ?? nil) ?? "https://www.instagram.com/")
    }

    private static func get(_ p: Platform, _ path: String, _ q: [(String, String)]) async throws -> JSON {
        try await Web.call(p, "GET", "\(Endpoints.graph)/\(path)?" + q.map { "\($0.0)=\($0.1.encoded)" }.joined(separator: "&"))
    }

    /// Swaps the short token for a long one, then lists the Pages it can post to. The app secret is used once and never saved.
    public static func pages(appId: String, appSecret: String, token: String) async throws -> [MetaPage] {
        let longer = try await get(.facebook, "oauth/access_token", [("grant_type", "fb_exchange_token"), ("client_id", appId), ("client_secret", appSecret), ("fb_exchange_token", token)]).need("access_token")
        let pages = try await get(.facebook, "me/accounts", [("fields", "id,name,access_token,instagram_business_account{id,username}"), ("limit", "100"), ("access_token", longer)])["data"].array
            .map { g in MetaPage(id: try g.need("id"), name: try g.need("name"), token: try g.need("access_token"), instagramId: g["instagram_business_account"]["id"].text, instagramName: g["instagram_business_account"]["username"].text) }
        if pages.isEmpty { throw PublishError("That token has no Facebook Pages. When you generate it, tick your Page in the Facebook window.") }
        return pages
    }
}

// MARK: X

@MainActor final class XApi: HasStore {
    let store: Store
    private let p = Platform.x
    private static let chunk: Int64 = 4 * 1024 * 1024
    private var refreshing: Task<String, any Error>?
    init(_ store: Store) { self.store = store }

    /// X swaps the refresh token each time, so only one refresh may run at once.
    private func token() async throws -> String {
        if let refreshing { return try await refreshing.value }
        let a = try account(p)
        if let t = a.accessToken, a.expiresAt > Clock.now() + 120_000 { return t }
        let task = Task { () throws -> String in
            defer { refreshing = nil }
            let r = try await Web.call(p, "POST", "\(Endpoints.x)/2/oauth2/token", .form([("grant_type", "refresh_token"), ("refresh_token", a.refreshToken), ("client_id", a.clientId)]), headers: Self.clientHeader(a.clientId ?? "", a.clientSecret))
            let t = try r.need("access_token")
            store.db.accounts[p.id]?.accessToken = t
            if let next = r["refresh_token"].text { store.db.accounts[p.id]?.refreshToken = next }
            store.db.accounts[p.id]?.expiresAt = Clock.now() + Int64(r["expires_in"].int ?? 7200) * 1000
            store.save()
            return t
        }
        refreshing = task
        return try await task.value
    }

    private func upload(_ m: MediaItem) async throws -> String {
        let category = m.isVideo ? "tweet_video" : m.type == "image/gif" ? "tweet_gif" : "tweet_image"
        let id = try await Web.call(p, "POST", "\(Endpoints.x)/2/media/upload/initialize", .json(["media_type": m.type, "total_bytes": m.size, "media_category": category]), bearer: token())["data"].need("id")
        var at: Int64 = 0, i = 0
        while at < m.size {
            let piece = Body.file("application/octet-stream", store.source(of: m), from: at, count: min(Self.chunk, m.size - at))
            try await Web.call(p, "POST", "\(Endpoints.x)/2/media/upload/\(id)/append", .parts([("segment_index", "\(i)")], file: ("media", "chunk", piece)), bearer: token())
            at += Self.chunk; i += 1
        }
        var info = try await Web.call(p, "POST", "\(Endpoints.x)/2/media/upload/\(id)/finalize", .nothing, bearer: token())["data"]["processing_info"]
        let until = Clock.now() + 15 * Clock.minute
        while info.exists && info["state"].text != "succeeded" {
            if info["state"].text == "failed" { throw PublishError("X couldn't process the file. \(info["error"]["message"].text ?? "")".trimmingCharacters(in: .whitespaces)) }
            if Clock.now() > until { throw PublishError("X is taking too long to process the video.", retry: true) }
            await Clock.sleep(min(Clock.poll, Int64(info["check_after_secs"].int ?? 5) * 1000))
            info = try await Web.call(p, "GET", "\(Endpoints.x)/2/media/upload?command=STATUS&media_id=\(id)", bearer: token())["data"]["processing_info"]
        }
        return id
    }

    func publish(_ post: Post) async throws -> Published {
        var body: [String: Any] = ["text": post.text(for: p)]
        var ids: [String] = []
        for m in post.media { ids.append(try await upload(try item(m))) }
        if !ids.isEmpty { body["media"] = ["media_ids": ids] }
        let id = try await Web.call(p, "POST", "\(Endpoints.x)/2/tweets", .json(body), bearer: token(), final: true)["data"].need("id")
        return Published(remoteId: id, url: "https://x.com/\(store.db.accounts[p.id]?.username ?? "i/web")/status/\(id)")
    }

    static func clientHeader(_ id: String, _ secret: String?) -> [String: String] {
        guard let secret, !secret.isEmpty else { return [:] }
        return ["Authorization": "Basic " + Data("\(id.encoded):\(secret.encoded)".utf8).base64EncodedString()]
    }
    static func username(_ accessToken: String) async throws -> String { try await Web.call(.x, "GET", "\(Endpoints.x)/2/users/me", bearer: accessToken)["data"].need("username") }
}
