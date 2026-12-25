// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import Security
import XCTest

@testable import Purlis

/// **How the live link treats the keys it is handed** (#9912): it never holds a pairing's key set
/// while that pairing is under way, says so when a pairing has lost its key, and takes one close
/// at the first message for what it may be, not for keys that changed. Each test keeps under a
/// Keychain service of its own, with keys made in software (`SoftwareEnclave`), and links to
/// TEST-NET-1, which is on no network, so nothing is reached.
@MainActor
final class LinkerTests: XCTestCase {
    private var enclave = SoftwareEnclave()
    private var keys = Keys()
    private var linkers: [Linker] = []

    private static let home = "01J9HME0000000000000000000"

    override func setUp() async throws {
        try await super.setUp()
        let suite = "dev.purlis.phone.linker-tests"
        UserDefaults().removePersistentDomain(forName: suite)
        enclave = SoftwareEnclave()
        keys = Keys(
            service: "dev.purlis.phone.linker.tests", label: "purlis linker tests",
            defaults: UserDefaults(suiteName: suite)!, enclave: enclave)
        wipeAll()
    }

    override func tearDown() async throws {
        for linker in linkers { linker.stop() }
        linkers = []
        wipeAll()
        try await super.tearDown()
    }

    private func wipeAll() {
        SecItemDelete(
            [
                kSecClass as String: kSecClassGenericPassword,
                kSecAttrService as String: keys.service,
            ] as CFDictionary)
    }

    private func linker(pairing: @escaping @MainActor () -> Bool = { false }) -> Linker {
        let linker = Linker(keys: keys, pairing: pairing)
        linkers.append(linker)
        return linker
    }

    private func pin(device: String? = "01JPHONE", keySet: Bool = true) throws -> PinnedHome {
        let id = keySet ? try keys.makeKeySet(linkKey: keys.makeLinkKey()) : UUID().uuidString
        return PinnedHome(
            home: Self.home, key: Data(repeating: 9, count: 32), address: "10.255.255.1",
            port: 9, keys: id, device: device)
    }

    private func paired(keySet: Bool = true) throws -> PinnedHome {
        let pinned = try pin(keySet: keySet)
        try keys.pinAside(pinned)
        try keys.pair(pinned)
        return pinned
    }

    private func introducedAside(at: Date? = nil) throws -> PinnedHome {
        var pinned = try pin(device: nil)
        pinned.introduced = true
        pinned.introducedAt = at
        try keys.pinAside(pinned)
        return pinned
    }

    func testAPairingKeptAsideIsNotTriedWhileAPairingIsUnderWay() throws {
        let aside = try introducedAside()
        final class Flag { var on = true }
        let going = Flag()
        let linker = linker(pairing: { going.on })
        XCTAssertNil(linker.chosen(), "the live link took a key set a pairing may still pair")
        linker.start()
        XCTAssertNotNil(keys.linkKey(aside.keys))
        going.on = false
        XCTAssertEqual(linker.chosen()?.0.keys, aside.keys)
        XCTAssertEqual(linker.chosen()?.1, true)
    }

    func testThePairingThePhoneHasIsLinkedWithWhileAnotherIsUnderWay() throws {
        let home = try paired()
        let linker = linker(pairing: { true })
        XCTAssertEqual(linker.chosen()?.0.keys, home.keys)
        XCTAssertEqual(linker.chosen()?.1, false)
    }

    func testForgettingAnAsideKeepsTheKeysOfThePairingThatHoldsThem() throws {
        let home = try paired()
        keys.forgetAside(home)
        XCTAssertEqual(keys.homes(), [home])
        XCTAssertNotNil(keys.linkKey(home.keys), "a pairing lost its keys with an aside")
        XCTAssertEqual(enclave.count, 2)
    }

    func testAPairingWithoutItsLinkKeySaysSoAndIsNotReached() throws {
        _ = try paired(keySet: false)
        let linker = linker()
        linker.start()
        XCTAssertEqual(linker.said.ended, "no_keys")
        XCTAssertFalse(linker.said.reached)
    }

    func testOneCloseAtTheFirstMessageIsTriedAgainBeforeTheKeysAreTakenAsChanged() throws {
        _ = try paired()
        let linker = linker()
        linker.start()
        for _ in 1..<Linker.closesThatSayNotThisComputer {
            linker.ended(.notThisComputer)
            XCTAssertNil(linker.said.ended, "one close was taken as keys that changed")
        }
        linker.ended(.notThisComputer)
        XCTAssertEqual(linker.said.ended, "not_this_computer")
    }

    func testOneCloseAtTheFirstMessageKeepsAPairingKeptAside() throws {
        let aside = try introducedAside()
        let linker = linker()
        linker.start()
        XCTAssertEqual(linker.chosen()?.0.keys, aside.keys)
        for _ in 1..<Linker.closesThatSayNotThisComputer {
            linker.ended(.notThisComputer)
            XCTAssertEqual(keys.aside().map(\.keys), [aside.keys], "one close forgot the aside")
            XCTAssertNotNil(keys.linkKey(aside.keys))
        }
        linker.ended(.notThisComputer)
        XCTAssertTrue(keys.aside().isEmpty)
        XCTAssertNil(keys.linkKey(aside.keys))
    }

    func testAnAsideIntroducedJustNowIsKeptAndTriedAgainWhenTheComputerSaysNotPairedYet() throws {
        let aside = try introducedAside(at: Date())
        let linker = linker()
        linker.start()
        XCTAssertEqual(linker.chosen()?.0.keys, aside.keys)
        linker.ended(.noLongerPaired)
        XCTAssertEqual(
            keys.aside().map(\.keys), [aside.keys],
            "an aside the computer may still confirm was forgotten")
        XCTAssertNotNil(keys.linkKey(aside.keys))
        XCTAssertNil(linker.said.ended)
    }

    func testAnAsideIntroducedLongerAgoThanAPairingWaitsIsForgottenWhenNotPaired() throws {
        let aside = try introducedAside(at: Date(timeIntervalSinceNow: -600))
        let linker = linker()
        linker.start()
        linker.ended(.noLongerPaired)
        XCTAssertTrue(keys.aside().isEmpty)
        XCTAssertNil(keys.linkKey(aside.keys))
    }

    func testAPairingKeptAsideThatBecomesThePairingIsShownAsPaired() throws {
        let aside = try introducedAside()
        XCTAssertTrue(try keys.promote(aside))
        let shown = Pairer(keys: keys).paired()
        XCTAssertEqual(shown.map { $0["home"] as? String }, [Self.home])
    }

    func testRemovingWhileTheComputerIsNotReachedSaysSoAndForgetsThePairing() async throws {
        let home = try paired()
        let linker = linker()
        let said = await linker.removeThisPhone(Self.home)
        XCTAssertEqual(said, "not_reached")
        XCTAssertTrue(keys.homes().isEmpty)
        XCTAssertNil(keys.linkKey(home.keys))
    }

    func testAScreenWatchedWithNoLinkHasEndedAndKeepsNothing() async throws {
        _ = try paired()
        let linker = linker()
        let first = linker.watch(chat: "c1")
        let shown = await linker.followScreen(watch: first, after: 0)
        XCTAssertEqual(shown.said?["is"] as? String, "ended")
        XCTAssertFalse(linker.showsAScreen)

        // Another takes its place, and what still follows the first hears that it ended.
        let second = linker.watch(chat: "c1")
        XCTAssertNotEqual(first, second)
        let replaced = await linker.followScreen(watch: first, after: 7)
        XCTAssertEqual(replaced.version, 8)
        XCTAssertEqual(replaced.said?["is"] as? String, "ended")
    }

    func testAConversationFollowedWithNoLinkWaitsForOneAndEndsWithItsPairing() async throws {
        _ = try paired()
        let linker = linker()
        linker.start()
        let first = linker.converse(chat: "c1", since: nil)
        // Another takes its place, and what still reads the first hears that it ended.
        let second = linker.converse(chat: "c1", since: #"{"epoch":"e","count":3}"#)
        XCTAssertNotEqual(first, second)
        let replaced = await linker.nextOf(follow: first, after: 7)
        XCTAssertEqual(replaced.version, 8)
        XCTAssertEqual(replaced.said.map { $0["is"] as? String }, ["ended"])

        _ = await linker.removeThisPhone(Self.home)
        let over = await linker.nextOf(follow: second, after: 0)
        XCTAssertEqual(over.said.map { $0["is"] as? String }, ["ended"])
    }
}
