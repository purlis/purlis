// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import CryptoKit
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

/// A computer that holds the old key and takes a new one, in place of Rust's client, which needs a
/// computer to link with. It keeps what each key signed.
private final class TakesAKey: Client, @unchecked Sendable {
    static let ofItself = Data("the new key's own words".utf8)
    static let whole = Data("the whole action".utf8)
    private(set) var given: Data?
    private(set) var proof: Data?
    private(set) var signature: Data?
    private(set) var forgotten: [String] = []
    /// Whether it was last told that the key in use is one a changed face does not end.
    private(set) var outlasts: Bool?

    override func connect(linkKey: Data) throws -> Data { Data() }
    override func closed() -> LinkEnded { .wentAway }
    override func tick() -> ClientStep { ClientStep(send: Data(), events: []) }
    override func answers() -> String { "[]" }
    override func approval(
        held: HeldKeys, biometry: Biometry, stands: BiometryStands, gone: Bool, outlasts: Bool
    ) -> String? {
        self.outlasts = outlasts
        return nil
    }
    override func keys(held: HeldKeys) -> KeysNow {
        KeysNow(signs: .signing, forgetSigning: false, forgetNext: false)
    }
    override func giveKey(key: Data, biometry: Biometry) -> NewKey? {
        given = key
        return NewKey(action: "A", signs: Self.ofItself)
    }
    override func proveKey(action: String, proof: Data) -> Made {
        self.proof = proof
        let made = Prepared(action: action, needsUnlock: true, signs: Self.whole, reason: "")
        return Made(prepared: made, refused: nil)
    }
    override func act(action: String, signature: Data?) -> ClientStep {
        self.signature = signature
        let acted = #"{"class":"done","outcome":{"done":{}}}"#
        return ClientStep(send: Data(), events: [.acted(action: action, acted: acted)])
    }
    override func forget(action: String) { forgotten.append(action) }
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

    private func link(with client: Client? = nil) -> Linker {
        let linker: Linker
        if let client {
            linker = Linker(
                keys: keys, biometrics: person.biometrics, pairing: { false },
                center: NotificationCenter(), clientOf: { _ in client })
        } else {
            linker = Linker(
                keys: keys, biometrics: person.biometrics, pairing: { false },
                center: NotificationCenter())
        }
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

    func testAReasonThisAppDoesNotKnowIsNotTakenAsReadyNorAsLocked() {
        for code in [LAError.Code.notInteractive.rawValue, 4242, nil] {
            XCTAssertEqual(
                Biometrics.stands(code, hasNone: false), .unavailable, "\(String(describing: code))")
        }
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

    private func signed(_ bytes: Data, _ signature: Data?, by half: Data) throws -> Bool {
        let key = try P256.Signing.PublicKey(x963Representation: half)
        let signature = try P256.Signing.ECDSASignature(
            derRepresentation: try XCTUnwrap(signature))
        return key.isValidSignature(signature, for: bytes)
    }

    func testOnePromptCoversBothKeysOfTheStep() async throws {
        let (linker, pinned, next) = try linkedWithANextKey()
        let old = try XCTUnwrap(try kept().signing)

        let came = await linker.signatures(
            [(Data([1]), next), (Data([2]), old)], of: pinned.keys, reason: "Make a new key")

        guard case .made(let made) = came else { return XCTFail("\(came)") }
        XCTAssertEqual(made.count, 2)
        XCTAssertEqual(person.asked, ["Make a new key"])
        XCTAssertEqual(enclave.unlocks.count, 2)
        let unlock = try XCTUnwrap(person.given.first)
        XCTAssertTrue(enclave.unlocks.allSatisfy { $0 === unlock })
    }

    func testChangingTheKeyAsksOnceForBothSignaturesAndKeepsTheOldKey() async throws {
        let pinned = try keys.pair(try aside())
        let old = try XCTUnwrap(try kept().signing)
        let client = TakesAKey(noHandle: Client.NoHandle())
        let linker = link(with: client)

        let came = await linker.changeKey()

        XCTAssertEqual(came["is"] as? String, "given", "\(came)")
        XCTAssertEqual(person.asked.count, 1)
        XCTAssertEqual(enclave.unlocks.count, 2)
        let unlock = try XCTUnwrap(person.given.first)
        XCTAssertTrue(enclave.unlocks.allSatisfy { $0 === unlock })
        let new = try XCTUnwrap(client.given)
        XCTAssertTrue(try signed(TakesAKey.ofItself, client.proof, by: new))
        XCTAssertTrue(try signed(TakesAKey.whole, client.signature, by: old.half))
        XCTAssertEqual(try kept().signing, old)
        XCTAssertEqual(try kept().next?.half, new)
        XCTAssertEqual(try keys.publicKey(old.slot, of: pinned.keys), old.half)
    }

    func testADeclinedChangeOfTheKeyGivesNothingAndKeepsTheOldKeyAlone() async throws {
        _ = try keys.pair(try aside())
        let old = try XCTUnwrap(try kept().signing)
        let client = TakesAKey(noHandle: Client.NoHandle())
        let linker = link(with: client)
        person.refuses = .declined

        let came = await linker.changeKey()

        XCTAssertEqual(came["is"] as? String, "declined", "\(came)")
        XCTAssertNil(client.signature)
        XCTAssertEqual(client.forgotten, ["A"])
        XCTAssertEqual(try kept(), ApprovalKeys(signing: old))
    }

    func testAKeyThatApprovesSignsNothingWithoutFaceIDOrTouchID() throws {
        let pinned = try keys.pair(try aside())
        _ = try giveANextKey(pinned)
        for kind in [Keys.Kind.signing, .approval] {
            XCTAssertThrowsError(try keys.sign(Data([7]), with: kind, of: pinned.keys)) { error in
                XCTAssertEqual(error as? Keys.Failure, .noUnlock, "\(kind)")
            }
        }
        XCTAssertNoThrow(try keys.sign(Data([7]), with: .device, of: pinned.keys))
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

    func testTheOldKeyStaysWhileTheComputerHasNotSaidOnThisLinkThatItIsOver() throws {
        let (linker, pinned, next) = try linkedWithANextKey()
        let old = try XCTUnwrap(try kept().signing)

        linker.settle(KeysNow(signs: .next, forgetSigning: false, forgetNext: false))

        XCTAssertEqual(try kept(), ApprovalKeys(signing: old, next: next))
        XCTAssertNoThrow(try keys.publicKey(old.slot, of: pinned.keys))
        XCTAssertNoThrow(try keys.publicKey(next.slot, of: pinned.keys))
    }

    func testNoKeyGoesWhereThePhoneCouldNotKeepTheChange() throws {
        final class Flag { var on = false }
        let refuses = Flag()
        keys.readPins = {
            refuses.on ? errSecInteractionNotAllowed : SecItemCopyMatching($0, &$1)
        }
        let (linker, pinned, next) = try linkedWithANextKey()
        let old = try XCTUnwrap(try kept().signing)
        refuses.on = true
        for now in [
            KeysNow(signs: .next, forgetSigning: true, forgetNext: false),
            KeysNow(signs: nil, forgetSigning: true, forgetNext: false),
            KeysNow(signs: .signing, forgetSigning: false, forgetNext: true),
        ] {
            linker.settle(now)
            XCTAssertNoThrow(try keys.publicKey(old.slot, of: pinned.keys), "\(now)")
            XCTAssertNoThrow(try keys.publicKey(next.slot, of: pinned.keys), "\(now)")
        }

        refuses.on = false
        XCTAssertEqual(try kept(), ApprovalKeys(signing: old, next: next))
        linker.settle(KeysNow(signs: .next, forgetSigning: true, forgetNext: false))
        XCTAssertEqual(try kept(), ApprovalKeys(signing: next))
        XCTAssertThrowsError(try keys.publicKey(old.slot, of: pinned.keys))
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

    func testAKeyFromBeforeApprovalKeysThatIOSFindsNoMoreHasEnded() async throws {
        let (linker, pinned) = try linked()
        let old = try XCTUnwrap(try kept().signing)
        XCTAssertNil(old.madeUnder)
        enclave.failsToSign = errSecItemNotFound
        _ = await linker.signatures([(Data([7]), old)], of: pinned.keys, reason: "Allow")
        XCTAssertEqual(try kept(), ApprovalKeys(gone: old.half))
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
        let unavailable = await madeFor(.unavailable).outcome
        XCTAssertEqual(unavailable, .ended("unlock_unavailable", said: nil))
        XCTAssertEqual(enclave.count, 0)
    }

    func testAPairingSaysWhyFaceIDCouldNotBeUsed() {
        let said: [(BiometryStands, String)] = [
            (.locked, "unlock_locked"), (.notSetUp, "unlock_not_set_up"),
            (.offForPurlis, "unlock_off"), (.noneHere, "unlock_none_here"),
            (.unavailable, "unlock_unavailable"), (.ready, "unlock_unavailable"),
        ]
        for (stands, word) in said { XCTAssertEqual(Pairer.unusable(stands), word, "\(stands)") }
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

    func testOnlyAKeyFromBeforeApprovalKeysOutlastsAChangedFace() throws {
        let pinned = try keys.pair(try aside())
        let client = TakesAKey(noHandle: Client.NoHandle())
        _ = link(with: client)
        XCTAssertEqual(client.outlasts, true)

        // iOS deletes it with the passcode.
        person.found.hasPasscode = false
        let withNoPasscode = TakesAKey(noHandle: Client.NoHandle())
        _ = link(with: withNoPasscode)
        XCTAssertEqual(withNoPasscode.outlasts, false)
        person.found.hasPasscode = true

        let next = try giveANextKey(pinned)
        try keys.changeApprovals(of: pinned.keys) { $0 = ApprovalKeys(signing: next) }
        let withAnApprovalKey = TakesAKey(noHandle: Client.NoHandle())
        _ = link(with: withAnApprovalKey)
        XCTAssertEqual(withAnApprovalKey.outlasts, false)
    }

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
