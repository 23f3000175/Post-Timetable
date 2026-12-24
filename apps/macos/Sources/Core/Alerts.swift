import Foundation

public enum AlertKind: String, CaseIterable, Sendable { case missed, toset, lost, remind, failed }
public struct Alert: Sendable { public let kind: AlertKind; public let title, body: String; public let action: String?; public let postIds: [String] }

@MainActor public protocol AlertView: AnyObject {
    func show(_ alert: Alert)
    func close(_ kind: AlertKind)
}

/// Decides when to alert. Each kind alerts once for every new set of posts, and closes when nothing is left.
@MainActor public final class Alerts {
    private let engine: Engine, view: AlertView
    private var known: [AlertKind: [String]] = [:]
    public init(_ engine: Engine, _ view: AlertView) { self.engine = engine; self.view = view }

    private func counts(_ p: Post, _ kind: AlertKind) -> Bool {
        switch kind {
        case .lost: Self.isLost(p, engine.db)
        case .missed: p.targets.values.contains { $0.status == .missed }
        case .toset: p.targets.values.contains { $0.status == .toset && !$0.quiet }
        case .remind: p.targets.values.contains { $0.status == .remind }
        case .failed: p.targets.values.contains { $0.status == .failed }
        }
    }

    public func update() {
        for kind in AlertKind.allCases {
            let posts = engine.db.posts.filter { !$0.draft && counts($0, kind) }
            let old = known[kind] ?? []
            known[kind] = posts.map(\.id)
            if !old.isEmpty && posts.isEmpty { view.close(kind) }
            if posts.contains(where: { !old.contains($0.id) }) { view.show(make(kind, posts)) }
        }
    }

    private func make(_ kind: AlertKind, _ posts: [Post]) -> Alert {
        let n = posts.count
        let body = posts.prefix(4).map(Self.title).joined(separator: "\n") + (n > 4 ? "\nand \(n - 4) more" : "")
        func on(_ s: Status) -> String { posts[0].ordered.filter { $0.target.status == s }.map(\.platform.title).joined(separator: ", ") }
        let title = switch kind {
        case .missed: n == 1 ? "A post is late. Post it now?" : "\(n) posts are late. Post them now?"
        case .lost: n == 1 ? "A scheduled post's file is missing" : "\(n) scheduled posts have missing files"
        case .toset: n == 1 ? "Schedule a post on \(on(.toset))" : "\(n) posts are ready to schedule"
        case .remind: n == 1 ? "Time to post on \(on(.remind))" : "\(n) posts are ready for you to post"
        case .failed: n == 1 ? "A post didn't go out on \(on(.failed))" : "\(n) posts didn't go out"
        }
        return Alert(kind: kind, title: title, body: body, action: kind == .missed ? (n == 1 ? "Post now" : "Post all now") : nil, postIds: posts.map(\.id))
    }

    nonisolated public static func title(_ p: Post) -> String {
        let named = p.targets["youtube"]?.title.flatMap { $0.isEmpty ? nil : $0 }
        let own = p.ordered.compactMap(\.target.text).first { !$0.isEmpty } ?? ""
        let text = (named ?? (p.caption.isEmpty ? own : p.caption)).trimmingCharacters(in: .whitespacesAndNewlines)
        let line = text.split(separator: "\n").first.map { $0.trimmingCharacters(in: .whitespaces) } ?? ""
        return line.isEmpty ? "Untitled post" : line
    }
    nonisolated public static func isLost(_ p: Post, _ db: Database) -> Bool {
        p.media.contains { db.media[$0]?.missing == true } && p.targets.values.contains { ![.posted, .failed, .handed].contains($0.status) }
    }
}
