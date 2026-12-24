import Core
import SwiftUI

// SwiftUI has these names too.
typealias Settings = Core.Settings
typealias Alert = Core.Alert

extension Color {
    init(hex: UInt32) { self.init(.sRGB, red: Double(hex >> 16 & 255) / 255, green: Double(hex >> 8 & 255) / 255, blue: Double(hex & 255) / 255) }
}

/// The same colors as in shared/assets/themes.json.
struct Theme: Identifiable, Sendable {
    let id, name: String
    let dark: Bool
    let ink, ink2, ground, paper, soft, soft2, line, edge, rail, railLine, mark, markInk, mark2, new, go, goInk, bad, bad2, good: Color

    static let all = [
        Theme(id: "blossom", name: "Blossom", dark: false, ink: Color(hex: 0x2d3a35), ink2: Color(hex: 0x5b6b64), ground: Color(hex: 0xe6ede2), paper: Color(hex: 0xffffff), soft: Color(hex: 0xf0f5ed), soft2: Color(hex: 0xe2ebde),
              line: Color(hex: 0xdce5d8), edge: Color(hex: 0x9fb2a4), rail: Color(hex: 0xc9dac2), railLine: Color(hex: 0x9db594), mark: Color(hex: 0xf6c0cc), markInk: Color(hex: 0x3d2229), mark2: Color(hex: 0xfde8ec),
              new: Color(hex: 0xf2a9b9), go: Color(hex: 0x35604f), goInk: Color(hex: 0xffffff), bad: Color(hex: 0xb3261e), bad2: Color(hex: 0xfbe6e3), good: Color(hex: 0x2c7450)),
        Theme(id: "lagoon", name: "Lagoon", dark: false, ink: Color(hex: 0x1f3347), ink2: Color(hex: 0x51667a), ground: Color(hex: 0xdfebf1), paper: Color(hex: 0xffffff), soft: Color(hex: 0xedf5f9), soft2: Color(hex: 0xdbe9f0),
              line: Color(hex: 0xd3e1e9), edge: Color(hex: 0x92abbc), rail: Color(hex: 0xb5d9e4), railLine: Color(hex: 0x83b3c2), mark: Color(hex: 0xffd59b), markInk: Color(hex: 0x402a0c), mark2: Color(hex: 0xfff1dc),
              new: Color(hex: 0xffc27c), go: Color(hex: 0x1f5f7a), goInk: Color(hex: 0xffffff), bad: Color(hex: 0xb3261e), bad2: Color(hex: 0xfbe6e3), good: Color(hex: 0x1f7355)),
        Theme(id: "night", name: "Night", dark: true, ink: Color(hex: 0xe9efea), ink2: Color(hex: 0xa6b5ad), ground: Color(hex: 0x151c1a), paper: Color(hex: 0x1f2826), soft: Color(hex: 0x2a3532), soft2: Color(hex: 0x35423e),
              line: Color(hex: 0x33403c), edge: Color(hex: 0x5d7068), rail: Color(hex: 0x2b3f38), railLine: Color(hex: 0x4b655b), mark: Color(hex: 0xf2a9b9), markInk: Color(hex: 0x33191f), mark2: Color(hex: 0x4b343b),
              new: Color(hex: 0xf2a9b9), go: Color(hex: 0xa9cfba), goInk: Color(hex: 0x15211b), bad: Color(hex: 0xff9d92), bad2: Color(hex: 0x4a2b28), good: Color(hex: 0x8fd3ab)),
    ]
    static func named(_ id: String) -> Theme { all.first { $0.id == id } ?? all[0] }
}

extension EnvironmentValues { @Entry var theme = Theme.all[0] }

extension Platform {
    var color: Color { switch self { case .youtube: Color(hex: 0xc93c37); case .instagram: Color(hex: 0xad4a8b); case .facebook: Color(hex: 0x3f6cb8); case .x: Color(hex: 0x26292b) } }
}

extension Font {
    enum Barlow: String { case regular = "Regular", medium = "Medium", semi = "SemiBold", bold = "Bold" }
    static func app(_ size: CGFloat = 15, _ weight: Barlow = .medium) -> Font { .custom("Barlow-\(weight.rawValue)", size: size) }
}

/// Marks parts between * as bold: "Due at *9:00*."
func rich(_ s: String, _ size: CGFloat = 15) -> Text {
    s.split(separator: "*", omittingEmptySubsequences: false).enumerated().reduce(Text("")) { t, part in t + Text(String(part.element)).font(.app(size, part.offset % 2 == 1 ? .semi : .medium)) }
}

/// Buttons in the app's own colors.
struct AppButton: ButtonStyle {
    enum Kind { case normal, go, new, warn, flat, link }
    var kind = Kind.normal
    func makeBody(configuration: Configuration) -> some View { Face(kind: kind, configuration: configuration) }

    private struct Face: View {
        let kind: Kind, configuration: Configuration
        @Environment(\.theme) private var theme
        @Environment(\.isEnabled) private var enabled
        @State private var over = false
        var body: some View {
            let shape = RoundedRectangle(cornerRadius: 10)
            let (back, ink, edge): (Color, Color, Color) = switch kind {
            case .normal: (over ? theme.soft : theme.paper, theme.ink, theme.edge)
            case .go: (theme.go, theme.goInk, theme.go)
            case .new: (theme.new, Color(hex: 0x3d2229), theme.new)
            case .warn: (over ? theme.bad2 : theme.paper, theme.bad, theme.bad)
            case .flat: (over ? theme.soft2.opacity(0.7) : .clear, theme.ink, .clear)
            case .link: (.clear, theme.ink2, .clear)
            }
            configuration.label
                .font(.app(kind == .link ? 14 : 15, kind == .link ? .medium : .semi)).underline(kind == .link).lineLimit(1).fixedSize()
                .foregroundStyle(ink)
                .padding(.horizontal, kind == .link ? 0 : 13).padding(.vertical, kind == .link ? 2 : 6)
                .background(back, in: shape).overlay(shape.strokeBorder(edge, lineWidth: 1.5))
                .brightness(over && (kind == .go || kind == .new) ? 0.04 : 0)
                .opacity(!enabled ? 0.45 : configuration.isPressed ? 0.7 : 1)
                .contentShape(shape).onHover { over = $0 }
        }
    }
}
extension ButtonStyle where Self == AppButton { static func app(_ kind: AppButton.Kind = .normal) -> AppButton { AppButton(kind: kind) } }

/// The small YT, IG, X or FB label. Its color shows how the post is doing there.
struct Code: View {
    let platform: Platform
    var status = Status.waiting
    @Environment(\.theme) private var theme
    var body: some View {
        let (back, ink, edge): (Color, Color, Color) = switch status {
        case .posted: (theme.paper, theme.good, theme.good)
        case .failed, .missed: (theme.paper, theme.bad, theme.bad)
        case .remind, .toset: (theme.mark, theme.markInk, theme.mark)
        default: (platform.color, .white, theme.dark && platform == .x ? theme.edge : platform.color)
        }
        Text(platform.code).font(.app(11.5, .semi)).foregroundStyle(ink).padding(.horizontal, 4).frame(minWidth: 24, minHeight: 18, maxHeight: 18)
            .background(back, in: RoundedRectangle(cornerRadius: 5)).overlay(RoundedRectangle(cornerRadius: 5).strokeBorder(edge))
            .opacity(status == .sending ? 0.55 : 1).fixedSize().accessibilityLabel(platform.title)
    }
}
struct Codes: View {
    let post: Post
    var body: some View { HStack(spacing: 2) { ForEach(post.ordered, id: \.platform) { Code(platform: $0.platform, status: post.draft ? .waiting : $0.target.status) } }.fixedSize() }
}

/// How a post is doing, in one line. Short texts always fit, and long ones leave room for the title.
struct Say: View {
    let post: Post, text: String
    @Environment(\.theme) private var theme
    var body: some View {
        Text(text).font(.app(14)).foregroundStyle(Words.isAlert(post) ? theme.bad : post.isDone ? theme.good : theme.ink2).lineLimit(1)
            .frame(minWidth: text.count < 24 ? nil : 150, maxWidth: 340, alignment: .trailing).fixedSize(horizontal: text.count < 24, vertical: false).help(text)
    }
}

struct Card<Content: View>: View {
    var color: Color?
    var edge: Color?
    var radius: CGFloat = 12
    @ViewBuilder let content: Content
    @Environment(\.theme) private var theme
    var body: some View {
        content.padding(.horizontal, 14).padding(.vertical, 11).frame(maxWidth: .infinity, alignment: .leading)
            .background(color ?? theme.paper, in: RoundedRectangle(cornerRadius: radius))
            .overlay { if let edge { RoundedRectangle(cornerRadius: radius).strokeBorder(edge, lineWidth: 1.5) } }
    }
}

/// A small preview picture.
struct Preview: View {
    let store: Store, id: String, size: CGFloat
    var radius: CGFloat = 9
    @MainActor private static let cache = NSCache<NSString, NSImage>()
    var body: some View {
        if let i = picture { Image(nsImage: i).resizable().scaledToFill().frame(width: size, height: size).clipShape(RoundedRectangle(cornerRadius: radius)).accessibilityHidden(true) }
    }
    private var picture: NSImage? {
        if let i = Self.cache.object(forKey: id as NSString) { return i }
        guard let i = NSImage(contentsOf: store.thumb(id)) else { return nil }
        Self.cache.setObject(i, forKey: id as NSString)
        return i
    }
}

/// Lays buttons out in rows, like words in a sentence.
struct Wrap: Layout {
    var gap: CGFloat = 6
    private func place(_ width: CGFloat, _ views: Subviews) -> (points: [CGPoint], size: CGSize) {
        var points: [CGPoint] = [], x: CGFloat = 0, y: CGFloat = 0, row: CGFloat = 0, widest: CGFloat = 0
        for v in views {
            let s = v.sizeThatFits(ProposedViewSize(width: width, height: nil))
            if x > 0 && x + s.width > width { x = 0; y += row + gap; row = 0 }
            points.append(CGPoint(x: x, y: y))
            x += s.width + gap; row = max(row, s.height); widest = max(widest, x - gap)
        }
        return (points, CGSize(width: widest, height: y + row))
    }
    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize { place(proposal.width ?? .infinity, subviews).size }
    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        for (v, p) in zip(subviews, place(bounds.width, subviews).points) { v.place(at: CGPoint(x: bounds.minX + p.x, y: bounds.minY + p.y), proposal: ProposedViewSize(width: bounds.width, height: nil)) }
    }
}
