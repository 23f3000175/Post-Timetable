import Foundation

/// Protects the sign-ins on disk.
public protocol Vault: Sendable {
    func lock(_ plain: Data) throws -> String
    /// Returns nil when it was locked on another Mac.
    func unlock(_ locked: String) -> Data?
}

/// The user's own photos and videos, used where they are.
@MainActor public protocol Originals: AnyObject {
    /// Is it still there? Returns the item with its new place if the file was moved or changed, or nil when it's gone.
    func locate(_ m: MediaItem, search: Bool) async -> MediaItem?
}

/// Everything lives in one folder: a JSON file plus any copied media.
@MainActor public final class Store {
    public let folder: URL
    public let originals: Originals
    public var db: Database
    /// Runs after every change that was saved.
    public var changed: () -> Void = {}
    private let vault: Vault
    private var locked: Data? // what the vault holds now
    private var file: URL { folder.appending(path: "timetable.json") }
    private var media: URL { folder.appending(path: "media") }

    public init(folder: URL, vault: Vault, originals: Originals) throws {
        self.folder = folder; self.vault = vault; self.originals = originals
        let files = FileManager.default
        try files.createDirectory(at: folder.appending(path: "media"), withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])
        let main = folder.appending(path: "timetable.json")
        func read(_ u: URL) -> Database? { (try? Data(contentsOf: u)).flatMap { try? JSONDecoder().decode(Database.self, from: $0) } }
        if !files.fileExists(atPath: main.path) { db = Database() }
        else if let d = read(main) ?? read(folder.appending(path: "timetable.json.bak")) { db = d }
        else { throw UserError("Your saved posts can't be read. Nothing has been deleted.") }
        if let v = db.vault, let plain = vault.unlock(v), let a = try? JSONDecoder().decode([String: Account].self, from: plain) { db.accounts = a }
    }

    public func save() {
        do {
            let e = JSONEncoder(); e.outputFormatting = [.sortedKeys, .prettyPrinted, .withoutEscapingSlashes]
            let plain = db.accounts.isEmpty ? nil : try e.encode(db.accounts)
            // Sign-ins that couldn't be opened stay in the file until new ones replace them.
            if let plain { if plain != locked || db.vault == nil { db.vault = try vault.lock(plain) } } else if locked != nil { db.vault = nil }
            locked = plain
            let files = FileManager.default
            let tmp = folder.appending(path: "timetable.json.tmp"), backup = folder.appending(path: "timetable.json.bak")
            files.createFile(atPath: tmp.path, contents: nil, attributes: [.posixPermissions: 0o600])
            let h = try FileHandle(forWritingTo: tmp)
            try h.write(contentsOf: e.encode(db)); try h.synchronize(); try h.close()
            if files.fileExists(atPath: file.path) { try? files.removeItem(at: backup); try files.copyItem(at: file, to: backup) }
            guard rename(tmp.path, file.path) == 0 else { throw CocoaError(.fileWriteUnknown) }
            problem = nil
        } catch { problem = "Your changes couldn't be saved: \(error.localizedDescription)" }
        changed()
    }
    /// Why the last save didn't work.
    public private(set) var problem: String?

    public func copy(of m: MediaItem) -> URL { media.appending(path: m.file) }
    public func thumb(_ id: String) -> URL { media.appending(path: "\(id).thumb.jpg") }
    public func source(of m: MediaItem) -> URL { m.path.map { URL(filePath: $0) } ?? copy(of: m) }

    /// Changes one platform of a post, if it still exists.
    func set(_ id: String, _ p: Platform, _ f: (inout Target) -> Void) {
        guard let i = db.posts.firstIndex(where: { $0.id == id }), var t = db.posts[i][p] else { return }
        f(&t); db.posts[i][p] = t
    }
    func set(_ id: String, _ f: (inout Post) -> Void) {
        guard let i = db.posts.firstIndex(where: { $0.id == id }) else { return }
        var p = db.posts[i] // a copy, so `f` can read the rest of the timetable
        f(&p); db.posts[i] = p
    }

    /// Adds a photo or video that stays where it is.
    public func link(_ url: URL, type: String, size: Int64, mtime: Double, sig: String?, w: Int?, h: Int?, duration: Double?) throws -> MediaItem {
        var m = try MediaItem(id: newId(), name: url.lastPathComponent, type: type, w: w, h: h, duration: duration)
        m.path = url.path; m.size = size; m.mtime = mtime; m.sig = sig
        db.media[m.id] = m
        return m
    }

    /// Adds a copy. `write` fills the new file, away from the main thread.
    public func copyIn(name: String, type: String, w: Int?, h: Int?, duration: Double?, write: @escaping @Sendable (URL) throws -> Void) async throws -> MediaItem {
        var m = try MediaItem(id: newId(), name: name, type: type, w: w, h: h, duration: duration)
        let to = copy(of: m)
        do {
            m.size = try await Task.detached {
                try write(to)
                try? FileManager.default.setAttributes([.posixPermissions: 0o600], ofItemAtPath: to.path)
                return try FileManager.default.attributesOfItem(atPath: to.path)[.size] as? Int64 ?? 0
            }.value
        } catch {
            try? FileManager.default.removeItem(at: to)
            throw UserError("\(name) couldn't be copied: \(error.localizedDescription)")
        }
        db.media[m.id] = m
        return m
    }

    /// Deletes the app's copies once their posts are out. Never touches an original.
    @discardableResult public func deleteSpent(_ hours: Double?) -> Int {
        guard let hours else { return 0 }
        var n = 0
        for (id, at) in Rules.mediaDoneAt(db) {
            guard let m = db.media[id], m.path == nil, Double(at) + hours * Double(Clock.hour) <= Double(Clock.now()), drop(copy(of: m)) else { continue }
            db.media[id]?.gone = Clock.now()
            n += 1
        }
        if n > 0 { save() }
        return n
    }

    public func dropUnusedMedia(olderThan: Int64) {
        let used = Set(db.posts.flatMap(\.media))
        for (id, m) in db.media where !used.contains(id) && Clock.now() - m.addedAt >= olderThan {
            if m.path == nil && !drop(copy(of: m)) { continue }
            _ = drop(thumb(id))
            db.media[id] = nil
        }
    }

    private func drop(_ u: URL) -> Bool {
        let files = FileManager.default
        return !files.fileExists(atPath: u.path) || (try? files.removeItem(at: u)) != nil
    }
}
