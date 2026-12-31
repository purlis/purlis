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
        let linker = Linker(
            keys: keys, biometrics: SoftwareBiometrics().biometrics, pairing: pairing)
        linkers.append(linker)
        return linker
    }

    /// What iOS gave a linker whose app left the front, and what a test has it say.
    @MainActor
    private final class Phone {
        let center = NotificationCenter()
        var isUnlocked = true
        var givesTime = true
        var keepsFor: TimeInterval = 25
        var isOver: (@MainActor () -> Void)?
        private(set) var begun = 0
        private(set) var ended = 0

        var behind: Linker.Behind {
            Linker.Behind(
                keepsFor: keepsFor,
                begins: { over in
                    guard self.givesTime else { return .invalid }
                    self.begun += 1
                    self.isOver = over
                    return UIBackgroundTaskIdentifier(rawValue: self.begun)
                },
                ends: { _ in self.ended += 1 },
                isUnlocked: { self.isUnlocked })
        }

        func leaves() { center.post(name: UIApplication.didEnterBackgroundNotification, object: nil) }
        func comesBack() {
            center.post(name: UIApplication.willEnterForegroundNotification, object: nil)
        }
        func locks() {
            isUnlocked = false
            center.post(name: UIApplication.protectedDataWillBecomeUnavailableNotification, object: nil)
        }
    }

    /// A linker the computer has let in, on `phone`.
    private func linked(on phone: Phone) throws -> Linker {
        _ = try paired()
        let linker = Linker(
            keys: keys, biometrics: SoftwareBiometrics().biometrics, pairing: { false },
            behind: phone.behind, center: phone.center)
        linkers.append(linker)
        linker.start()
        linker.took(ClientStep(send: Data(), events: [.linked]))
        XCTAssertTrue(linker.said.reached, "the test's linker has no link")
        return linker
    }

    private static let other = "01J9HME0000000000000000001"

    private func pin(
        home: String = LinkerTests.home, device: String? = "01JPHONE", keySet: Bool = true
    ) throws -> PinnedHome {
        let id = keySet ? try keys.makeKeySet(linkKey: keys.makeLinkKey()) : UUID().uuidString
        return PinnedHome(
            home: home, key: Data(repeating: 9, count: 32), address: "10.255.255.1",
            port: 9, keys: id, device: device)
    }

    private func paired(keySet: Bool = true) throws -> PinnedHome {
        let pinned = try pin(keySet: keySet)
        try keys.pinAside(pinned)
        return try keys.pair(pinned)
    }

    /// Pairs with the computer `home`, `at` a time.
    private func paired(with home: String, at: TimeInterval) throws -> PinnedHome {
        var pinned = try pin(home: home)
        pinned.pairedAt = Date(timeIntervalSince1970: at)
        try keys.pinAside(pinned)
        return try keys.pair(pinned)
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

    func testRemovingTheLinkedComputerLeavesTheOtherPairingAndLinksToIt() async throws {
        let first = try paired(with: Self.home, at: 1_000)
        let second = try paired(with: Self.other, at: 2_000)
        let linker = linker()
        linker.start()
        XCTAssertEqual(linker.said.home, Self.home, "the first computer paired is the one linked")
        let connections = linker.generation
        _ = await linker.removeThisPhone(Self.home)
        XCTAssertEqual(keys.homes().map(\.keys), [second.keys])
        XCTAssertNil(keys.linkKey(first.keys))
        XCTAssertNotNil(keys.linkKey(second.keys), "the other pairing lost its keys")
        for kind in [Keys.Kind.device, .signing] {
            XCTAssertThrowsError(try keys.publicKey(kind, of: first.keys))
            XCTAssertNoThrow(
                try keys.publicKey(kind, of: second.keys), "the other pairing lost its \(kind) key")
        }
        XCTAssertEqual(enclave.count, 2)
        XCTAssertEqual(linker.said.home, Self.other, "the link did not go on to the other computer")
        XCTAssertEqual(linker.chosen()?.0.keys, second.keys)
        XCTAssertGreaterThan(linker.generation, connections, "no connection was made to it")
        XCTAssertNil(linker.said.ended)
    }

    func testRemovingAnotherComputerLeavesTheLinkAsItIs() async throws {
        let first = try paired(with: Self.home, at: 1_000)
        _ = try paired(with: Self.other, at: 2_000)
        let linker = linker()
        linker.start()
        let version = linker.said.version
        // `stop` and `connect` each count one more, whether or not the computer is reached.
        let connections = linker.generation
        let said = await linker.removeThisPhone(Self.other)
        XCTAssertEqual(said, "not_reached")
        XCTAssertEqual(keys.homes().map(\.keys), [first.keys])
        XCTAssertEqual(linker.said.home, Self.home)
        XCTAssertEqual(linker.said.version, version, "the link was stopped with another's pairing")
        XCTAssertEqual(linker.generation, connections, "the link was stopped with another's pairing")
    }

    func testAPairingThatCannotBeForgottenIsNotToldAsRemoved() async throws {
        final class Flag { var on = false }
        let refuses = Flag()
        keys.deleteItem = { refuses.on ? errSecInteractionNotAllowed : SecItemDelete($0) }
        _ = try paired(with: Self.home, at: 1_000)
        _ = try paired(with: Self.other, at: 2_000)
        let linker = linker()
        linker.start()
        refuses.on = true
        for home in [Self.other, Self.home] {
            let said = await linker.removeThisPhone(home)
            XCTAssertEqual(said, "failed")
        }
        XCTAssertEqual(
            keys.homes().map(\.home), [Self.home, Self.other], "nothing is left to try again")
        refuses.on = false
        for home in [Self.other, Self.home] {
            let said = await linker.removeThisPhone(home)
            XCTAssertEqual(said, "not_reached")
        }
        XCTAssertTrue(keys.homes().isEmpty)
    }

    func testAnActWaitingForItsOutcomeSettlesWhenItsComputerIsRemoved() async throws {
        _ = try paired()
        let linker = linker()
        linker.start()
        let settled = expectation(description: "the act settled")
        Task {
            let acted = await linker.outcome(ofAction: "a1") { ClientStep(send: Data(), events: []) }
            XCTAssertEqual(acted["class"] as? String, "not_known")
            settled.fulfill()
        }
        for _ in 0..<5 { await Task.yield() }
        _ = await linker.removeThisPhone(Self.home)
        await fulfillment(of: [settled], timeout: 5)
    }

    func testAComputerPairedLaterNeverTakesThePlaceOfTheOneTheLinkIsTo() throws {
        // Its id sorts first, the phone's clock is set back between the two, and the first is
        // paired again after it.
        _ = try paired(with: Self.other, at: 3_000)
        _ = try paired(with: Self.home, at: 2_000)
        let again = try paired(with: Self.other, at: 1_000)
        XCTAssertEqual(keys.homes().map(\.home), [Self.other, Self.home])
        XCTAssertEqual(linker().chosen()?.0.keys, again.keys)
    }

    func testTheNameAComputerSaysIsKeptWithItsPairingAndThroughAnother() throws {
        let first = try paired(with: Self.home, at: 1_000)
        XCTAssertEqual(try keys.rename(first, to: "Studio Mac").name, "Studio Mac")
        XCTAssertEqual(Pairer(keys: keys).paired().first?["name"] as? String, "Studio Mac")
        _ = try paired(with: Self.home, at: 2_000)
        XCTAssertEqual(keys.homes().map(\.name), ["Studio Mac"])
        // One removed since is not written again.
        keys.forget(Self.home)
        _ = try keys.rename(first, to: "Studio Mac")
        XCTAssertTrue(keys.homes().isEmpty)
    }

    func testAScreenWatchedWithNoLinkHasEndedAndKeepsNothing() async throws {
        _ = try paired()
        let linker = linker()
        let first = await linker.watch(chat: "c1")
        let shown = await linker.followScreen(watch: first, after: 0)
        XCTAssertEqual(shown.said?["is"] as? String, "ended")
        XCTAssertFalse(linker.showsAScreen)

        // Another takes its place, and what still follows the first hears that it ended.
        let second = await linker.watch(chat: "c1")
        XCTAssertNotEqual(first, second)
        let replaced = await linker.followScreen(watch: first, after: 7)
        XCTAssertEqual(replaced.version, 8)
        XCTAssertEqual(replaced.said?["is"] as? String, "ended")
    }

    func testAConversationOfAChatNotYetHeardOfIsRefusedAndEndsWithItsPairing() async throws {
        _ = try paired()
        let linker = linker()
        linker.start()
        let first = await linker.converse(chat: "c1", since: nil)
        // Another takes its place, and what still reads the first hears that it ended.
        let second = await linker.converse(chat: "c1", since: #"{"epoch":"e","count":3}"#)
        XCTAssertNotEqual(first, second)
        let replaced = await linker.nextOf(follow: first, after: 7)
        XCTAssertEqual(replaced.version, 8)
        XCTAssertEqual(replaced.said.map { $0["is"] as? String }, ["ended"])

        _ = await linker.removeThisPhone(Self.home)
        let over = await linker.nextOf(follow: second, after: 0)
        // Nothing was read of the computer yet, so the page is told to read this chat by page.
        XCTAssertEqual(over.said.map { $0["is"] as? String }, ["refused", "ended"])
    }

    /// A linker whose page follows a chat, has heard the first thing said of it (number 1), and
    /// takes nothing more until it asks.
    private func followed() async throws -> (Linker, Int) {
        _ = try paired()
        let linker = linker()
        linker.start()
        let follow = await linker.converse(chat: "c1", since: nil)
        let first = await linker.nextOf(follow: follow, after: 0)
        XCTAssertEqual(first.version, 1)
        XCTAssertEqual(kinds(first), ["refused"])
        return (linker, follow)
    }

    private func kinds(_ conversation: Linker.Conversation) -> [String?] {
        conversation.said.map { $0["is"] as? String }
    }

    private func move(_ linker: Linker, times: Int) {
        for n in 0..<times { linker.converses(["is": "moved", "n": n]) }
    }

    func testAPageThatWasSlowTakesEveryBatchThatWaitedInOrder() async throws {
        let (linker, follow) = try await followed()
        move(linker, times: Linker.Conversation.most)
        let next = await linker.nextOf(follow: follow, after: 1)
        XCTAssertEqual(
            next.said.map { $0["n"] as? Int }, (0..<Linker.Conversation.most).map { $0 })
        XCTAssertEqual(next.version, 1 + Linker.Conversation.most)
    }

    func testAPageThatTookNothingForLongFollowsAfreshAndHeapsUpNoBatches() async throws {
        let (linker, follow) = try await followed()
        move(linker, times: Linker.Conversation.most * 3)
        // This computer has yet to show the chat, so a follow asked for anew is refused: the page
        // hears that and none of what waited.
        let next = await linker.nextOf(follow: follow, after: 1)
        XCTAssertEqual(kinds(next), ["refused"])
    }

    func testAStartNotTakenYetIsKeptWhereTheBatchesAfterItAreTooMany() async throws {
        let (linker, follow) = try await followed()
        linker.converses(["is": "start"])
        move(linker, times: Linker.Conversation.most * 3)
        let next = await linker.nextOf(follow: follow, after: 1)
        XCTAssertEqual(kinds(next), ["start", "refused"])
    }

    func testAStartThatComesAfterTooManyBatchesIsGoneOnFrom() async throws {
        let (linker, follow) = try await followed()
        move(linker, times: Linker.Conversation.most * 3)
        linker.converses(["is": "start"])
        move(linker, times: 1)
        let next = await linker.nextOf(follow: follow, after: 1)
        XCTAssertEqual(kinds(next), ["start", "moved"])
    }

    func testAChatGoneAfterTooManyBatchesIsNotSaidToBeWhole() async throws {
        let (linker, follow) = try await followed()
        move(linker, times: Linker.Conversation.most * 3)
        linker.converses(["is": "gone"])
        // Its last words were let go of, so the page is told to read by page and not that it has
        // all of them.
        let next = await linker.nextOf(follow: follow, after: 1)
        XCTAssertEqual(kinds(next), ["refused"])
    }

    /// A conversation that let go of batches its page did not take, and is followed afresh.
    private func followedAfresh() -> Linker.Conversation {
        var conversation = Linker.Conversation(follow: 1, chat: "c1")
        for n in 0...Linker.Conversation.most {
            _ = conversation.hears(["is": "moved", "n": n])
        }
        XCTAssertTrue(conversation.lacksSome)
        XCTAssertEqual(kinds(conversation), [])
        XCTAssertTrue(conversation.isToStartAfresh())
        return conversation
    }

    func testAChatGoneBeforeTheFreshStartIsNotSaidToBeWhole() {
        var conversation = followedAfresh()
        XCTAssertTrue(conversation.hears(["is": "gone"]))
        XCTAssertEqual(kinds(conversation), ["refused"])
    }

    func testAConversationIsFollowedAfreshOnceUntilItsStartComes() {
        var conversation = followedAfresh()
        XCTAssertFalse(conversation.isToStartAfresh())
        // A batch of the follow before says nothing of what was let go of.
        XCTAssertFalse(conversation.hears(["is": "moved"]))
        XCTAssertTrue(conversation.hears(["is": "start"]))
        XCTAssertTrue(conversation.hears(["is": "moved"]))
        XCTAssertTrue(conversation.hears(["is": "gone"]))
        XCTAssertEqual(kinds(conversation), ["start", "moved", "gone"])
    }

    func testAConversationThatLacksSomeAgainIsFollowedAfreshAgain() {
        var conversation = followedAfresh()
        _ = conversation.hears(["is": "start"])
        for n in 0...Linker.Conversation.most {
            _ = conversation.hears(["is": "moved", "n": n])
        }
        XCTAssertTrue(conversation.isToStartAfresh())
    }

    // MARK: A short switch away (#10363)

    func testComingBackWithinTheTimeMakesNoNewConnection() throws {
        let phone = Phone()
        let linker = try linked(on: phone)
        let connections = linker.generation
        phone.leaves()
        XCTAssertTrue(linker.said.reached, "the link closed as the app left the front")
        phone.comesBack()
        XCTAssertTrue(linker.said.reached)
        XCTAssertEqual(linker.generation, connections, "a new connection was made")
        XCTAssertNotNil(linker.ticking, "nothing looks for a silent link any more")
        XCTAssertEqual(phone.begun, 1)
        XCTAssertEqual(phone.ended, 1, "the time iOS gave was not handed back")
    }

    func testALinkIsClosedOnceItsTimeBehindIsOverAndMadeAgainInFront() async throws {
        let phone = Phone()
        phone.keepsFor = 0.2
        let linker = try linked(on: phone)
        phone.leaves()
        XCTAssertTrue(linker.said.reached, "the link closed before its time")
        for _ in 0..<100 where linker.said.reached || phone.ended == 0 {
            try await Task.sleep(nanoseconds: 50_000_000)
        }
        XCTAssertFalse(linker.said.reached, "the link outlived its time")
        XCTAssertEqual(phone.ended, 1, "the time iOS gave was not handed back")
        let connections = linker.generation
        phone.comesBack()
        XCTAssertGreaterThan(linker.generation, connections, "no connection was made in front")
    }

    /// The app was suspended before its timer ran: the time by the clock says it is over.
    func testALinkPastItsTimeIsMadeAgainWhereTheTimerNeverRan() throws {
        let phone = Phone()
        phone.keepsFor = 0.05
        let linker = try linked(on: phone)
        phone.leaves()
        XCTAssertTrue(linker.said.reached, "the link closed before its time")
        let connections = linker.generation
        // The main queue is held, so no timer on it runs.
        Thread.sleep(forTimeInterval: 0.1)
        phone.comesBack()
        XCTAssertFalse(linker.said.reached, "a link past its time was gone on with")
        XCTAssertGreaterThan(linker.generation, connections)
    }

    func testTheLinkIsClosedAtOnceWhereIOSEndsTheTimeEarly() throws {
        let phone = Phone()
        let linker = try linked(on: phone)
        phone.leaves()
        XCTAssertTrue(linker.said.reached, "the link closed as the app left the front")
        try XCTUnwrap(phone.isOver)()
        XCTAssertFalse(linker.said.reached)
        XCTAssertEqual(phone.ended, 1, "iOS ends an app that keeps the time past its end")
    }

    func testTheLinkIsClosedAsIOSSaysThePhoneIsLocked() throws {
        let phone = Phone()
        let linker = try linked(on: phone)
        phone.leaves()
        XCTAssertTrue(linker.said.reached, "the link closed as the app left the front")
        phone.locks()
        XCTAssertFalse(linker.said.reached, "a locked phone kept its link")
    }

    func testNoLinkIsKeptOnALockedPhoneOrWithNoTimeGiven() throws {
        for isLocked in [true, false] {
            let phone = Phone()
            phone.isUnlocked = !isLocked
            phone.givesTime = isLocked
            let linker = try linked(on: phone)
            phone.leaves()
            XCTAssertFalse(linker.said.reached)
            XCTAssertEqual(phone.begun, phone.ended)
        }
    }

    func testTheScreenWatchedEndsAsTheAppLeavesTheFrontThoughTheLinkIsKept() async throws {
        let phone = Phone()
        let linker = try linked(on: phone)
        let watch = await linker.watch(chat: "c1")
        linker.took(ClientStep(send: Data(), events: [.screen(screen: #"{"is":"shown"}"#)]))
        XCTAssertTrue(linker.showsAScreen)
        phone.leaves()
        XCTAssertTrue(linker.said.reached, "the link closed as the app left the front")
        XCTAssertFalse(linker.showsAScreen)
        phone.comesBack()
        let shown = await linker.followScreen(watch: watch, after: 0)
        XCTAssertEqual(shown.said?["is"] as? String, "ended", "a screen was followed again by itself")
    }

    /// What the page asks by itself is sent only in front, and it hears nothing to ask for until
    /// then.
    func testNothingIsAskedOfTheComputerNorToldToThePageBehind() async throws {
        let phone = Phone()
        let linker = try linked(on: phone)
        let follow = await linker.converse(chat: "c1", since: nil)
        _ = await linker.nextOf(follow: follow, after: 0)
        let version = linker.said.version
        phone.leaves()
        XCTAssertTrue(linker.said.reached, "the link closed as the app left the front")
        XCTAssertNil(linker.ticking, "what waits is sent again while behind")

        var came: [String] = []
        let asked = [
            Task {
                _ = await linker.read(chat: "c1", what: "report", page: nil)
                came.append("read")
            },
            Task {
                let said = await linker.follow(after: version)
                came.append("link \(said.reached)")
            },
            Task {
                let next = await linker.nextOf(follow: follow, after: 1)
                came.append("batch \(next.said.count)")
            },
        ]
        for _ in 0..<20 { await Task.yield() }
        linker.took(ClientStep(send: Data(), events: [.shown(snapshot: "{}"), .forget]))
        linker.converses(["is": "moved"])
        for _ in 0..<20 { await Task.yield() }
        XCTAssertEqual(came, [], "the page was told, or asked, behind")

        phone.comesBack()
        for one in asked { await one.value }
        XCTAssertEqual(Set(came), ["read", "link true", "batch 1"])
        XCTAssertEqual(linker.said.snapshot, "{}")
    }

    /// The page was waiting for more as the app left the front, so it asks for nothing on its return:
    /// what was let go of is made good all the same.
    func testAPageThatWaitedThroughTooManyBatchesBehindIsFollowedAfreshInFront() async throws {
        let phone = Phone()
        let linker = try linked(on: phone)
        let follow = await linker.converse(chat: "c1", since: nil)
        _ = await linker.nextOf(follow: follow, after: 0)
        var heard: [String?]?
        let waits = Task { heard = kinds(await linker.nextOf(follow: follow, after: 1)) }
        for _ in 0..<20 { await Task.yield() }
        phone.leaves()
        XCTAssertTrue(linker.said.reached, "the link closed as the app left the front")
        move(linker, times: Linker.Conversation.most + 1)
        for _ in 0..<20 { await Task.yield() }
        XCTAssertNil(heard, "the page was told behind")

        phone.comesBack()
        for _ in 0..<20 { await Task.yield() }
        // This computer has yet to show the chat, so a follow asked for anew is refused.
        XCTAssertEqual(heard, ["refused"], "the conversation was not followed afresh")
        await linker.unfollow(follow)
        await waits.value
    }

    func testAConversationLeftBehindIsUnfollowedOnlyInFront() async throws {
        let phone = Phone()
        let linker = try linked(on: phone)
        let follow = await linker.converse(chat: "c1", since: nil)
        phone.leaves()
        XCTAssertTrue(linker.said.reached, "the link closed as the app left the front")
        var isLeft = false
        let leaves = Task {
            await linker.unfollow(follow)
            isLeft = true
        }
        for _ in 0..<20 { await Task.yield() }
        XCTAssertFalse(isLeft, "the computer was told behind")
        phone.comesBack()
        await leaves.value
        XCTAssertTrue(isLeft)
    }

    func testThePageIsToldAtOnceThatALinkKeptBehindWasLost() async throws {
        let phone = Phone()
        let linker = try linked(on: phone)
        phone.leaves()
        XCTAssertTrue(linker.said.reached, "the link closed as the app left the front")
        let version = linker.said.version
        let told = Task { await linker.follow(after: version) }
        for _ in 0..<20 { await Task.yield() }
        let connections = linker.generation
        linker.ended(.wentAway)
        let said = await told.value
        XCTAssertFalse(said.reached)
        // The one more is its end: none is made while behind.
        XCTAssertEqual(linker.generation, connections + 1)
        for _ in 0..<60 where phone.ended == 0 {
            try await Task.sleep(nanoseconds: 50_000_000)
        }
        XCTAssertEqual(phone.ended, 1, "the time iOS gave was kept with no link")
    }
}
