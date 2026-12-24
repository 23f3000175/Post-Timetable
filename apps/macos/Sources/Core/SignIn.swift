import CryptoKit
import Foundation

/// A small web server that only this Mac can reach.
public final class LocalServer: @unchecked Sendable {
    public struct Request: Sendable { public let method, path, query: String; public let headers: [String: String]; public let body: Data }
    public struct Response: Sendable {
        let status: Int, type: String, body: Data
        public init(_ status: Int, type: String = "application/json", _ body: Data = Data()) { self.status = status; self.type = type; self.body = body }
    }
    private let socket: Int32
    private let guarded = NSLock()
    private var stopped = false
    private var isStopped: Bool { guarded.withLock { stopped } }

    /// Fails when another program has the port.
    public init(port: UInt16) throws {
        socket = Darwin.socket(AF_INET, SOCK_STREAM, 0)
        var yes: Int32 = 1
        setsockopt(socket, SOL_SOCKET, SO_REUSEADDR, &yes, socklen_t(MemoryLayout<Int32>.size))
        var a = sockaddr_in()
        a.sin_len = UInt8(MemoryLayout<sockaddr_in>.size); a.sin_family = sa_family_t(AF_INET); a.sin_port = port.bigEndian; a.sin_addr.s_addr = inet_addr("127.0.0.1")
        let bound = withUnsafePointer(to: &a) { $0.withMemoryRebound(to: sockaddr.self, capacity: 1) { bind(socket, $0, socklen_t(MemoryLayout<sockaddr_in>.size)) } }
        guard socket >= 0, bound == 0, listen(socket, 32) == 0 else { close(socket); throw POSIXError(.EADDRINUSE) }
    }

    public func start(maxBody: Int = 0, _ answer: @escaping @Sendable (Request) async -> Response) {
        let thread = Thread { [self] in
            while !isStopped {
                var p = pollfd(fd: socket, events: Int16(POLLIN), revents: 0)
                guard poll(&p, 1, 200) > 0 else { continue }
                let c = accept(socket, nil, nil)
                guard c >= 0 else { continue }
                var yes: Int32 = 1, patience = timeval(tv_sec: 10, tv_usec: 0)
                setsockopt(c, SOL_SOCKET, SO_NOSIGPIPE, &yes, socklen_t(MemoryLayout<Int32>.size))
                setsockopt(c, SOL_SOCKET, SO_RCVTIMEO, &patience, socklen_t(MemoryLayout<timeval>.size))
                let one = Thread {
                    guard let r = Self.read(c, maxBody) else { close(c); return }
                    Task { let a = await answer(r); Self.write(c, a); close(c) }
                }
                one.start()
            }
            close(socket)
        }
        thread.start()
    }
    public func stop() { guarded.withLock { stopped = true } }

    private static func read(_ c: Int32, _ maxBody: Int) -> Request? {
        var data = Data(), buffer = [UInt8](repeating: 0, count: 65536), end: Range<Data.Index>?
        while end == nil {
            let n = recv(c, &buffer, buffer.count, 0)
            guard n > 0, data.count < 65536 else { return nil }
            data.append(contentsOf: buffer[0..<n])
            end = data.range(of: Data("\r\n\r\n".utf8))
        }
        let lines = String(decoding: data[..<end!.lowerBound], as: UTF8.self).components(separatedBy: "\r\n")
        let first = lines[0].split(separator: " ")
        guard first.count == 3 else { return nil }
        var headers: [String: String] = [:]
        for l in lines.dropFirst() { if let i = l.firstIndex(of: ":") { headers[l[..<i].lowercased()] = l[l.index(after: i)...].trimmingCharacters(in: .whitespaces) } }
        var body = Data(data[end!.upperBound...])
        let length = Int(headers["content-length"] ?? "") ?? 0
        guard length <= maxBody || maxBody == 0 else { return nil }
        while maxBody > 0 && body.count < length { let n = recv(c, &buffer, buffer.count, 0); guard n > 0 else { return nil }; body.append(contentsOf: buffer[0..<n]) }
        let target = first[1].split(separator: "?", maxSplits: 1)
        return Request(method: String(first[0]), path: String(target.first ?? "/"), query: target.count > 1 ? String(target[1]) : "", headers: headers, body: body)
    }

    private static func write(_ c: Int32, _ r: Response) {
        let name = [200: "OK", 206: "Partial Content", 400: "Bad Request", 403: "Forbidden", 404: "Not Found"][r.status] ?? "Error"
        let all = Data("HTTP/1.1 \(r.status) \(name)\r\nContent-Type: \(r.type)\r\nContent-Length: \(r.body.count)\r\nConnection: close\r\n\r\n".utf8) + r.body
        all.withUnsafeBytes { raw in var at = 0; while at < raw.count { let n = Darwin.send(c, raw.baseAddress! + at, raw.count - at, 0); if n <= 0 { break }; at += n } }
        // Let the browser finish reading before the connection closes.
        shutdown(c, SHUT_WR)
        var rest = [UInt8](repeating: 0, count: 1024), p = pollfd(fd: c, events: Int16(POLLIN), revents: 0)
        while poll(&p, 1, 300) > 0, recv(c, &rest, rest.count, 0) > 0 {}
    }
}

/// Signs in to Google or X in the user's own browser. The browser comes back to a page this app serves for a moment.
@MainActor public final class SignIn {
    nonisolated public static let port: UInt16 = 4680
    nonisolated public static func callback(_ p: Platform) -> String { "http://127.0.0.1:\(port)/auth/\(p.id)/callback" }
    private static let stoppedText = "That sign-in was stopped or ran out of time. Start it again."

    private var server: LocalServer?
    private var waiting: CheckedContinuation<String, any Error>?
    private var stopped = false
    private let back: String?

    /// - Parameter back: A link that opens the app again, shown on the page after signing in.
    public init(back: String? = nil) { self.back = back }

    /// Stops a sign-in that is still waiting. Safe to call more than once.
    public func stop() { stopped = true; finish(.failure(UserError(Self.stoppedText))) }
    private func finish(_ r: Result<String, any Error>) { server?.stop(); waiting?.resume(with: r); waiting = nil }

    /// - Parameter open: Opens a web address in the browser.
    public func run(_ p: Platform, id: String, secret: String, open: (URL) -> Void) async throws -> Account {
        let verifier = Self.random(32), state = Self.random(24)
        var q = [("response_type", "code"), ("client_id", id), ("redirect_uri", Self.callback(p)), ("state", state),
                 ("code_challenge", Self.url64(Data(SHA256.hash(data: Data(verifier.utf8))))), ("code_challenge_method", "S256"),
                 ("scope", p == .x ? "tweet.read tweet.write users.read media.write offline.access" : "https://www.googleapis.com/auth/youtube")]
        if p == .youtube { q += [("access_type", "offline"), ("prompt", "consent")] }

        server = try await listen()
        guard !stopped else { server?.stop(); throw UserError(Self.stoppedText) }
        server?.start { [weak self] r in await self?.answer(r, p, state) ?? .init(404) }
        let limit = Task { try await Task.sleep(for: .seconds(15 * 60)); stop() }
        defer { limit.cancel(); server?.stop() }
        open(URL(string: (p == .x ? Endpoints.xAuth : Endpoints.googleAuth) + "?" + q.map { "\($0.0)=\($0.1.encoded)" }.joined(separator: "&"))!)
        let code = try await withCheckedThrowingContinuation { waiting = $0 }

        let form = Body.form([("grant_type", "authorization_code"), ("code", code), ("redirect_uri", Self.callback(p)), ("code_verifier", verifier), ("client_id", id), ("client_secret", p == .youtube ? secret : nil)])
        let r = try await Web.call(p, "POST", p == .x ? "\(Endpoints.x)/2/oauth2/token" : Endpoints.googleToken, form, headers: p == .x ? XApi.clientHeader(id, secret) : [:])
        var a = Account()
        a.clientId = id; a.clientSecret = secret; a.accessToken = try r.need("access_token"); a.refreshToken = r["refresh_token"].text; a.expiresAt = Clock.now() + Int64(r["expires_in"].int ?? 3600) * 1000
        if p == .youtube { a.label = try await YouTubeApi.channel(a.accessToken!) } else { a.username = try await XApi.username(a.accessToken!); a.label = "@\(a.username!)" }
        return a
    }

    private func listen() async throws -> LocalServer {
        // A sign-in that was just replaced may need a moment to let go of the port.
        for _ in 0..<12 { if let s = try? LocalServer(port: Self.port) { return s }; await Clock.sleep(150) }
        throw UserError("Another app is using port \(Self.port), which the sign-in needs. Close it and try again.")
    }

    private func answer(_ r: LocalServer.Request, _ p: Platform, _ state: String) -> LocalServer.Response {
        guard r.method == "GET", r.path == "/auth/\(p.id)/callback" else { return page(404, "Nothing here.", link: false) }
        let q = Dictionary(URLComponents(string: "?" + r.query)?.queryItems?.map { ($0.name, $0.value ?? "") } ?? [], uniquingKeysWith: { a, _ in a })
        // Only the answer to this sign-in counts.
        guard q["state"] == state, waiting != nil else { return page(400, "This sign-in has expired. Start it again in Post Timetable.") }
        if let code = q["code"], !code.isEmpty { finish(.success(code)); return page(200, "You're signed in. Go back to Post Timetable.") }
        finish(.failure(UserError("\(p.title) sign-in was cancelled.")))
        return page(200, "The sign-in was cancelled.")
    }

    private func page(_ status: Int, _ text: String, link: Bool = true) -> LocalServer.Response {
        let button = link && back != nil ? "<p><a href=\"\(back!)\" style=\"display:inline-block;background:#35604f;color:#fff;padding:.7em 1.2em;border-radius:.8em;text-decoration:none\">Open Post Timetable</a>" : ""
        let html = "<!doctype html><meta charset=utf-8><meta name=viewport content=\"width=device-width\"><title>Post Timetable</title><body style=\"font:18px system-ui;margin:15vh auto;max-width:30em;padding:0 1em\">\(text.replacingOccurrences(of: "'", with: "&#39;"))\(button)"
        return .init(status, type: "text/html; charset=utf-8", Data(html.utf8))
    }

    private static func url64(_ d: Data) -> String { d.base64EncodedString().replacingOccurrences(of: "+", with: "-").replacingOccurrences(of: "/", with: "_").replacingOccurrences(of: "=", with: "") }
    private static func random(_ n: Int) -> String { url64(Data((0..<n).map { _ in UInt8.random(in: 0...255) })) }
}
