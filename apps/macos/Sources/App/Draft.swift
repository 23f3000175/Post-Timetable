import Core
import SwiftUI

/// A post while it is being written or changed.
@MainActor @Observable final class Draft {
    struct Adding: Identifiable { let id = UUID(); let name: String }
    private struct Content: Equatable { var caption: String, media: [String], targets: [String: Target], time: Int64 }

    let id = UUID()
    let postId: String?
    let wasDraft: Bool
    var caption = ""
    var media: [String] = []
    var targets: [Platform: Target] = [:]
    var date: Date
    /// Which text is being edited: nil is the shared one.
    var tab: Platform?
    var adding: [Adding] = []
    var tried = false
    var busy = false
    var reallyPost = false
    var reallyDelete = false
    var error: String?

    @ObservationIgnored private let model: Model
    @ObservationIgnored private var start: Content?
    private var engine: Engine { model.engine }

    init(_ model: Model, _ post: Post? = nil, copy: Bool = false, day: Date? = nil, hour: Int? = nil) {
        self.model = model
        postId = copy ? nil : post?.id
        wasDraft = post.map { copy || $0.draft } ?? true
        date = !copy ? post?.time.map { Date(ms: $0) } ?? Self.goodTime(day, hour) : Self.goodTime(day, hour)
        if let post {
            caption = post.caption
            media = post.media.filter { id in !copy || model.engine.db.media[id].map { $0.gone == 0 } ?? false }
            for (p, x) in post.ordered {
                var t = Target(text: x.text, byHand: x.byHand)
                t.via = x.via; t.beyondPick = copy ? nil : x.beyondPick; t.title = x.title; t.tags = x.tags; t.category = x.category; t.privacy = x.privacy; t.kids = x.kids
                targets[p] = t
            }
        } else {
            let last = model.engine.db.posts.last
            for p in Platform.allCases where last.map({ $0[p] != nil }) ?? model.engine.connected(p) { targets[p] = Self.fresh(p) }
        }
        start = content
    }

    /// At least an hour from now, and not in the night.
    private static func goodTime(_ day: Date?, _ hour: Int?) -> Date {
        let now = Date()
        var t = Calendar.current.dateInterval(of: .hour, for: now)!.start.adding(2, .hour)
        func at(_ h: Int, _ d: Date) -> Date { Calendar.current.date(bySettingHour: h, minute: 0, second: 0, of: d) ?? d }
        if t.hour >= 22 { t = at(9, t.adding(1, .day)) }
        if t.hour < 9 { t = at(9, t) }
        guard let day else { return t }
        let wish = at(hour ?? 18, day)
        if wish > (hour == nil ? t : now) { return wish }
        // The hour that is running now: a few minutes from now.
        return hour == nil ? t : Date(timeIntervalSince1970: (now.timeIntervalSince1970 / 300).rounded(.down) * 300 + 600)
    }
    private static func fresh(_ p: Platform) -> Target {
        var t = Target()
        if p == .youtube { t.title = ""; t.tags = ""; t.category = "22"; t.privacy = "public" }
        return t
    }

    private var content: Content { Content(caption: caption, media: media, targets: Dictionary(uniqueKeysWithValues: targets.map { ($0.key.id, $0.value) }), time: time) }
    var changed: Bool { !adding.isEmpty || content != start }
    var time: Int64 { Int64(date.timeIntervalSince1970 / 60) * 60_000 }
    var post: Post? { model.db.post(postId ?? "") }
    var isDone: Bool { post?.isDone == true }
    func posted(on p: Platform) -> Bool { post?[p]?.isPosted == true }
    var open: [Platform] { Platform.allCases.filter { targets[$0] != nil && !posted(on: $0) } }

    func toggle(_ p: Platform) {
        if targets[p] == nil { targets[p] = Self.fresh(p) } else { targets[p] = nil; if tab == p { tab = nil } }
        error = nil
    }

    // MARK: Text

    var text: String {
        get { tab.flatMap { targets[$0]?.text } ?? caption }
        set {
            if let tab { if newValue != text || targets[tab]?.text != nil { targets[tab]?.text = newValue } } else { caption = newValue }
            error = nil
        }
    }
    func text(for p: Platform) -> String { targets[p]?.text ?? caption }

    // MARK: Who posts it

    func picks(_ p: Platform) -> String {
        guard let t = targets[p] else { return "app" }
        let on = engine.connected(p)
        return t.byHand ? "hand" : Rules.pick(p, t, engine.db.settings, on) == "platform" ? "platform" : on ? "app" : "hand"
    }
    func choices(_ p: Platform) -> [(id: String, label: String)] {
        let on = engine.connected(p)
        var o: [(String, String)] = on ? [("app", "Post Timetable posts it")] : []
        if !(p == .youtube && on && targets[p]?.visibility != "public") { o.append(("platform", on && p.api ? p.scheduler : "\(p.scheduler), set by me")) }
        return o + [("hand", "Remind me to post")]
    }
    func pick(_ p: Platform, _ v: String) {
        let on = engine.connected(p)
        targets[p]?.byHand = false; targets[p]?.via = nil
        guard let t = targets[p] else { return }
        // Keep following Settings unless this post really differs from them.
        if v != "hand" || !on { let want = v == "platform" ? "platform" : "app"; if Rules.pick(p, t, engine.db.settings, on) != want { targets[p]?.via = want } }
        else { targets[p]?.byHand = true }
    }

    /// Platforms whose scheduler can't reach that far.
    var beyond: [Platform] { open.filter { p in !targets[p]!.byHand && Rules.pick(p, targets[p]!, model.db.settings, engine.connected(p)) == "platform" && engine.reach(p, time) == .beyond } }

    // MARK: Checks

    var findings: [(platform: Platform, findings: Findings)] {
        let p = Post(id: "", caption: caption, media: media, targets: Dictionary(uniqueKeysWithValues: open.map { ($0.id, targets[$0]!) }))
        return Rules.check(p, model.db.media, model.db.settings)
    }
    /// Holds back what's missing until something has been entered or a save was tried.
    var problems: [(text: String, bad: Bool)] {
        if !tried && caption.isEmpty && media.isEmpty && postId == nil { return [] }
        return findings.flatMap { p, f in
            f.errors.map { e in (Platform.allCases.contains { e.hasPrefix($0.title + " ") } ? e : "\(p.title): \(e)", true) }
                + (engine.way(p, targets[p]!) == .app ? f.notes.map { ($0, false) } : [])
        }
    }

    // MARK: Files

    func add(_ urls: [URL]) {
        error = nil
        let slots = urls.map { ($0, Adding(name: $0.lastPathComponent)) }
        adding += slots.map(\.1)
        Task {
            for (u, slot) in slots {
                do { media.append(try await Adder.add(u, to: engine.store).id) }
                catch let e as UserError { model.say(e.message, bad: true) }
                catch { model.say("\(slot.name) can't be opened: \(error.localizedDescription)", bad: true) }
                adding.removeAll { $0.id == slot.id }
            }
        }
    }

    // MARK: Saving

    func save(asDraft: Bool) async {
        tried = true
        if !adding.isEmpty { error = "Wait for the files to finish loading."; return }
        if !asDraft {
            if targets.isEmpty { error = "Pick at least one place to post."; return }
            if findings.contains(where: { !$0.findings.errors.isEmpty }) { error = "Fix the points marked in red first."; return }
        }
        let edit = PostEdit(caption: caption, media: media, targets: content.targets, time: time, draft: asDraft), scheduled = post?.draft == false
        await finish {
            let id: String
            if let postId { try await engine.update(postId, edit); id = postId } else { id = try await engine.create(edit).id }
            let mine = asDraft ? [] : engine.db.post(id)?.ordered.filter { $0.target.status == .toset }.map(\.platform.title) ?? []
            return (!mine.isEmpty ? "Saved. Now schedule it on \(Words.join(mine)): see Needs you." : asDraft ? "Draft saved." : scheduled ? "Saved. Goes out \(Words.stamp(time))." : "Scheduled for \(Words.stamp(time)).", false)
        }
    }
    func postNow() async {
        if changed { error = "Save your changes first, then post."; return }
        if !reallyPost { reallyPost = true; return }
        await finish { try engine.postNow(postId!); return ("Sending it now.", false) }
    }
    func delete() async {
        if !reallyDelete { reallyDelete = true; return }
        let live = post?.ordered.filter { $0.target.status == .handed } ?? []
        let own = live.filter(\.target.manual).map(\.platform.title), tube = live.contains { $0.platform == .youtube && !$0.target.manual }
        await finish {
            try await engine.delete(postId!)
            return (!own.isEmpty ? "Deleted here. Delete it on \(Words.join(own)) too, or it will still go out." : tube ? "Deleted here. The video stays on YouTube as private." : "Post deleted.", !own.isEmpty)
        }
    }
    private func finish(_ job: () async throws -> (String, Bool)) async {
        busy = true; error = nil
        defer { busy = false }
        do { let (said, bad) = try await job(); model.closeEditor(); model.say(said, bad: bad) } catch { self.error = error.localizedDescription }
    }

    func duplicate() {
        guard let id = postId, close() else { return }
        let lost = media.contains { engine.db.media[$0].map { $0.gone > 0 } ?? true }
        // Let this sheet go away first.
        Task {
            try? await Task.sleep(for: .milliseconds(350))
            model.open(id, copy: true)
            model.say(lost ? "This is a copy, but its photos or videos were deleted after posting. Add them again." : "This is a copy. Pick a new time for it.", bad: lost)
        }
    }
    /// Asks first when there is something to lose.
    @discardableResult func close() -> Bool {
        if changed && !model.sure("Close without saving your changes?", yes: "Close without saving", bad: true) { return false }
        model.closeEditor()
        return true
    }
}
