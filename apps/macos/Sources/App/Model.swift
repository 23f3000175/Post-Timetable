import AppKit
import Core
import SwiftUI
import UniformTypeIdentifiers

enum Page: String { case month, week, day, list, accounts, settings }

struct Toast: Equatable {
    var id = UUID()
    let text: String, bad: Bool
    var undo: [Move]?
    struct Move: Equatable { let id: String, time: Int64 }
}

enum Sheet: Identifiable {
    case editor(Draft), late
    var id: String { switch self { case .editor(let d): d.id.uuidString; case .late: "late" } }
}

/// What the window shows. The timetable itself lives in the engine.
@MainActor @Observable final class Model {
    @ObservationIgnored let engine: Engine
    @ObservationIgnored var words: Words { Words(engine: engine) }
    @ObservationIgnored let signIns: SignIns
    private var version = 0
    /// Goes up every minute, so "today" and "now" stay right.
    var minute = 0

    var page = Page.month
    var cursor = Date()
    var sheet: Sheet?
    var toast: Toast?
    var filter = Filter.coming
    var picked = Set<String>()
    private var putOff = Set<String>()

    // Set by the app.
    @ObservationIgnored var bring: () -> Void = {}
    @ObservationIgnored var windowIsOpen: () -> Bool = { false }
    @ObservationIgnored var testAlert: () -> Void = {}
    @ObservationIgnored var redrawn: () -> Void = {}

    enum Filter: String, CaseIterable { case coming = "Coming up", problems = "Not sent", posted = "Posted" }

    init(_ engine: Engine) {
        self.engine = engine
        signIns = SignIns()
        signIns.model = self
        engine.store.changed = { [weak self] in self?.refresh() }
    }

    /// Reading this makes a view follow every change to the timetable.
    var db: Database { _ = version; _ = minute; return engine.db }
    var theme: Theme { Theme.named(db.settings.theme) }

    @ObservationIgnored private var queued = false
    /// Redraws once, however many things changed.
    func refresh() {
        if queued { return }
        queued = true
        Task {
            queued = false
            version += 1
            redrawn()
            let movable = Set(engine.db.posts.filter(Words.movable).map(\.id))
            if !picked.isSubset(of: movable) { picked.formIntersection(movable) }
            if case .editor(let d) = sheet, let id = d.postId, engine.db.post(id) == nil { sheet = nil }
            askLate()
            if let p = engine.store.problem, toast?.text != p { say(p, bad: true) }
        }
    }

    // MARK: Posts

    func posts(on day: Date) -> [Post] {
        let from = day.day.ms, to = day.day.adding(1, .day).ms
        return db.posts.filter { !$0.draft && $0.at >= from && $0.at < to }.sorted { $0.at < $1.at }
    }
    var next: Post? { db.posts.filter { !$0.draft && $0.at > Clock.now() && !$0.isDone }.min { $0.at < $1.at } }
    var todo: [Todo] { db.posts.filter { !$0.draft }.flatMap { p in p.ordered.filter { [.remind, .failed, .missed, .toset].contains($0.target.status) }.map { Todo(post: p, platform: $0.platform, target: $0.target) } } }
    struct Todo: Identifiable { let post: Post, platform: Platform, target: Target; var id: String { post.id + platform.id } }

    func open(_ day: Date) { cursor = day; page = .day }
    func step(_ n: Int) { cursor = switch page { case .day: cursor.adding(n, .day); case .week: cursor.adding(n * 7, .day); default: cursor.monthStart.adding(n, .month) } }

    func newPost(on day: Date? = nil, hour: Int? = nil) {
        if case .editor = sheet { return }
        if sheet != nil { putOffLate() }
        sheet = .editor(Draft(self, day: day, hour: hour))
    }
    func open(_ id: String, copy: Bool = false) { if let p = engine.db.post(id) { sheet = .editor(Draft(self, p, copy: copy)) } }
    func closeEditor() { sheet = nil; askLate() }

    func move(_ moves: [Toast.Move], _ done: String) {
        attempt {
            let old = moves.compactMap { m in engine.db.post(m.id).map { Toast.Move(id: m.id, time: $0.at) } }
            try engine.reschedule(moves.map { ($0.id, $0.time) })
            say(done, undo: old.allSatisfy { $0.time > Clock.now() } ? old : nil)
        }
    }
    func undo(_ old: [Toast.Move]) { attempt { try engine.reschedule(old.map { ($0.id, $0.time) }); say("Moved back.") } }
    /// A post was dropped somewhere.
    func drop(_ m: Moved, at time: (Date) -> Date) -> Bool {
        guard let p = engine.db.post(m.id) else { return false }
        let to = time(Date(ms: p.at)).ms
        if to != p.at { move([.init(id: p.id, time: to)], "Moved to \(Words.stamp(to)).") }
        return true
    }

    // MARK: Late posts

    var late: [Post] { db.posts.filter { !$0.draft && $0.targets.values.contains { $0.status == .missed } }.sorted { $0.at < $1.at } }
    func askLate() {
        let late = late
        if case .late = sheet { if late.isEmpty { sheet = nil } }
        else if sheet == nil, windowIsOpen(), late.contains(where: { !putOff.contains($0.id) }) { sheet = .late }
    }
    func putOffLate() { putOff.formUnion(late.map(\.id)); if case .late = sheet { sheet = nil } }
    func sendLate(_ ids: [String]) { engine.postLate(ids); say(engine.net.isOffline ? "It goes out as soon as you're back online." : "Sending it now.") }

    // MARK: Messages

    func say(_ text: String, bad: Bool = false, undo: [Toast.Move]? = nil) {
        let t = Toast(text: text, bad: bad, undo: undo)
        toast = t
        AccessibilityNotification.Announcement(text).post()
        Task { try? await Task.sleep(for: .seconds(bad || undo != nil ? 8 : 4)); if toast?.id == t.id { toast = nil } }
    }
    /// Does something the user asked for, and says why if it can't.
    func attempt(_ act: () throws -> Void) { do { try act() } catch { say(error.localizedDescription, bad: true) } }
    func set(_ said: String = "Saved.", _ change: (inout Settings) -> Void) { engine.changeSettings(change); say(said) }

    func sure(_ question: String, _ detail: String = "", yes: String, bad: Bool = false) -> Bool {
        let a = NSAlert()
        a.messageText = question; a.informativeText = detail
        a.addButton(withTitle: yes).hasDestructiveAction = bad
        a.addButton(withTitle: "Cancel")
        return a.runModal() == .alertFirstButtonReturn
    }
    func copy(_ text: String, _ said: String = "Text copied.") { NSPasteboard.general.clearContents(); NSPasteboard.general.setString(text, forType: .string); say(said) }
    func web(_ address: String) { if let u = URL(string: address) { NSWorkspace.shared.open(u) } }
}

/// A post that is being dragged.
struct Moved: Codable, Transferable {
    let id: String
    static var transferRepresentation: some TransferRepresentation { CodableRepresentation(contentType: UTType(exportedAs: "posttimetable.post")) }
}

/// Signing in to YouTube, X and Meta.
@MainActor @Observable final class SignIns {
    @ObservationIgnored weak var model: Model?
    @ObservationIgnored private var running: SignIn?
    var pages: [MetaPage] = []
    var busy: Platform?

    func browser(_ p: Platform, id: String, secret: String) async -> Bool {
        guard let model else { return false }
        if id.isEmpty || (p == .youtube && secret.isEmpty) { model.say("Paste both the client ID and the client secret.", bad: true); return false }
        running?.stop()
        let one = SignIn(back: "posttimetable://open")
        running = one; busy = p
        defer { if running === one { running = nil; busy = nil } }
        model.say("Finish signing in to \(p.title) in your browser.")
        do {
            let a = try await one.run(p, id: id, secret: secret) { NSWorkspace.shared.open($0) }
            model.engine.connect(p, a)
            model.bring()
            model.say("\(p.title) is connected. Its waiting posts will now go out by themselves.")
            return true
        } catch {
            if running === one { model.say(error.localizedDescription, bad: true) } // otherwise a newer one took over
            return false
        }
    }
    func stop() { running?.stop() }

    func meta(appId: String, secret: String, token: String) async -> Bool {
        guard let model else { return false }
        if appId.isEmpty || secret.isEmpty || token.isEmpty { model.say("Fill in all three boxes.", bad: true); return false }
        busy = .facebook
        defer { busy = nil }
        do {
            let found = try await MetaApi.pages(appId: appId, appSecret: secret, token: token)
            if found.count == 1 { use(found[0]) } else { pages = found }
            return true
        } catch { model.say(error.localizedDescription, bad: true); return false }
    }
    func use(_ g: MetaPage) {
        pages = []
        model?.engine.usePage(g)
        model?.say(g.instagramName.map { "Connected \(g.name) and @\($0). Waiting posts will now go out by themselves." } ?? "Connected \(g.name). No Instagram account is linked to it.")
    }
}
