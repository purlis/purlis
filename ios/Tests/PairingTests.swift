// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import CryptoKit
import LocalAuthentication
import Security
import XCTest

@testable import Purlis

/// Keys made in software, where the tests' simulator has no Secure Enclave. `fails` makes none.
final class SoftwareEnclave: Enclave {
    private var made: [Data: P256.Signing.PrivateKey] = [:]
    var fails = false
    /// Refuses to forget a key.
    var keeps = false
    /// Why a key that approves can't sign, where it can't.
    var failsToSign: OSStatus?
    /// What each signature by a key that approves was made with.
    private(set) var unlocks: [LAContext] = []

    func make(_ kind: Keys.Kind, tag: Data, label: String) throws {
        if fails { throw Keys.Failure.refused(errSecNotAvailable) }
        made[tag] = P256.Signing.PrivateKey()
    }

    func publicKey(tag: Data) throws -> Data {
        guard let key = made[tag] else { throw Keys.Failure.refused(errSecItemNotFound) }
        return key.publicKey.x963Representation
    }

    func sign(_ bytes: Data, tag: Data, unlock: LAContext?) throws -> Data {
        guard let key = made[tag] else { throw Keys.Failure.refused(errSecItemNotFound) }
        if let unlock {
            if let failsToSign { throw Keys.Failure.refused(failsToSign) }
            unlocks.append(unlock)
        }
        return try key.signature(for: bytes).derRepresentation
    }

    @discardableResult
    func forget(tag: Data) -> Bool {
        if keeps { return false }
        made[tag] = nil
        return true
    }
    func forgetAll(label: String) { made.removeAll() }
    var count: Int { made.count }
}

/// **What the phone keeps of a pairing, and how it ends one that did not pair** (#9911, ADR 0136
/// §8). Each test keeps under a Keychain service of its own, with keys made in software: the Secure
/// Enclave and the unlock are tried on a real iPhone (`TRIAL.md`), as a simulator has neither.
final class PairingTests: XCTestCase {
    private var enclave = SoftwareEnclave()
    private var keys = Keys()

    override func setUp() {
        super.setUp()
        let suite = "dev.purlis.phone.tests"
        UserDefaults().removePersistentDomain(forName: suite)
        enclave = SoftwareEnclave()
        keys = Keys(
            service: "dev.purlis.phone.pairing.tests", label: "purlis pairing tests",
            defaults: UserDefaults(suiteName: suite)!, enclave: enclave)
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

    private static let home = "01J9HME0000000000000000000"

    /// A computer this phone is paired with, as a pairing that paired leaves it.
    private func pairedHome() throws -> PinnedHome {
        let id = try keys.makeKeySet(linkKey: keys.makeLinkKey())
        let pinned = PinnedHome(
            home: Self.home, key: Data(repeating: 9, count: 32), address: "192.168.8.23",
            port: 47_810, keys: id, device: "01JPHONE", pairedAt: Date())
        try keys.pinAside(pinned)
        return try keys.pair(pinned)
    }

    /// A pairing code's text, as the computer draws it, for the computer at `address`, whose
    /// public link key is `key`, repeated.
    private func scanned(
        at address: String = "192.168.8.23", port: UInt16 = 47_810, key: UInt8 = 9
    ) -> String {
        func url(_ bytes: Data) -> String {
            bytes.base64EncodedString().replacingOccurrences(of: "+", with: "-")
                .replacingOccurrences(of: "/", with: "_").replacingOccurrences(of: "=", with: "")
        }
        return "PURLIS-PAIR-1:\(url(Data(repeating: 7, count: 16)));\(Self.home);"
            + "\(url(Data(repeating: key, count: 32)));\(address);\(port)"
    }

    func testEachHomeGetsItsOwnKeys() throws {
        let first = keys.makeLinkKey()
        let second = keys.makeLinkKey()
        XCTAssertEqual(first.count, 32)
        XCTAssertNotEqual(first, second)
        let one = try keys.makeKeySet(linkKey: first)
        let other = try keys.makeKeySet(linkKey: second)
        XCTAssertNotEqual(one, other)
        XCTAssertNotEqual(try keys.publicKey(.device, of: one), try keys.publicKey(.device, of: other))
        XCTAssertNotEqual(try keys.publicKey(.device, of: one), try keys.publicKey(.signing, of: one))
        XCTAssertEqual(keys.linkKey(one), first)
        XCTAssertEqual(keys.linkKey(other), second)
    }

    func testTheLinkKeyIsThisDeviceOnlyAndNotSynced() throws {
        let id = try keys.makeKeySet(linkKey: keys.makeLinkKey())
        var found: CFTypeRef?
        let status = SecItemCopyMatching(
            [
                kSecClass as String: kSecClassGenericPassword,
                kSecAttrService as String: keys.service,
                kSecAttrAccount as String: "\(id)/link",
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
    func testAPairedComputerIsShownWithoutAKeyAndRemovingItForgetsItsKeys() throws {
        let pinned = try pairedHome()
        let shown = Pairer(keys: keys).paired()
        XCTAssertEqual(shown.count, 1)
        XCTAssertEqual(shown.first?["address"] as? String, "192.168.8.23")
        XCTAssertNil(shown.first?["key"], "a key reached the page")
        Pairer(keys: keys).unpair(Self.home)
        XCTAssertTrue(keys.homes().isEmpty)
        XCTAssertNil(keys.linkKey(pinned.keys))
        XCTAssertEqual(enclave.count, 0, "removing a pairing left its Secure Enclave keys")
    }

    func testAnswersKeptForADayOutliveTheAppAndGoWithThePairing() throws {
        let pinned = try pairedHome()
        let kept = #"{"home":"01J9HME0000000000000000000","answers":[]}"#
        try keys.keepAnswers(kept, of: pinned.keys)
        XCTAssertEqual(Keys(service: keys.service).keptAnswers(of: pinned.keys), kept)
        keys.forget(Self.home)
        XCTAssertNil(
            keys.keptAnswers(of: pinned.keys), "a removed pairing's answers would still be sent")
    }

    func testAReinstallWipesWhatAnOldInstallLeft() throws {
        _ = try pairedHome()
        keys.wipeWhatAnOldInstallLeft()
        XCTAssertTrue(keys.homes().isEmpty)
        XCTAssertEqual(enclave.count, 0)
        // Once marked, a later start of the same install keeps what it has.
        _ = try pairedHome()
        keys.wipeWhatAnOldInstallLeft()
        XCTAssertEqual(keys.homes().map(\.home), [Self.home])
    }

    func testAPairingARunLeftUnfinishedIsForgottenUnlessThePhoneIntroducedItself() throws {
        let unfinished = PinnedHome(
            home: "A", key: Data(), address: "192.168.8.23", port: 1,
            keys: try keys.makeKeySet(linkKey: keys.makeLinkKey()))
        try keys.pinAside(unfinished)
        var introduced = unfinished
        introduced.home = "B"
        introduced.keys = try keys.makeKeySet(linkKey: keys.makeLinkKey())
        introduced.introduced = true
        try keys.pinAside(introduced)
        keys.forgetUnfinished()
        XCTAssertEqual(keys.aside().map(\.home), ["B"])
        XCTAssertNil(keys.linkKey(unfinished.keys))
        XCTAssertNotNil(keys.linkKey(introduced.keys))
    }

    /// A pairing kept aside for a computer, as one that introduced itself and heard nothing.
    private func introducedAside() throws -> PinnedHome {
        var pinned = PinnedHome(
            home: Self.home, key: Data(repeating: 9, count: 32), address: "192.168.8.23",
            port: 47_810, keys: try keys.makeKeySet(linkKey: keys.makeLinkKey()))
        pinned.introduced = true
        try keys.pinAside(pinned)
        return pinned
    }

    func testAPairingThatPairsForgetsEveryOtherKeptAsideForTheSameComputer() throws {
        let leftOver = try introducedAside()
        let paired = try pairedHome()
        XCTAssertEqual(keys.homes(), [paired])
        XCTAssertTrue(keys.aside().isEmpty, "a pairing kept aside could come back")
        XCTAssertNil(keys.linkKey(leftOver.keys))
    }

    @MainActor
    func testRemovingAPairingForgetsWhatWasKeptAsideForThatComputer() throws {
        _ = try pairedHome()
        let leftOver = try introducedAside()
        Pairer(keys: keys).unpair(Self.home)
        XCTAssertTrue(keys.homes().isEmpty)
        XCTAssertTrue(keys.aside().isEmpty, "a removed pairing could come back")
        XCTAssertNil(keys.linkKey(leftOver.keys))
        XCTAssertEqual(enclave.count, 0)
    }

    func testAPairingKeptAsideNeverTakesThePlaceOfOneThePhoneHas() throws {
        let working = try pairedHome()
        let leftOver = try introducedAside()
        XCTAssertFalse(try keys.promote(leftOver))
        XCTAssertEqual(keys.homes(), [working], "an aside replaced a working pairing")
        XCTAssertTrue(keys.aside().isEmpty)
        XCTAssertNotNil(keys.linkKey(working.keys))
    }

    func testAPairingWithAnotherKeyNeverTakesThePlaceOfOneThePhoneHas() throws {
        let working = try keys.rename(try pairedHome(), to: "Studio Mac")
        var other = working
        other.key = Data(repeating: 8, count: 32)
        other.keys = try keys.makeKeySet(linkKey: keys.makeLinkKey())
        other.name = nil
        try keys.pinAside(other)
        XCTAssertThrowsError(try keys.pair(other))
        XCTAssertEqual(keys.homes(), [working], "a pairing with another key replaced a pairing")
        XCTAssertNotNil(keys.linkKey(working.keys))
        XCTAssertNoThrow(try keys.publicKey(.signing, of: working.keys))
    }

    @MainActor
    func testACodeWithAnotherKeyForAPairedComputerIsRefusedBeforeAnyKeyIsMade() async throws {
        let working = try pairedHome()
        let pairer = Pairer(
            keys: keys, biometrics: SoftwareBiometrics().biometrics, connectsWithin: 2)
        let outcome = await pairer.pair(scanned: scanned(at: "10.255.255.1", port: 9, key: 8))
        XCTAssertEqual(outcome, .ended("other_key", said: nil))
        XCTAssertEqual(keys.homes(), [working])
        XCTAssertEqual(enclave.count, 2, "only the pairing's own two keys are there")
        XCTAssertTrue(keys.aside().isEmpty)
    }

    @MainActor
    func testACodeIsNotPairedWithWhileTheKeychainDoesNotSayWhatIsPaired() async throws {
        let working = try pairedHome()
        var unread = keys
        unread.readPins = { _, _ in errSecInteractionNotAllowed }
        var began = false
        let pairer = Pairer(
            keys: unread, biometrics: SoftwareBiometrics().biometrics, connectsWithin: 2,
            begins: { began = true })
        let outcome = await pairer.pair(scanned: scanned(at: "10.255.255.1", port: 9, key: 8))
        XCTAssertEqual(outcome, .ended("keys_failed", said: nil))
        XCTAssertFalse(began, "a pairing began, and the computer could be asked")
        XCTAssertEqual(keys.homes(), [working])
        XCTAssertEqual(enclave.count, 2, "only the pairing's own two keys are there")
        XCTAssertTrue(keys.aside().isEmpty)
    }

    func testAPairingWhoseKeysCannotBeForgottenStaysToBeRemovedAgain() throws {
        let pinned = try pairedHome()
        enclave.keeps = true
        XCTAssertFalse(keys.forget(Self.home), "keys that are still there were told as forgotten")
        XCTAssertEqual(keys.homes(), [pinned], "nothing is left to remove the keys by")
        enclave.keeps = false
        XCTAssertTrue(keys.forget(Self.home))
        XCTAssertTrue(keys.homes().isEmpty)
        XCTAssertEqual(enclave.count, 0)
    }

    func testAPairingKeptAsideBecomesThePairingWhereThereIsNone() throws {
        let leftOver = try introducedAside()
        XCTAssertTrue(try keys.promote(leftOver))
        XCTAssertEqual(keys.homes().map(\.keys), [leftOver.keys])
        XCTAssertEqual(keys.homes().first?.introduced, false)
        XCTAssertTrue(keys.aside().isEmpty)
    }

    func testKeepingAgainUpdatesTheItemInPlace() throws {
        var pinned = try introducedAside()
        pinned.address = "192.168.8.99"
        try keys.pinAside(pinned)
        XCTAssertEqual(keys.aside().map(\.address), ["192.168.8.99"])
    }

    func testRustReadsTheCodeAndSaysWhatTheComputerIs() throws {
        XCTAssertThrowsError(try Pairing(scanned: "https://example.com", linkKey: keys.makeLinkKey(), replaces: nil))
        let pairing = try Pairing(scanned: scanned(), linkKey: keys.makeLinkKey(), replaces: nil)
        let home = pairing.home()
        XCTAssertEqual(home.home, Self.home)
        XCTAssertEqual(home.address, "192.168.8.23")
        XCTAssertEqual(home.key, Data(repeating: 9, count: 32))
        let request = String(decoding: pairing.opening(), as: UTF8.self)
        XCTAssertTrue(request.hasPrefix("GET /purlis HTTP/1.1\r\n"), request)
    }

    func testAnExpiredOrUsedCodeIsToldAsSuch() throws {
        for (status, expired) in [("410 Gone", true), ("409 Conflict", false)] {
            let pairing = try Pairing(scanned: scanned(), linkKey: keys.makeLinkKey(), replaces: nil)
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
    func testACodeForAnAddressOutsideAPrivateNetworkMakesNoKeys() async {
        let outcome = await Pairer(keys: keys, biometrics: SoftwareBiometrics().biometrics).pair(scanned: scanned(at: "8.8.8.8"))
        XCTAssertEqual(outcome, .ended("not_private", said: nil))
        XCTAssertEqual(enclave.count, 0)
        XCTAssertTrue(keys.aside().isEmpty)
    }

    @MainActor
    func testAPairingWhoseKeysCannotBeMadeLeavesNone() async {
        enclave.fails = true
        let outcome = await Pairer(keys: keys, biometrics: SoftwareBiometrics().biometrics).pair(scanned: scanned())
        XCTAssertEqual(outcome, .ended("keys_failed", said: nil))
        XCTAssertTrue(keys.aside().isEmpty)
        XCTAssertTrue(keys.homes().isEmpty)
    }

    /// TEST-NET-1 is on no network, so the connection never opens and the deadline ends it.
    @MainActor
    func testANewCodeThatDoesNotPairLeavesThePairingThePhoneHad() async throws {
        let before = try pairedHome()
        let pairer = Pairer(
            keys: keys, biometrics: SoftwareBiometrics().biometrics, connectsWithin: 2)
        let outcome = await pairer.pair(scanned: scanned(at: "10.255.255.1", port: 9))
        XCTAssertEqual(outcome, .ended("unreachable", said: nil))
        XCTAssertEqual(keys.homes(), [before], "a code that did not pair changed the pairing")
        XCTAssertNotNil(keys.linkKey(before.keys))
        XCTAssertTrue(keys.aside().isEmpty, "the new key set was left")
        XCTAssertEqual(enclave.count, 2, "only the pairing's own two keys are left")
        let next = await pairer.pairWait()
        XCTAssertEqual(next, .cancelled, "an ended pairing is still held")
    }

    @MainActor
    func testASecondWaitWhileOneWaitsIsAnsweredAtOnceAndEndsNothing() async throws {
        let pairing = try Pairing(
            scanned: scanned(at: "10.255.255.1", port: 9), linkKey: keys.makeLinkKey(), replaces: nil)
        let id = try keys.makeKeySet(linkKey: keys.makeLinkKey())
        let pinned = PinnedHome(
            home: Self.home, key: Data(), address: "10.255.255.1", port: 9, keys: id)
        // Not started: no connection ends it before the test does.
        let going = Going(
            pairing: pairing, pinned: pinned, keysItHad: nil, keys: keys,
            biometrics: SoftwareBiometrics().biometrics, found: Biometrics.Found(), connectsWithin: 60)
        let first = Task { await going.next() }
        for _ in 0..<5 { await Task.yield() }
        let second = await going.next()
        XCTAssertEqual(second, .alreadyWaiting)
        XCTAssertFalse(second.isLast, "a second wait would let the live pairing go")
        going.end(.ended("went_away", said: nil))
        let firstSaw = await first.value
        XCTAssertEqual(firstSaw, .ended("went_away", said: nil), "the first wait was dropped")
    }

    func testRustSaysWhichCodesAreOnAPrivateNetwork() {
        XCTAssertTrue(pairingCodeIsOnAPrivateNetwork(text: scanned()))
        XCTAssertFalse(pairingCodeIsOnAPrivateNetwork(text: scanned(at: "8.8.8.8")))
        XCTAssertFalse(pairingCodeIsOnAPrivateNetwork(text: "not a code"))
    }
}
