// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import Security
import XCTest

@testable import Purlis

/// **What the phone keeps of a pairing, and how it ends one that did not pair** (#9911, ADR 0136
/// §8). Each test keeps under a Keychain service of its own. The Secure Enclave and the unlock
/// are tried on a real iPhone (`TRIAL.md`): a simulator has neither.
final class PairingTests: XCTestCase {
    private var keys = Keys()

    override func setUp() {
        super.setUp()
        let suite = "dev.purlis.phone.tests"
        UserDefaults().removePersistentDomain(forName: suite)
        keys = Keys(
            service: "dev.purlis.phone.pairing.tests", label: "purlis pairing tests",
            defaults: UserDefaults(suiteName: suite)!)
        wipeAll()
    }

    override func tearDown() {
        wipeAll()
        super.tearDown()
    }

    private func wipeAll() {
        SecItemDelete(
            [
                kSecClass as String: kSecClassGenericPassword,
                kSecAttrService as String: keys.service,
            ] as CFDictionary)
    }

    private func home(_ id: String) -> PinnedHome {
        PinnedHome(home: id, key: Data(repeating: 9, count: 32), address: "127.0.0.1", port: 9)
    }

    /// A pairing code's text, as the computer draws it, for the computer at `address`.
    private func scanned(at address: String = "127.0.0.1", port: UInt16 = 9) -> String {
        func url(_ bytes: Data) -> String {
            bytes.base64EncodedString().replacingOccurrences(of: "+", with: "-")
                .replacingOccurrences(of: "/", with: "_").replacingOccurrences(of: "=", with: "")
        }
        return "PURLIS-PAIR-1:\(url(Data(repeating: 7, count: 16)));01J9HME0000000000000000000;"
            + "\(url(Data(repeating: 9, count: 32)));\(address);\(port)"
    }

    func testEachHomeGetsItsOwnKeys() throws {
        let first = keys.makeLinkKey()
        let second = keys.makeLinkKey()
        XCTAssertEqual(first.count, 32)
        XCTAssertNotEqual(first, second)
        try keys.keepLinkKey(first, for: "A")
        try keys.keepLinkKey(second, for: "B")
        XCTAssertEqual(keys.linkKey(for: "A"), first)
        XCTAssertEqual(keys.linkKey(for: "B"), second)
        keys.forget("A")
        XCTAssertNil(keys.linkKey(for: "A"))
        XCTAssertEqual(keys.linkKey(for: "B"), second, "forgetting one computer kept another's key")
    }

    func testTheLinkKeyIsThisDeviceOnlyAndNotSynced() throws {
        try keys.keepLinkKey(keys.makeLinkKey(), for: "A")
        var found: CFTypeRef?
        let status = SecItemCopyMatching(
            [
                kSecClass as String: kSecClassGenericPassword,
                kSecAttrService as String: keys.service,
                kSecAttrAccount as String: "A/link",
                kSecAttrSynchronizable as String: kSecAttrSynchronizableAny,
                kSecReturnAttributes as String: true,
            ] as CFDictionary, &found)
        XCTAssertEqual(status, errSecSuccess)
        let attributes = try XCTUnwrap(found as? [String: Any])
        XCTAssertEqual(
            attributes[kSecAttrAccessible as String] as? String,
            kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly as String)
        XCTAssertFalse(
            (attributes[kSecAttrSynchronizable as String] as? NSNumber)?.boolValue ?? false,
            "the link key is synced to the person's other devices")
    }

    @MainActor
    func testAPinnedHomeReadsBackAsItWasKeptAndOnlyOnceAComputerPairedIsItShown() throws {
        var pinned = home("A")
        try keys.pin(pinned)
        XCTAssertEqual(keys.homes(), [pinned])
        XCTAssertTrue(Pairer(keys: keys).paired().isEmpty, "a computer still pairing is shown")
        pinned.device = "01JPHONE"
        pinned.pairedAt = Date(timeIntervalSince1970: 1_780_000_000)
        try keys.pin(pinned)
        XCTAssertEqual(keys.homes(), [pinned])
        let shown = Pairer(keys: keys).paired()
        XCTAssertEqual(shown.count, 1)
        XCTAssertEqual(shown.first?["address"] as? String, "127.0.0.1")
        XCTAssertNil(shown.first?["key"], "a key reached the page")
    }

    func testAReinstallWipesWhatAnOldInstallLeft() throws {
        try keys.pin(home("A"))
        try keys.keepLinkKey(keys.makeLinkKey(), for: "A")
        keys.wipeWhatAnOldInstallLeft()
        XCTAssertTrue(keys.homes().isEmpty)
        XCTAssertNil(keys.linkKey(for: "A"))
        // Once marked, a later start of the same install keeps what it has.
        try keys.pin(home("B"))
        keys.wipeWhatAnOldInstallLeft()
        XCTAssertEqual(keys.homes().map(\.home), ["B"])
    }

    func testRustReadsTheCodeAndKeepsItSaysWhatTheComputerIsAndATextIsRefused() throws {
        XCTAssertThrowsError(try Pairing(scanned: "https://example.com", linkKey: keys.makeLinkKey()))
        let pairing = try Pairing(scanned: scanned(), linkKey: keys.makeLinkKey())
        let home = pairing.home()
        XCTAssertEqual(home.home, "01J9HME0000000000000000000")
        XCTAssertEqual(home.address, "127.0.0.1")
        XCTAssertEqual(home.key, Data(repeating: 9, count: 32))
        let request = String(decoding: pairing.opening(), as: UTF8.self)
        XCTAssertTrue(request.hasPrefix("GET /purlis HTTP/1.1\r\n"), request)
    }

    func testAnExpiredOrUsedCodeIsToldAsSuch() throws {
        for (status, expired) in [("410 Gone", true), ("409 Conflict", false)] {
            let pairing = try Pairing(scanned: scanned(), linkKey: keys.makeLinkKey())
            let step = pairing.heard(
                bytes: Data("HTTP/1.1 \(status)\r\nContent-Length: 0\r\n\r\n".utf8))
            XCTAssertTrue(step.send.isEmpty)
            switch step.events.first {
            case .ended(why: .codeExpired): XCTAssertTrue(expired, status)
            case .ended(why: .codeUsed): XCTAssertFalse(expired, status)
            default: XCTFail("\(status): \(step.events)")
            }
        }
    }

    @MainActor
    func testAPairingThatDoesNotPairLeavesNoKeysBehind() async {
        let pairer = Pairer(keys: keys)
        let outcome = await pairer.pair(scanned: scanned(at: "127.0.0.1", port: 9))
        if case .paired = outcome { XCTFail("paired with nothing listening") }
        XCTAssertTrue(keys.homes().isEmpty, "\(outcome) left \(keys.homes())")
        XCTAssertNil(keys.linkKey(for: "01J9HME0000000000000000000"))
        let refused = await pairer.pair(scanned: "not a code")
        XCTAssertEqual(refused, .ended("not_a_code", said: nil))
    }
}
