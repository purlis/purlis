// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import UIKit
import WebKit
import XCTest

@testable import Purlis

/// **This iPhone's own Usage data, as the app hosts it** (#10713): when it looks for a send, what
/// the system's HTTP client adds to one, where it is kept, and what the privacy manifest says of it.
/// What is kept and sent is Rust's, tested in `bridge/`. Nothing here reaches the network.
@MainActor
final class UsageDataTests: XCTestCase {
    /// Stands in for Rust's: it keeps what it was told and asked.
    private final class Told: PhoneUsageDataProtocol, @unchecked Sendable {
        private let lock = NSLock()
        private var held: [String] = []
        var refuses: String?
        var said: [String] { lock.withLock { held } }
        private func keep(_ one: String) { lock.withLock { held.append(one) } }

        func standing() throws -> String {
            if let refuses { throw UsageDataError.Failed(why: refuses) }
            return "{}"
        }
        func answer(yes: Bool) throws -> String {
            if let refuses { throw UsageDataError.Failed(why: refuses) }
            keep("answer \(yes)")
            return "{}"
        }
        func told(did: Did) { keep("told") }
        func lookedAtChanges(what: String) { keep("changes \(what)") }
        func gotStuck(screen: String, stuck: String) { keep("\(screen) \(stuck)") }
        func sendDue(carrier: UsageCarrier) { keep("look") }
    }

    private func until(_ what: String, _ holds: @escaping () -> Bool) async {
        for _ in 0..<200 where !holds() { try? await Task.sleep(nanoseconds: 25_000_000) }
        XCTAssertTrue(holds(), what)
    }

    func testItLooksForADueSendAsItStartsAndAsTheAppComesBack() async {
        let (told, center) = (Told(), NotificationCenter())
        let here = UsageDataHere(data: told, center: center)
        here.start()
        await until("it looks as it starts") { told.said == ["look"] }
        XCTAssertNotNil(here.ticking)

        center.post(name: UIApplication.didEnterBackgroundNotification, object: nil)
        XCTAssertNil(here.ticking, "nothing is sent from behind other apps")

        center.post(name: UIApplication.willEnterForegroundNotification, object: nil)
        await until("it looks again in front") { told.said == ["look", "look"] }
        XCTAssertNotNil(here.ticking)
        here.stop()
    }

    func testWhatThePersonDidIsToldInOrder() async {
        let told = Told()
        let here = UsageDataHere(data: told, center: NotificationCenter())
        here.told(.acted)
        here.lookedAtChanges("p1 footer")
        here.gotStuck(screen: "start_chat", stuck: "left_unfinished")
        await until("all three are told") {
            told.said == ["told", "changes p1 footer", "start_chat left_unfinished"]
        }
    }

    func testAnAnswerThatWasNotKeptSaysWhy() async {
        let told = Told()
        told.refuses = "The disk is full."
        let here = UsageDataHere(data: told, center: NotificationCenter())
        let answered = await here.answer(false)
        XCTAssertEqual(answered, .failure(.Failed(why: "The disk is full.")))
        XCTAssertEqual(told.said, [])
    }

    /// The app under test is a debug build with no key: it asks nothing and takes no yes.
    func testThisBuildHasNobodyToSendTo() async throws {
        let (said, refused) = await Bridge.answer(["ask": "usage_data"], presenter: nil)
        XCTAssertNil(refused)
        let json = try XCTUnwrap(said as? String)
        let standing = try XCTUnwrap(
            JSONSerialization.jsonObject(with: Data(json.utf8)) as? [String: Any])
        XCTAssertEqual(standing["sends"] as? String, "no_recipient")
        XCTAssertTrue(standing["question"] is NSNull)
        let yes = await Bridge.answer(["ask": "usage_data_answer", "yes": true], presenter: nil)
        XCTAssertNil(yes.0)
        XCTAssertNotNil(yes.1)
    }

    func testItsFolderIsInNoBackup() throws {
        let parent = FileManager.default.temporaryDirectory
            .appendingPathComponent(UUID().uuidString, isDirectory: true)
        defer { try? FileManager.default.removeItem(at: parent) }
        // Made, and then found there as the app opens again.
        for _ in 0..<2 {
            let folder = try UsageDataHere.folder(under: parent)
            let fresh = URL(fileURLWithPath: folder.path, isDirectory: true)
            let kept = try fresh.resourceValues(forKeys: [.isExcludedFromBackupKey])
            XCTAssertEqual(kept.isExcludedFromBackup, true)
        }
    }

    // MARK: The system's HTTP client

    /// Takes the network's place: it keeps each request and answers as it was told to.
    private final class Service: URLProtocol {
        nonisolated(unsafe) static var status: Int?
        nonisolated(unsafe) static var headers: [String: String] = [:]
        nonisolated(unsafe) static var asked: [URLRequest] = []
        nonisolated(unsafe) static var bodies: [Data] = []

        override class func canInit(with request: URLRequest) -> Bool { true }
        override class func canonicalRequest(for request: URLRequest) -> URLRequest { request }
        override func stopLoading() {}
        override func startLoading() {
            Self.asked.append(request)
            Self.bodies.append(request.httpBodyStream.map(Self.read) ?? request.httpBody ?? Data())
            guard let status = Self.status, let url = request.url,
                let answer = HTTPURLResponse(
                    url: url, statusCode: status, httpVersion: "HTTP/1.1",
                    headerFields: Self.headers)
            else {
                client?.urlProtocol(self, didFailWithError: URLError(.notConnectedToInternet))
                return
            }
            if let to = Self.headers["Location"].flatMap(URL.init(string:)) {
                client?.urlProtocol(
                    self, wasRedirectedTo: URLRequest(url: to), redirectResponse: answer)
            }
            client?.urlProtocol(self, didReceive: answer, cacheStoragePolicy: .notAllowed)
            client?.urlProtocolDidFinishLoading(self)
        }

        private static func read(_ stream: InputStream) -> Data {
            stream.open()
            defer { stream.close() }
            var (all, some) = (Data(), [UInt8](repeating: 0, count: 4096))
            while case let count = stream.read(&some, maxLength: some.count), count > 0 {
                all.append(contentsOf: some[0..<count])
            }
            return all
        }
    }

    private func carried(status: Int?, headers: [String: String] = [:]) async -> UInt16? {
        Service.status = status
        Service.headers = headers
        Service.asked = []
        Service.bodies = []
        let request = UsageRequest(
            url: "https://usage-data.invalid/events",
            headers: [UsageHeader(name: "content-type", value: "application/json")],
            body: "{\"made\":\"up\"}")
        let carrier = SystemCarrier(protocols: [Service.self])
        return await Task.detached { carrier.carry(request: request) }.value
    }

    func testASendIsTheBytesRustMadeAndSaysNothingMoreOfThePhone() async throws {
        let status = await carried(status: 200)
        XCTAssertEqual(status, 200)
        XCTAssertEqual(Service.bodies, [Data("{\"made\":\"up\"}".utf8)])
        let asked = try XCTUnwrap(Service.asked.first)
        XCTAssertEqual(asked.httpMethod, "POST")
        XCTAssertEqual(asked.url?.absoluteString, "https://usage-data.invalid/events")
        XCTAssertEqual(asked.value(forHTTPHeaderField: "Content-Type"), "application/json")
        XCTAssertEqual(asked.value(forHTTPHeaderField: "User-Agent"), "purlis")
        XCTAssertEqual(asked.value(forHTTPHeaderField: "Accept-Language"), "en")
        XCTAssertNil(asked.value(forHTTPHeaderField: "Cookie"))
    }

    func testNoAnswerIsToldAsNone() async {
        let status = await carried(status: nil)
        XCTAssertNil(status)
    }

    func testARedirectIsNotFollowed() async {
        _ = await carried(status: 307, headers: ["Location": "https://elsewhere.invalid/"])
        XCTAssertEqual(
            Service.asked.compactMap { $0.url?.host }, ["usage-data.invalid"],
            "what is sent goes to the address it names alone")
    }

    // MARK: What is said of it

    /// What the App Store's answers say too (`docs/phone-app-store.md`).
    func testThePrivacyManifestDeclaresItAsNotLinkedAndNotForTracking() throws {
        let file = try XCTUnwrap(
            Bundle.main.url(forResource: "PrivacyInfo", withExtension: "xcprivacy"))
        let manifest = try XCTUnwrap(
            PropertyListSerialization.propertyList(from: Data(contentsOf: file), format: nil)
                as? [String: Any])
        XCTAssertEqual(manifest["NSPrivacyTracking"] as? Bool, false)
        XCTAssertEqual(manifest["NSPrivacyTrackingDomains"] as? [String], [])
        let collected = try XCTUnwrap(
            manifest["NSPrivacyCollectedDataTypes"] as? [[String: Any]])
        XCTAssertEqual(
            collected.compactMap { $0["NSPrivacyCollectedDataType"] as? String },
            ["NSPrivacyCollectedDataTypeProductInteraction", "NSPrivacyCollectedDataTypeDeviceID"])
        for one in collected {
            XCTAssertEqual(one["NSPrivacyCollectedDataTypeLinked"] as? Bool, false)
            XCTAssertEqual(one["NSPrivacyCollectedDataTypeTracking"] as? Bool, false)
            XCTAssertEqual(
                one["NSPrivacyCollectedDataTypePurposes"] as? [String],
                ["NSPrivacyCollectedDataTypePurposeAnalytics"])
        }
    }

    /// The page copies an ID with the web's own clipboard, which a page has only where the system
    /// takes its address as a secure one.
    func testThePageHasAClipboardUnderTheAppsOwnScheme() async throws {
        let configuration = WKWebViewConfiguration()
        configuration.setURLSchemeHandler(BundleFiles(), forURLScheme: BundleFiles.scheme)
        configuration.websiteDataStore = .nonPersistent()
        let view = WKWebView(frame: .zero, configuration: configuration)
        view.load(URLRequest(url: URL(string: BundleFiles.home)!))
        var has = false
        for _ in 0..<200 where !has {
            try await Task.sleep(nanoseconds: 50_000_000)
            let here = "location.protocol === '\(BundleFiles.scheme):'"
            let said = try? await view.evaluateJavaScript(
                "\(here) && typeof navigator.clipboard?.writeText === 'function'")
            has = said as? Bool ?? false
        }
        XCTAssertTrue(has, "the page has no clipboard")
    }
}
