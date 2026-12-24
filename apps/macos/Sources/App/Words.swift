import Core
import Foundation

extension Date {
    init(ms: Int64) { self.init(timeIntervalSince1970: Double(ms) / 1000) }
    var ms: Int64 { Int64((timeIntervalSince1970 * 1000).rounded()) }
    var day: Date { Calendar.current.startOfDay(for: self) }
    var isToday: Bool { Calendar.current.isDateInToday(self) }
    var hour: Int { Calendar.current.component(.hour, from: self) }
    var minute: Int { Calendar.current.component(.minute, from: self) }
    func adding(_ n: Int, _ unit: Calendar.Component) -> Date { Calendar.current.date(byAdding: unit, value: n, to: self) ?? self }
    /// The same clock time on another day.
    func time(on day: Date) -> Date { Calendar.current.date(bySettingHour: hour, minute: minute, second: 0, of: day) ?? day }
    var weekStart: Date { Calendar.current.dateInterval(of: .weekOfYear, for: self)?.start ?? day }
    var monthStart: Date { Calendar.current.dateInterval(of: .month, for: self)?.start ?? day }
}

/// How dates, posts and their state are described.
@MainActor struct Words {
    let engine: Engine

    static func time(_ ms: Int64) -> String { Date(ms: ms).formatted(date: .omitted, time: .shortened) }
    static func day(_ ms: Int64) -> String { Date(ms: ms).formatted(.dateTime.weekday(.abbreviated).day().month(.abbreviated)) }
    static func long(_ d: Date) -> String { d.formatted(.dateTime.weekday(.wide).day().month(.wide)) }
    static func stamp(_ ms: Int64) -> String { "\(day(ms)), \(time(ms))" }
    static func hour(_ h: Int) -> String { (Calendar.current.date(bySettingHour: h, minute: 0, second: 0, of: Date(timeIntervalSince1970: 1_767_268_800)) ?? .now).formatted(.dateTime.hour()) }
    static func posts(_ n: Int) -> String { n == 1 ? "1 post" : "\(n) posts" }
    static func files(_ n: Int) -> String { n == 1 ? "1 file" : "\(n) files" }
    static func size(_ b: Int64) -> String { b == 0 ? "0 MB" : b.formatted(.byteCount(style: .file)) }
    static func cap(_ s: String) -> String { s.prefix(1).uppercased() + s.dropFirst() }
    static func join(_ x: [String]) -> String { x.count < 2 ? x.joined() : x.dropLast().joined(separator: ", ") + " and " + x.last! }

    static func isAlert(_ p: Post) -> Bool { p.targets.values.contains { $0.status == .failed || $0.status == .missed } }
    static func needsYou(_ p: Post) -> Bool { p.targets.values.contains { [.failed, .missed, .remind, .toset].contains($0.status) } }
    static func movable(_ p: Post) -> Bool { !p.draft && p.targets.values.contains { !$0.isPosted } && !p.isBusy }

    func title(_ p: Post) -> String {
        let t = Alerts.title(p)
        return t == "Untitled post" ? p.media.first.flatMap { engine.db.media[$0]?.name }.flatMap { $0.isEmpty ? nil : $0 } ?? t : t
    }

    func status(_ p: Post, _ k: Platform, _ t: Target) -> String {
        if p.draft { return "draft" }
        let name = k.title, theirs = k.scheduler, ahead = p.at > Clock.now()
        switch t.status {
        case .posted: return t.assumed ? "left to \(theirs) for \(Self.stamp(p.at))" : "posted \(t.postedAt > 0 ? Self.stamp(t.postedAt) : "")"
        case .sending: return ahead ? "going to \(theirs) now" : "being sent now"
        case .handed:
            if t.manual { return "you scheduled it on \(name) for \(Self.stamp(p.at))" }
            if t.stale && ahead { return "\(engine.net.isOffline ? "offline, so " : "")your change hasn't reached \(name) yet" }
            return ahead ? "\(theirs) has it and will release it on time" : "with \(name), checking that it went out"
        case .toset: return !t.moved ? "ready for you to schedule there" : engine.reach(k, p.at) == .beyond ? "delete the one you scheduled on \(name), because the new time is too far ahead" : "change it on \(name) too"
        case .remind: return "ready for you to post"
        case .missed: return "late. This Mac was off, asleep or offline at the set time"
        case .failed: return t.error ?? "failed"
        case .waiting: break
        }
        if t.held { return ahead ? "waiting for the internet" : engine.db.settings.whenOffline == "ask" && !t.asap ? "waiting for the internet. You'll be asked when it's back" : "waiting for the internet. Goes out when it's back" }
        if let e = t.error { return "\(e) Trying again at \(Self.time(t.nextTry))." }
        let far = engine.reach(k, p.at) == .beyond
        return switch engine.way(k, t) {
        case .app: "Post Timetable will post it"
        case .handOver: far ? "kept here until \(Self.day(engine.opensAt(k, p.at))), then goes to \(theirs)" : engine.reach(k, p.at) == .soon ? "Post Timetable will post it" : "going to \(theirs)"
        case .handSet where far: "kept here until \(Self.day(engine.opensAt(k, p.at))), then you schedule it on \(name)"
        default: "will remind you to post"
        }
    }

    func summary(_ p: Post) -> String {
        let all = p.ordered
        if let w = all.first(where: { $0.target.status == .failed || $0.target.status == .missed }) ?? all.first(where: { $0.target.error != nil || $0.target.held || [.remind, .toset, .sending].contains($0.target.status) }) {
            return "\(w.platform.title): \(status(p, w.platform, w.target))"
        }
        if p.isDone { return "Posted" }
        var said: [String] = []
        for (k, t) in all where t.status != .posted {
            let s: String = if t.status == .handed { "With \(k.scheduler)" } else {
                switch engine.way(k, t) {
                case .app: "Automatic"
                case .handOver, .handSet: engine.reach(k, p.at) == .beyond ? "\(k.title) from \(Self.day(engine.opensAt(k, p.at)))" : engine.way(k, t) == .handOver ? "Automatic" : "Reminder"
                case .remind: "Reminder"
                }
            }
            if !said.contains(s) { said.append(s) }
        }
        return said.joined(separator: ", ")
    }

    static func tally(_ posts: [Post]) -> String {
        let done = posts.filter(\.isDone).count, you = posts.filter(needsYou).count, rest = posts.count - done - you
        if posts.count > 1 {
            if done == posts.count { return "all posted" }
            if rest == posts.count { return "all coming up" }
            if you == posts.count { return "all waiting for you" }
        }
        return [done > 0 ? "\(done) posted" : "", rest > 0 ? "\(rest) coming up" : "", you > 0 ? "\(you) \(you == 1 ? "needs" : "need") you" : ""].filter { !$0.isEmpty }.joined(separator: ", ")
    }
}

extension Platform {
    /// What the platform's own scheduler is called.
    var scheduler: String { "\(title)'s scheduler" }
}
