import Foundation

/// What a platform is called and what its own scheduler can do.
public enum Platform: String, CaseIterable, Identifiable, Codable, Sendable {
    case youtube, instagram, x, facebook

    public var id: String { rawValue }
    public var title: String { switch self { case .youtube: "YouTube"; case .instagram: "Instagram"; case .x: "X"; case .facebook: "Facebook" } }
    public var code: String { switch self { case .youtube: "YT"; case .instagram: "IG"; case .x: "X"; case .facebook: "FB" } }
    /// Apps can fill the scheduler. The others are filled in by hand.
    public var api: Bool { self == .youtube || self == .facebook }
    /// Closer than this, the scheduler doesn't take a post.
    var soonMinutes: Int64 { self == .youtube ? 5 : 30 }
    /// How far ahead the scheduler goes. Can be changed in Settings.
    var days: Int { switch self { case .youtube: 730; case .x: 540; default: 30 } }
    /// A limit of the connection itself.
    public var hardDays: Int? { self == .facebook ? 30 : nil }
    public var site: String { switch self { case .youtube: "YouTube Studio"; case .x: "X"; default: "Meta Business Suite" } }
    public var url: String { switch self { case .youtube: "https://studio.youtube.com/"; case .x: "https://x.com/compose/post"; default: "https://business.facebook.com/latest/content_calendar" } }
    var textLimit: Int { switch self { case .youtube: 5000; case .instagram: 2200; case .x: 280; case .facebook: 63206 } }
}

public struct Findings: Sendable { public var errors: [String] = []; public var notes: [String] = [] }
public enum Reach: Sendable { case soon, within, beyond }
/// app: this app posts it. remind: the user posts it. handOver: this app fills the platform's scheduler. handSet: the user fills it.
public enum Way: Sendable { case app, remind, handOver, handSet }

public enum Rules {
    private static let links = try! NSRegularExpression(pattern: #"\bhttps?://\S+|\b(?:[a-z0-9-]+\.)+(?:com|org|net|in|io|co|gg|tv|me|app|dev|ly|be|ai|xyz|info|store|shop)\b(?:/\S*)?"#, options: .caseInsensitive)
    private static let hashtags = try! NSRegularExpression(pattern: #"#[\p{L}\p{N}_]+"#)
    private static func count(_ r: NSRegularExpression, _ s: String) -> Int { r.numberOfMatches(in: s, range: NSRange(s.startIndex..., in: s)) }
    public static func hasLink(_ text: String) -> Bool { count(links, text) > 0 }

    /// X counts links as 23, and emoji and most non-Latin letters as 2.
    static func xLength(_ text: String) -> Int {
        let whole = text.precomposedStringWithCanonicalMapping
        let rest = links.stringByReplacingMatches(in: whole, range: NSRange(whole.startIndex..., in: whole), withTemplate: "")
        return rest.reduce(count(links, text) * 23) { n, letter in
            let codes = letter.unicodeScalars.map(\.value)
            if codes.contains(where: isPictograph) { return n + 2 }
            return n + codes.reduce(0) { $0 + ($1 <= 4351 || (8192...8205).contains($1) || (8208...8223).contains($1) || (8242...8247).contains($1) ? 1 : 2) }
        }
    }
    private static func isPictograph(_ c: UInt32) -> Bool {
        (0x1F000...0x1FAFF).contains(c) || (0x2600...0x27BF).contains(c) || (0x2300...0x23FF).contains(c) || (0x2B00...0x2BFF).contains(c) || (0x2190...0x21FF).contains(c)
            || [0x3030, 0x303D, 0x3297, 0x3299, 0x203C, 0x2049, 0x2122, 0x2139, 0x20E3].contains(c)
    }
    public static func length(_ p: Platform, _ text: String) -> Int { p == .x ? xLength(text) : text.unicodeScalars.count }
    public static func limit(_ p: Platform, _ s: Settings) -> Int { p == .x && s.xLong ? 25000 : p.textLimit }
    public static func number(_ n: Int) -> String { n.formatted(.number.locale(Locale(identifier: "en_US"))) }

    /// What each platform would refuse (errors) and what is worth knowing (notes).
    public static func check(_ post: Post, _ media: [String: MediaItem], _ settings: Settings) -> [(platform: Platform, findings: Findings)] {
        let items = post.media.compactMap { media[$0] }
        let videos = items.filter(\.isVideo)
        let gifs = items.filter { $0.type == "image/gif" }.count
        let photos = items.count - videos.count
        return post.ordered.map { p, t in
            var f = Findings()
            let text = post.text(for: p)
            let empty = text.allSatisfy(\.isWhitespace) && items.isEmpty
            let over = length(p, text) - limit(p, settings)
            if over > 0 { f.errors.append("The text is \(number(over)) over the \(number(limit(p, settings))) limit.") }
            switch p {
            case .youtube:
                let title = (t.title ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
                if videos.count != 1 || items.count != 1 { f.errors.append("YouTube needs exactly one video and nothing else.") }
                if title.isEmpty { f.errors.append("Add a video title.") }
                if title.unicodeScalars.count > 100 { f.errors.append("The title can be 100 characters at most.") }
                if (title + text).contains(where: { $0 == "<" || $0 == ">" }) { f.errors.append("YouTube doesn't allow < or > in the title or description.") }
                if (t.tags ?? "").count > 500 { f.errors.append("Tags can be 500 characters in total.") }
            case .instagram:
                if items.isEmpty { f.errors.append("Instagram needs a photo or video.") }
                if items.count > 10 { f.errors.append("Instagram takes 10 photos or videos at most.") }
                if gifs > 0 { f.errors.append("Instagram doesn't accept GIFs. Use a video or photo.") }
                if count(hashtags, text) > 30 { f.errors.append("Instagram allows 30 hashtags at most.") }
                if items.contains(where: { m in guard !m.isVideo, let w = m.w, let h = m.h, w > 0, h > 0 else { return false }; let r = Double(w) / Double(h); return r < 0.795 || r > 1.92 }) {
                    f.errors.append("One photo is too tall or too wide. Crop it to between 4:5 and 1.91:1.")
                }
                if items.count == 1, let d = videos.first?.duration, d > 0, d < 3 || d > 900 { f.errors.append("Reels must be between 3 seconds and 15 minutes.") }
            case .x:
                if empty { f.errors.append("Write something or add a photo or video.") }
                let moving = videos.count + gifs
                if moving > 1 || (moving == 1 && items.count > 1) { f.errors.append("X takes up to 4 photos, or one video, or one GIF.") }
                else if photos > 4 { f.errors.append("X takes 4 photos at most.") }
                if hasLink(text) { f.notes.append("X charges about $0.20 for a post with a link, and about $0.015 without one.") }
            case .facebook:
                if empty { f.errors.append("Write something or add a photo or video.") }
                if !videos.isEmpty && items.count > 1 { f.errors.append("Facebook takes several photos, or one video, but not both.") }
            }
            return (p, f)
        }
    }

    // MARK: Who publishes

    public static func days(_ p: Platform, _ s: Settings, _ connected: Bool) -> Int {
        let days = s.days[p.id].flatMap { $0 > 0 ? $0 : nil } ?? p.days
        return connected ? min(days, p.hardDays ?? days) : days
    }

    public static func pick(_ p: Platform, _ t: Target, _ s: Settings, _ connected: Bool) -> String {
        // YouTube's scheduler can only release a video to everyone.
        if p == .youtube && connected && t.visibility != "public" { return "app" }
        return t.via ?? s.via[p.id] ?? (p == .youtube && connected ? "platform" : "app")
    }

    public static func way(_ p: Platform, _ t: Target, _ s: Settings, _ connected: Bool) -> Way {
        if t.byHand { return .remind }
        if t.beyond != "app" && pick(p, t, s, connected) == "platform" { return connected && p.api ? .handOver : .handSet }
        return connected ? .app : .remind
    }

    private static func opensAfter(_ p: Platform, _ s: Settings, _ connected: Bool) -> Int64 { Int64(days(p, s, connected)) * Clock.day - Clock.hour }
    /// Can the platform's scheduler take this time?
    public static func reach(_ p: Platform, _ time: Int64, _ s: Settings, _ connected: Bool, now: Int64 = Clock.now()) -> Reach {
        let lead = time - now
        return lead < p.soonMinutes * Clock.minute ? .soon : lead > opensAfter(p, s, connected) ? .beyond : .within
    }
    public static func opensAt(_ p: Platform, _ time: Int64, _ s: Settings, _ connected: Bool) -> Int64 { time - opensAfter(p, s, connected) }

    /// When the last post that uses each of the app's copies went out. Copies still needed are left out.
    public static func mediaDoneAt(_ db: Database) -> [String: Int64] {
        var last: [String: Int64] = [:]
        for p in db.posts {
            let done = !p.draft && p.isDone ? p.targets.values.map { $0.postedAt > 0 ? $0.postedAt : p.at }.max()! : Int64.max
            for id in p.media { last[id] = max(last[id] ?? 0, done) }
        }
        return last.filter { id, at in at != .max && db.media[id].map { $0.gone == 0 && $0.path == nil } ?? false }
    }
}
