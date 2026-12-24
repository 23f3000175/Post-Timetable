import Core
import SwiftUI

/// The number or name of a day. Today is marked, and a click opens the day.
private struct DayName: View {
    let model: Model, day: Date, text: String, count: Int
    @Environment(\.theme) private var theme
    var body: some View {
        let past = day < Date().day
        Button { model.open(day) } label: {
            Text(text).font(.app(15, day.isToday ? .bold : past ? .medium : .semi)).foregroundStyle(day.isToday ? theme.markInk : past ? theme.ink2 : theme.ink).lineLimit(1)
                .padding(.horizontal, 7).padding(.vertical, 2).background(day.isToday ? theme.mark : .clear, in: RoundedRectangle(cornerRadius: 8)).contentShape(Rectangle())
        }.buttonStyle(.plain).accessibilityLabel("\(Words.long(day)), \(Words.posts(count))")
    }
}

/// Gives a new page a moment to be laid out, so it can be scrolled.
@MainActor private func settle() async { try? await Task.sleep(for: .milliseconds(60)) }

/// A post in the month and week views.
private struct Chip: View {
    enum Shape { case line, tall, narrow }
    let model: Model, post: Post
    var shape = Shape.line
    @Environment(\.theme) private var theme
    var body: some View {
        let time = Text(Words.time(post.at)).font(.app(13.5, .semi)).lineLimit(1).fixedSize(horizontal: shape != .narrow, vertical: true).minimumScaleFactor(0.75), title = Text(model.words.title(post)).font(.app(13.5)).lineLimit(1)
        OpenPost(model: model, post: post, drag: true) {
            Group {
                switch shape {
                case .line: HStack(spacing: 4) { time; Codes(post: post); title; Spacer(minLength: 0) }
                case .tall: VStack(alignment: .leading, spacing: 1) { HStack(spacing: 5) { time; Codes(post: post); Spacer(minLength: 0) }; title }
                case .narrow: VStack(alignment: .leading, spacing: 1) { time; Codes(post: post) }
                }
            }
            .padding(.horizontal, shape == .narrow ? 4 : 6).padding(.vertical, 3).frame(minWidth: 0, maxWidth: .infinity, minHeight: 0, maxHeight: shape == .line ? nil : .infinity, alignment: .topLeading).clipped()
            .background(Words.isAlert(post) ? theme.bad2 : post.isDone ? theme.paper.opacity(0.6) : theme.soft2, in: RoundedRectangle(cornerRadius: 8))
        }.opacity(post.isDone ? 0.75 : 1).help(model.words.title(post))
    }
}

// MARK: - Month

struct MonthView: View {
    let model: Model
    @Environment(\.theme) private var theme
    var body: some View {
        let first = model.cursor.monthStart, start = first.weekStart, after = first.adding(1, .month)
        let days = Calendar.current.dateComponents([.day], from: start, to: after).day ?? 35, weeks = (days + 6) / 7
        VStack(spacing: 0) {
            Head(title: first.formatted(.dateTime.month(.wide).year())) { Steps(model: model).buttonStyle(.app()) }
            HStack(spacing: 0) { ForEach(0..<7, id: \.self) { Text(start.adding($0, .day).formatted(.dateTime.weekday(.abbreviated))).font(.app(15, .semi)).foregroundStyle(theme.ink2).padding(.leading, 11).frame(maxWidth: .infinity, alignment: .leading) } }.padding(.vertical, 7).background(theme.soft)
            GeometryReader { g in
                ScrollView {
                    VStack(spacing: 0) {
                        ForEach(0..<weeks, id: \.self) { w in
                            HStack(spacing: 0) {
                                ForEach(0..<7, id: \.self) { i in
                                    let d = start.adding(w * 7 + i, .day)
                                    MonthCell(model: model, day: d, inMonth: d >= first && d < after).overlay(alignment: .trailing) { if i < 6 { theme.line.frame(width: 1) } }
                                }
                            }.frame(height: max(136, g.size.height / CGFloat(weeks))).overlay(alignment: .bottom) { if w < weeks - 1 { theme.line.frame(height: 1) } }
                        }
                    }
                }
            }
        }
    }
}

private struct MonthCell: View {
    let model: Model, day: Date, inMonth: Bool
    @State private var over = false
    @State private var target = false
    @Environment(\.theme) private var theme
    var body: some View {
        let posts = model.posts(on: day), show = posts.count > 4 ? 3 : 4
        VStack(alignment: .leading, spacing: 3) {
            HStack {
                DayName(model: model, day: day, text: day.formatted(.dateTime.day()), count: posts.count)
                Spacer()
                if day >= Date().day { Button { model.newPost(on: day) } label: { Image(systemName: "plus").padding(5).contentShape(Rectangle()) }.buttonStyle(.plain).opacity(over ? 1 : 0).accessibilityLabel("New post on \(Words.long(day))") }
            }
            ForEach(posts.prefix(show)) { Chip(model: model, post: $0) }
            if posts.count > show { Button("\(posts.count - show) more") { model.open(day) }.buttonStyle(.app(.link)).padding(.leading, 7) }
        }
        .padding(5).frame(minWidth: 0, maxWidth: .infinity, minHeight: 0, maxHeight: .infinity, alignment: .topLeading).clipped().background(target ? theme.mark2 : inMonth ? theme.paper : theme.soft).contentShape(Rectangle())
        .onHover { over = $0 }.onTapGesture(count: 2) { if day >= Date().day { model.newPost(on: day) } }
        .dropDestination(for: Moved.self) { m, _ in m.first.map { model.drop($0) { $0.time(on: day) } } ?? false } isTargeted: { target = $0 }
    }
}

// MARK: - Week

struct WeekView: View {
    let model: Model
    static let hour: CGFloat = 48
    @Environment(\.theme) private var theme
    var body: some View {
        let start = model.cursor.weekStart, end = start.adding(6, .day)
        VStack(spacing: 0) {
            Head(title: "\(start.formatted(.dateTime.day().month(.abbreviated))) to \(end.formatted(.dateTime.day().month(.abbreviated).year()))") { Steps(model: model).buttonStyle(.app()) }
            HStack(spacing: 0) {
                Color.clear.frame(width: 62, height: 1)
                ForEach(0..<7, id: \.self) { i in
                    let d = start.adding(i, .day), n = model.posts(on: d).count
                    HStack(spacing: 5) { DayName(model: model, day: d, text: d.formatted(.dateTime.weekday(.abbreviated).day()), count: n); if n > 0 { Text("\(n)").font(.app(14)).foregroundStyle(theme.ink2) } }.padding(.leading, 4).frame(minWidth: 0, maxWidth: .infinity, alignment: .leading)
                }
            }.padding(.vertical, 5).background(theme.soft)
            ScrollViewReader { scroll in
                ScrollView {
                    HStack(alignment: .top, spacing: 0) {
                        VStack(alignment: .trailing, spacing: 0) {
                            ForEach(0..<24, id: \.self) { h in Text(h == 0 ? "" : Words.hour(h)).font(.app(13)).foregroundStyle(theme.ink2).offset(y: -8).frame(width: 54, height: Self.hour, alignment: .topTrailing).id("hour \(h)") }
                        }.frame(width: 62, alignment: .leading)
                        ForEach(0..<7, id: \.self) { WeekColumn(model: model, day: start.adding($0, .day)) }
                    }
                    .background(alignment: .topLeading) { ForEach(1..<24, id: \.self) { h in theme.line.frame(height: 1).padding(.leading, 62).offset(y: CGFloat(h) * Self.hour) } }
                }
                .task { await settle(); scroll.scrollTo("hour \(max(0, Date().hour - 2))", anchor: .top) }
            }
        }
    }
}

private struct WeekColumn: View {
    let model: Model, day: Date
    @State private var target = false
    @Environment(\.theme) private var theme

    private struct Spot: Identifiable { let post: Post, lane: Int; var lanes = 1; var id: String { post.id } }

    /// Posts closer than an hour go side by side, in as few lanes as possible.
    private var spots: [Spot] {
        var done: [Spot] = [], group: [Spot] = [], ends: [Int64] = []
        func close() { done += group.map { Spot(post: $0.post, lane: $0.lane, lanes: ends.count) }; group = []; ends = [] }
        for p in model.posts(on: day) {
            if ends.allSatisfy({ $0 <= p.at }) { close() }
            let end = p.at + 55 * Clock.minute
            if let free = ends.firstIndex(where: { $0 <= p.at }) { ends[free] = end; group.append(Spot(post: p, lane: free)) } else { ends.append(end); group.append(Spot(post: p, lane: ends.count - 1)) }
        }
        close()
        return done
    }
    private func y(_ d: Date) -> CGFloat { (CGFloat(d.hour) + CGFloat(d.minute) / 60) * WeekView.hour }

    var body: some View {
        ZStack(alignment: .topLeading) {
            (target ? theme.mark2 : Color.clear).contentShape(Rectangle())
            GeometryReader { g in
                ForEach(spots) { s in
                    let w = (g.size.width - 4) / CGFloat(s.lanes)
                    Chip(model: model, post: s.post, shape: s.lanes > 1 ? .narrow : .tall).frame(width: max(8, w - 2), height: 44).position(x: 3 + w * (CGFloat(s.lane) + 0.5), y: min(y(Date(ms: s.post.at)), 24 * WeekView.hour - 44) + 22)
                }
            }
            if day.isToday {
                theme.mark.frame(height: 3).overlay(alignment: .leading) { Circle().fill(theme.mark).frame(width: 13, height: 13).offset(x: -6) }.offset(y: y(Date())).allowsHitTesting(false).accessibilityHidden(true)
            }
        }
        .frame(minWidth: 0, maxWidth: .infinity).frame(height: 24 * WeekView.hour).overlay(alignment: .leading) { theme.line.frame(width: 1) }
        .onTapGesture(count: 2) { p in let h = Int(p.y / WeekView.hour); if day.adding(h + 1, .hour) > Date() { model.newPost(on: day, hour: h) } }
        .dropDestination(for: Moved.self) { m, at in
            // The pointer is near the middle of the post it holds.
            let quarter = min(max(Int(((at.y - 12) / WeekView.hour * 4).rounded()), 0), 95)
            return m.first.map { model.drop($0) { _ in Calendar.current.date(bySettingHour: quarter / 4, minute: quarter % 4 * 15, second: 0, of: day) ?? day } } ?? false
        } isTargeted: { target = $0 }
    }
}

// MARK: - One day, hour by hour

struct DayView: View {
    let model: Model
    @Environment(\.theme) private var theme
    var body: some View {
        let d = model.cursor.day, start = d.weekStart, posts = model.posts(on: d), now = Date()
        VStack(alignment: .leading, spacing: 0) {
            Head(title: Words.long(d)) { Steps(model: model).buttonStyle(.app()) }
            HStack(spacing: 6) { ForEach(0..<7, id: \.self) { DayTab(model: model, day: start.adding($0, .day), chosen: start.adding($0, .day) == d) } }.padding(.horizontal, 20)
            (posts.isEmpty ? Text("No posts on this day. Pick an hour to add one.") : rich("*\(Words.posts(posts.count))*  \(Words.tally(posts))")).padding(.horizontal, 22).padding(.top, 14).padding(.bottom, 12)
            ScrollViewReader { scroll in
                ScrollView { VStack(spacing: 0) { ForEach(0..<24, id: \.self) { h in HourRow(model: model, day: d, hour: h, posts: posts.filter { Date(ms: $0.at).hour == h }, now: now).id(h) } }.padding(.bottom, 30) }
                    // Starts near now, or near the first post of another day.
                    .task(id: d) { await settle(); scroll.scrollTo(d.isToday ? max(0, now.hour - 3) : min(posts.first.map { max(0, Date(ms: $0.at).hour - 2) } ?? 7, 12), anchor: .top) }
            }
        }
    }
}

private struct DayTab: View {
    let model: Model, day: Date, chosen: Bool
    @State private var target = false
    @Environment(\.theme) private var theme
    var body: some View {
        let posts = model.posts(on: day), bad = posts.contains(where: Words.needsYou), shape = RoundedRectangle(cornerRadius: 12)
        Button { model.open(day) } label: {
            VStack(alignment: .leading, spacing: 2) {
                Text(day.formatted(.dateTime.weekday(.abbreviated).day())).font(.app(15, .semi)).foregroundStyle(day.isToday ? theme.markInk : theme.ink).padding(.horizontal, day.isToday ? 7 : 0).background(day.isToday ? theme.mark : .clear, in: RoundedRectangle(cornerRadius: 8))
                Text(posts.isEmpty ? "None" : Words.posts(posts.count)).font(.app(14, bad ? .semi : .medium)).foregroundStyle(bad ? theme.bad : theme.ink2)
            }.lineLimit(1).padding(.horizontal, 10).padding(.vertical, 7).frame(maxWidth: .infinity, alignment: .leading).background(target ? theme.mark2 : chosen ? theme.paper : theme.soft, in: shape).overlay(shape.strokeBorder(chosen ? theme.go : .clear, lineWidth: 1.5)).contentShape(shape)
        }.buttonStyle(.plain).accessibilityLabel("\(Words.long(day)), \(Words.posts(posts.count))\(bad ? ", needs you" : "")").accessibilityAddTraits(chosen ? .isSelected : [])
            .dropDestination(for: Moved.self) { m, _ in m.first.map { model.drop($0) { $0.time(on: day) } } ?? false } isTargeted: { target = $0 }
    }
}

private struct HourRow: View {
    let model: Model, day: Date, hour: Int, posts: [Post], now: Date
    @State private var over = false
    @State private var target = false
    @Environment(\.theme) private var theme
    var body: some View {
        let at = Calendar.current.date(bySettingHour: hour, minute: 0, second: 0, of: day) ?? day, past = at.adding(1, .hour) <= now, current = day.isToday && now.hour == hour
        HStack(alignment: .top, spacing: 0) {
            Text(Words.hour(hour)).font(.app(15, past ? .medium : .semi)).foregroundStyle(current ? theme.markInk : past ? theme.ink2 : theme.ink).padding(.horizontal, 8).padding(.vertical, 1)
                .background(current ? theme.mark : .clear, in: RoundedRectangle(cornerRadius: 8)).padding(.top, 9).padding(.trailing, 6).frame(width: 82, alignment: .trailing)
            VStack(alignment: .leading, spacing: 4) {
                ForEach(posts) { row($0, current) }
                if posts.isEmpty && !past { add("Add a post").frame(maxWidth: .infinity, alignment: .leading) }
            }.padding(.leading, 8).padding(.vertical, 4).frame(maxWidth: .infinity, minHeight: 41, alignment: .topLeading).overlay(alignment: .leading) { theme.line.frame(width: 1) }
            HStack(spacing: 4) { if !posts.isEmpty { Text(Words.posts(posts.count)).font(.app(14)).foregroundStyle(theme.ink2).padding(.leading, 12); if !past { add("+") } } }.padding(.top, 5).frame(width: 112, alignment: .leading)
        }
        .background(target || current ? theme.mark2 : theme.paper).overlay(alignment: .top) { theme.line.frame(height: 1) }.contentShape(Rectangle()).onHover { over = $0 }
        .dropDestination(for: Moved.self) { m, _ in m.first.map { model.drop($0) { Calendar.current.date(bySettingHour: hour, minute: $0.minute, second: 0, of: day) ?? day } } ?? false } isTargeted: { target = $0 }
    }
    private func add(_ label: String) -> some View {
        Button { model.newPost(on: day, hour: hour) } label: { Text(label).foregroundStyle(theme.ink2).padding(.horizontal, 12).padding(.vertical, 5).frame(maxWidth: label == "+" ? nil : .infinity, alignment: .leading).contentShape(Rectangle()) }
            .buttonStyle(.plain).opacity(over ? 1 : 0).accessibilityLabel("New post at \(Words.hour(hour))")
    }
    private func row(_ p: Post, _ current: Bool) -> some View {
        let say = model.words.summary(p)
        return OpenPost(model: model, post: p, drag: true) {
            HStack(spacing: 8) {
                Text(Words.time(p.at)).font(.app(15, .semi)).fixedSize().frame(minWidth: 72, alignment: .leading)
                Codes(post: p)
                if let id = p.media.first, model.db.media[id]?.thumb == true { Preview(store: model.engine.store, id: id, size: 32, radius: 8) }
                Text(model.words.title(p)).lineLimit(1)
                Spacer(minLength: 8)
                Say(post: p, text: say)
            }.padding(.horizontal, 12).padding(.vertical, 6).background(Words.isAlert(p) ? theme.bad2 : current || p.isDone ? theme.paper : theme.soft2, in: RoundedRectangle(cornerRadius: 10))
        }.help(say)
    }
}
