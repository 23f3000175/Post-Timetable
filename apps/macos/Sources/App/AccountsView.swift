import Core
import SwiftUI

struct AccountsView: View {
    let model: Model
    @Environment(\.theme) private var theme
    private var accounts: [String: Account] { model.db.accounts }

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            Head(title: "Accounts") { EmptyView() }
            ScrollView {
                VStack(alignment: .leading, spacing: 0) {
                    Text("You can use Post Timetable without connecting anything: at the set time it reminds you, with the text and files ready to post by hand. Connect an account and its posts go out by themselves. Each platform needs a one-time setup on its own developer site.").fixedSize(horizontal: false, vertical: true).padding(.bottom, 22)
                    meta; youTube; x
                }.frame(maxWidth: 720, alignment: .leading).padding(.horizontal, 20).padding(.bottom, 20).frame(maxWidth: .infinity, alignment: .leading)
            }
        }
    }

    private func tinted(_ t: Text, bad: Bool = false) -> some View { Card(color: bad ? theme.bad2 : theme.mark2) { t.fixedSize(horizontal: false, vertical: true) } }
    private func disconnect(_ ps: Platform...) { ps.forEach(model.engine.disconnect); model.say("Disconnected. Its posts are now reminders.") }

    // MARK: Facebook and Instagram

    private var meta: some View {
        let fb = accounts["facebook"], ig = accounts["instagram"], pages = model.signIns.pages
        return Article(title: "Facebook and Instagram", platforms: [.facebook, .instagram], first: true) {
            if fb != nil || ig != nil {
                rich("Facebook Page: *\(fb?.label ?? "not connected")*")
                rich("Instagram: *\(ig?.label ?? "no professional account is linked to this Page")*")
                if let p = fb?.problem ?? ig?.problem { tinted(Text(p), bad: true) }
                Button("Disconnect") { disconnect(.facebook, .instagram) }.buttonStyle(.app(.warn))
            }
            if !pages.isEmpty {
                Text("Which Page should posts go to?").font(.app(15, .semi))
                Wrap(gap: 8) { ForEach(pages) { g in Button(g.instagramName.map { "\(g.name) and @\($0)" } ?? g.name) { model.signIns.use(g) }.buttonStyle(.app()) } }
            }
            HowTo(connected: fb != nil) {
                tinted(Text("Posts go to a Facebook Page, not a personal profile. Instagram must be a professional account (creator or business) that is linked to that Page."))
                Steps123([
                    link("Go to ", "Meta for Developers", "https://developers.facebook.com/apps/", " and create an app. Pick the use cases for managing a Page and for managing Instagram content."),
                    Text("In the app, open App settings, then Basic. Copy the App ID and App secret into the boxes below."),
                    link("Open the ", "Graph API Explorer", "https://developers.facebook.com/tools/explorer/", " and pick your app. Add these permissions: pages_show_list, pages_read_engagement, pages_manage_posts, instagram_basic, instagram_content_publish, business_management."),
                    Text("Press Generate Access Token, tick your Page and Instagram account, then paste the token below."),
                    Text("Switch the app from Development to Live in its dashboard. Meta asks for a link to a privacy policy first. Until the app is Live, only you can see what it posts."),
                ])
                Form(button: "Connect Facebook and Instagram", busy: model.signIns.busy == .facebook, fields: [("App ID", false), ("App secret", true), ("Access token", true)]) { await model.signIns.meta(appId: $0[0], secret: $0[1], token: $0[2]) }
            }
        }
    }

    // MARK: YouTube and X

    @ViewBuilder private func connected(_ p: Platform) -> some View {
        if let a = accounts[p.id] {
            if let e = a.problem { tinted(Text(e), bad: true) }
            rich("Connected to *\(a.label)*")
            Button("Disconnect") { disconnect(p) }.buttonStyle(.app(.warn))
        }
    }
    private func browser(_ p: Platform, _ button: String) -> some View {
        VStack(alignment: .leading, spacing: 8) {
            Form(button: button, busy: model.signIns.busy == p, fields: [("Client ID", false), ("Client secret", true)]) { await model.signIns.browser(p, id: $0[0], secret: $0[1]) }
            if model.signIns.busy == p { Button("Stop signing in") { model.signIns.stop() }.buttonStyle(.app(.link)) }
        }
    }

    private var youTube: some View {
        Article(title: "YouTube", platforms: [.youtube]) {
            connected(.youtube)
            HowTo(connected: accounts["youtube"] != nil) {
                tinted(link("Google keeps videos from new API projects private until it has audited the project. The ", "audit form", "https://support.google.com/youtube/contact/yt_api_form", " is free, but approval takes time. Until then, YouTube works best as a reminder."))
                Steps123([
                    link("In ", "Google Cloud", "https://console.cloud.google.com/projectcreate", ", create a project."),
                    link("Turn on the ", "YouTube Data API v3", "https://console.cloud.google.com/apis/library/youtube.googleapis.com", " for it."),
                    link("Open the ", "Google Auth Platform", "https://console.cloud.google.com/auth/overview", " and fill in the app details. Choose External."),
                    Text("Under Audience, press Publish app. If you leave it in Testing, you must add yourself as a test user and sign in again every 7 days."),
                    Text("Under Clients, create a client of the type Desktop app. Copy its ID and secret below."),
                    Text("Google warns that the app isn't verified. It's your own app, so choose Advanced and carry on."),
                ])
                browser(.youtube, "Sign in with Google")
            }
        }
    }

    private var x: some View {
        let back = SignIn.callback(.x)
        return Article(title: "X", platforms: [.x]) {
            connected(.x)
            HowTo(connected: accounts["x"] != nil) {
                tinted(Text("X charges for automatic posting: about $0.015 a post, or $0.20 if it has a link. You buy credits in advance. Reminders are free."))
                Steps123([
                    link("Sign in to the ", "X developer console", "https://console.x.com/", ", create an app, and add credits."),
                    Text("Open the app's user authentication settings. Choose Read and write, and the type Web App."),
                    Text("Set the callback URL to the address below."),
                    Text("Copy the OAuth 2.0 client ID and client secret below."),
                ])
                HStack(spacing: 8) { Text(back).font(.system(size: 13, design: .monospaced)).textSelection(.enabled); Button("Copy") { model.copy(back, "Address copied.") }.buttonStyle(.app()) }.padding(.leading, 24)
                browser(.x, "Sign in with X")
            }
            Toggle("I have X Premium, so allow posts over 280 characters", isOn: Binding(get: { model.db.settings.xLong }, set: { v in model.engine.changeSettings { $0.xLong = v } })).toggleStyle(.checkbox).padding(.top, 8)
        }
    }

    private func link(_ before: String, _ name: String, _ url: String, _ after: String) -> Text {
        var a = AttributedString(name)
        a.link = URL(string: url); a.underlineStyle = .single; a.foregroundColor = theme.go
        return Text(before) + Text(a) + Text(after)
    }
}

/// The steps, hidden once an account is connected.
private struct HowTo<Content: View>: View {
    let connected: Bool
    @ViewBuilder let content: Content
    @State private var again = false
    var body: some View {
        Group {
            if connected && !again { Button("Connect again") { again = true }.buttonStyle(.app(.link)) }
            else { if !connected { Text("How to connect").font(.app(15, .semi)) }; content }
        }.onChange(of: connected) { again = false }
    }
}

private struct Steps123: View {
    let steps: [Text]
    init(_ steps: [Text]) { self.steps = steps }
    var body: some View {
        ForEach(Array(steps.enumerated()), id: \.offset) { n, s in HStack(alignment: .firstTextBaseline, spacing: 0) { Text("\(n + 1).").frame(width: 24, alignment: .leading); s.fixedSize(horizontal: false, vertical: true) } }
    }
}

private struct Form: View {
    let button: String, busy: Bool, fields: [(label: String, secret: Bool)], go: ([String]) async -> Bool
    @State private var values: [String] = ["", "", ""]
    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            ForEach(Array(fields.enumerated()), id: \.offset) { i, f in
                Text(f.label).font(.app(15, .semi)).padding(.top, 6)
                if f.secret { SecureField(f.label, text: $values[i], prompt: Text("")) } else { TextField(f.label, text: $values[i], prompt: Text("")) }
            }
            HStack {
                Button(button) { Task { if await go(values.map { $0.trimmingCharacters(in: .whitespacesAndNewlines) }) { values = ["", "", ""] } } }.buttonStyle(.app(.go)).disabled(busy)
                if busy { ProgressView().controlSize(.small) }
            }.padding(.top, 12)
        }.textFieldStyle(.roundedBorder).controlSize(.large).labelsHidden().frame(width: 460, alignment: .leading)
    }
}
