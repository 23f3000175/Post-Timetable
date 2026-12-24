import Core
import SwiftUI

struct ListView: View {
    @Bindable var model: Model
    @Environment(\.theme) private var theme

    private var shown: [Post] {
        let all = model.db.posts.filter { !$0.draft }
        return switch model.filter {
        case .problems: all.filter(Words.isAlert).sorted { $0.at < $1.at }
        case .posted: all.filter(\.isDone).sorted { $0.at > $1.at }
        case .coming: all.filter { !$0.isDone && !Words.isAlert($0) }.sorted { $0.at < $1.at }
        }
    }

    var body: some View {
        let shown = shown, movable = shown.filter(Words.movable)
        let days: [(day: Date, posts: [Post])] = shown.reduce(into: []) { r, p in let d = Date(ms: p.at).day; if r.last?.day == d { r[r.count - 1].posts.append(p) } else { r.append((d, [p])) } }
        VStack(alignment: .leading, spacing: 0) {
            Head(title: model.filter.rawValue) {
                ForEach(Model.Filter.allCases, id: \.self) { f in Button(f.rawValue) { model.filter = f; model.picked = [] }.buttonStyle(.app(f == model.filter ? .go : .normal)).accessibilityAddTraits(f == model.filter ? .isSelected : []) }
                if model.picked.isEmpty && !movable.isEmpty { Button("Select all") { model.picked = Set(movable.map(\.id)) }.buttonStyle(.app()) }
            }
            if shown.isEmpty {
                VStack(alignment: .leading, spacing: 14) {
                    Text(model.filter == .problems ? "Everything went out as planned." : model.filter == .posted ? "Posts show up here once they have gone out." : "Nothing is scheduled. Write a post, pick a time, and it shows up here.")
                    if model.filter == .coming { Button("New post") { model.newPost() }.buttonStyle(.app(.go)) }
                }.padding(.horizontal, 20).padding(.top, 26)
                Spacer()
            } else {
                ScrollView {
                    LazyVStack(alignment: .leading, spacing: 0) {
                        ForEach(days, id: \.day) { d in
                            Text(Words.long(d.day)).font(.app(17, .semi)).padding(.top, 20).padding(.bottom, 4).accessibilityAddTraits(.isHeader)
                            ForEach(d.posts, content: row)
                        }
                    }.frame(maxWidth: 1000).padding(.horizontal, 20).padding(.bottom, 40).frame(maxWidth: .infinity, alignment: .leading)
                }
                if !model.picked.isEmpty { Bulk(model: model) }
            }
        }
    }

    private func row(_ p: Post) -> some View {
        let say = model.words.summary(p)
        return HStack(spacing: 0) {
            Group {
                if Words.movable(p) { Toggle("Select \(model.words.title(p))", isOn: Binding(get: { model.picked.contains(p.id) }, set: { if $0 { model.picked.insert(p.id) } else { model.picked.remove(p.id) } })).toggleStyle(.checkbox).labelsHidden() }
            }.frame(width: 34, alignment: .leading)
            OpenPost(model: model, post: p) {
                HStack(spacing: 10) {
                    Text(Words.time(p.at)).font(.app(15, .semi)).frame(width: 78, alignment: .leading)
                    Codes(post: p).frame(width: 106, alignment: .leading)
                    if let id = p.media.first, model.db.media[id]?.thumb == true { Preview(store: model.engine.store, id: id, size: 46) }
                    Text(model.words.title(p)).lineLimit(1).layoutPriority(1)
                    Spacer(minLength: 12)
                    Text(say).font(.app(14)).foregroundStyle(Words.isAlert(p) ? theme.bad : p.isDone ? theme.good : theme.ink2).lineLimit(1).help(say)
                }.frame(minHeight: 34)
            }
        }.padding(.vertical, 7).overlay(alignment: .top) { theme.line.frame(height: 1) }
    }
}

private struct Bulk: View {
    let model: Model
    @State private var amount = 1
    @State private var later = true
    @State private var unit = Calendar.Component.day
    @Environment(\.theme) private var theme
    var body: some View {
        HStack(spacing: 10) {
            Text("\(model.picked.count) selected").font(.app(15, .semi))
            Text("Move")
            Picker("Direction", selection: $later) { Text("later").tag(true); Text("earlier").tag(false) }.labelsHidden().fixedSize()
            Text("by")
            TextField("Amount", value: $amount, format: .number).textFieldStyle(.roundedBorder).frame(width: 54)
            Picker("Unit", selection: $unit) { Text("days").tag(Calendar.Component.day); Text("hours").tag(Calendar.Component.hour); Text("weeks").tag(Calendar.Component.weekOfYear) }.labelsHidden().fixedSize()
            Button("Move") { move() }.buttonStyle(.app(.new))
            Spacer()
            Button("Clear selection") { model.picked = [] }.buttonStyle(.plain).underline()
        }.foregroundStyle(theme.goInk).padding(.horizontal, 20).padding(.vertical, 12).background(theme.go).environment(\.colorScheme, theme.dark ? .light : .dark)
    }
    private func move() {
        guard (1...999).contains(amount) else { return model.say("Enter a number from 1 to 999.", bad: true) }
        let moves = model.picked.compactMap { model.engine.db.post($0) }.map { Toast.Move(id: $0.id, time: Date(ms: $0.at).adding(later ? amount : -amount, unit).ms) }
        if moves.contains(where: { $0.time < Clock.now() }) { return model.say("Some of these would land in the past. Move them by a different amount.", bad: true) }
        model.picked = []
        model.move(moves, "Moved \(Words.posts(moves.count)).")
    }
}
