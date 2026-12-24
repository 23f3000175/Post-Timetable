#if TESTING
import AppKit
import Core
import SwiftUI

/// For tests only: takes commands from a file, so a script can walk through the app. Not part of the released app.
@MainActor enum Tour {
    private static func env(_ k: String) -> String? { ProcessInfo.processInfo.environment[k] }

    static func useStandIns() {
        guard let base = env("STAND_INS") else { return }
        Endpoints.google = base; Endpoints.googleToken = base + "/gtoken"; Endpoints.x = base; Endpoints.probe = base + "/net"
        Endpoints.graph = base + "/v25.0"; Endpoints.graphVideo = Endpoints.graph; Endpoints.rupload = base
    }

    static func start(_ model: Model, _ app: Delegate) {
        guard let dir = env("TOUR") else { return }
        if let f = env("ACCOUNTS"), let d = FileManager.default.contents(atPath: f), let a = try? JSONDecoder().decode([String: Account].self, from: d) { for (k, v) in a { if let p = Platform(rawValue: k) { model.engine.connect(p, v) } } }
        let file = URL(filePath: dir).appending(path: "do")
        Task {
            while true {
                try? await Task.sleep(for: .milliseconds(50))
                guard let s = try? String(contentsOf: file, encoding: .utf8), !s.isEmpty else { continue }
                for line in s.split(separator: "\n") { await run(line.split(separator: " ", maxSplits: 2).map(String.init), model, app, dir) }
                try? await Task.sleep(for: .milliseconds(700))
                try? FileManager.default.removeItem(at: file)
            }
        }
    }

    private static func run(_ c: [String], _ model: Model, _ app: Delegate, _ dir: String) async {
        let a = c.count > 1 ? c[1] : "", b = c.count > 2 ? c[2] : ""
        var draft: Draft? { if case .editor(let d) = model.sheet { d } else { nil } }
        func post(_ n: String) -> Post? { model.engine.db.posts.first { $0.caption.hasPrefix(n) || $0.id == n } }
        switch c[0] {
        case "page": model.page = Page(rawValue: a)!
        case "step": model.step(Int(a)!)
        case "today": model.cursor = Date()
        case "theme": model.engine.changeSettings { $0.theme = a }
        case "filter": model.filter = .init(rawValue: a + (b.isEmpty ? "" : " " + b))!
        case "pick": model.picked = Set(model.engine.db.posts.filter(Words.movable).prefix(Int(a)!).map(\.id))
        case "new": model.newPost()
        case "open": if let p = post(b.isEmpty ? a : a + " " + b) { model.open(p.id) }
        case "close": model.sheet = nil
        case "text": draft?.text = a + " " + b
        case "file": draft?.add([URL(filePath: a)])
        case "on": draft?.toggle(Platform(rawValue: a)!)
        case "in": draft?.date = Date().addingTimeInterval(Double(a)!)
        case "title": draft?.targets[.youtube]?.title = a
        case "save": await draft?.save(asDraft: false)
        case "delete": await draft?.delete(); await draft?.delete()
        case "later": model.putOffLate()
        case "move": if let p = post(b) { model.move([.init(id: p.id, time: p.at + Int64(a)! * Clock.minute)], "Moved to \(Words.stamp(p.at + Int64(a)! * Clock.minute)).") }
        case "size": NSApp.windows.first { $0.delegate === app }?.setFrame(NSRect(x: 10, y: (NSScreen.main?.visibleFrame.maxY ?? 800) - Double(b)!, width: Double(a)!, height: Double(b)!), display: true)
        case "hide": NSApp.windows.first { $0.delegate === app }?.performClose(nil)
        case "bring": app.bring()
        case "alert": model.testAlert()
        case "set": model.engine.changeSettings { s in if a == "copies" { s.keepCopies = b == "on" } else { s.whenOffline = b } }
        case "login": do { try Startup.set(a == "on"); print("login item \(Startup.on)") } catch { print("login item: \(error.localizedDescription)") }
        case "beyond": if let p = Platform(rawValue: a) { draft?.pick(p, "platform") }
        case "wait": try? await Task.sleep(for: .seconds(Double(a)!))
        case "quit": NSApp.terminate(nil)
        case "say": print(windows(app)); print("sheet \(model.sheet?.id ?? "none"), toast \(model.toast?.text ?? "none"), error \(draft?.error ?? "none"), problems \(draft?.problems.map(\.text) ?? [])")
        case "picture": picture(app, URL(filePath: dir).appending(path: a + ".png"))
        default: print("Unknown: \(c)")
        }
        fflush(stdout)
    }
    private static func windows(_ app: Delegate) -> String { NSApp.windows.filter(\.isVisible).map { "\($0.windowNumber) \"\($0.title)\" \($0.frame)" }.joined(separator: "; ") }

    /// Draws the window without needing permission to record the screen.
    private static func picture(_ app: Delegate, _ to: URL) {
        guard let w = NSApp.windows.first(where: { $0.delegate === app }), let v = (w.attachedSheet ?? w).contentView?.superview, let r = v.bitmapImageRepForCachingDisplay(in: v.bounds) else { return print("No window") }
        v.cacheDisplay(in: v.bounds, to: r)
        try? r.representation(using: .png, properties: [:])?.write(to: to)
    }
}
#endif
