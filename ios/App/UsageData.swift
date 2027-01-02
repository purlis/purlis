// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import Foundation
import UIKit

/// **This iPhone's own Usage data** (#10713, spec #10702; ADR 0083 as amended 2027-01-01). Rust
/// (`PhoneUsageData`, over the crate the computer uses too) decides what is kept, what is due and what
/// the bytes are. Here is what it is handed: a folder, the app's version, and the system's HTTP
/// client.
///
/// - **The answer is this phone's alone.** Nothing of it is sent to the computer or heard from it,
///   and it all works with no computer in reach.
/// - **It looks for a send that is due while the app is in front**: as it comes there, then every
///   ten minutes. Nothing is sent from behind other apps, so what is due leaves as the person next
///   opens purlis.
/// - **Its files are in no backup**: a phone restored from one would carry the same ID as the phone
///   it was made of.
@MainActor
final class UsageDataHere {
    static let shared = UsageDataHere()

    /// None where the app has no folder to keep it in: then it asks nothing and keeps nothing.
    private let data: PhoneUsageDataProtocol?
    private let carrier: UsageCarrier
    private(set) var ticking: Timer?
    /// One at a time and off the main thread: each reads and writes files.
    private let files = DispatchQueue(label: "dev.purlis.phone.usage-data", qos: .utility)
    /// A send's own, so that an answer given while one is under way is kept at once.
    private let sends = DispatchQueue(label: "dev.purlis.phone.usage-data.sends", qos: .utility)

    init(
        data: PhoneUsageDataProtocol? = UsageDataHere.opened(),
        carrier: UsageCarrier = SystemCarrier(),
        center: NotificationCenter = .default
    ) {
        self.data = data
        self.carrier = carrier
        center.addObserver(
            forName: UIApplication.didEnterBackgroundNotification, object: nil, queue: .main
        ) { [weak self] _ in
            MainActor.assumeIsolated { self?.stop() }
        }
        center.addObserver(
            forName: UIApplication.willEnterForegroundNotification, object: nil, queue: .main
        ) { [weak self] _ in
            MainActor.assumeIsolated { self?.start() }
        }
    }

    /// Usage data as this app keeps it, in a build that says whether it is a release.
    nonisolated static func opened() -> PhoneUsageDataProtocol? {
        guard let folder = try? folder() else { return nil }
        let version = Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString")
        return PhoneUsageData(
            folder: folder.path, version: version as? String ?? "",
            osVersion: UInt16(exactly: ProcessInfo.processInfo.operatingSystemVersion.majorVersion),
            isRelease: isRelease)
    }

    /// Said by the project's Release configuration alone, so a build that says nothing is none.
    #if PURLIS_RELEASE
        nonisolated static let isRelease = true
    #else
        nonisolated static let isRelease = false
    #endif

    /// Its folder, made where it is not there, under `parent`: Application Support, unless a test
    /// says. It is kept out of every backup, and none is answered where that can't be promised.
    nonisolated static func folder(under parent: URL? = nil) throws -> URL {
        let parent =
            try parent
            ?? FileManager.default.url(
                for: .applicationSupportDirectory, in: .userDomainMask, appropriateFor: nil,
                create: true)
        var folder = parent.appendingPathComponent("usage-data", isDirectory: true)
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        var kept = URLResourceValues()
        kept.isExcludedFromBackup = true
        try folder.setResourceValues(kept)
        return folder
    }

    // MARK: Sending

    /// Looks for a send that is due now, and again for as long as the app is in front.
    func start() {
        guard ticking == nil, data != nil else { return }
        look()
        let every = TimeInterval(lookEverySeconds())
        ticking = Timer.scheduledTimer(withTimeInterval: every, repeats: true) { [weak self] _ in
            MainActor.assumeIsolated { self?.look() }
        }
    }

    func stop() {
        ticking?.invalidate()
        ticking = nil
    }

    private func look() {
        guard let data else { return }
        let carrier = carrier
        sends.async { data.sendDue(carrier: carrier) }
    }

    // MARK: What the person did

    /// Counted under a standing yes alone, which Rust looks at: without one, nothing is kept of it.
    func told(_ did: Did) {
        tell { $0.told(did: did) }
    }

    func lookedAtChanges(_ what: String) {
        tell { $0.lookedAtChanges(what: what) }
    }

    func gotStuck(screen: String, stuck: String) {
        tell { $0.gotStuck(screen: screen, stuck: stuck) }
    }

    private func tell(_ what: @escaping (PhoneUsageDataProtocol) -> Void) {
        guard let data else { return }
        files.async { what(data) }
    }

    // MARK: What the page asks

    /// What this phone holds of it, as the page reads it in JSON, or why it can't be read.
    func standing() async -> Result<String, UsageDataError> {
        await asked { try $0.standing() }
    }

    /// Keeps the person's answer, and answers what a no deleted, in JSON, or why it was not kept.
    func answer(_ yes: Bool) async -> Result<String, UsageDataError> {
        await asked { try $0.answer(yes: yes) }
    }

    private func asked(
        _ what: @escaping (PhoneUsageDataProtocol) throws -> String
    ) async -> Result<String, UsageDataError> {
        guard let data else {
            return .failure(.Failed(why: "purlis has no folder for usage data on this iPhone."))
        }
        return await withCheckedContinuation { continuation in
            files.async {
                do {
                    continuation.resume(returning: .success(try what(data)))
                } catch let why as UsageDataError {
                    continuation.resume(returning: .failure(why))
                } catch {
                    continuation.resume(
                        returning: .failure(.Failed(why: error.localizedDescription)))
                }
            }
        }
    }
}

/// **Carries one send with the system's HTTP client**, and nothing but what Rust made: no cookie, no
/// cache, no credential, and no language or system version of this phone's beside it. It goes to the
/// address it names alone: a redirect is not followed, and its status is the answer.
final class SystemCarrier: NSObject, UsageCarrier, URLSessionTaskDelegate, @unchecked Sendable {
    /// How long a send may take.
    private static let within: TimeInterval = 30

    private let protocols: [AnyClass]?

    /// `protocols` take the place of the network in a test.
    init(protocols: [AnyClass]? = nil) {
        self.protocols = protocols
    }

    /// It waits for the answer, so it is called off the main thread.
    func carry(request: UsageRequest) -> UInt16? {
        guard let url = URL(string: request.url) else { return nil }
        var asked = URLRequest(url: url)
        asked.httpMethod = "POST"
        asked.httpBody = Data(request.body.utf8)
        // What the system would say by itself names the phone's languages and its system.
        asked.setValue("en", forHTTPHeaderField: "Accept-Language")
        asked.setValue("purlis", forHTTPHeaderField: "User-Agent")
        for header in request.headers {
            asked.setValue(header.value, forHTTPHeaderField: header.name)
        }
        let session = URLSession(configuration: settings(), delegate: self, delegateQueue: nil)
        defer { session.finishTasksAndInvalidate() }
        let answered = DispatchSemaphore(value: 0)
        let status = Status()
        session.dataTask(with: asked) { _, answer, _ in
            status.code = (answer as? HTTPURLResponse).flatMap { UInt16(exactly: $0.statusCode) }
            answered.signal()
        }.resume()
        answered.wait()
        return status.code
    }

    private func settings() -> URLSessionConfiguration {
        let settings = URLSessionConfiguration.ephemeral
        settings.httpCookieStorage = nil
        settings.httpShouldSetCookies = false
        settings.urlCache = nil
        settings.urlCredentialStorage = nil
        settings.timeoutIntervalForRequest = Self.within
        settings.timeoutIntervalForResource = Self.within
        if let protocols { settings.protocolClasses = protocols }
        return settings
    }

    func urlSession(
        _ session: URLSession, task: URLSessionTask,
        willPerformHTTPRedirection response: HTTPURLResponse, newRequest request: URLRequest,
        completionHandler: @escaping (URLRequest?) -> Void
    ) {
        completionHandler(nil)
    }

    /// Written once, before the wait for it ends.
    private final class Status: @unchecked Sendable {
        var code: UInt16?
    }
}
