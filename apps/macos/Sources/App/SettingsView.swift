import Core
import SwiftUI

/// One part of the settings or accounts page.
struct Article<Content: View>: View {
    let title: String
    var platforms: [Platform] = []
    var first = false
    @ViewBuilder let content: Content
    @Environment(\.theme) private var theme
    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack(spacing: 8) { ForEach(platforms) { Code(platform: $0) }; Text(title).font(.app(20, .bold)).accessibilityAddTraits(.isHeader) }
            content
        }.padding(.top, first ? 0 : 22).padding(.bottom, 26).frame(maxWidth: .infinity, alignment: .leading).overlay(alignment: .top) { if !first { theme.line.frame(height: 1) } }
    }
}

/// A big choice with an explanation.
private struct Option<Content: View>: View {
    let title: String, on: Bool, pick: () -> Void
    @ViewBuilder let content: Content
    @Environment(\.theme) private var theme
    var body: some View {
        Card(color: on ? theme.soft : theme.paper, edge: on ? theme.go : theme.line, radius: 14) {
            HStack(alignment: .firstTextBaseline, spacing: 10) {
                Image(systemName: on ? "largecircle.fill.circle" : "circle").foregroundStyle(on ? theme.go : theme.edge)
                VStack(alignment: .leading, spacing: 6) { Text(title).font(.app(15, .semi)); content }
            }
        }.contentShape(Rectangle()).onTapGesture(perform: pick).accessibilityElement(children: .contain).accessibilityLabel(title).accessibilityAddTraits(on ? [.isButton, .isSelected] : .isButton).accessibilityAction(.default, pick)
            .focusable(interactions: .activate).onKeyPress(keys: [.return, .space]) { _ in pick(); return .handled }
    }
}

struct SettingsView: View {
    let model: Model
    @State private var custom = false
    @State private var amount = 2
    @State private var unit = 1.0
    @State private var starts = Startup.on
    @Environment(\.theme) private var theme
    private var settings: Settings { model.db.settings }

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            Head(title: "Settings") { EmptyView() }
            ScrollView {
                VStack(alignment: .leading, spacing: 0) { colors; publishers; offline; starting; keeping; deleting; alerts }.frame(maxWidth: 720, alignment: .leading).padding(.horizontal, 20).padding(.bottom, 20).frame(maxWidth: .infinity, alignment: .leading)
            }
        }
        .onReceive(NotificationCenter.default.publisher(for: NSApplication.didBecomeActiveNotification)) { _ in starts = Startup.on }
    }
    private func say(_ s: String) -> some View { Text(s).fixedSize(horizontal: false, vertical: true) }

    private var colors: some View {
        Article(title: "Colors", first: true) {
            HStack(spacing: 10) {
                ForEach(Theme.all) { t in
                    let on = settings.theme == t.id, shape = RoundedRectangle(cornerRadius: 14)
                    Button { model.engine.changeSettings { $0.theme = t.id } } label: {
                        VStack(alignment: .leading, spacing: 0) {
                            HStack(spacing: 6) { block(t.rail, 40); block(t.paper, 60); block(t.new, 20) }.padding(10).frame(width: 168, height: 70).background(t.ground)
                            Text(t.name).font(.app(15, .semi)).foregroundStyle(t.ink).padding(.horizontal, 12).padding(.vertical, 9)
                        }.frame(width: 168, alignment: .leading).background(t.paper).clipShape(shape).overlay(shape.strokeBorder(on ? theme.go : theme.edge, lineWidth: on ? 3 : 1.5)).contentShape(shape)
                    }.buttonStyle(.plain).accessibilityLabel(t.name).accessibilityAddTraits(on ? .isSelected : [])
                }
            }
        }
    }
    private func block(_ c: Color, _ w: CGFloat) -> some View { RoundedRectangle(cornerRadius: 7).fill(c).frame(maxWidth: w * 1.3) }

    private var publishers: some View {
        Article(title: "Who publishes your posts") {
            say("The app can post at the set time, or use the platform's own scheduler. With the platform's scheduler, posts go out even when this Mac is off. You can choose differently for a single post.")
            ForEach(Platform.allCases) { PublisherRow(model: model, platform: $0) }
            rich("*If a post is further ahead than the platform allows*, the app keeps it until it's close enough. Then:").fixedSize(horizontal: false, vertical: true).padding(.top, 6)
            Picker("Then", selection: Binding(get: { settings.beyond == "app" ? "app" : "platform" }, set: { v in model.set { $0.beyond = v } })) {
                Text("Use the platform's scheduler as soon as it accepts the date").tag("platform")
                Text("Leave it with Post Timetable until the set time").tag("app")
            }.pickerStyle(.radioGroup).labelsHidden()
        }
    }

    private var offline: some View {
        Article(title: "If this Mac is off, asleep or offline when a post is due") {
            Option(title: "Post it as soon as I'm back online", on: settings.whenOffline != "ask", pick: { model.set { $0.whenOffline = "send" } }) {
                HStack(spacing: 8) {
                    Text("If it's later than this, ask me instead:")
                    Picker("How late a post may be", selection: Binding(get: { settings.graceMinutes }, set: { v in model.set { $0.graceMinutes = v; $0.whenOffline = "send" } })) {
                        ForEach([(15, "15 minutes"), (60, "1 hour"), (120, "2 hours"), (360, "6 hours"), (1440, "1 day"), (0, "never ask, always post")], id: \.0) { Text($0.1).tag($0.0) }
                    }.labelsHidden().fixedSize()
                }
            }
            Option(title: "Ask me first", on: settings.whenOffline == "ask", pick: { model.set { $0.whenOffline = "ask" } }) { say("You get an alert when you sign in, wake the Mac or reconnect. Post it now, or pick a new time.") }
            say("This is for automatic posts. Reminders always show up as soon as the app is running. Posts that a platform's own scheduler already has go out on time, even when this Mac is off.")
        }
    }

    private var starting: some View {
        Article(title: "Running in the background") {
            if !starts { Card(color: theme.mark2) { say("The app doesn't start with your Mac yet, so after a restart your posts wait until you open it.") } }
            Toggle("Start Post Timetable when I sign in to this Mac", isOn: Binding(get: { starts }, set: { on in
                model.attempt { defer { starts = Startup.on }; try Startup.set(on); model.say(on ? "Saved. It starts in the background, in the menu bar." : "Saved. It only runs when you open it.") }
            })).toggleStyle(.checkbox)
            say("Closing the window doesn't stop the app. It stays in the menu bar so your posts go out. To stop it, choose Quit there.")
            say("A sleeping Mac can't post. If posts should go out while you're away, keep it plugged in and turn off automatic sleep in System Settings, or let the platforms' own schedulers publish them.")
        }
    }

    private var keeping: some View {
        Article(title: "Where your photos and videos are kept") {
            Option(title: "Use my original files", on: !settings.keepCopies, pick: { model.set("Saved. New files are used where they are.") { $0.keepCopies = false } }) { say("Saves space. The app posts each file from where it already is, so keep it until the post has gone out. You can rename it or move it on the same disk. The app tells you if it can't find it.") }
            Option(title: "Make a copy in the app", on: settings.keepCopies, pick: { model.set("Saved. New files are copied into the app.") { $0.keepCopies = true } }) { say("Safer, but may take up space twice. You can move or delete the original as soon as you've added it.") }
            say("This applies to files you add from now on. PNG and HEIC photos, and photos over 4.8 MB, always get a small JPG version, because Instagram and X need one.")
        }
    }

    // MARK: Deleting copies

    private static let presets: [(hours: Double?, label: String)] = [(nil, "Never, keep them"), (0, "Right after posting"), (1, "1 hour after posting"), (6, "6 hours after posting"), (24, "1 day after posting"), (72, "3 days after posting"), (168, "1 week after posting"), (720, "30 days after posting")]
    private func after(_ h: Double) -> String {
        if h == 0 { return "right after posting" }
        let days = h.truncatingRemainder(dividingBy: 24) == 0, n = Int(days ? h / 24 : h), unit = days ? "day" : "hour"
        return "\(n) \(unit)\(n == 1 ? "" : "s") after posting"
    }
    /// Copies that would be deleted now with this setting.
    private func spent(_ hours: Double) -> [MediaItem] { Rules.mediaDoneAt(model.db).filter { Double($0.value) + hours * Double(Clock.hour) <= Double(Clock.now()) }.compactMap { model.db.media[$0.key] } }
    private func weigh(_ m: [MediaItem]) -> String { Words.size(m.reduce(0) { $0 + $1.size }) }

    private func save(_ hours: Double?) {
        custom = false
        let gone = hours.map(spent) ?? []
        // A short time can apply to posts that went out long ago, so say so before anything is deleted.
        if !gone.isEmpty && !model.sure("Also delete \(Words.files(gone.count)) right now?", "\(weigh(gone)) belongs to posts that already went out. Your original files stay.", yes: "Delete and save", bad: true) { return }
        model.set(hours.map { "Saved. Copies are deleted \(after($0))." } ?? "Saved. Files are kept.") { $0.deleteAfterHours = hours }
    }

    private var isPreset: Bool { Self.presets.contains { $0.hours == settings.deleteAfterHours } }
    /// -1 stands for an own time and -2 for never.
    private func choose(_ v: Double) {
        if v >= 0 { return save(v) }
        if v == -2 { return save(nil) }
        custom = true
        if let now = settings.deleteAfterHours, !isPreset { unit = now.truncatingRemainder(dividingBy: 24) == 0 ? 24 : 1; amount = Int(now / unit) }
    }

    private var deleting: some View {
        let now = settings.deleteAfterHours, own = custom || !isPreset
        let kept = model.db.media.values.filter { $0.gone == 0 && $0.path == nil }, spent = spent(0)
        let used: String = "*\(weigh(Array(kept)))* used by " + (kept.count == 1 ? "1 copy" : "\(kept.count) copies")
        let finished: String = spent.isEmpty ? "." : ", of which *\(weigh(spent))* belongs to posts that are finished."
        return Article(title: "Delete copies after posting") {
            say("This is only for copies that the app made. It never deletes your original files.")
            Picker("When to delete copies", selection: Binding(get: { own ? -1 : now ?? -2 }, set: { choose($0) })) {
                ForEach(Self.presets, id: \.label) { Text($0.label).tag($0.hours ?? -2) }
                Text(isPreset ? "Choose my own time" : "My own time: \(after(now ?? 0))").tag(-1.0)
            }.labelsHidden().fixedSize()
            if own {
                HStack(spacing: 8) {
                    TextField("Amount", value: $amount, format: .number).textFieldStyle(.roundedBorder).frame(width: 64)
                    Picker("Unit", selection: $unit) { Text("hours").tag(1.0); Text("days").tag(24.0) }.labelsHidden().fixedSize()
                    Text("after posting")
                    Button("Save") { if (1...365).contains(amount) { save(Double(amount) * unit) } else { model.say("Enter a number from 1 to 365.", bad: true) } }.buttonStyle(.app(.go))
                }
            }
            say("A copy is deleted only after its post has gone out everywhere you picked. Files in drafts and in waiting, late or failed posts are kept. The post itself stays in your history with a small preview.")
            rich(used + finished)
            if !spent.isEmpty {
                Button("Delete finished posts' files now") {
                    if model.sure("Delete \(Words.files(spent.count)) from posts that already went out?", "This frees \(weigh(spent)). Your original files stay.", yes: "Delete", bad: true) { model.say("Deleted \(Words.files(model.engine.store.deleteSpent(0))).") }
                }.buttonStyle(.app(.warn))
            }
        }
    }

    private var alerts: some View {
        Article(title: "Alerts") {
            say("Late posts and reminders show as notifications, even when this window is closed. They also stay under Needs you until you answer them. To keep them on screen, choose the Persistent or Alerts style for Post Timetable in System Settings.")
            HStack { Button("Show a test alert") { model.testAlert() }; Button("Open notification settings") { model.web("x-apple.systempreferences:com.apple.Notifications-Settings.extension") } }.buttonStyle(.app())
        }
    }
}

private struct PublisherRow: View {
    let model: Model, platform: Platform
    @State private var days = 0
    @FocusState private var typing: Bool
    @Environment(\.theme) private var theme
    var body: some View {
        let p = platform, s = model.db.settings, on = model.engine.connected(p), pick = Rules.pick(p, Target(), s, on), now = Rules.days(p, s, on)
        Card(color: theme.soft) {
            VStack(alignment: .leading, spacing: 7) {
                HStack(spacing: 7) {
                    HStack(spacing: 7) { Code(platform: p); Text(p.title).font(.app(15, .semi)) }.frame(width: 124, alignment: .leading)
                    Picker("Who publishes on \(p.title)", selection: Binding(get: { pick }, set: { set($0) })) { Text(on ? "Post Timetable" : "Me, with a reminder").tag("app"); Text(p.scheduler).tag("platform") }.labelsHidden().frame(width: 210)
                    Text("Takes posts").padding(.leading, 8)
                    TextField("Days ahead for \(p.title)", value: $days, format: .number).textFieldStyle(.roundedBorder).frame(width: 52).focused($typing).onSubmit(save)
                    Text("days ahead")
                }
                if pick == "platform" {
                    Text(on && p.api ? "The app fills in the scheduler for you." : p.api ? "You fill in the scheduler, and the app gives you the text, file and time. Connect \(p.title) and the app does it for you." : "\(p.title) doesn't let apps fill in its scheduler. The app gives you the text, file and time, and you set it there.")
                        .font(.app(14)).foregroundStyle(theme.ink2).fixedSize(horizontal: false, vertical: true)
                }
            }
        }
        .onAppear { days = now }.onChange(of: now) { days = now }.onChange(of: typing) { if !typing { save() } }
    }
    private func save() {
        let now = Rules.days(platform, model.db.settings, model.engine.connected(platform))
        if days == now { return }
        if (1...730).contains(days) { let d = days; model.set { $0.days[platform.id] = d }; days = Rules.days(platform, model.engine.db.settings, model.engine.connected(platform)) } else { days = now; model.say("Enter a number of days from 1 to 730.", bad: true) }
    }
    private func set(_ v: String) {
        // This also changes posts that are waiting, unless they have their own choice.
        let n = model.engine.db.posts.filter { !$0.draft && $0[platform].map { $0.status == .waiting && !$0.byHand && $0.via == nil } ?? false }.count
        if n > 0 && !model.sure("This also applies to \(Words.posts(n)) waiting for \(platform.title). Continue?", v == "platform" ? "Those close enough go to \(platform.scheduler) now." : "", yes: "Continue") { return }
        model.set { $0.via[platform.id] = v }
    }
}
