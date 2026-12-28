// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import LocalAuthentication
import Security
import XCTest

@testable import Purlis

/// A Face ID or Touch ID made in software: how it stands, and what the person does when asked.
final class SoftwareBiometrics {
    var found = Biometrics.Found(biometry: .face, stands: .ready, enrolled: Data([1]))
    var refuses: Biometrics.Refused?
    private(set) var asked: [String] = []
    /// What each prompt gave, for the tests to find again where a key signed.
    private(set) var given: [LAContext] = []

    var biometrics: Biometrics {
        Biometrics(
            look: { self.found },
            ask: { reason in
                self.asked.append(reason)
                if let refuses = self.refuses { throw refuses }
                let unlock = LAContext()
                self.given.append(unlock)
                return unlock
            })
    }
}

/// **What this phone approves with** (ADR 0136 as amended 2026-12-26), with keys and a Face ID made
/// in software: a simulator has no Secure Enclave and no enrolled face. What is decided from the
/// computer's word is Rust's, and tested there (`ios/bridge`); iOS's own behaviour is tried on a
/// real iPhone (`TRIAL.md`).
@MainActor
final class ApprovalTests: XCTestCase {
    private var enclave = SoftwareEnclave()
    private var person = SoftwareBiometrics()
    private var keys = Keys()
    private var linkers: [Linker] = []

    private static let home = "01J9HME0000000000000000000"

    override func setUp() async throws {
        try await super.setUp()
        let suite = "dev.purlis.phone.approval-tests"
        UserDefaults().removePersistentDomain(forName: suite)
        enclave = SoftwareEnclave()
        person = SoftwareBiometrics()
        keys = Keys(
            service: "dev.purlis.phone.approval.tests", label: "purlis approval tests",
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

    /// A pairing kept aside, whose keys are in software.
    private func aside(device: String? = "01JPHONE", approves: Bool = true) throws -> PinnedHome {
        let id = try keys.makeKeySet(linkKey: keys.makeLinkKey(), approves: approves)
        let pinned = PinnedHome(
            home: Self.home, key: Data(repeating: 9, count: 32), address: "10.255.255.1", port: 9,
            keys: id, device: device)
        try keys.pinAside(pinned)
        return pinned
    }

    /// A pairing from before approval keys, and a linker the computer has let in.
    private func linked() throws -> (Linker, PinnedHome) {
        let pinned = try keys.pair(try aside())
        return (link(), pinned)
    }

    /// `linked`, where the pairing has a new key beside its old one. The key is given before the
    /// linker picks the pairing up: from then on only the linker changes the pairing's keys.
    private func linkedWithANextKey() throws -> (Linker, PinnedHome, ApprovalKey) {
        let pinned = try keys.pair(try aside())
        let next = try giveANextKey(pinned)
        return (link(), pinned, next)
    }

    private func link() -> Linker {
        let linker = Linker(
            keys: keys, biometrics: person.biometrics, pairing: { false },
            center: NotificationCenter())
        linkers.append(linker)
        linker.start()
        linker.took(ClientStep(send: Data(), events: [.linked]))
        return linker
    }

    private func kept() throws -> ApprovalKeys {
        keys.approvals(try XCTUnwrap(keys.homes().first))
    }

    /// Gives the pairing a new key, made under the enrolment the phone has now, beside its old one.
    private func giveANextKey(_ pinned: PinnedHome) throws -> ApprovalKey {
        let next = try keys.makeApprovalKey(.approval, of: pinned.keys, under: person.found.enrolled)
        try keys.changeApprovals(of: pinned.keys) { $0.next = next }
        return next
    }

    // MARK: What iOS says

    func testEachReasonThatFaceIDCannotBeUsedIsToldApart() {
        let said: [(LAError.Code, BiometryStands)] = [
            (.biometryLockout, .locked), (.biometryNotEnrolled, .notSetUp),
            (.passcodeNotSet, .notSetUp), (.biometryNotAvailable, .offForPurlis),
        ]
        for (code, stands) in said {
            XCTAssertEqual(Biometrics.stands(code.rawValue, hasNone: false), stands, "\(code)")
        }
        XCTAssertEqual(
            Biometrics.stands(LAError.Code.biometryNotAvailable.rawValue, hasNone: true), .noneHere)
    }

    func testCancellingIsNotTakenAsAFaceIDThatCannotBeUsed() {
        for code in [LAError.Code.userCancel, .appCancel, .systemCancel, .authenticationFailed] {
            XCTAssertEqual(Biometrics.refusal(code), .declined, "\(code)")
        }
        for code in [LAError.Code.biometryLockout, .biometryNotEnrolled, .biometryNotAvailable] {
            XCTAssertEqual(Biometrics.refusal(code), .unusable, "\(code)")
        }
    }

    // MARK: Which key signs

    func testAPairingFromBeforeApprovalKeysSignsWithTheKeyItHas() throws {
        let pinned = try keys.pair(try aside())
        XCTAssertNil(pinned.approvals)
        let old = try XCTUnwrap(keys.approvals(pinned).signing)
        XCTAssertEqual(old.half, try keys.publicKey(.signing, of: pinned.keys))
        XCTAssertNil(old.madeUnder, "a changed face does not end a key from before approval keys")
    }

    func testAKeySignsOnlyWithWhatThePersonGaveForThisOneAct() async throws {
        let (linker, pinned) = try linked()
        let old = try XCTUnwrap(try kept().signing)
        for _ in 1...2 {
            let came = await linker.signatures([(Data([7]), old)], of: pinned.keys, reason: "Allow")
            guard case .made = came else { return XCTFail("\(came)") }
        }
        XCTAssertEqual(person.asked, ["Allow", "Allow"], "an unlock was used for a second act")
        XCTAssertEqual(enclave.unlocks.count, 2)
        XCTAssertTrue(zip(enclave.unlocks, person.given).allSatisfy { $0 === $1 })
    }

    func testOnePromptCoversBothKeysOfTheStep() async throws {
        let (linker, pinned, next) = try linkedWithANextKey()
        let old = try XCTUnwrap(try kept().signing)
        let came = await linker.signatures(
            [(Data([1]), next), (Data([2]), old)], of: pinned.keys, reason: "Make a new key")
        guard case .made(let made) = came else { return XCTFail("\(came)") }
        XCTAssertEqual(made.count, 2)
        XCTAssertEqual(person.asked.count, 1)
    }

    func testADeclinedPromptSignsNothing() async throws {
        let (linker, pinned) = try linked()
        person.refuses = .declined
        let old = try XCTUnwrap(try kept().signing)
        let came = await linker.signatures([(Data([7]), old)], of: pinned.keys, reason: "Allow")
        guard case .declined = came else { return XCTFail("\(came)") }
        XCTAssertTrue(enclave.unlocks.isEmpty)
        XCTAssertEqual(try kept().signing, old)
    }

    // MARK: Which key goes

    func testTheOldKeyGoesOnlyOnceTheComputerUsesTheNewOne() throws {
        let (linker, pinned, next) = try linkedWithANextKey()
        let old = try XCTUnwrap(try kept().signing)

        linker.settle(KeysNow(signs: .signing, forgetSigning: false, forgetNext: false))
        XCTAssertEqual(try kept(), ApprovalKeys(signing: old, next: next))
        XCTAssertNoThrow(try keys.publicKey(.signing, of: pinned.keys))

        linker.settle(KeysNow(signs: .next, forgetSigning: true, forgetNext: false))
        XCTAssertEqual(try kept(), ApprovalKeys(signing: next))
        XCTAssertThrowsError(try keys.publicKey(.signing, of: pinned.keys), "the old key was kept")
        XCTAssertNoThrow(try keys.publicKey(.approval, of: pinned.keys))
    }

    func testANewKeyTheComputerDroppedGoesAndTheOldOneStays() throws {
        let (linker, pinned, _) = try linkedWithANextKey()
        let old = try XCTUnwrap(try kept().signing)
        linker.settle(KeysNow(signs: .signing, forgetSigning: false, forgetNext: true))
        XCTAssertEqual(try kept(), ApprovalKeys(signing: old))
        XCTAssertThrowsError(try keys.publicKey(.approval, of: pinned.keys))
        XCTAssertNoThrow(try keys.publicKey(.signing, of: pinned.keys))
    }

    func testAnOldKeyPastItsDayGoesAndTheNewOneWaitsOn() throws {
        let (linker, pinned, next) = try linkedWithANextKey()
        linker.settle(KeysNow(signs: nil, forgetSigning: true, forgetNext: false))
        XCTAssertEqual(try kept(), ApprovalKeys(next: next))
    }

    /// The pairing's key in use is an approval key, made under the enrolment the phone has now.
    private func inUse() throws -> (Linker, PinnedHome, ApprovalKey) {
        let (linker, pinned, key) = try linkedWithANextKey()
        linker.settle(KeysNow(signs: .next, forgetSigning: true, forgetNext: false))
        return (linker, pinned, key)
    }

    func testAKeyEndsWithTheFaceItWasMadeWith() async throws {
        let (linker, pinned, key) = try inUse()
        person.found.enrolled = Data([2])
        enclave.failsToSign = errSecAuthFailed
        let came = await linker.signatures([(Data([7]), key)], of: pinned.keys, reason: "Allow")
        guard case .refused = came else { return XCTFail("\(came)") }
        XCTAssertEqual(try kept(), ApprovalKeys(gone: key.half), "the computer is told by its half")
        XCTAssertThrowsError(try keys.publicKey(key.slot, of: pinned.keys))
    }

    func testAKeyIOSFindsNoMoreHasEnded() async throws {
        let (linker, pinned, key) = try inUse()
        enclave.failsToSign = errSecItemNotFound
        _ = await linker.signatures([(Data([7]), key)], of: pinned.keys, reason: "Allow")
        XCTAssertEqual(try kept().gone, key.half)
    }

    func testAFailedSignatureUnderTheSameFaceDeletesNothing() async throws {
        let (linker, pinned, key) = try inUse()
        enclave.failsToSign = errSecAuthFailed
        let came = await linker.signatures([(Data([7]), key)], of: pinned.keys, reason: "Allow")
        guard case .refused = came else { return XCTFail("\(came)") }
        XCTAssertEqual(try kept(), ApprovalKeys(signing: key))
        XCTAssertNoThrow(try keys.publicKey(key.slot, of: pinned.keys))
    }

    func testAChangedFaceWhileFaceIDIsLockedDeletesNothingYet() async throws {
        let (linker, pinned, key) = try inUse()
        person.found.enrolled = nil
        person.found.stands = .locked
        enclave.failsToSign = errSecAuthFailed
        _ = await linker.signatures([(Data([7]), key)], of: pinned.keys, reason: "Allow")
        XCTAssertEqual(try kept(), ApprovalKeys(signing: key))
    }

    func testAChangedFaceDoesNotEndAKeyFromBeforeApprovalKeys() async throws {
        let (linker, pinned) = try linked()
        let old = try XCTUnwrap(try kept().signing)
        person.found.enrolled = Data([2])
        enclave.failsToSign = errSecAuthFailed
        _ = await linker.signatures([(Data([7]), old)], of: pinned.keys, reason: "Allow")
        XCTAssertEqual(try kept(), ApprovalKeys(signing: old))
    }

    func testRemovingAPairingForgetsBothKeysItApprovesWith() throws {
        let pinned = try keys.pair(try aside())
        _ = try giveANextKey(pinned)
        XCTAssertTrue(keys.forget(Self.home))
        XCTAssertEqual(enclave.count, 0, "a key of the removed pairing was left")
    }

    // MARK: Pairing

    /// A code for a computer at an address on no network, so a pairing ends without reaching one.
    private var code: String {
        func url(_ bytes: Data) -> String {
            bytes.base64EncodedString().replacingOccurrences(of: "+", with: "-")
                .replacingOccurrences(of: "/", with: "_").replacingOccurrences(of: "=", with: "")
        }
        return "PURLIS-PAIR-1:\(url(Data(repeating: 7, count: 16)));\(Self.home);"
            + "\(url(Data(repeating: 9, count: 32)));10.255.255.1;47810"
    }

    /// The keys the phone had made as it began to connect.
    private func madeFor(_ stands: BiometryStands, hasPasscode: Bool = true) async
        -> (outcome: Pairer.Outcome, approvals: ApprovalKeys?)
    {
        person.found.stands = stands
        person.found.hasPasscode = hasPasscode
        let pairer = Pairer(keys: keys, biometrics: person.biometrics, connectsWithin: 0.2)
        let pairing = Task { await pairer.pair(scanned: code) }
        // Its keys are kept aside until the connection it can't make is given up.
        var approvals: ApprovalKeys?
        for _ in 0..<200 where approvals == nil {
            approvals = keys.aside().first?.approvals
            await Task.yield()
        }
        return (await pairing.value, approvals)
    }

    func testAPhoneWithFaceIDPairsWithAKeyMadeUnderTheFaceItHas() async throws {
        let made = await madeFor(.ready).approvals
        XCTAssertEqual(try XCTUnwrap(made?.signing).madeUnder, person.found.enrolled)
    }

    func testAPhoneWithNoFaceIDSetUpPairsWithNoKeyToApproveWith() async {
        for stands in [BiometryStands.notSetUp, .noneHere, .offForPurlis] {
            let made = await madeFor(stands).approvals
            XCTAssertEqual(made, ApprovalKeys(), "\(stands)")
        }
        XCTAssertTrue(person.asked.isEmpty, "a phone that only reads was asked for its unlock")
    }

    func testAPhoneWithNoPasscodeOrALockedFaceIDMakesNoKeys() async {
        let none = await madeFor(.notSetUp, hasPasscode: false).outcome
        XCTAssertEqual(none, .ended("no_passcode", said: nil))
        let locked = await madeFor(.locked).outcome
        XCTAssertEqual(locked, .ended("unlock_locked", said: nil))
        XCTAssertEqual(enclave.count, 0)
    }

    func testAPairingTheComputerPutInTheOldOnesPlaceTakesItHereToo() throws {
        let (linker, old) = try linked()
        var again = try aside(device: nil)
        again.introduced = true
        again.introducedAt = Date()
        try keys.pinAside(again)

        linker.ended(.noLongerPaired)

        XCTAssertEqual(keys.homes().map(\.keys), [again.keys])
        XCTAssertNil(linker.said.ended, "the phone was told that it is no longer paired")
        XCTAssertNil(keys.linkKey(old.keys), "the old pairing's keys were kept")
    }

    // MARK: What the page is told

    func testWhatGivingTheNewKeyCameToIsSaidInTheComputersWords() {
        let given = Linker.keyGiven(["class": "done", "outcome": ["done": [String: Any]()]])
        XCTAssertEqual(given["is"] as? String, "given")
        let refused = Linker.keyGiven([
            "class": "nothing_done", "outcome": ["refused": ["why": "try again in an hour"]],
        ])
        XCTAssertEqual(refused["is"] as? String, "failed")
        XCTAssertEqual(refused["why"] as? String, "try again in an hour")
        let late = Linker.keyGiven([
            "class": "nothing_done", "outcome": ["too_old": [String: Any]()],
        ])
        XCTAssertEqual(late["is"] as? String, "failed")
    }
}
