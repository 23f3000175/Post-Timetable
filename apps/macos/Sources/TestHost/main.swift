// For tests only. Puts the same web interface as the Linux app around the Swift engine,
// so the shared behavior tests can run against it. See shared/tests.
import Core
import CryptoKit
import Foundation

func env(_ k: String, _ d: String = "") -> String { ProcessInfo.processInfo.environment[k].flatMap { $0.isEmpty ? nil : $0 } ?? d }
typealias Object = [String: Any]

struct PlainVault: Vault { func lock(_ plain: Data) -> String { String(decoding: plain, as: UTF8.self) }; func unlock(_ locked: String) -> Data? { Data(locked.utf8) } }

/// Finds files by name and content, like the Windows and Linux apps. The Mac app follows moved files its own way.
@MainActor final class DiskFiles: Originals {
    let root = URL(filePath: env("FIND_HOME", "/nowhere"))
    weak var store: Store?

    nonisolated static func sig(_ u: URL) -> (sig: String, size: Int64, mtime: Double)? {
        guard let a = try? FileManager.default.attributesOfItem(atPath: u.path), let size = a[.size] as? Int64, size > 0, let h = try? FileHandle(forReadingFrom: u) else { return nil }
        defer { try? h.close() }
        let n = min(65536, size)
        guard let first = try? h.read(upToCount: Int(n)), (try? h.seek(toOffset: UInt64(size - n))) != nil, let last = try? h.read(upToCount: Int(n)) else { return nil }
        return (SHA256.hash(data: first + last).map { String(format: "%02x", $0) }.joined(), size, ((a[.modificationDate] as? Date)?.timeIntervalSince1970 ?? 0) * 1000)
    }

    func find(name: String, size: Int64, sig: String, any: Bool, ms: Double) async -> URL? {
        let recent = store?.db.media.values.filter { $0.path != nil }.sorted { $0.addedAt > $1.addedAt }.map { URL(filePath: $0.path!).deletingLastPathComponent() } ?? []
        let start = recent + ["Videos", "Downloads", "Desktop", "Pictures", "Documents"].map { root.appending(path: $0) } + [root]
        let own = store?.folder.path
        return await Task.detached { () -> URL? in
            let until = Date().addingTimeInterval(ms / 1000)
            var queue = start.map { ($0, 0) }, seen = Set<String>()
            while !queue.isEmpty, Date() < until {
                let (dir, depth) = queue.removeFirst()
                if depth > 12 || dir.path == own || !seen.insert(dir.path).inserted { continue }
                for f in (try? FileManager.default.contentsOfDirectory(at: dir, includingPropertiesForKeys: [.isDirectoryKey, .isSymbolicLinkKey, .fileSizeKey])) ?? [] {
                    let v = try? f.resourceValues(forKeys: [.isDirectoryKey, .isSymbolicLinkKey, .fileSizeKey])
                    if v?.isSymbolicLink == true { continue }
                    if v?.isDirectory == true { if !f.lastPathComponent.hasPrefix("."), f.lastPathComponent != "node_modules" { queue.append((f, depth + 1)) }; continue }
                    if any ? f.pathExtension.lowercased() != (name as NSString).pathExtension.lowercased() : f.lastPathComponent != name { continue }
                    if Int64(v?.fileSize ?? -1) == size, Self.sig(f)?.sig == sig { return f }
                }
            }
            return nil
        }.value
    }

    func locate(_ m: MediaItem, search: Bool) async -> MediaItem? {
        guard let path = m.path else { return m }
        var m = m
        if let a = try? FileManager.default.attributesOfItem(atPath: path), let size = a[.size] as? Int64, size > 0 {
            let mtime = ((a[.modificationDate] as? Date)?.timeIntervalSince1970 ?? 0) * 1000
            if size != m.size || mtime != m.mtime { guard let s = Self.sig(URL(filePath: path)) else { return nil }; m.sig = s.sig; m.size = s.size; m.mtime = s.mtime }
            return m
        }
        guard search, let sig = m.sig, let hit = await find(name: m.name, size: m.size, sig: sig, any: true, ms: 20000), let s = Self.sig(hit) else { return nil }
        m.path = hit.path; m.mtime = s.mtime; m.name = hit.lastPathComponent
        return m
    }
}

/// Shows alerts with notify-send, which the tests replace with a stand-in.
@MainActor final class Notify: AlertView {
    weak var engine: Engine?
    var working = false
    private var open: [AlertKind: Process] = [:]

    func close(_ kind: AlertKind) { open.removeValue(forKey: kind)?.terminate() }
    func show(_ alert: Alert) {
        close(alert.kind)
        if alert.kind == .failed { return } // the Linux app doesn't have this one
        Task {
            for _ in 0..<18 {
                let p = Process(), out = Pipe()
                p.executableURL = URL(filePath: "/usr/bin/env")
                func safe(_ s: String) -> String { s.replacingOccurrences(of: "&", with: "&amp;").replacingOccurrences(of: "<", with: "&lt;").replacingOccurrences(of: ">", with: "&gt;") }
                p.arguments = ["notify-send"] + (alert.action.map { ["--action=post=\($0)", "--action=open=Choose"] } ?? ["--action=open=Open"]) + ["--", alert.title, safe(alert.body)]
                p.standardOutput = out
                guard (try? p.run()) != nil else { return }
                open[alert.kind] = p
                Task { try? await Task.sleep(for: .seconds(1)); if p.isRunning { working = true } }
                let choice = await Task.detached { String(decoding: out.fileHandleForReading.readDataToEndOfFile(), as: UTF8.self).trimmingCharacters(in: .whitespacesAndNewlines) }.value
                while p.isRunning { try? await Task.sleep(for: .milliseconds(10)) }
                guard open[alert.kind] === p else { return }
                if p.terminationStatus == 0 {
                    if choice == "post" { engine?.postLate(alert.postIds) } else if choice == "open" { let x = Process(); x.executableURL = URL(filePath: "/usr/bin/env"); x.arguments = ["xdg-open", "app"]; try? x.run() }
                    return
                }
                try? await Task.sleep(for: .milliseconds(Int(10000 * Clock.scale)))
            }
        }
    }
}

struct NotFound: Error {}

@MainActor final class Host {
    let files = DiskFiles(), notify = Notify(), store: Store, engine: Engine, alerts: Alerts
    var pages: [MetaPage] = []

    init() throws {
        let folder = URL(filePath: env("DATA_DIR", "data"))
        store = try Store(folder: folder, vault: PlainVault(), originals: files)
        // The tests write accounts in the open.
        if store.db.accounts.isEmpty, let d = try? Data(contentsOf: folder.appending(path: "timetable.json")), let a = (try? JSONSerialization.jsonObject(with: d) as? Object)?["accounts"], let raw = try? JSONSerialization.data(withJSONObject: a) {
            store.db.accounts = (try? JSONDecoder().decode([String: Account].self, from: raw)) ?? [:]
        }
        engine = Engine(store); alerts = Alerts(engine, notify)
        files.store = store; notify.engine = engine
        if env("ALERTS") != "off" { engine.ticked = { [alerts] in alerts.update() } }
        engine.start()
        every(Double(env("TICK_MS", "5000"))!) { $0.tick() }
        every(60000 * Clock.scale) { $0.housekeeping() }
    }
    private func every(_ ms: Double, _ f: @escaping @MainActor (Engine) -> Void) { Task { while true { try? await Task.sleep(for: .milliseconds(Int(ms))); f(engine) } } }

    private func raw(_ v: some Encodable) -> Any { try! JSONSerialization.jsonObject(with: JSONEncoder().encode(v)) }
    private func whole(_ v: Any?) -> Int64? { (v as? NSNumber)?.int64Value }

    func route(_ r: LocalServer.Request) async throws -> Any {
        let b = (try? JSONSerialization.jsonObject(with: r.body)) as? Object ?? [:]
        func edit() throws -> PostEdit {
            let t = try JSONDecoder().decode([String: Target].self, from: JSONSerialization.data(withJSONObject: b["targets"] ?? [:]))
            return PostEdit(caption: b["caption"] as? String ?? "", media: b["media"] as? [String] ?? [], targets: t, time: whole(b["when"]), draft: b["draft"] as? Bool ?? false)
        }
        let p = r.path.split(separator: "/").map(String.init) // api, ...
        let none = Object()
        func platform(_ i: Int) throws -> Platform { guard p.count > i, let x = Platform(rawValue: p[i]) else { throw NotFound() }; return x }

        switch (r.method, p.dropFirst().first ?? "", p.count) {
        case ("GET", "state", 2):
            let media = store.db.media.mapValues { m in var o = raw(m) as! Object; if !m.missing { o["missing"] = nil }; return o }
            return ["posts": raw(store.db.posts), "media": media, "settings": raw(store.db.settings), "offline": engine.net.isOffline, "alerts": notify.working,
                    "accounts": store.db.accounts.mapValues { a -> Object in var o: Object = ["label": a.label]; if let x = a.problem { o["problem"] = x }; return o }] as Object
        case ("POST", "posts", 2): return ["id": try await engine.create(edit()).id]
        case ("PUT", "posts", 3): try await engine.update(p[2], edit()); return none
        case ("DELETE", "posts", 3): try await engine.delete(p[2]); return none
        case ("POST", "posts", 4) where p[3] == "now": try engine.postNow(p[2]); return none
        case ("POST", "posts", 5):
            switch p[3] {
            case "retry": try engine.tryAgain(p[2], platform(4))
            case "done": try engine.markPosted(p[2], platform(4))
            case "placed": try engine.markPlaced(p[2], platform(4))
            case "unplaced": try engine.markNotPlaced(p[2], platform(4))
            default: throw NotFound()
            }
            return none
        case ("POST", "reschedule", 2): try engine.reschedule((b["moves"] as? [Object] ?? []).map { ($0["id"] as? String ?? "", whole($0["when"]) ?? 0) }); return none
        case ("POST", "late", 2): engine.postLate(b["ids"] as? [String] ?? []); return none
        case ("POST", "clean", 2): return ["deleted": store.deleteSpent(0)]
        case ("POST", "alert-test", 2): return ["shown": true]
        case ("POST", "media", 2):
            let h = (try? JSONSerialization.jsonObject(with: Data((r.headers["x-media"]?.removingPercentEncoding ?? "{}").utf8))) as? Object ?? [:]
            let body = r.body
            let m = try await store.copyIn(name: h["name"] as? String ?? "", type: r.headers["content-type"] ?? "", w: (h["w"] as? NSNumber)?.intValue, h: (h["h"] as? NSNumber)?.intValue, duration: (h["duration"] as? NSNumber)?.doubleValue) { try body.write(to: $0) }
            store.save()
            return raw(m)
        case ("POST", "media", 3) where p[2] == "link":
            guard let name = b["name"] as? String, !name.contains("/"), let sig = b["sig"] as? String, let size = whole(b["size"]) else { throw UserError("Unreadable request.") }
            guard let hit = await files.find(name: name, size: size, sig: sig, any: false, ms: 8000), let s = DiskFiles.sig(hit) else { return ["found": false] }
            let m = try store.link(hit, type: b["type"] as? String ?? "", size: size, mtime: s.mtime, sig: sig, w: (b["w"] as? NSNumber)?.intValue, h: (b["h"] as? NSNumber)?.intValue, duration: (b["duration"] as? NSNumber)?.doubleValue)
            store.save()
            return raw(m)
        case ("POST", "media", 4) where p[3] == "thumb": try r.body.write(to: store.thumb(p[2])); store.db.media[p[2]]?.thumb = true; store.save(); return none
        case ("POST", "media", 4) where p[3] == "reveal":
            try URL(filePath: store.db.media[p[2]]?.path ?? "").absoluteString.write(toFile: "gdbus.log", atomically: true, encoding: .utf8)
            return ["shown": true]
        case ("PUT", "settings", 2):
            engine.changeSettings { s in
                if let v = b["whenOffline"] as? String { s.whenOffline = v }
                if let v = whole(b["graceMinutes"]) { s.graceMinutes = Int(v) }
                if let v = b["beyond"] as? String { s.beyond = v }
                if let v = b["via"] as? [String: String] { s.via.merge(v) { $1 } }
                if let v = b["days"] as? [String: Int] { s.days.merge(v) { $1 } }
                if let v = b["deleteAfterHours"] { s.deleteAfterHours = (v as? NSNumber)?.doubleValue }
            }
            return none
        case ("POST", "connect", 3): pages = try await MetaApi.pages(appId: b["appId"] as? String ?? "", appSecret: b["appSecret"] as? String ?? "", token: b["token"] as? String ?? ""); return ["pages": pages.map { ["id": $0.id, "name": $0.name] }]
        case ("DELETE", "connect", 3): engine.disconnect(try platform(2)); return none
        case ("POST", "meta", 3): guard let g = pages.first(where: { $0.id == b["pageId"] as? String }) else { throw NotFound() }; engine.usePage(g); return none
        default: throw NotFound()
        }
    }

    func answer(_ r: LocalServer.Request) async -> LocalServer.Response {
        if r.method != "GET" && r.headers["origin"] != "http://127.0.0.1:4680" { return .init(403) }
        let p = r.path.split(separator: "/").map(String.init)
        if p.first == "media", p.count >= 2 {
            let small = p.count == 3
            guard let m = store.db.media[p[1]], small || m.gone == 0, let d = try? Data(contentsOf: small ? store.thumb(m.id) : store.source(of: m)) else { return .init(404) }
            return r.headers["range"] == nil ? .init(200, type: m.type, d) : .init(206, type: m.type, d.prefix(10))
        }
        do { return .init(200, try JSONSerialization.data(withJSONObject: try await route(r))) }
        catch {
            let text = (error as? UserError)?.message ?? (error is NotFound ? "Not found." : "\(error)")
            return .init(error is UserError ? 400 : error is NotFound ? 404 : 500, try! JSONSerialization.data(withJSONObject: ["error": text]))
        }
    }
}

/// Plays the browser during a sign-in, with some visitors that must be turned away.
@MainActor func signIns() async {
    @Sendable func visit(_ path: String) async -> String {
        guard let (d, r) = try? await URLSession.shared.data(from: URL(string: "http://127.0.0.1:4680" + path)!) else { return "no answer" }
        return "\((r as! HTTPURLResponse).statusCode) " + String(decoding: d, as: UTF8.self).replacingOccurrences(of: "<[^>]+>", with: "", options: .regularExpression)
    }
    for p in [Platform.x, .youtube] {
        for ok in [true, false] {
            do {
                let a = try await SignIn(back: "posttimetable://open").run(p, id: "my-id", secret: "my-secret") { url in
                    let q = Dictionary(uniqueKeysWithValues: URLComponents(url: url, resolvingAgainstBaseURL: false)!.queryItems!.map { ($0.name, $0.value ?? "") })
                    print("\(p.id): opens \(url.host()!), asks for \(q["scope"]!), \(q["code_challenge_method"]!), back to \(q["redirect_uri"]!)")
                    Task {
                        print("  stranger:", await visit("/auth/\(p.id)/callback?code=evil&state=guess")); print("  other page:", await visit("/favicon.ico"))
                        print("  real:", await visit("/auth/\(p.id)/callback?state=\(q["state"]!)&" + (ok ? "code=good" : "error=access_denied")))
                    }
                }
                print("  signed in as \(a.label)")
            } catch { print("  stopped:", (error as? UserError)?.message ?? "\(error)") }
            try? await Task.sleep(for: .milliseconds(300))
        }
    }
    let one = SignIn(), two = SignIn()
    let first = Task { try await one.run(.x, id: "i", secret: "s") { _ in } }
    try? await Task.sleep(for: .milliseconds(300)); one.stop(); one.stop()
    let second = Task { try await two.run(.x, id: "i", secret: "s") { _ in print("second sign-in opened") } }
    do { _ = try await first.value } catch { print("first:", (error as? UserError)?.message ?? "\(error)") }
    try? await Task.sleep(for: .milliseconds(800)); two.stop()
    do { _ = try await second.value } catch { print("second stopped") }
}

setvbuf(stdout, nil, _IOLBF, 0)
Clock.scale = Double(env("RETRY_SCALE", "1"))!; Clock.poll = Int64(env("POLL_MS", "5000"))!
Endpoints.google = env("GOOGLE_BASE"); Endpoints.googleToken = env("GOOGLE_TOKEN_URL"); Endpoints.x = env("X_BASE"); Endpoints.probe = env("NET_URL")
Endpoints.graph = env("GRAPH_BASE") + "/v25.0"; Endpoints.graphVideo = Endpoints.graph; Endpoints.rupload = env("GRAPH_BASE")

if CommandLine.arguments.last == "signin" {
    Task { await signIns(); exit(0) }
    dispatchMain()
}
let host = try Host()
let server = try LocalServer(port: 4680)
server.start(maxBody: 1 << 30) { r in await host.answer(r) }
print("running")
dispatchMain()
