import Core
import SwiftUI
import UniformTypeIdentifiers

/// The sheet for writing and changing one post.
struct EditorView: View {
    let model: Model
    @Bindable var draft: Draft
    @State private var dropping = false
    @FocusState private var typing: Bool
    @Environment(\.theme) private var theme

    var body: some View {
        VStack(spacing: 0) {
            HStack {
                Text(draft.postId == nil ? "New post" : draft.wasDraft ? "Draft" : "Edit post").font(.app(24, .bold))
                Spacer()
                Button { draft.close() } label: { Image(systemName: "xmark").font(.system(size: 14, weight: .semibold)).padding(7).contentShape(Rectangle()) }.buttonStyle(.plain).keyboardShortcut(.cancelAction).accessibilityLabel("Close").help("Close")
            }.padding(.horizontal, 24).padding(.top, 18).padding(.bottom, 12)
            ScrollViewReader { scroll in
                ScrollView {
                    VStack(alignment: .leading, spacing: 20) {
                        track
                        section("Post to") { places }
                        section("Photos and video") { files }
                        section("Text") { text }
                        if draft.open.contains(.youtube) { section("YouTube details") { YouTubePart(draft: draft) } }
                        section("When") { when; ForEach(draft.beyond, content: beyond) }
                        VStack(spacing: 6) { ForEach(Array(draft.problems.enumerated()), id: \.offset) { p in Card(color: p.element.bad ? theme.bad2 : theme.mark2, radius: 10) { Text(p.element.text).fixedSize(horizontal: false, vertical: true) } } }.id("problems")
                    }.padding(.horizontal, 24).padding(.bottom, 24)
                }
                .onChange(of: draft.error) { if draft.error?.hasPrefix("Fix") == true { withAnimation { scroll.scrollTo("problems", anchor: .bottom) } } }
            }
            foot
        }
        .frame(width: 640).frame(minHeight: 520, idealHeight: 780, maxHeight: 860).background(theme.paper).disabled(draft.busy)
        .overlay(alignment: .bottom) { ToastView(model: model).padding(.horizontal, 24).padding(.bottom, 84) }
        .onDrop(of: [.fileURL], isTargeted: $dropping) { items in take(items) }
        .onAppear { if draft.postId == nil { typing = true } }
    }

    private func section(_ title: String, @ViewBuilder _ content: () -> some View) -> some View {
        VStack(alignment: .leading, spacing: 8) { Text(title).font(.app(15, .semi)).accessibilityAddTraits(.isHeader); content() }
    }

    // MARK: How the post is doing

    @ViewBuilder private var track: some View {
        if let p = draft.post, !p.draft, !p.targets.values.allSatisfy({ $0.status == .waiting && $0.error == nil && !$0.held }) {
            VStack(spacing: 6) {
                ForEach(p.ordered, id: \.platform) { k, t in
                    Card(color: theme.soft) {
                        VStack(alignment: .leading, spacing: 8) {
                            HStack(alignment: .top, spacing: 10) { Code(platform: k); Text(Words.cap(model.words.status(p, k, t))).font(.app(14)).foregroundStyle(t.status == .failed || t.status == .missed ? theme.bad : t.isPosted ? theme.good : theme.ink2).fixedSize(horizontal: false, vertical: true) }
                            if Actions.exist(t) { Wrap { Actions(model: model, post: p, platform: k, target: t) } }
                        }
                    }
                }
            }
        }
    }

    // MARK: Where

    private var places: some View {
        LazyVGrid(columns: [GridItem(.flexible(), spacing: 8, alignment: .top), GridItem(.flexible(), alignment: .top)], alignment: .leading, spacing: 8) {
            ForEach(Platform.allCases) { p in
                let on = draft.targets[p] != nil, posted = draft.posted(on: p)
                Card(color: on ? theme.soft : theme.paper, edge: on ? theme.go : theme.line) {
                    VStack(alignment: .leading, spacing: 6) {
                        Toggle(isOn: Binding(get: { on }, set: { _ in draft.toggle(p) })) { HStack(spacing: 7) { Code(platform: p); Text(p.title).font(.app(15, .semi)) }.padding(.leading, 3) }.toggleStyle(.checkbox).disabled(posted)
                        if posted { Text("Already posted").font(.app(14)).foregroundStyle(theme.ink2) }
                        else if on, let live = draft.post, !live.draft, let t = live[p], t.status == .handed { Text(t.manual ? "You scheduled it on \(p.title)" : "\(p.scheduler) has it").font(.app(14)).foregroundStyle(theme.ink2) }
                        else if on { Picker("Who posts it on \(p.title)", selection: Binding(get: { draft.picks(p) }, set: { draft.pick(p, $0) })) { ForEach(draft.choices(p), id: \.id) { Text($0.label).tag($0.id) } }.labelsHidden() }
                    }
                }
            }
        }
    }

    /// The platform's scheduler can't reach that far: say so and let the user decide.
    private func beyond(_ p: Platform) -> some View {
        let engine = model.engine, on = engine.connected(p), from = Words.day(engine.opensAt(p, draft.time)), live = draft.post?[p]
        let back = live?.status != .handed ? "" : live!.manual ? " You'll need to delete the one you scheduled there." : " It is taken back from \(p.title) for now."
        let away = Int((Double(draft.time - Clock.now()) / Double(Clock.day)).rounded())
        return Card(color: theme.mark2) {
            VStack(alignment: .leading, spacing: 8) {
                rich("*\(p.title) takes posts up to \(Rules.days(p, model.db.settings, on)) days ahead.* This one is \(away) days away, so the app keeps it until then.\(back)").fixedSize(horizontal: false, vertical: true)
                Picker("Then", selection: Binding(get: { draft.targets[p]?.beyondPick ?? model.db.settings.beyond }, set: { draft.targets[p]?.beyondPick = $0 })) {
                    Text(on && p.api ? "On \(from), hand it to \(p.scheduler)" : "On \(from), ask me to schedule it on \(p.title)").tag("platform")
                    Text(on ? "Keep it here, and Post Timetable posts it at the set time" : "Keep it here, and remind me at the set time").tag("app")
                }.pickerStyle(.radioGroup).labelsHidden()
            }
        }
    }

    // MARK: Files

    private func take(_ items: [NSItemProvider]) -> Bool {
        let files = items.filter { $0.canLoadObject(ofClass: URL.self) }
        for f in files { _ = f.loadObject(ofClass: URL.self) { @Sendable u, _ in if let u, u.isFileURL { Task { @MainActor in draft.add([u]) } } } }
        return !files.isEmpty
    }
    private func choose() {
        let p = NSOpenPanel()
        p.allowsMultipleSelection = true; p.canChooseDirectories = false; p.allowedContentTypes = Adder.types; p.message = "Add photos or a video"; p.prompt = "Add"
        if p.runModal() == .OK { draft.add(p.urls) }
    }

    @ViewBuilder private var files: some View {
        if !draft.media.isEmpty || !draft.adding.isEmpty {
            Wrap(gap: 10) {
                ForEach(Array(draft.media.enumerated()), id: \.offset) { i, id in if let m = model.db.media[id] { shot(i, m) } }
                ForEach(draft.adding) { a in VStack { ProgressView().controlSize(.small); Text(a.name).font(.app(13)).foregroundStyle(theme.ink2).lineLimit(2) }.padding(6).frame(width: 96, height: 96).background(theme.soft, in: RoundedRectangle(cornerRadius: 12)).accessibilityLabel("Adding \(a.name)") }
            }
        }
        if !draft.isDone {
            Button { choose() } label: {
                Text("Drop files here or choose them").font(.app(15, .semi)).frame(maxWidth: .infinity).padding(.vertical, 16).background(dropping ? theme.mark2 : theme.paper, in: RoundedRectangle(cornerRadius: 12))
                    .overlay(RoundedRectangle(cornerRadius: 12).strokeBorder(theme.edge, style: StrokeStyle(lineWidth: 1.5, dash: [5, 4]))).contentShape(Rectangle())
            }.buttonStyle(.plain)
        }
    }
    private func shot(_ i: Int, _ m: MediaItem) -> some View {
        let state = m.gone > 0 ? "Deleted after posting" : m.missing ? "File not found" : m.path != nil ? "Your original" : ""
        return VStack(alignment: .leading, spacing: 3) {
            Group {
                if m.thumb { Preview(store: model.engine.store, id: m.id, size: 96, radius: 12) }
                else { Text(m.name).font(.app(13)).foregroundStyle(theme.ink2).lineLimit(4).padding(6).frame(width: 96, height: 96).background(theme.soft, in: RoundedRectangle(cornerRadius: 12)) }
            }.help(m.path ?? m.name).accessibilityElement().accessibilityLabel(m.name)
            if !state.isEmpty { Text(state).font(.app(13)).foregroundStyle(m.missing && m.gone == 0 ? theme.bad : theme.ink2).lineLimit(2) }
            if !draft.isDone {
                HStack {
                    Button("Remove") { draft.media.remove(at: i); draft.error = nil }.buttonStyle(.app(.link)).accessibilityLabel("Remove \(m.name)")
                    Spacer()
                    if i > 0 { Button { draft.media.swapAt(i, i - 1) } label: { Image(systemName: "arrow.left") }.buttonStyle(.plain).accessibilityLabel("Move \(m.name) earlier").help("Move earlier") }
                }
            }
        }.frame(width: 96)
    }

    // MARK: Text

    @ViewBuilder private var text: some View {
        HStack(spacing: 4) {
            tab(nil, "Everywhere")
            ForEach(draft.open) { p in tab(p, p.title + (draft.targets[p]?.text != nil ? " *" : "")) }
        }
        TextEditor(text: $draft.text).font(.app()).scrollContentBackground(.hidden).focused($typing).padding(.horizontal, 7).padding(.vertical, 9).frame(minHeight: 130, maxHeight: 300).fixedSize(horizontal: false, vertical: true)
            .background(theme.paper, in: RoundedRectangle(cornerRadius: 10)).overlay(RoundedRectangle(cornerRadius: 10).strokeBorder(typing ? theme.go : theme.edge, lineWidth: 1.5)).accessibilityLabel(draft.tab.map { "Text for \($0.title)" } ?? "Text")
        Wrap(gap: 12) {
            ForEach(draft.open) { p in
                let n = Rules.length(p, draft.text(for: p)), limit = Rules.limit(p, model.db.settings)
                Text("\(p.code) \(n.formatted()) / \(limit.formatted())").font(.app(14, n > limit ? .semi : .medium)).foregroundStyle(n > limit ? theme.bad : theme.ink2).monospacedDigit()
            }
            if let p = draft.tab {
                if draft.targets[p]?.text != nil { Button("Use the shared text") { draft.targets[p]?.text = nil }.buttonStyle(.app(.link)) }
                else { Text("Typing here changes \(p.title) only.").font(.app(14)).foregroundStyle(theme.ink2) }
            }
        }
    }
    private func tab(_ p: Platform?, _ name: String) -> some View {
        let on = draft.tab == p
        return Button { draft.tab = p; typing = true } label: {
            Text(name).font(.app(15, on ? .semi : .medium)).foregroundStyle(on ? theme.ink : theme.ink2).padding(.horizontal, 11).padding(.vertical, 5).background(on ? theme.soft2 : .clear, in: RoundedRectangle(cornerRadius: 9)).contentShape(Rectangle())
        }.buttonStyle(.plain).accessibilityAddTraits(on ? .isSelected : [])
    }

    // MARK: When

    @ViewBuilder private var when: some View {
        HStack(spacing: 12) {
            DatePicker("Date", selection: $draft.date, displayedComponents: .date).datePickerStyle(.compact)
            DatePicker("Time", selection: $draft.date, displayedComponents: .hourAndMinute)
        }.labelsHidden().controlSize(.large)
        Wrap {
            Button("1 hour later") { later(1, .hour) }
            Button("1 day later") { later(1, .day) }
            Button("1 week later") { later(7, .day) }
        }.buttonStyle(.app())
    }
    private func later(_ n: Int, _ unit: Calendar.Component) { draft.date = max(draft.date, Date()).adding(n, unit); draft.error = nil }

    // MARK: Saving

    private var foot: some View {
        VStack(alignment: .leading, spacing: 10) {
            if let e = draft.error { Text(e).foregroundStyle(theme.bad).fixedSize(horizontal: false, vertical: true) }
            HStack(spacing: 8) {
                let p = draft.post, isDraft = p?.draft ?? true
                if !draft.isDone { Button(isDraft ? "Schedule post" : "Save changes") { Task { await draft.save(asDraft: false) } }.buttonStyle(.app(.go)).keyboardShortcut(.return, modifiers: .command) }
                if isDraft { Button("Save draft") { Task { await draft.save(asDraft: true) } }.buttonStyle(.app()) }
                else if !draft.isDone { Button(draft.reallyPost ? "Really post now?" : "Post now") { Task { await draft.postNow() } }.buttonStyle(.app()) }
                Spacer()
                if draft.busy { ProgressView().controlSize(.small) }
                if p != nil {
                    Button("Duplicate") { draft.duplicate() }.buttonStyle(.app())
                    Button(draft.reallyDelete ? "Really delete?" : "Delete") { Task { await draft.delete() } }.buttonStyle(.app(.warn))
                }
            }
        }.padding(.horizontal, 24).padding(.vertical, 14).frame(maxWidth: .infinity, alignment: .leading).overlay(alignment: .top) { theme.line.frame(height: 1) }
    }
}

private struct YouTubePart: View {
    @Bindable var draft: Draft
    private static let categories = [("22", "People and blogs"), ("1", "Film and animation"), ("20", "Gaming"), ("24", "Entertainment"), ("23", "Comedy"), ("27", "Education"), ("28", "Science and technology"), ("26", "How-to and style"), ("10", "Music"), ("17", "Sports"), ("19", "Travel"), ("25", "News")]

    private func field(_ key: WritableKeyPath<Target, String?>, _ fallback: String = "") -> Binding<String> {
        Binding(get: { draft.targets[.youtube]?[keyPath: key] ?? fallback }, set: { draft.targets[.youtube]?[keyPath: key] = $0; draft.error = nil })
    }
    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            labeled("Title") { TextField("Title", text: field(\.title)) }
            labeled("Tags, separated by commas") { TextField("Tags", text: field(\.tags)) }
            HStack(spacing: 12) {
                labeled("Who can see it") { Picker("Who can see it", selection: field(\.privacy, "public")) { Text("Everyone").tag("public"); Text("Anyone with the link").tag("unlisted"); Text("Only me").tag("private") }.labelsHidden() }
                labeled("Category") { Picker("Category", selection: field(\.category, "22")) { ForEach(Self.categories, id: \.0) { Text($0.1).tag($0.0) } }.labelsHidden() }
            }
            Toggle("This video is made for kids", isOn: Binding(get: { draft.targets[.youtube]?.kids ?? false }, set: { draft.targets[.youtube]?.kids = $0 })).toggleStyle(.checkbox)
        }.textFieldStyle(.roundedBorder).controlSize(.large)
    }
    private func labeled(_ name: String, @ViewBuilder _ content: () -> some View) -> some View { VStack(alignment: .leading, spacing: 5) { Text(name).font(.app(15, .semi)); content() } }
}
