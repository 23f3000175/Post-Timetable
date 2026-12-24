import Foundation

/// Where the platforms live. Tests point these at stand-ins, before anything starts.
public enum Endpoints {
    nonisolated(unsafe) public static var google = "https://www.googleapis.com"
    nonisolated(unsafe) public static var googleToken = "https://oauth2.googleapis.com/token"
    static let googleAuth = "https://accounts.google.com/o/oauth2/v2/auth"
    static let xAuth = "https://x.com/i/oauth2/authorize"
    nonisolated(unsafe) public static var graph = "https://graph.facebook.com/v25.0"
    nonisolated(unsafe) public static var graphVideo = "https://graph-video.facebook.com/v25.0"
    nonisolated(unsafe) public static var rupload = "https://rupload.facebook.com"
    nonisolated(unsafe) public static var x = "https://api.x.com"
    nonisolated(unsafe) public static var probe: String?
}

/// A JSON answer from a platform.
public struct JSON: @unchecked Sendable {
    let value: Any?
    init(_ value: Any?) { self.value = value is NSNull ? nil : value }
    init(data: Data) { self.init(try? JSONSerialization.jsonObject(with: data)) }
    subscript(key: String) -> JSON { JSON((value as? [String: Any])?[key]) }
    var first: JSON { JSON((value as? [Any])?.first) }
    var array: [JSON] { (value as? [Any] ?? []).map(JSON.init) }
    var exists: Bool { value != nil }
    var isEmpty: Bool { (value as? [String: Any])?.isEmpty ?? true }
    var text: String? {
        if let s = value as? String { return s }
        guard let n = value as? NSNumber else { return nil }
        return CFGetTypeID(n) == CFBooleanGetTypeID() ? (n.boolValue ? "true" : "false") : n.stringValue
    }
    var int: Int? { text.flatMap(Int.init) }
    func need(_ key: String) throws -> String {
        guard let s = self[key].text else { throw PublishError("The answer was missing \"\(key)\".") }
        return s
    }
}

/// What a request sends: pieces of text and stretches of files, read while they are being sent.
struct Body: Sendable {
    enum Piece: Sendable { case data(Data), file(URL, from: UInt64, count: Int64) }
    var type: String?
    var pieces: [Piece]
    var length: Int64 { pieces.reduce(0) { n, p in switch p { case .data(let d): n + Int64(d.count); case .file(_, _, let c): n + c } } }

    static let nothing = Body(type: nil, pieces: [])
    static func file(_ type: String, _ url: URL, from: Int64 = 0, count: Int64) -> Body { Body(type: type, pieces: [.file(url, from: UInt64(from), count: count)]) }
    static func json(_ o: [String: Any]) -> Body { Body(type: "application/json; charset=utf-8", pieces: [.data(try! JSONSerialization.data(withJSONObject: o))]) }
    static func form(_ fields: [(String, String?)]) -> Body {
        let s = fields.compactMap { k, v in v.flatMap { $0.isEmpty ? nil : "\(k.encoded)=\($0.encoded)" } }.joined(separator: "&")
        return Body(type: "application/x-www-form-urlencoded", pieces: [.data(Data(s.utf8))])
    }
    static func parts(_ fields: [(String, String)], file: (field: String, name: String, body: Body)) -> Body {
        let edge = "post-timetable-\(newId())"
        var head = fields.reduce(into: "") { $0 += "--\(edge)\r\nContent-Disposition: form-data; name=\"\($1.0)\"\r\n\r\n\($1.1)\r\n" }
        head += "--\(edge)\r\nContent-Disposition: form-data; name=\"\(file.field)\"; filename=\"\(file.name)\"\r\nContent-Type: \(file.body.type ?? "application/octet-stream")\r\n\r\n"
        return Body(type: "multipart/form-data; boundary=\(edge)", pieces: [.data(Data(head.utf8))] + file.body.pieces + [.data(Data("\r\n--\(edge)--\r\n".utf8))])
    }
}

extension String {
    var encoded: String {
        var ok = CharacterSet.alphanumerics.intersection(CharacterSet(charactersIn: Unicode.Scalar(0)..<Unicode.Scalar(128)))
        ok.insert(charactersIn: "-._~")
        return addingPercentEncoding(withAllowedCharacters: ok) ?? self
    }
}

struct Reply: Sendable {
    let status: Int
    let headers: [String: String]
    let body: JSON
    var ok: Bool { (200..<300).contains(status) }
}

/// Runs one request. Its body can be sent only once, so the system can never quietly send it again.
private final class Sender: NSObject, URLSessionDataDelegate, @unchecked Sendable {
    enum Outcome { case answer(HTTPURLResponse, Data), broken(sent: Bool), file(String) }
    private let guarded = NSLock()
    private var states: [Int: State] = [:]
    private final class State: @unchecked Sendable { let body: Body; let done: (Outcome) -> Void; var handed = false, sent = true, data = Data(), fileProblem: String?; init(_ b: Body, _ d: @escaping (Outcome) -> Void) { body = b; done = d } }
    private func state(_ t: URLSessionTask) -> State? { guarded.withLock { states[t.taskIdentifier] } }

    func run(_ session: URLSession, _ request: URLRequest, _ body: Body?) async -> Outcome {
        await withCheckedContinuation { c in
            let task = body == nil ? session.dataTask(with: request) : session.uploadTask(withStreamedRequest: request)
            guarded.withLock { states[task.taskIdentifier] = State(body ?? .nothing) { c.resume(returning: $0) } }
            task.resume()
        }
    }

    func urlSession(_ session: URLSession, task: URLSessionTask, needNewBodyStream give: @escaping @Sendable (InputStream?) -> Void) {
        guard let s = state(task) else { return give(nil) }
        // Asked for a second time: the system wants to send it again. It mustn't.
        if guarded.withLock({ defer { s.handed = true }; return s.handed }) { give(nil); task.cancel(); return }
        if s.body.pieces.count <= 1, case .data(let d)? = s.body.pieces.first ?? .data(Data()) { return give(InputStream(data: d)) }
        var input: InputStream?, output: OutputStream?
        Stream.getBoundStreams(withBufferSize: 1 << 18, inputStream: &input, outputStream: &output)
        guard let input, let output else { return give(nil) }
        nonisolated(unsafe) let to = output
        let thread = Thread { [self] in
            to.open()
            if let problem = Self.pour(s.body, into: to) { guarded.withLock { s.fileProblem = problem }; task.cancel() }
            to.close()
        }
        thread.start()
        give(input)
    }

    /// Returns what was wrong with a file. A closed connection isn't a file problem.
    private static func pour(_ body: Body, into to: OutputStream) -> String? {
        func write(_ d: Data) -> Bool {
            d.withUnsafeBytes { raw in
                guard let base = raw.bindMemory(to: UInt8.self).baseAddress else { return true }
                var at = 0
                while at < raw.count { let n = to.write(base + at, maxLength: raw.count - at); if n <= 0 { return false }; at += n }
                return true
            }
        }
        for piece in body.pieces {
            switch piece {
            case .data(let d): if !write(d) { return nil }
            case .file(let url, let from, let count):
                do {
                    let h = try FileHandle(forReadingFrom: url); defer { try? h.close() }
                    try h.seek(toOffset: from)
                    var left = count
                    while left > 0 {
                        guard let d = try autoreleasepool(invoking: { try h.read(upToCount: Int(min(left, 1 << 18))) }), !d.isEmpty else { return "The file changed while it was being sent." }
                        if !write(d) { return nil }
                        left -= Int64(d.count)
                    }
                } catch { return error.localizedDescription }
            }
        }
        return nil
    }

    func urlSession(_ session: URLSession, dataTask: URLSessionDataTask, didReceive data: Data) { if let s = state(dataTask) { guarded.withLock { s.data.append(data) } } }
    func urlSession(_ session: URLSession, task: URLSessionTask, willPerformHTTPRedirection r: HTTPURLResponse, newRequest: URLRequest, completionHandler: @escaping @Sendable (URLRequest?) -> Void) { completionHandler(nil) }
    func urlSession(_ session: URLSession, task: URLSessionTask, didFinishCollecting metrics: URLSessionTaskMetrics) {
        // Without a start time for the request itself, the connection was never made.
        if let s = state(task) { guarded.withLock { s.sent = metrics.transactionMetrics.isEmpty || metrics.transactionMetrics.contains { $0.requestStartDate != nil } } }
    }
    func urlSession(_ session: URLSession, task: URLSessionTask, didCompleteWithError error: (any Error)?) {
        guard let s = guarded.withLock({ states.removeValue(forKey: task.taskIdentifier) }) else { return }
        if let p = s.fileProblem { s.done(.file(p)) }
        else if error == nil, let r = task.response as? HTTPURLResponse { s.done(.answer(r, s.data)) }
        else { s.done(.broken(sent: s.sent)) }
    }
}

/// Every failure becomes a PublishError that says whether trying again is safe, so nothing is posted twice.
enum Web {
    private static let sender = Sender()
    private static func session(_ d: URLSessionDelegate?, timeout: TimeInterval = 600) -> URLSession {
        let c = URLSessionConfiguration.ephemeral
        c.urlCache = nil; c.httpCookieStorage = nil; c.httpShouldSetCookies = false; c.waitsForConnectivity = false
        c.timeoutIntervalForRequest = timeout; c.httpAdditionalHeaders = ["User-Agent": "PostTimetable/1.0"]
        return URLSession(configuration: c, delegate: d, delegateQueue: nil)
    }
    private static let normal = session(sender)
    private static let quick = session(nil, timeout: 6)

    /// - Parameters:
    ///   - final: This request makes the post public. If the connection drops here, nobody can know whether it worked.
    ///   - warn: What to say in that case.
    static func send(_ p: Platform, _ method: String, _ url: String, _ body: Body? = nil, bearer: String? = nil, headers: [String: String] = [:], final: Bool = false, warn: String? = nil) async throws -> Reply {
        guard let u = URL(string: url) else { throw PublishError("\(p.title) gave an address that can't be used.") }
        var r = URLRequest(url: u)
        r.httpMethod = method
        if let body { r.setValue(body.type, forHTTPHeaderField: "Content-Type"); r.setValue("\(body.length)", forHTTPHeaderField: "Content-Length") }
        if let bearer { r.setValue("Bearer \(bearer)", forHTTPHeaderField: "Authorization") }
        for (k, v) in headers { r.setValue(v, forHTTPHeaderField: k) }
        let outcome: Sender.Outcome
        if final {
            // The request that publishes gets a connection of its own, never one that may have gone stale.
            let own = Sender(), s = session(own)
            outcome = await own.run(s, r, body)
            s.finishTasksAndInvalidate()
        } else { outcome = await sender.run(normal, r, body) }
        switch outcome {
        case .answer(let a, let data):
            let h = Dictionary(a.allHeaderFields.compactMap { k, v in (k as? String).map { ($0.lowercased(), "\(v)") } }, uniquingKeysWith: { $1 })
            return Reply(status: a.statusCode, headers: h, body: JSON(data: data))
        case .file(let problem): throw PublishError("A file in this post can't be opened: \(problem)") // The platform never got all of it, so nothing was published.
        case .broken(let sent):
            if final && sent { throw PublishError(warn ?? unsure(p.title)) }
            throw PublishError("Couldn't reach \(p.title). Check the internet connection.", retry: true)
        }
    }

    @discardableResult
    static func call(_ p: Platform, _ method: String, _ url: String, _ body: Body? = nil, bearer: String? = nil, headers: [String: String] = [:], final: Bool = false, warn: String? = nil) async throws -> JSON {
        let r = try await send(p, method, url, body, bearer: bearer, headers: headers, final: final, warn: warn)
        if final && r.ok && r.body.isEmpty { throw PublishError(warn ?? unsure(p.title)) }
        if r.ok && !r.body["error"].exists { return r.body }
        throw explain(p, r, final: final, warn: warn)
    }

    private static func unsure(_ name: String) -> String { "The connection dropped while \(name) was publishing. Look on \(name) first, and only try again if the post isn't there." }

    static func explain(_ p: Platform, _ r: Reply, final: Bool = false, warn: String? = nil) -> PublishError {
        let name = p.title, status = r.status, body = r.body, error = body["error"]
        let message = error["message"].text
        switch p {
        case .instagram, .facebook:
            switch error["code"].int {
            case 190: return PublishError("\(name) no longer accepts the saved sign-in. Reconnect it in Accounts.", reconnect: true)
            case 4, 17, 32, 613: return PublishError("\(name) says you've hit its posting limit for now.", retry: true)
            case 10, 200: return PublishError("\(name) refused permission: \(message ?? "no reason given"). Make a new token with every permission ticked, then reconnect.", reconnect: true)
            default: break
            }
            if final && status >= 500 { return PublishError(warn ?? unsure(name)) }
            let said = error["error_user_msg"].text ?? message ?? body["debug_info"]["message"].text ?? "error \(status)"
            return PublishError("\(name) said: \(said)", retry: error["is_transient"].text == "true" || status >= 500)
        case .youtube:
            if error.text == "invalid_grant" { return PublishError("The Google sign-in has expired. Reconnect YouTube in Accounts. If this happens every week, your Google project is still in \"Testing\".", reconnect: true) }
            if ["quotaExceeded", "uploadLimitExceeded"].contains(error["errors"].first["reason"].text) { return PublishError("YouTube's daily upload limit is used up. Move this post to tomorrow.") }
            let said = message ?? body["error_description"].text ?? "error \(status)"
            return PublishError("YouTube said: \(said.replacingOccurrences(of: "<[^>]+>", with: "", options: .regularExpression))", retry: status >= 500 || status == 429, reconnect: status == 401)
        case .x:
            if status == 402 { return PublishError("Your X developer account is out of credits. Add credits at console.x.com, then try again.") }
            if status == 401 || error.text == "invalid_request" || error.text == "invalid_grant" { return PublishError("X no longer accepts the saved sign-in. Reconnect it in Accounts.", reconnect: true) }
            if final && status >= 500 { return PublishError(warn ?? unsure(name)) }
            let said = body["detail"].text ?? body["errors"].first["message"].text ?? body["title"].text ?? body["error_description"].text ?? "error \(status)"
            return PublishError("X said: \(said)", retry: status >= 500 || status == 429)
        }
    }

    static func status(_ url: String) async -> Int? { ((try? await quick.data(from: URL(string: url)!))?.1 as? HTTPURLResponse)?.statusCode }
}

/// Is this Mac online? Only asked when a post needs sending.
@MainActor public final class Connectivity {
    private var last: Bool?
    private var at: Int64 = 0
    private var checking: Task<Bool, Never>?
    private let changed: () -> Void
    init(changed: @escaping () -> Void) { self.changed = changed }
    public var isOffline: Bool { last == false }

    private static func probe() async -> Bool {
        if let p = Endpoints.probe { return (await Web.status(p)).map { $0 < 300 } ?? false }
        // Wi-Fi sign-in pages answer too, so the first test looks for one exact reply.
        if await Web.status("https://www.gstatic.com/generate_204") == 204 { return true }
        if await Web.status("https://graph.facebook.com/") != nil { return true }
        return await Web.status("https://api.x.com/") != nil
    }

    func check() async -> Bool {
        if let checking { return await checking.value }
        let t = Task { () -> Bool in
            let ok = await Self.probe()
            let different = last != ok
            last = ok; at = Clock.now(); checking = nil
            if different { changed() }
            return ok
        }
        checking = t
        return await t.value
    }

    /// The Mac just woke up, connected or disconnected, so the last answer is out of date.
    public func forget() { at = 0 }

    /// True or false when known, nil while finding out. `onAnswer` runs once it is known.
    func online(_ onAnswer: @escaping () -> Void) -> Bool? {
        if let last, Clock.now() - at < Clock.scaled(last ? 30_000 : 10_000) { return last }
        if checking == nil { Task { _ = await check(); onAnswer() } }
        return last == false ? false : nil
    }

    func untilOnline() async { while !(await check()) { await Clock.sleep(Clock.scaled(10_000)) } }
}
