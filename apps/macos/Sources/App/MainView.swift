import Core
import SwiftUI

/// The frame: side panel, page, and the layers on top (editor, late posts, messages).
struct MainView: View {
    @Bindable var model: Model
    @State private var columns = NavigationSplitViewVisibility.all

    var body: some View {
        let theme = model.theme
        NavigationSplitView(columnVisibility: $columns) {
            RailView(model: model).navigationSplitViewColumnWidth(min: 250, ideal: 290, max: 360)
        } detail: {
            PageView(model: model).toolbar { bar }.withoutToolbarTitle()
                .toolbarBackground(theme.ground, for: .windowToolbar).toolbarBackground(.visible, for: .windowToolbar)
        }
        .frame(minWidth: 940, minHeight: 560)
        .overlay(alignment: .bottom) { if model.sheet == nil { ToastView(model: model).padding(.bottom, model.page == .list && !model.picked.isEmpty ? 90 : 26) } }
        .sheet(item: $model.sheet) { s in
            Group { switch s { case .editor(let d): EditorView(model: model, draft: d); case .late: LateView(model: model) } }.dressed(theme)
        }
        .dressed(theme)
    }

    @ToolbarContentBuilder private var bar: some ToolbarContent {
        ToolbarItem(placement: .principal) {
            Picker("View", selection: Binding(get: { [.month, .week, .day].contains(model.page) ? model.page : nil }, set: { if let p = $0 { model.page = p } })) {
                Text("Month").tag(Page?.some(.month)); Text("Week").tag(Page?.some(.week)); Text("Day").tag(Page?.some(.day))
            }.pickerStyle(.segmented).labelsHidden()
        }
        ToolbarItemGroup(placement: .primaryAction) {
            tool(.list, "List", "list.bullet"); tool(.accounts, "Accounts", "person.crop.circle"); tool(.settings, "Settings", "slider.horizontal.3")
            Button { model.newPost() } label: { Label("New post", systemImage: "plus").labelStyle(.titleAndIcon) }.buttonStyle(.borderedProminent).help("Write a new post")
        }
    }
    private func tool(_ p: Page, _ name: String, _ icon: String) -> some View {
        Toggle(isOn: Binding(get: { model.page == p }, set: { _ in model.page = p })) { Label(name, systemImage: icon).labelStyle(.titleAndIcon) }.toggleStyle(.button)
    }
}

extension View {
    /// The window's name is only needed in the Window menu.
    @ViewBuilder func withoutToolbarTitle() -> some View { if #available(macOS 15, *) { toolbar(removing: .title) } else { self } }
    func dressed(_ t: Theme) -> some View { environment(\.theme, t).font(.app()).foregroundStyle(t.ink).tint(t.go).preferredColorScheme(t.dark ? .dark : .light) }
}

struct PageView: View {
    let model: Model
    @Environment(\.theme) private var theme
    var body: some View {
        Group {
            switch model.page {
            case .month: MonthView(model: model)
            case .week: WeekView(model: model)
            case .day: DayView(model: model)
            case .list: ListView(model: model)
            case .accounts: AccountsView(model: model)
            case .settings: SettingsView(model: model)
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading).background(theme.paper)
    }
}

struct Head<Extra: View>: View {
    let title: String
    @ViewBuilder let extra: Extra
    var body: some View {
        HStack(spacing: 8) { Text(title).font(.app(26, .bold)).lineLimit(1); Spacer(); extra }.padding(.horizontal, 20).padding(.top, 16).padding(.bottom, 14)
    }
}
struct Steps: View {
    let model: Model
    var body: some View {
        Button { model.step(-1) } label: { Image(systemName: "chevron.left") }.accessibilityLabel("Earlier")
        Button("Today") { model.cursor = Date() }
        Button { model.step(1) } label: { Image(systemName: "chevron.right") }.accessibilityLabel("Later")
    }
}

struct ToastView: View {
    let model: Model
    @Environment(\.theme) private var theme
    var body: some View {
        if let t = model.toast {
            HStack(spacing: 16) {
                Text(t.text).font(.app()).fixedSize(horizontal: false, vertical: true)
                if let u = t.undo { Button("Undo") { model.toast = nil; model.undo(u) }.buttonStyle(.plain).underline().font(.app(15, .semi)) }
            }
            .foregroundStyle(theme.paper).padding(.horizontal, 17).padding(.vertical, 11).background(t.bad ? theme.bad : theme.ink, in: RoundedRectangle(cornerRadius: 12))
            .frame(maxWidth: 520).shadow(color: .black.opacity(0.15), radius: 8, y: 3).transition(.opacity)
        }
    }
}

// MARK: - Side panel

struct RailView: View {
    let model: Model
    @Environment(\.theme) private var theme

    var body: some View {
        let db = model.db, posts = db.posts.filter { !$0.draft }
        let held = posts.filter { $0.targets.values.contains { $0.status == .waiting && $0.held } }
        let lost = db.posts.filter { p in p.media.contains { db.media[$0]?.missing == true } && (p.draft || Alerts.isLost(p, db)) }
        let todo = model.todo, drafts = db.posts.filter(\.draft)
        ScrollView {
            VStack(alignment: .leading, spacing: 26) {
                section("Next out") {
                    if let p = model.next {
                        Countdown(to: p.at)
                        OpenPost(model: model, post: p) {
                            Card { VStack(alignment: .leading, spacing: 5) { Wrap { Text(Words.stamp(p.at)).font(.app(15, .semi)); Codes(post: p) }; Text(model.words.title(p)).lineLimit(3) } }
                        }
                    } else { Text("Nothing is scheduled.") }
                }
                if !held.isEmpty { section("Waiting for the internet") { ForEach(held, content: entry) } }
                if !lost.isEmpty {
                    section("File not found") {
                        ForEach(lost) { p in
                            let m = p.media.compactMap { db.media[$0] }.first { $0.missing }
                            Card(edge: theme.bad) {
                                VStack(alignment: .leading, spacing: 6) {
                                    Text(model.words.title(p)).font(.app(15, .semi)).lineLimit(2)
                                    Text("\"\(m?.name ?? "")\" isn't at \(m?.path ?? "") any more. Put it back, or open the post and add it again.").textSelection(.enabled)
                                    Button("Open post") { model.open(p.id) }.buttonStyle(.app(.go))
                                }
                            }
                        }
                    }
                }
                if !todo.isEmpty { section("Needs you") { ForEach(todo) { NeedsCard(model: model, item: $0) } } }
                if !drafts.isEmpty { section("Drafts") { ForEach(drafts, content: entry) } }
            }
            .padding(.horizontal, 18).padding(.vertical, 14).frame(maxWidth: .infinity, alignment: .leading)
        }
        .scrollContentBackground(.hidden).background { theme.rail.ignoresSafeArea() }
    }
    private func section(_ title: String, @ViewBuilder _ content: () -> some View) -> some View {
        VStack(alignment: .leading, spacing: 8) { Text(title).font(.app(15, .semi)).accessibilityAddTraits(.isHeader); content() }
    }
    private func entry(_ p: Post) -> some View {
        OpenPost(model: model, post: p) { Text(model.words.title(p)).lineLimit(1).padding(.vertical, 6).frame(maxWidth: .infinity, alignment: .leading).overlay(alignment: .bottom) { theme.railLine.frame(height: 1) } }
    }
}

private struct Countdown: View {
    let to: Int64
    var body: some View {
        TimelineView(.periodic(from: .now, by: 1)) { c in
            let left = max(0, (to - c.date.ms) / 1000), days = left / 86400, hours = left / 3600 % 24
            Text(days > 0 ? "\(days) \(days == 1 ? "day" : "days") \(hours) h" : String(format: "%02d:%02d:%02d", hours, left / 60 % 60, left % 60))
                .font(.app(days > 0 ? 36 : 50, .bold)).monospacedDigit().lineLimit(1).minimumScaleFactor(0.6)
        }
    }
}

private struct NeedsCard: View {
    let model: Model, item: Model.Todo
    @Environment(\.theme) private var theme
    var body: some View {
        let (p, k, t) = (item.post, item.platform, item.target)
        Card(edge: t.status == .failed || t.status == .missed ? theme.bad : nil) {
            VStack(alignment: .leading, spacing: 5) {
                HStack(spacing: 6) { Code(platform: k); Text(title(p, k, t)).font(.app(15, .semi)) }
                Text(model.words.title(p)).foregroundStyle(theme.ink2).lineLimit(2)
                if let n = note(p, k, t) { n.fixedSize(horizontal: false, vertical: true) }
                Wrap { Actions(model: model, post: p, platform: k, target: t); Button("Reschedule") { model.open(p.id) }.buttonStyle(.app()) }.padding(.top, 5)
            }
        }
    }
    private func title(_ p: Post, _ k: Platform, _ t: Target) -> String {
        switch t.status {
        case .toset: t.moved ? "Change it on \(k.title)" : "Schedule it on \(k.title)"
        case .remind: "Post this now"
        case .missed: "Late. Post it now?"
        default: p.at > Clock.now() ? "Not with \(k.scheduler) yet" : "Didn't go out"
        }
    }
    private func note(_ p: Post, _ k: Platform, _ t: Target) -> Text? {
        switch t.status {
        case .toset where t.moved && model.engine.reach(k, p.at) == .beyond: rich("You already scheduled this there. Delete it there: the new time, *\(Words.stamp(p.at))*, is too far ahead for \(k.title). The app keeps it for now.")
        case .toset where t.moved: rich("You already scheduled this there. The new time is *\(Words.stamp(p.at))*.")
        case .toset: rich("Pick *\(Words.stamp(p.at))* in \(k.title)'s own scheduler.")
        case .remind: t.moved ? Text("Check \(k.title) first. You had scheduled an earlier version there.") : nil
        case .missed: Text("It was due \(Words.stamp(p.at)), when this Mac was off, asleep or offline.")
        default: Text(t.error ?? "")
        }
    }
}

/// What the user can do about one platform of a post.
struct Actions: View {
    let model: Model, post: Post, platform: Platform, target: Target
    static func exist(_ t: Target) -> Bool { switch t.status { case .toset, .remind, .failed, .missed: true; case .handed: t.manual; case .posted: t.url != nil; default: false } }

    var body: some View {
        let (p, k, t, engine) = (post, platform, target, model.engine)
        switch t.status {
        case .toset:
            let gone = t.moved && engine.reach(k, p.at) == .beyond
            if !gone { copy; if !t.moved { files } }
            Button("Open \(k.site)") { model.web(k != .x ? k.url : t.moved ? "https://x.com/compose/post/unsent/scheduled" : compose) }.buttonStyle(.app())
            Button(gone ? "I've deleted it" : t.moved ? "I've changed it" : "I've scheduled it") { model.attempt { try engine.markPlaced(p.id, k); model.say("Noted.") } }.buttonStyle(.app(.go))
        case .handed where t.manual:
            Button("I haven't scheduled it") { model.attempt { try engine.markNotPlaced(p.id, k) } }.buttonStyle(.app())
        case .remind:
            copy; files
            Button("Open \(k.title)") { model.web(k == .x ? compose : k == .youtube ? "https://studio.youtube.com/" : k == .instagram ? "https://www.instagram.com/" : "https://www.facebook.com/") }.buttonStyle(.app())
            Button("I've posted it") { model.attempt { try engine.markPosted(p.id, k) } }.buttonStyle(.app(.go))
        case .failed, .missed:
            let way = engine.way(k, t)
            Button(t.isHeld ? "Check again" : way != .app && way != .handOver ? "Post by hand" : t.status == .missed ? "Post now" : "Try again") { model.attempt { try engine.tryAgain(p.id, k) } }.buttonStyle(.app(.go))
            Button("Mark as posted") { model.attempt { try engine.markPosted(p.id, k) } }.buttonStyle(.app())
        case .posted: if let u = t.url { Button("View") { model.web(u) }.buttonStyle(.app()) }
        default: EmptyView()
        }
    }
    private var compose: String {
        var c = URLComponents(string: "https://x.com/intent/post")!
        c.percentEncodedQuery = "text=" + (post.text(for: platform).addingPercentEncoding(withAllowedCharacters: .alphanumerics) ?? "")
        return c.string ?? "https://x.com/compose/post"
    }
    private var copy: some View { Button("Copy text") { model.copy(platform == .youtube ? "\(target.title ?? "")\n\n\(post.text(for: platform))" : post.text(for: platform)) }.buttonStyle(.app()) }
    private var files: some View {
        let items = post.media.compactMap { model.db.media[$0] }.filter { $0.gone == 0 }
        return ForEach(Array(items.enumerated()), id: \.element.id) { n, m in
            Button(items.count > 1 ? "Show file \(n + 1)" : "Show file") {
                let u = model.engine.store.source(of: m)
                if FileManager.default.fileExists(atPath: u.path) { NSWorkspace.shared.activateFileViewerSelecting([u]) } else { model.say("\"\(m.name)\" isn't there any more.", bad: true) }
            }.buttonStyle(.app())
        }
    }
}

/// Anything that stands for a post: click to open it, drag to move it.
struct OpenPost<Content: View>: View {
    let model: Model, post: Post
    var drag = false
    @ViewBuilder let content: Content
    var body: some View {
        let title = model.words.title(post)
        let base = content.contentShape(Rectangle()).onTapGesture { model.open(post.id) }
            .focusable(interactions: .activate).onKeyPress(keys: [.return, .space]) { _ in model.open(post.id); return .handled }
            .contextMenu { Button("Open") { model.open(post.id) }; Button("Duplicate") { model.open(post.id, copy: true) }; Button("Copy Text") { model.copy(post.caption) } }
            .accessibilityElement(children: .ignore).accessibilityAddTraits(.isButton).accessibilityAction { model.open(post.id) }
            .accessibilityLabel(post.draft ? "Draft, \(title)" : "\(Words.stamp(post.at)), \(title), \(model.words.summary(post))")
        if drag && Words.movable(post) { base.draggable(Moved(id: post.id)) { Text("\(Words.time(post.at))  \(title)").font(.app(14, .semi)).lineLimit(1).padding(.horizontal, 10).padding(.vertical, 5).background(.background, in: RoundedRectangle(cornerRadius: 8)) } } else { base }
    }
}

// MARK: - The question about late posts

struct LateView: View {
    let model: Model
    @Environment(\.theme) private var theme
    var body: some View {
        let late = model.late, one = late.count == 1
        VStack(alignment: .leading, spacing: 8) {
            Text(one ? "This post is late" : "\(late.count) posts are late").font(.app(24, .bold))
            Text("This Mac was off, asleep or offline when \(one ? "it was" : "they were") due.\(model.engine.net.isOffline ? " You're still offline, so anything you post now goes out once the internet is back." : "")").fixedSize(horizontal: false, vertical: true)
            ScrollView {
                VStack(spacing: 8) {
                    ForEach(late) { p in
                        Card(color: theme.soft) {
                            VStack(alignment: .leading, spacing: 4) {
                                Text(model.words.title(p)).font(.app(15, .semi)).lineLimit(2)
                                HStack(spacing: 8) { Text("Due \(Words.stamp(p.at))").font(.app(14)).foregroundStyle(theme.ink2); ForEach(p.ordered.filter { $0.target.status == .missed }, id: \.platform) { Code(platform: $0.platform) } }
                                HStack { Button("Post now") { model.sendLate([p.id]) }.buttonStyle(.app(one ? .go : .normal)); Button("Reschedule") { model.putOffLate(); Task { try? await Task.sleep(for: .milliseconds(350)); model.open(p.id) } }.buttonStyle(.app()) }.padding(.top, 6)
                            }
                        }
                    }
                }
            }.frame(maxHeight: 380).fixedSize(horizontal: false, vertical: true).padding(.vertical, 8)
            HStack { if !one { Button("Post all now") { model.sendLate(late.map(\.id)) }.buttonStyle(.app(.go)) }; Button("Decide later") { model.putOffLate() }.buttonStyle(.app()).keyboardShortcut(.cancelAction) }
        }
        .padding(24).frame(width: 520).background(theme.paper)
    }
}
