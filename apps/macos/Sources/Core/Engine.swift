import Foundation

/// What the user entered in the editor.
public struct PostEdit: Sendable {
    public var caption: String, media: [String], targets: [String: Target], time: Int64?, draft: Bool
    public init(caption: String, media: [String], targets: [String: Target], time: Int64?, draft: Bool) { self.caption = caption; self.media = media; self.targets = targets; self.time = time; self.draft = draft }
}

/// Checks the timetable and sends whatever is due.
/// Everything here runs on the main actor. Only network and disk work happen elsewhere.
@MainActor public final class Engine {
    public let store: Store
    public let net: Connectivity
    private let youTube: YouTubeApi, meta: MetaApi, x: XApi
    private var active = Set<String>()
    private var checkingFiles = false
    private static let retryAfter: [Int64] = [60_000, 300_000, 900_000]
    private var late: Int64 { Clock.scaled(120_000) } // anything sooner counts as on time

    public var db: Database { store.db }
    /// Runs after each check, so alerts can be updated.
    public var ticked: () -> Void = {}

    public init(_ store: Store) {
        self.store = store
        net = Connectivity { [weak store] in store?.changed() }
        youTube = YouTubeApi(store, net); meta = MetaApi(store); x = XApi(store)
    }

    public func connected(_ p: Platform) -> Bool { db.accounts[p.id] != nil }
    public func way(_ p: Platform, _ t: Target) -> Way { Rules.way(p, t, db.settings, connected(p)) }
    public func reach(_ p: Platform, _ time: Int64) -> Reach { Rules.reach(p, time, db.settings, connected(p)) }
    public func opensAt(_ p: Platform, _ time: Int64) -> Int64 { Rules.opensAt(p, time, db.settings, connected(p)) }

    public func start() {
        for (id, p) in everyTarget({ $0.status == .sending }) {
            store.set(id, p) { $0.status = .failed; $0.error = "The app closed while this was being sent. Look on the platform first, and only try again if the post isn't there." }
        }
        store.dropUnusedMedia(olderThan: Clock.day)
        store.save()
        tick()
        housekeeping()
    }

    private func everyTarget(_ test: (Target) -> Bool) -> [(String, Platform)] { db.posts.flatMap { post in post.ordered.filter { test($0.target) }.map { (post.id, $0.platform) } } }

    /// Once a minute, and whenever the Mac wakes up.
    public func housekeeping() {
        Task { await checkFiles() }
        store.deleteSpent(db.settings.deleteAfterHours)
        store.dropUnusedMedia(olderThan: Clock.day)
    }

    /// Makes sure files that are still needed haven't gone missing.
    private func checkFiles() async {
        if checkingFiles { return }
        checkingFiles = true
        defer { checkingFiles = false }
        var changed = false
        for id in Set(db.posts.filter { $0.draft || !$0.isDone }.flatMap(\.media)) {
            guard let m = db.media[id], m.path != nil else { continue }
            // A full search takes a while, so do it when the file goes missing and then every half hour.
            let search = !m.missing || Clock.now() - m.searched > Clock.scaled(30 * Clock.minute)
            let place = await store.originals.locate(m, search: search)
            guard db.media[id] != nil else { continue }
            var now = place ?? m
            let found = place != nil
            now.missing = !found
            if now != m { changed = true }
            if !found && search { now.searched = Clock.now() }
            now.thumb = db.media[id]!.thumb
            store.db.media[id] = now
        }
        if changed { store.save() }
    }

    private func mustAsk(_ by: Int64) -> Bool { by > late && (db.settings.whenOffline == "ask" || (db.settings.graceMinutes > 0 && by > Int64(db.settings.graceMinutes) * Clock.minute)) }

    // MARK: The clock

    public func tick() {
        let now = Clock.now()
        var changed = false
        for post in db.posts {
            guard let time = post.time, !post.draft else { continue }
            for (p, t) in post.ordered where !active.contains(post.id + p.id) {
                func set(_ f: (inout Target) -> Void) { store.set(post.id, p, f); changed = true }
                let way = way(p, t)

                switch t.status {
                case .handed where t.manual:
                    if time <= now { set { $0.status = .posted; $0.postedAt = time; $0.assumed = true } }
                case .toset:
                    if time <= now { set { $0.status = .remind } }
                    else if !t.moved && way != .handSet { set { $0.status = .waiting } }
                case .handed:
                    guard t.nextTry <= now, t.stale || now > time, net.online(tick) == true else { continue }
                    if t.stale { run(post.id, p) { try await self.amend(post.id, p) } }
                    else if now > time + Clock.scaled(60_000) || t.asap { run(post.id, p) { try await self.confirm(post.id, p) } }
                case .waiting where t.nextTry <= now && time <= now:
                    if way == .remind || way == .handSet { set { $0.status = .remind }; continue }
                    let ask = !t.asap && mustAsk(now - time)
                    // The Mac was off: ask straight away.
                    if ask && !t.held && t.attempts == 0 { set { $0.status = .missed }; continue }
                    guard let up = net.online(tick) else { continue }
                    if !up { if !t.held { set { $0.held = true } }; continue }
                    // The internet was down while the app was running: ask now that it's back.
                    if ask && t.held { set { $0.status = .missed; $0.held = false }; continue }
                    run(post.id, p) { try await self.send(post.id, p, nil) }
                case .waiting where t.nextTry <= now && (way == .handOver || way == .handSet):
                    // Too far ahead stays here until the platform's scheduler can take it.
                    guard Rules.reach(p, time, db.settings, connected(p), now: now) == .within else { continue }
                    if way == .handSet { set { $0.status = .toset; $0.quiet = now - $0.editedAt < 15_000 } }
                    else if net.online(tick) == true { run(post.id, p) { try await self.send(post.id, p, time) } }
                default: break
                }
            }
        }
        if changed { store.save() }
        ticked()
    }

    /// Something is being sent or checked right now.
    public var isWorking: Bool { !active.isEmpty }

    private func run(_ id: String, _ p: Platform, _ job: @escaping @MainActor () async throws -> Void) {
        let key = id + p.id
        active.insert(key)
        Task {
            defer { active.remove(key); store.save(); ticked() }
            do { try await job() } catch {
                let known = error as? PublishError
                // No internet isn't a failed try. Hold the post until the connection is back.
                if known?.retry == true, !(await net.check()) {
                    store.set(id, p) { $0.held = true; $0.error = nil; $0.nextTry = 0; if $0.status == .sending { $0.status = .waiting } }
                    return
                }
                if let known, known.reconnect { store.db.accounts[p.id]?.problem = known.message }
                store.set(id, p) { t in
                    t.attempts += 1
                    t.error = (error as? UserError)?.message ?? "Something went wrong: \(error.localizedDescription)"
                    let again = known?.retry == true && t.attempts <= Self.retryAfter.count
                    if again { t.nextTry = Clock.now() + Clock.scaled(Self.retryAfter[t.attempts - 1]) }
                    if t.status == .sending { t.status = again ? .waiting : .failed } else if !again { t.status = .failed }
                }
            }
        }
    }

    private func send(_ id: String, _ p: Platform, _ publishAt: Int64?) async throws {
        store.set(id, p) { $0.status = .sending; $0.held = false; $0.error = nil }
        store.save()
        guard let post = db.post(id) else { return }
        for mid in post.media {
            guard let m = db.media[mid], m.path != nil else { continue }
            let found = await store.originals.locate(m, search: true)
            if var found { found.missing = false; found.thumb = db.media[mid]?.thumb ?? false; store.db.media[mid] = found }
            else { store.db.media[mid]?.missing = true; throw PublishError("\"\(m.name)\" isn't on this Mac any more. Put it back and try again, or add the file again.") }
        }
        let r = switch p {
        case .youtube: try await youTube.publish(post, publishAt)
        case .instagram: try await meta.publishInstagram(post)
        case .x: try await x.publish(post)
        case .facebook: try await meta.publishFacebook(post, publishAt)
        }
        store.db.accounts[p.id]?.problem = nil
        let time = db.post(id)?.time // it may have been changed during the upload
        store.set(id, p) { t in
            t.remoteId = r.remoteId; t.url = r.url; t.video = r.video; t.attempts = 0; t.nextTry = 0
            if let publishAt { t.status = .handed; if time != publishAt { t.stale = true } }
            // Look again shortly: YouTube locks uploads from unaudited projects to private.
            else if p == .youtube && t.visibility != "private" { t.status = .handed; t.nextTry = Clock.now() + Clock.scaled(90_000) }
            else { t.status = .posted; t.postedAt = Clock.now() }
        }
    }

    private func needs(_ p: Platform) throws { if !connected(p) { throw PublishError("Reconnect \(p.title) in Accounts, so the app can check on this post.") } }

    /// Passes a new time or new text on to a platform that already holds the post.
    private func amend(_ id: String, _ p: Platform) async throws {
        try needs(p)
        guard let post = db.post(id), let t = post[p] else { return }
        store.set(id, p) { $0.stale = false }
        do {
            if p == .youtube {
                let later = post.at > Clock.now() + 60_000
                try await youTube.update(post, later ? post.at : nil)
                if !later { store.set(id, p) { $0.status = .posted; $0.postedAt = Clock.now() } }
            } else if !t.redo && Rules.reach(p, post.at, db.settings, true) == .within { try await meta.moveScheduled(t, post.at) }
            else {
                // Take it back. It is handed over again, or posted from here, when it's time.
                try await meta.unschedule(t)
                store.set(id, p) { $0.status = .waiting; $0.remoteId = nil; $0.url = nil; $0.redo = false; $0.stale = false }
                store.set(id, setBeyond)
            }
            store.set(id, p) { $0.error = nil; $0.attempts = 0 }
        } catch let e as PublishError where e.live { store.set(id, p) { $0.status = .posted; $0.postedAt = Clock.now(); $0.error = nil } }
        catch { store.set(id, p) { $0.stale = true }; throw error }
    }

    private func confirm(_ id: String, _ p: Platform) async throws {
        try needs(p)
        guard let post = db.post(id), let t = post[p] else { return }
        let privacy = p == .youtube ? try await youTube.privacy(t.remoteId ?? "") : nil
        let out = p == .youtube ? privacy == t.visibility : try await meta.isLive(t)
        if out { store.set(id, p) { $0.status = .posted; $0.postedAt = Clock.now(); $0.error = nil }; return }
        // Platforms can be a few minutes late.
        if !t.asap && Clock.now() < post.at + Clock.scaled(15 * Clock.minute) { store.set(id, p) { $0.nextTry = Clock.now() + Clock.scaled(120_000) }; return }
        store.set(id, p) {
            $0.status = .failed
            $0.error = p == .facebook ? "Facebook has this post but hasn't published it. Open Meta Business Suite to see why."
                : privacy != nil ? "YouTube has the video but kept it private. That happens until Google has audited your API project. Open it in YouTube Studio and change it there."
                : "The video is no longer on YouTube."
        }
    }

    private func takeBack(_ p: Platform, _ t: Target) async throws { try needs(p); if p == .youtube { try await youTube.hold(t.remoteId ?? "") } else { try await meta.unschedule(t) } }

    // MARK: What the user does

    private func get(_ id: String) throws -> Post { guard let p = db.post(id) else { throw UserError("That post no longer exists.") }; return p }

    private func free(_ post: Post) throws {
        if post.isBusy { throw UserError("This post is being sent right now. Try again in a moment.") }
        // The platform is releasing it about now, so changes would come too late.
        if post.targets.values.contains(where: { $0.status == .handed && !$0.manual }) && post.at <= Clock.now() + 60_000 { throw UserError("This post is going out right now. Try again in a few minutes.") }
    }

    @discardableResult public func create(_ edit: PostEdit) async throws -> Post {
        let post = try await applied(edit, to: Post(id: newId(), createdAt: Clock.now(), draft: true))
        store.db.posts.append(post)
        store.save(); tick()
        return db.post(post.id) ?? post
    }

    public func update(_ id: String, _ edit: PostEdit) async throws {
        let post = try await applied(edit, to: get(id))
        store.set(id) { $0 = post }
        store.dropUnusedMedia(olderThan: Clock.hour)
        store.save(); tick()
    }

    private func applied(_ edit: PostEdit, to old: Post) async throws -> Post {
        var post = old
        try free(post)
        if edit.media.contains(where: { db.media[$0].map { $0.gone > 0 } ?? true }) { throw UserError("A photo or video in this post has been deleted from the app. Remove it here and add it again.") }
        // Platforms that already have the file don't need it again. Facebook does, if the post changes.
        let needsFile = Platform.allCases.contains { p in edit.targets[p.id] != nil && !(post[p].map { $0.isPosted || $0.manual || (p == .youtube && $0.isHeld) } ?? false) }
        if !edit.draft && needsFile {
            for m in edit.media.compactMap({ db.media[$0] }) where m.path != nil {
                if await store.originals.locate(m, search: false) == nil { throw UserError("\"\(m.name)\" isn't on this Mac any more. Put it back, or remove it here and add it again.") }
            }
            // Something may have started while the files were being checked.
            if let now = db.post(post.id) { post = now; try free(post) }
        }
        let swapped = edit.media != post.media
        if swapped && edit.targets["youtube"] != nil && post[.youtube]?.isHeld == true { throw UserError("YouTube already has this video, so the file can't be swapped. Turn off YouTube for this post, or make a new post.") }

        func choice(_ v: String?) -> String? { v == "app" || v == "platform" ? v : nil }
        func build() -> Post {
            var next = Post(id: post.id, createdAt: post.createdAt, caption: edit.caption, media: edit.media, time: edit.time, draft: edit.draft)
            for p in Platform.allCases {
                let old = post[p]
                if let old, old.isPosted { next[p] = old; continue }
                guard let want = edit.targets[p.id] else { continue }
                var t = old ?? Target()
                t.text = want.text
                if !t.isHeld && !t.manual { t.byHand = want.byHand; t.via = choice(want.via) }
                t.beyondPick = choice(want.beyondPick)
                if p == .youtube {
                    t.title = want.title ?? ""; t.tags = want.tags ?? ""; t.kids = want.kids
                    t.category = want.category.flatMap { Int($0) != nil ? $0 : nil } ?? "22"
                    t.privacy = want.privacy.flatMap { ["unlisted", "private"].contains($0) ? $0 : nil } ?? "public"
                }
                next[p] = t
            }
            return next
        }

        var next = build()
        if !next.draft {
            if next.targets.isEmpty { throw UserError("Pick at least one place to post.") }
            guard let time = next.time else { throw UserError("Pick a date and time.") }
            var open = next
            open.targets = open.targets.filter { !$0.value.isPosted }
            if !open.targets.isEmpty && time < Clock.now() - 60_000 { throw UserError("That time has already passed.") }
            for (p, f) in Rules.check(open, db.media, db.settings) { if let e = f.errors.first { throw UserError("\(p.title): \(e)") } }
        } else if let p = Platform.allCases.first(where: { p in next[p] != nil && post[p].map { $0.isHeld || $0.manual } ?? false }) {
            throw UserError("\(p.title) already has this post, so it can't go back to being a draft. Turn off \(p.title) first.")
        }

        // Take it off platforms that were turned off, before anything changes here.
        let drop = Platform.allCases.filter { post[$0]?.isHeld == true && next[$0] == nil }
        for p in drop { try await takeBack(p, post[p]!); post[p] = nil; store.set(post.id) { $0[p] = nil }; store.save() }
        if !drop.isEmpty { if let now = db.post(post.id) { post = now }; try free(post); next = build() }

        let before = post, after = next
        rearm(&next, moved: before.time != next.time) { p in swapped || (before[p] != nil && before.text(for: p) != after.text(for: p)) }
        return next
    }

    /// Posts further ahead than the platform allows: remember who should publish them.
    private func setBeyond(_ post: inout Post) {
        for (p, t) in post.ordered where t.status == .waiting {
            let far = post.time.map { !t.byHand && Rules.pick(p, t, db.settings, connected(p)) == "platform" && reach(p, $0) == .beyond } ?? false
            post[p]?.beyond = far ? t.beyondPick ?? db.settings.beyond : nil
        }
    }

    /// After an edit or a new time, everything that hasn't gone out gets a fresh start.
    private func rearm(_ post: inout Post, moved: Bool, rewritten: (Platform) -> Bool = { _ in false }) {
        let changed = Dictionary(uniqueKeysWithValues: Platform.allCases.map { ($0, rewritten($0)) })
        for (p, old) in post.ordered where !old.isPosted && old.status != .sending {
            var t = old
            let rewrote = changed[p]!
            t.attempts = 0; t.nextTry = 0; t.error = nil; t.asap = false; t.held = false; t.editedAt = Clock.now()
            if t.remoteId?.isEmpty == false {
                // YouTube takes every change. Facebook takes a new time, but other changes mean handing it over again.
                t.status = .handed
                t.stale = t.stale || p == .youtube || moved || rewrote
                t.redo = t.redo || (p == .facebook && rewrote)
            } else if t.manual || t.moved {
                if moved || rewrote { t.status = .toset; t.manual = false; t.moved = true; t.quiet = true }
            } else { t.status = .waiting }
            post[p] = t
        }
        setBeyond(&post)
    }

    public func delete(_ id: String) async throws {
        let post = try get(id)
        try free(post)
        for (p, t) in post.ordered where t.isHeld && t.status == .handed { try await takeBack(p, t); store.set(id) { $0[p] = nil }; store.save() }
        store.db.posts.removeAll { $0.id == id }
        store.dropUnusedMedia(olderThan: Clock.hour)
        store.save(); tick()
    }

    public func reschedule(_ moves: [(id: String, time: Int64)]) throws {
        if moves.isEmpty { throw UserError("Nothing to move.") }
        for (id, time) in moves {
            let post = try get(id)
            if time < Clock.now() - 60_000 { throw UserError("That time has already passed.") }
            if post.draft { throw UserError("Open the draft to schedule it.") }
            if post.targets.values.allSatisfy(\.isPosted) { throw UserError("That post has already gone out. Duplicate it to post it again.") }
            // Before its time, only an early hand-over can be running, and that copes with a new time.
            if post.at <= Clock.now() || !post.isBusy { try free(post) }
        }
        for (id, time) in moves { store.set(id) { let moved = $0.time != time; $0.time = time; rearm(&$0, moved: moved) } }
        store.save(); tick()
    }

    public func postNow(_ id: String) throws {
        let post = try get(id)
        if post.draft { throw UserError("Schedule the draft first.") }
        try free(post)
        store.set(id) { $0.time = Clock.now(); rearm(&$0, moved: true); for p in $0.targets.keys { $0.targets[p]?.asap = true } }
        store.save(); tick()
    }

    private func change(_ id: String, _ p: Platform, from allowed: [Status], _ f: (inout Target) -> Void) throws {
        guard let t = try get(id)[p], allowed.contains(t.status) else { throw UserError("That has changed in the meantime.") }
        store.set(id, p, f)
        store.save(); tick()
    }

    public func tryAgain(_ id: String, _ p: Platform) throws {
        let due = try get(id).at <= Clock.now()
        try change(id, p, from: [.failed, .missed, .remind]) { $0.status = $0.remoteId?.isEmpty == false ? .handed : .waiting; $0.attempts = 0; $0.nextTry = 0; $0.error = nil; $0.asap = due; $0.held = false }
    }
    public func markPosted(_ id: String, _ p: Platform) throws {
        try change(id, p, from: [.waiting, .handed, .toset, .remind, .missed, .failed]) { $0.status = .posted; $0.postedAt = Clock.now(); $0.error = nil }
    }
    /// "I've scheduled it": it now sits in the platform's own scheduler.
    public func markPlaced(_ id: String, _ p: Platform) throws {
        let post = try get(id)
        // Moved too far ahead: it was removed from there, so keep it here for now.
        let keep = post[p]?.moved == true && reach(p, post.at) == .beyond
        let beyond = post[p]?.beyondPick ?? db.settings.beyond
        try change(id, p, from: [.toset]) { if keep { $0.status = .waiting; $0.moved = false; $0.beyond = beyond } else { $0.status = .handed; $0.manual = true; $0.moved = false } }
    }
    public func markNotPlaced(_ id: String, _ p: Platform) throws {
        if try get(id)[p]?.manual != true { throw UserError("Nothing to change.") }
        try change(id, p, from: [.handed]) { $0.status = .toset; $0.manual = false; $0.quiet = true }
    }

    /// The answer to "post it now?". Only touches posts that are still waiting for one.
    public func postLate(_ ids: [String]) {
        for (id, p) in everyTarget({ $0.status == .missed }) where ids.contains(id) {
            store.set(id, p) { $0.status = .waiting; $0.asap = true; $0.held = false; $0.attempts = 0; $0.nextTry = 0; $0.error = nil }
        }
        store.save(); tick()
    }

    public func changeSettings(_ change: (inout Settings) -> Void) {
        change(&store.db.settings)
        for post in db.posts where !post.draft { store.set(post.id, setBeyond) }
        store.save(); tick()
        store.deleteSpent(db.settings.deleteAfterHours)
    }

    public func connect(_ p: Platform, _ a: Account) { store.db.accounts[p.id] = a; store.save(); tick() }
    public func disconnect(_ p: Platform) { store.db.accounts[p.id] = nil; store.save(); tick() }

    public func usePage(_ g: MetaPage) {
        var a = Account(label: g.name); a.pageId = g.id; a.token = g.token
        store.db.accounts["facebook"] = a
        if let ig = g.instagramId { var b = Account(label: "@\(g.instagramName ?? "")"); b.igId = ig; b.token = g.token; store.db.accounts["instagram"] = b } else { store.db.accounts["instagram"] = nil }
        store.save(); tick()
    }
}
