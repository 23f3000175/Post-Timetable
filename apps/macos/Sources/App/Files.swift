import AVFoundation
import Core
import CryptoKit
import ImageIO
import Security
import UniformTypeIdentifiers

/// Encrypts sign-ins with a key that lives in the user's Keychain.
struct KeychainVault: Vault {
    let account: String
    private var query: [CFString: Any] { [kSecClass: kSecClassGenericPassword, kSecAttrService: "Post Timetable", kSecAttrAccount: account] }

    private func key() -> SymmetricKey? {
        var q = query, found: CFTypeRef?
        q[kSecReturnData] = true
        return SecItemCopyMatching(q as CFDictionary, &found) == errSecSuccess ? (found as? Data).map { SymmetricKey(data: $0) } : nil
    }
    private func newKey() throws -> SymmetricKey {
        let k = SymmetricKey(size: .bits256)
        SecItemDelete(query as CFDictionary) // one that this app isn't allowed to read any more
        var q = query
        q[kSecValueData] = k.withUnsafeBytes { Data($0) }
        q[kSecAttrLabel] = "Post Timetable sign-ins"
        let s = SecItemAdd(q as CFDictionary, nil)
        guard s == errSecSuccess else { throw UserError("the Keychain said: \(SecCopyErrorMessageString(s, nil) as String? ?? "error \(s)")") }
        return k
    }
    func lock(_ plain: Data) throws -> String { try AES.GCM.seal(plain, using: key() ?? newKey()).combined!.base64EncodedString() }
    func unlock(_ locked: String) -> Data? {
        guard let d = Data(base64Encoded: locked), let box = try? AES.GCM.SealedBox(combined: d), let k = key() else { return nil }
        return try? AES.GCM.open(box, using: k)
    }
}

/// Finds the user's own files again after they were moved or renamed, with the bookmarks that macOS keeps.
@MainActor final class Bookmarks: Originals {
    struct Facts: Sendable { let size: Int64, mtime: Double }

    nonisolated static func facts(_ path: String) -> Facts? {
        var s = stat()
        guard stat(path, &s) == 0, s.st_mode & S_IFMT == S_IFREG, s.st_size > 0 else { return nil }
        return Facts(size: s.st_size, mtime: (Double(s.st_mtimespec.tv_sec) * 1000 + Double(s.st_mtimespec.tv_nsec / 1_000_000)))
    }
    nonisolated static func bookmark(_ u: URL) -> String? { try? u.bookmarkData().base64EncodedString() }

    func locate(_ m: MediaItem, search: Bool) async -> MediaItem? {
        guard m.path != nil else { return m }
        return await Task.detached { Self.look(m, search) }.value
    }
    private nonisolated static func look(_ m: MediaItem, _ search: Bool) -> MediaItem? {
        var m = m
        errno = 0
        if let f = facts(m.path!) {
            // Saved again, or replaced: use the new version and follow that one.
            if f.size != m.size || f.mtime != m.mtime { m.size = f.size; m.mtime = f.mtime; m.sig = bookmark(URL(filePath: m.path!)) ?? m.sig }
            return m
        }
        // It's there, but macOS won't let the app look inside that folder. Sending it will say so.
        if errno == EPERM || errno == EACCES { return m }
        guard search, let d = m.sig.flatMap({ Data(base64Encoded: $0) }) else { return nil }
        var old = false
        guard let u = try? URL(resolvingBookmarkData: d, options: [.withoutUI, .withoutMounting], relativeTo: nil, bookmarkDataIsStale: &old), !isTrash(u), let f = facts(u.path) else { return nil }
        m.path = u.path; m.name = u.lastPathComponent; m.size = f.size; m.mtime = f.mtime
        if old { m.sig = bookmark(u) ?? m.sig }
        return m
    }
    /// A file in the Trash counts as gone.
    private nonisolated static func isTrash(_ u: URL) -> Bool { u.pathComponents.contains { $0 == ".Trash" || $0 == ".Trashes" } }
}

/// Brings a photo or video into a post.
enum Adder {
    static let types: [UTType] = [.image, .movie, .video]
    private static let photoLimit: Int64 = 4_800_000 // X stops at 5 MB
    private static let known = ["jpg": "image/jpeg", "jpeg": "image/jpeg", "gif": "image/gif", "mp4": "video/mp4", "m4v": "video/mp4", "mov": "video/quicktime", "webm": "video/webm"]

    private struct Picture: @unchecked Sendable { let image: CGImage }

    @MainActor static func add(_ url: URL, to store: Store) async throws -> MediaItem {
        let name = url.lastPathComponent
        guard let f = Bookmarks.facts(url.path), FileManager.default.isReadableFile(atPath: url.path) else { throw UserError("\(name) can't be opened.") }
        let type = known[url.pathExtension.lowercased()]
        var item: MediaItem, picture: Picture?

        func original(_ type: String, _ w: Int?, _ h: Int?, _ seconds: Double?) async throws -> MediaItem {
            if store.db.settings.keepCopies {
                return try await store.copyIn(name: name, type: type, w: w, h: h, duration: seconds) { try FileManager.default.copyItem(at: url, to: $0) }
            }
            let mark = await Task.detached { Bookmarks.bookmark(url) }.value
            return try store.link(url, type: type, size: f.size, mtime: f.mtime, sig: mark, w: w, h: h, duration: seconds)
        }

        if let type, type.hasPrefix("video/") {
            let (w, h, seconds, frame) = await video(url)
            picture = frame
            item = try await original(type, w, h, seconds)
        } else {
            guard let (w, h) = await Task.detached(operation: { size(url) }).value else { throw UserError("\(name) can't be read. Save it as JPG or PNG and add it again.") }
            picture = await Task.detached { photo(url, 320) }.value
            // Instagram only takes JPEG and X stops at 5 MB, so other photos get a converted version.
            if type == "image/gif" || (type == "image/jpeg" && f.size <= photoLimit) { item = try await original(type!, w, h, nil) }
            else {
                guard let (data, w, h) = await Task.detached(operation: { convert(url) }).value else { throw UserError("\(name) can't be read. Save it as JPG or PNG and add it again.") }
                item = try await store.copyIn(name: name, type: "image/jpeg", w: w, h: h, duration: nil) { try data.write(to: $0) }
            }
        }
        let place = store.thumb(item.id)
        if let picture, await Task.detached(operation: { jpeg(picture.image, 0.8).flatMap { try? $0.write(to: place) } }).value != nil { item.thumb = true; store.db.media[item.id]?.thumb = true }
        store.save()
        return item
    }

    private static func size(_ u: URL) -> (Int, Int)? {
        guard let s = CGImageSourceCreateWithURL(u as CFURL, nil), let p = CGImageSourceCopyPropertiesAtIndex(s, 0, nil) as? [CFString: Any],
              let w = p[kCGImagePropertyPixelWidth] as? Int, let h = p[kCGImagePropertyPixelHeight] as? Int else { return nil }
        // Phones store photos sideways with a note saying which way is up.
        return (p[kCGImagePropertyOrientation] as? Int ?? 1) > 4 ? (h, w) : (w, h)
    }

    /// The photo the right way up, at most `max` pixels on its longer side.
    private static func photo(_ u: URL, _ max: Int) -> Picture? {
        guard let s = CGImageSourceCreateWithURL(u as CFURL, nil) else { return nil }
        let o: [CFString: Any] = [kCGImageSourceCreateThumbnailFromImageAlways: true, kCGImageSourceCreateThumbnailWithTransform: true, kCGImageSourceThumbnailMaxPixelSize: max]
        return CGImageSourceCreateThumbnailAtIndex(s, 0, o as CFDictionary).map(Picture.init)
    }

    private static func convert(_ u: URL) -> (Data, Int, Int)? {
        var last: (Data, Int, Int)?
        for (max, quality) in [(4096, 0.92), (3000, 0.88), (2048, 0.85)] {
            guard let i = photo(u, max)?.image, let d = jpeg(i, quality) else { return nil }
            last = (d, i.width, i.height)
            if d.count < photoLimit { break }
        }
        return last
    }

    /// Draws on white, because JPEG has no see-through parts, and in the colors that every platform expects.
    private static func jpeg(_ i: CGImage, _ quality: Double) -> Data? {
        guard let c = CGContext(data: nil, width: i.width, height: i.height, bitsPerComponent: 8, bytesPerRow: 0, space: CGColorSpace(name: CGColorSpace.sRGB)!, bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue) else { return nil }
        let all = CGRect(x: 0, y: 0, width: i.width, height: i.height)
        c.setFillColor(CGColor(gray: 1, alpha: 1)); c.fill(all); c.interpolationQuality = .high; c.draw(i, in: all)
        let out = NSMutableData()
        guard let flat = c.makeImage(), let d = CGImageDestinationCreateWithData(out, UTType.jpeg.identifier as CFString, 1, nil) else { return nil }
        CGImageDestinationAddImage(d, flat, [kCGImageDestinationLossyCompressionQuality: quality] as CFDictionary)
        return CGImageDestinationFinalize(d) ? out as Data : nil
    }

    private static func video(_ u: URL) async -> (Int?, Int?, Double?, Picture?) {
        let a = AVURLAsset(url: u)
        guard let t = try? await a.loadTracks(withMediaType: .video).first, let (raw, turn) = try? await t.load(.naturalSize, .preferredTransform) else { return (nil, nil, nil, nil) }
        let seconds = (try? await a.load(.duration)).map(\.seconds).flatMap { $0.isFinite ? $0 : nil }
        let box = CGRect(origin: .zero, size: raw).applying(turn)
        let g = AVAssetImageGenerator(asset: a)
        g.appliesPreferredTrackTransform = true; g.maximumSize = CGSize(width: 320, height: 320)
        let frame = try? await g.image(at: CMTime(seconds: min(1, (seconds ?? 0) / 4), preferredTimescale: 600)).image
        return (Int(box.width.rounded()), Int(box.height.rounded()), seconds, frame.map(Picture.init))
    }
}
