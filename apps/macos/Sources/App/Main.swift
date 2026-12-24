import AppKit
import Core
import Network
import ServiceManagement
import SwiftUI

@main struct PostTimetableApp: App {
    @NSApplicationDelegateAdaptor private var delegate: Delegate
    var body: some Scene {
        MenuBarExtra { if let m = delegate.model { MenuBar(model: m, quit: { NSApp.terminate(nil) }) } } label: { if let m = delegate.model { MenuBarIcon(model: m) } }
        .commands { if let m = delegate.model { AppCommands(model: m) } }
    }
}

@MainActor final class Delegate: NSObject, NSApplicationDelegate, NSWindowDelegate {
    let model: Model?
    private var engine: Engine? { model?.engine }
    private var alerts: Alerts?
    private var notices: Notices?
    private var window: NSWindow?
    private var sending: NSObjectProtocol?
    private var running: NSObjectProtocol?
    private let network = NWPathMonitor()
    private var timers: [Timer] = []
    private let arguments = CommandLine.arguments
    private var problem: String?

    override init() {
        let given = CommandLine.arguments.drop { $0 != "--data" }.dropFirst().first
        let folder = given.map { URL(filePath: $0) } ?? URL.applicationSupportDirectory.appending(path: "PostTimetable")
        #if TESTING
        Tour.useStandIns()
        #endif
        do {
            let store = try Store(folder: folder, vault: KeychainVault(account: given == nil ? "sign-ins" : folder.path), originals: Bookmarks())
            #if TESTING
            if let a = Tour.accounts { store.db.accounts = a }
            #endif
            // Two copies of the app on one timetable would post everything twice.
            let lock = Darwin.open(folder.appending(path: "in-use").path, O_CREAT | O_RDWR, 0o600)
            if lock >= 0 && flock(lock, LOCK_EX | LOCK_NB) != 0 { model = nil; super.init(); return }
            model = Model(Engine(store))
        } catch { model = nil; problem = error.localizedDescription }
        super.init()
    }

    func applicationDidFinishLaunching(_ n: Notification) {
        guard let model, let engine else { return cannotStart() }
        NSApp.setActivationPolicy(.regular)
        let notices = Notices(model), alerts = Alerts(engine, notices)
        self.notices = notices; self.alerts = alerts
        model.bring = { [weak self] in self?.bring() }
        model.windowIsOpen = { [weak self] in self?.window?.isVisible == true }
        model.testAlert = { notices.test() }
        model.redrawn = { [weak self] in self?.dress() }
        dress()
        engine.ticked = { [weak self] in
            alerts.update()
            self?.stayAwake(engine.isWorking)
            if engine.db.posts.contains(where: { !$0.draft && !$0.isDone }) { notices.ask() }
            let n = model.todo.count
            NSApp.dockTile.badgeLabel = n > 0 ? "\(n)" : nil
            self?.window?.title = n > 0 ? "(\(n)) Post Timetable" : "Post Timetable"
        }
        // Without this, macOS slows down apps whose window is closed.
        running = ProcessInfo.processInfo.beginActivity(options: .userInitiatedAllowingIdleSystemSleep, reason: "Posts go out at their set time")
        engine.start()
        every(5) { engine.tick() }
        every(60) { engine.housekeeping(); model.minute += 1 }

        // Don't wait for the next check after waking up or reconnecting.
        let soon = { @MainActor in engine.net.forget(); engine.tick() }
        NSWorkspace.shared.notificationCenter.addObserver(forName: NSWorkspace.didWakeNotification, object: nil, queue: .main) { _ in MainActor.assumeIsolated { soon(); model.minute += 1 } }
        network.pathUpdateHandler = { _ in Task { @MainActor in soon() } }
        network.start(queue: .main)

        if !startedAtLogin { bring() }
        #if TESTING
        Tour.start(model, self)
        #endif
    }

    private func every(_ seconds: Double, _ act: @escaping @MainActor () -> Void) {
        let t = Timer(timeInterval: seconds, repeats: true) { _ in MainActor.assumeIsolated(act) }
        t.tolerance = seconds / 10
        RunLoop.main.add(t, forMode: .common) // also while a menu is open
        timers.append(t)
    }

    /// macOS opened the app because the user signed in, so it stays in the background.
    private var startedAtLogin: Bool {
        if arguments.contains("--background") { return true }
        guard let e = NSAppleEventManager.shared().currentAppleEvent, e.eventID == kAEOpenApplication else { return false }
        return e.paramDescriptor(forKeyword: keyAEPropData)?.enumCodeValue == keyAELaunchedAsLogInItem
    }

    private func stayAwake(_ on: Bool) {
        if on, sending == nil { sending = ProcessInfo.processInfo.beginActivity(options: [.userInitiated, .idleSystemSleepDisabled], reason: "Sending a post") }
        else if !on, let s = sending { ProcessInfo.processInfo.endActivity(s); sending = nil }
    }

    private func cannotStart() {
        if let problem {
            NSApp.activate()
            let a = NSAlert(); a.messageText = "Post Timetable can't open"; a.informativeText = problem; a.runModal()
        } else {
            // Another copy is running. Show that one instead.
            let me = NSRunningApplication.current
            NSRunningApplication.runningApplications(withBundleIdentifier: Bundle.main.bundleIdentifier ?? "").first { $0 != me }?.activate()
        }
        exit(0)
    }

    /// Menus, pickers and alerts follow the chosen colors, whatever the Mac itself uses.
    private func dress() {
        guard let model else { return }
        let want: NSAppearance.Name = model.theme.dark ? .darkAqua : .aqua
        if NSApp.appearance?.name != want { NSApp.appearance = NSAppearance(named: want) }
        window?.titleVisibility = .hidden
    }

    // MARK: The window

    func bring() {
        guard let model else { return }
        if window == nil {
            let view = NSHostingController(rootView: MainView(model: model))
            view.sceneBridgingOptions = .toolbars
            view.sizingOptions = [.minSize]
            let w = NSWindow(contentViewController: view)
            w.styleMask = [.titled, .closable, .miniaturizable, .resizable, .fullSizeContentView]
            w.title = "Post Timetable"; w.titleVisibility = .hidden; w.toolbarStyle = .unified; w.isReleasedWhenClosed = false; w.delegate = self; w.tabbingMode = .disallowed
            w.setContentSize(NSSize(width: 1360, height: 860)); w.center()
            w.setFrameAutosaveName("main")
            window = w
        }
        dress()
        window?.deminiaturize(nil)
        window?.makeKeyAndOrderFront(nil)
        NSApp.activate()
        model.minute += 1
        model.askLate()
    }
    func windowDidBecomeKey(_ n: Notification) { notices?.closePanels() }
    func applicationShouldHandleReopen(_ a: NSApplication, hasVisibleWindows: Bool) -> Bool { bring(); return false }
    func application(_ a: NSApplication, open urls: [URL]) { bring() }
    func applicationShouldTerminateAfterLastWindowClosed(_ a: NSApplication) -> Bool { false }

    func applicationShouldTerminate(_ a: NSApplication) -> NSApplication.TerminateReply {
        guard let model, let engine else { return .terminateNow }
        // Never hold up a restart or shutdown. Posts wait safely until the app opens again.
        if NSAppleEventManager.shared().currentAppleEvent?.attributeDescriptor(forKeyword: kAEQuitReason) != nil { return .terminateNow }
        if engine.isWorking { return model.sure("A post is being sent right now. Quit anyway?", "If you quit, it may not finish.", yes: "Quit", bad: true) ? .terminateNow : .terminateCancel }
        let waiting = engine.db.posts.filter { p in !p.draft && p.targets.values.contains { $0.status == .waiting || $0.status == .toset } }.count
        if waiting == 0 || UserDefaults.standard.bool(forKey: "quitQuietly") { return .terminateNow }
        let q = NSAlert()
        q.messageText = "\(Words.posts(waiting)) \(waiting == 1 ? "is" : "are") waiting. Quit anyway?"
        q.informativeText = "Posts can't go out while Post Timetable is closed. Keep it running and it stays in the menu bar."
        q.addButton(withTitle: "Keep running"); q.addButton(withTitle: "Quit"); q.showsSuppressionButton = true
        let quit = q.runModal() == .alertSecondButtonReturn
        if quit { UserDefaults.standard.set(q.suppressionButton?.state == .on, forKey: "quitQuietly"); return .terminateNow }
        window?.close()
        return .terminateCancel
    }
}

/// Starting together with the Mac.
@MainActor enum Startup {
    static var on: Bool { SMAppService.mainApp.status == .enabled }
    static var needsApproval: Bool { SMAppService.mainApp.status == .requiresApproval }
    static var isInstalled: Bool { !Bundle.main.bundlePath.hasPrefix("/Volumes/") && !Bundle.main.bundlePath.contains("/AppTranslocation/") }
    static func set(_ on: Bool) throws {
        if !isInstalled { throw UserError("Move Post Timetable to your Applications folder first, then open it from there.") }
        do { if on { try SMAppService.mainApp.register() } else { try SMAppService.mainApp.unregister() } }
        catch { if !needsApproval { throw UserError("macOS didn't allow that change: \(error.localizedDescription)") } }
        if on && needsApproval { SMAppService.openSystemSettingsLoginItems(); throw UserError("Turn on Post Timetable in System Settings, under Login Items.") }
    }
}

private struct MenuBarIcon: View {
    let model: Model
    var body: some View {
        let n = model.todo.count
        Image(systemName: n > 0 ? "calendar.badge.exclamationmark" : "calendar.badge.clock").accessibilityLabel(n > 0 ? "Post Timetable, \(n) need you" : "Post Timetable")
        if n > 0 { Text("\(n)") }
    }
}

private struct MenuBar: View {
    let model: Model, quit: () -> Void
    var body: some View {
        if let p = model.next { Text("Next: \(Words.stamp(p.at))"); Button(String(model.words.title(p).prefix(50))) { model.bring(); model.open(p.id) } } else { Text("Nothing is scheduled") }
        let n = model.todo.count
        if n > 0 { Divider(); Button(n == 1 ? "1 post needs you" : "\(n) posts need you") { model.bring() } }
        Divider()
        Button("Open Post Timetable") { model.bring() }
        Button("New Post") { model.bring(); model.newPost() }
        Divider()
        Button("Quit") { quit() }
    }
}

private struct AppCommands: Commands {
    let model: Model
    private func go(_ p: Page) { model.bring(); model.page = p }
    var body: some Commands {
        CommandGroup(replacing: .newItem) { Button("New Post") { model.bring(); model.newPost() }.keyboardShortcut("n") }
        CommandGroup(replacing: .appSettings) { Button("Settings…") { go(.settings) }.keyboardShortcut(",") }
        CommandGroup(before: .sidebar) {
            Button("Month") { go(.month) }.keyboardShortcut("1")
            Button("Week") { go(.week) }.keyboardShortcut("2")
            Button("Day") { go(.day) }.keyboardShortcut("3")
            Button("List") { go(.list) }.keyboardShortcut("4")
            Button("Accounts") { go(.accounts) }.keyboardShortcut("5")
            Divider()
            Button("Today") { model.cursor = Date(); if ![.month, .week, .day].contains(model.page) { model.page = .day } }.keyboardShortcut("t")
            Button("Earlier") { model.step(-1) }.keyboardShortcut("[")
            Button("Later") { model.step(1) }.keyboardShortcut("]")
            Divider()
        }
        CommandGroup(replacing: .help) { Button("Connecting Your Accounts") { go(.accounts) } }
    }
}
