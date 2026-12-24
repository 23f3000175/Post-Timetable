import Foundation

public extension KeyedDecodingContainer {
    /// Reads a value, or uses the default when an older file doesn't have it.
    func get<T: Decodable>(_ key: Key, _ fallback: T) -> T { ((try? decodeIfPresent(T.self, forKey: key)) ?? nil) ?? fallback }
    func maybe<T: Decodable>(_ key: Key) -> T? { (try? decodeIfPresent(T.self, forKey: key)) ?? nil }
}

/// A post's state on one platform.
///
/// waiting: not sent yet. sending: going out now. handed: the platform's own scheduler has it.
/// toset: the user must put it in the platform's scheduler. remind: time to post it by hand.
/// missed: the Mac was off or offline and the settings say to ask. failed, posted: finished.
public enum Status: String, Codable, Sendable { case waiting, sending, handed, toset, remind, missed, failed, posted }

public struct Target: Codable, Equatable, Sendable {
    public var status = Status.waiting
    public var text: String?
    public var byHand = false
    public var via: String?
    public var beyond: String?
    public var beyondPick: String?

    // YouTube only
    public var title: String?
    public var tags: String?
    public var category: String?
    public var privacy: String?
    public var kids = false

    public var attempts = 0
    public var nextTry: Int64 = 0
    public var error: String?
    public var asap = false
    public var held = false
    public var manual = false
    public var moved = false
    public var quiet = false
    public var assumed = false
    public var stale = false
    public var redo = false
    public var video = false
    public var editedAt: Int64 = 0
    public var postedAt: Int64 = 0
    public var remoteId: String?
    public var url: String?

    public init(text: String? = nil, byHand: Bool = false) { self.text = text; self.byHand = byHand }
    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        status = c.get(.status, .waiting); text = c.maybe(.text); byHand = c.get(.byHand, false); via = c.maybe(.via); beyond = c.maybe(.beyond); beyondPick = c.maybe(.beyondPick)
        title = c.maybe(.title); tags = c.maybe(.tags); category = c.maybe(.category); privacy = c.maybe(.privacy); kids = c.get(.kids, false)
        attempts = c.get(.attempts, 0); nextTry = c.get(.nextTry, 0); error = c.maybe(.error); asap = c.get(.asap, false); held = c.get(.held, false)
        manual = c.get(.manual, false); moved = c.get(.moved, false); quiet = c.get(.quiet, false); assumed = c.get(.assumed, false); stale = c.get(.stale, false); redo = c.get(.redo, false); video = c.get(.video, false)
        editedAt = c.get(.editedAt, 0); postedAt = c.get(.postedAt, 0); remoteId = c.maybe(.remoteId); url = c.maybe(.url)
    }

    public var visibility: String { privacy ?? "public" }
    public var isPosted: Bool { status == .posted }
    /// The platform holds a copy that this app put there.
    public var isHeld: Bool { remoteId?.isEmpty == false && status != .posted }
}

public struct Post: Codable, Equatable, Identifiable, Sendable {
    public var id: String
    public var createdAt: Int64 = 0
    public var caption = ""
    public var media: [String] = []
    public var targets: [String: Target] = [:]
    public var time: Int64?
    public var draft = false

    private enum CodingKeys: String, CodingKey { case id, createdAt, caption, media, targets, time = "when", draft }
    public init(id: String, createdAt: Int64 = 0, caption: String = "", media: [String] = [], targets: [String: Target] = [:], time: Int64? = nil, draft: Bool = false) {
        self.id = id; self.createdAt = createdAt; self.caption = caption; self.media = media; self.targets = targets; self.time = time; self.draft = draft
    }
    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        id = try c.decode(String.self, forKey: .id)
        createdAt = c.get(.createdAt, 0); caption = c.get(.caption, ""); media = c.get(.media, []); targets = c.get(.targets, [:]); time = c.maybe(.time); draft = c.get(.draft, false)
    }

    public var at: Int64 { time ?? 0 }
    public var isDone: Bool { !targets.isEmpty && targets.values.allSatisfy(\.isPosted) }
    public var isBusy: Bool { targets.values.contains { $0.status == .sending } }
    /// Platforms on this post, always in the same order.
    public var ordered: [(platform: Platform, target: Target)] { Platform.allCases.compactMap { p in targets[p.id].map { (p, $0) } } }
    public func text(for p: Platform) -> String { targets[p.id]?.text ?? caption }
    public subscript(p: Platform) -> Target? { get { targets[p.id] } set { targets[p.id] = newValue } }
}

public struct MediaItem: Codable, Equatable, Identifiable, Sendable {
    public var id: String
    public var file: String
    public var name = ""
    public var type: String
    public var kind: String
    public var size: Int64 = 0
    public var w: Int?
    public var h: Int?
    public var duration: Double?
    public var addedAt: Int64 = 0
    public var thumb = false

    /// Where the user's own file is, used in place. Without one, the app has a copy.
    public var path: String?
    public var mtime: Double = 0
    /// Lets the app find the file again after it was moved or renamed.
    public var sig: String?
    public var missing = false
    public var searched: Int64 = 0
    public var gone: Int64 = 0

    public init(id: String, name: String, type: String, w: Int?, h: Int?, duration: Double?) throws {
        self.id = id; file = "\(id).\(try MediaItem.fileExtension(type))"; self.name = name; self.type = type; kind = type.hasPrefix("video/") ? "video" : "image"
        self.w = w; self.h = h; self.duration = duration; addedAt = Clock.now()
    }
    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        id = try c.decode(String.self, forKey: .id); file = try c.decode(String.self, forKey: .file); type = try c.decode(String.self, forKey: .type)
        name = c.get(.name, ""); kind = c.get(.kind, type.hasPrefix("video/") ? "video" : "image"); size = c.get(.size, 0); w = c.maybe(.w); h = c.maybe(.h); duration = c.maybe(.duration)
        addedAt = c.get(.addedAt, 0); thumb = c.get(.thumb, false); path = c.maybe(.path); mtime = c.get(.mtime, 0); sig = c.maybe(.sig); missing = c.get(.missing, false); searched = c.get(.searched, 0); gone = c.get(.gone, 0)
    }
    public var isVideo: Bool { type.hasPrefix("video/") }

    public static func fileExtension(_ type: String) throws -> String {
        guard let e = ["image/jpeg": "jpg", "image/gif": "gif", "video/mp4": "mp4", "video/quicktime": "mov", "video/webm": "webm"][type] else { throw UserError("Use a photo, a GIF, or an MP4, MOV or WebM video.") }
        return e
    }
}

public struct Account: Codable, Equatable, Sendable {
    public var label = ""
    public var problem: String?
    public var connectedAt: Int64 = 0
    public var clientId: String?
    public var clientSecret: String?
    public var accessToken: String?
    public var refreshToken: String?
    public var expiresAt: Int64 = 0
    public var username: String?
    public var pageId: String?
    public var igId: String?
    public var token: String?

    public init(label: String = "") { self.label = label; connectedAt = Clock.now() }
    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        label = c.get(.label, ""); problem = c.maybe(.problem); connectedAt = c.get(.connectedAt, 0); clientId = c.maybe(.clientId); clientSecret = c.maybe(.clientSecret); accessToken = c.maybe(.accessToken)
        refreshToken = c.maybe(.refreshToken); expiresAt = c.get(.expiresAt, 0); username = c.maybe(.username); pageId = c.maybe(.pageId); igId = c.maybe(.igId); token = c.maybe(.token)
    }
}

public struct Settings: Codable, Equatable, Sendable {
    public var whenOffline = "send"
    public var graceMinutes = 120
    public var xLong = false
    public var via: [String: String] = [:]
    public var days: [String: Int] = [:]
    public var beyond = "platform"
    public var deleteAfterHours: Double?
    public var keepCopies = false
    public var theme = "blossom"

    public init() {}
    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        whenOffline = c.get(.whenOffline, "send"); graceMinutes = c.get(.graceMinutes, 120); xLong = c.get(.xLong, false); via = c.get(.via, [:]); days = c.get(.days, [:])
        beyond = c.get(.beyond, "platform"); deleteAfterHours = c.maybe(.deleteAfterHours); keepCopies = c.get(.keepCopies, false); theme = c.get(.theme, "blossom")
    }
}

public struct Database: Codable, Equatable, Sendable {
    public var posts: [Post] = []
    public var media: [String: MediaItem] = [:]
    /// Kept in `vault` on disk.
    public var accounts: [String: Account] = [:]
    /// The accounts, encrypted.
    var vault: String?
    public var settings = Settings()

    private enum CodingKeys: String, CodingKey { case posts, media, vault, settings }
    public init() {}
    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        posts = try c.decodeIfPresent([Post].self, forKey: .posts) ?? []
        media = try c.decodeIfPresent([String: MediaItem].self, forKey: .media) ?? [:]
        vault = c.maybe(.vault); settings = c.get(.settings, Settings())
    }
    public func post(_ id: String?) -> Post? { posts.first { $0.id == id } }
}

/// Something the user can fix. The message is shown as it is.
public class UserError: Error, LocalizedError, @unchecked Sendable {
    public let message: String
    public init(_ message: String) { self.message = message }
    public var errorDescription: String? { message }
}

/// A platform refused or couldn't be reached. Says whether trying again is safe.
public final class PublishError: UserError, @unchecked Sendable {
    let retry, reconnect, live: Bool
    init(_ message: String, retry: Bool = false, reconnect: Bool = false, live: Bool = false) { self.retry = retry; self.reconnect = reconnect; self.live = live; super.init(message) }
}

public enum Clock {
    /// Shortens waiting times in tests. Always 1 in the app. Set once, before anything starts.
    nonisolated(unsafe) public static var scale = 1.0
    nonisolated(unsafe) public static var poll: Int64 = 5000
    public static let minute: Int64 = 60_000
    public static let hour: Int64 = 3_600_000
    public static let day: Int64 = 86_400_000
    public static func now() -> Int64 { Int64(Date().timeIntervalSince1970 * 1000) }
    static func scaled(_ ms: Int64) -> Int64 { Int64(Double(ms) * scale) }
    static func sleep(_ ms: Int64) async { try? await Task.sleep(for: .milliseconds(max(1, ms))) }
}

func newId(_ bytes: Int = 8) -> String { (0..<bytes).map { _ in String(format: "%02x", UInt8.random(in: 0...255)) }.joined() }
