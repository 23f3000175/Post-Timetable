import AppKit
import Core
import SwiftUI
@preconcurrency import UserNotifications

/// Shows alerts as Mac notifications, or in a small window of its own when those aren't allowed.
@MainActor final class Notices: NSObject, AlertView, UNUserNotificationCenterDelegate {
    private let model: Model
    private let center = UNUserNotificationCenter.current()
    private var panels: [String: NSPanel] = [:]
    private var asked = false

    init(_ model: Model) {
        self.model = model
        super.init()
        center.delegate = self
        center.setNotificationCategories([
            UNNotificationCategory(identifier: "late", actions: [UNNotificationAction(identifier: "post", title: "Post now"), UNNotificationAction(identifier: "open", title: "Choose", options: .foreground)], intentIdentifiers: []),
            UNNotificationCategory(identifier: "lateMany", actions: [UNNotificationAction(identifier: "post", title: "Post all now"), UNNotificationAction(identifier: "open", title: "Choose", options: .foreground)], intentIdentifiers: []),
        ])
    }

    /// macOS asks the user once. Do it when there is something to be alerted about.
    func ask() {
        if asked { return }
        asked = true
        center.requestAuthorization(options: [.alert, .sound, .badge]) { @Sendable _, _ in } // answers on another thread
    }
    private nonisolated static func allowed() async -> Bool {
        let s = await UNUserNotificationCenter.current().notificationSettings()
        return s.authorizationStatus == .authorized && s.alertSetting == .enabled
    }

    func show(_ a: Alert) {
        close(a.kind)
        // The window asks about late posts itself when it's in front.
        if a.kind == .missed && NSApp.isActive && model.windowIsOpen() { return }
        show(a.kind.rawValue, a.title, a.body, category: a.action == nil ? nil : a.postIds.count == 1 ? "late" : "lateMany", action: a.action, ids: a.postIds)
    }
    func test() { ask(); show("test", "Alerts are working", "Late posts and reminders show up here.", category: nil, action: nil, ids: []) }

    private func show(_ id: String, _ title: String, _ body: String, category: String?, action: String?, ids: [String]) {
        Task {
            guard await Self.allowed() else {
                // The open window already shows it under Needs you.
                if id == "test" || !NSApp.isActive || !model.windowIsOpen() { panel(id, title, body, action, ids) }
                return
            }
            let c = UNMutableNotificationContent()
            c.title = title; c.body = body; c.sound = .default; c.userInfo = ["posts": ids]
            if let category { c.categoryIdentifier = category }
            try? await center.add(UNNotificationRequest(identifier: id, content: c, trigger: nil))
        }
    }
    func close(_ kind: AlertKind) { close(kind.rawValue) }
    private func close(_ id: String) {
        center.removeDeliveredNotifications(withIdentifiers: [id])
        if let p = panels.removeValue(forKey: id) { p.close(); arrange() }
    }

    /// The user opened the window, which shows the same things.
    func closePanels() { for id in panels.keys where id != "test" { close(id) } }

    // MARK: Answers

    nonisolated func userNotificationCenter(_ center: UNUserNotificationCenter, willPresent notification: UNNotification, withCompletionHandler done: @escaping (UNNotificationPresentationOptions) -> Void) { done([.banner, .list, .sound]) }
    nonisolated func userNotificationCenter(_ center: UNUserNotificationCenter, didReceive response: UNNotificationResponse, withCompletionHandler done: @escaping () -> Void) {
        let ids = response.notification.request.content.userInfo["posts"] as? [String] ?? [], post = response.actionIdentifier == "post"
        done()
        Task { @MainActor in answer(post, ids) }
    }
    private func answer(_ post: Bool, _ ids: [String]) { if post { model.engine.postLate(ids) } else { model.bring() } }

    // MARK: The app's own alert window

    private func panel(_ id: String, _ title: String, _ body: String, _ action: String?, _ ids: [String]) {
        close(id)
        let p = NSPanel(contentRect: .zero, styleMask: [.nonactivatingPanel, .fullSizeContentView, .borderless], backing: .buffered, defer: false)
        p.level = .floating; p.isFloatingPanel = true; p.hidesOnDeactivate = false; p.isReleasedWhenClosed = false; p.backgroundColor = .clear; p.isOpaque = false; p.hasShadow = true
        p.collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary]; p.title = "Post Timetable alert"
        let view = NSHostingView(rootView: Panel(title: title, text: body, action: action, theme: model.theme) { [weak self] choice in
            self?.close(id)
            if let choice, id != "test" { self?.answer(choice == "post", ids) }
        })
        p.contentView = view
        p.setContentSize(view.fittingSize)
        panels[id] = p
        arrange()
        p.orderFrontRegardless()
        NSSound(named: "Glass")?.play()
    }
    private func arrange() {
        guard let area = NSScreen.main?.visibleFrame else { return }
        var y = area.maxY - 14
        for p in panels.values { y -= p.frame.height; p.setFrameOrigin(NSPoint(x: area.maxX - p.frame.width - 14, y: y)); y -= 10 }
    }

    private struct Panel: View {
        let title, text: String, action: String?, theme: Theme, answer: (String?) -> Void
        var body: some View {
            VStack(alignment: .leading, spacing: 4) {
                HStack(alignment: .top) {
                    Text(title).font(.app(16, .semi))
                    Spacer()
                    Button { answer(nil) } label: { Image(systemName: "xmark").foregroundStyle(theme.ink2) }.buttonStyle(.plain).accessibilityLabel("Close alert")
                }
                Text(text).font(.app()).foregroundStyle(theme.ink2)
                HStack {
                    if let action { Button(action) { answer("post") }.buttonStyle(.app(.go)); Button("Choose") { answer("open") }.buttonStyle(.app()) }
                    else { Button("Open") { answer("open") }.buttonStyle(.app(.go)) }
                }.padding(.top, 8)
            }
            .foregroundStyle(theme.ink).padding(.horizontal, 18).padding(.vertical, 15).frame(width: 360, alignment: .leading).fixedSize(horizontal: false, vertical: true)
            .background(theme.paper, in: RoundedRectangle(cornerRadius: 16)).overlay(RoundedRectangle(cornerRadius: 16).strokeBorder(theme.mark, lineWidth: 2))
            .environment(\.theme, theme)
        }
    }
}
