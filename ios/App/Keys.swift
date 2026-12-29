// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import CryptoKit
import Foundation
import LocalAuthentication
import Security

/// **What the phone keeps of a computer it pairs with** (#9911, ADR 0136 §8): what it read of the
/// computer, which of its key sets is for it, and, once paired, the device id the computer gave it.
struct PinnedHome: Codable, Equatable {
    /// The computer's device id.
    var home: String
    /// The computer's public link key.
    var key: Data
    var address: String
    var port: UInt16
    /// The id of this phone's key set for the computer (`Keys`).
    var keys: String
    /// This phone's device id there, once paired.
    var device: String?
    /// The Bonjour names to find the computer by.
    var service: String?
    var host: String?
    var pairedAt: Date?
    /// Its place among the phone's computers: a counter, as the phone's clock may be set back. One
    /// paired by an app that kept none comes before those that have one.
    var order: Int?
    /// The computer's name, as a link to it last said it (#10101).
    var name: String?
    /// The phone introduced itself and did not hear whether it was paired: its keys are kept, so
    /// an ordinary link can find out (ADR 0136 §4, step 10).
    var introduced = false
    /// When it introduced itself: the computer may still confirm it until its pairing times out.
    var introducedAt: Date?
    /// The keys this phone approves with there. None in a pairing an app before approval keys
    /// made, whose one key is its signing key.
    var approvals: ApprovalKeys?
}

/// **One key that signs what this phone allows, replies, starts and sends** (ADR 0136 as amended
/// 2026-12-26): where it is kept, its public half, which outlives it, and the enrolment state it
/// was made under, which says whether the face or fingerprints changed since. None for a key made
/// before approval keys, which a changed face does not end.
struct ApprovalKey: Codable, Equatable {
    var slot: Keys.Kind
    var half: Data
    var madeUnder: Data?
}

/// **The keys this phone approves with on one computer.**
struct ApprovalKeys: Codable, Equatable {
    /// The one in use. None where the phone is reading only.
    var signing: ApprovalKey?
    /// A new one the computer has not begun to use.
    var next: ApprovalKey?
    /// The public half of the one that ended, until this phone pairs again.
    var gone: Data?

    /// The keys as Rust reads them.
    var held: HeldKeys { HeldKeys(signing: signing?.half, next: next?.half) }
}

/// **The phone's keys for each computer, and what it pinned of it** (ADR 0136 §6 and §8).
///
/// A pairing makes a **key set** of its own, named by a random id:
///
/// - the **link key**, X25519, in the Keychain, after the first unlock since the phone started, on
///   this device only and never synced;
/// - the **device key**, P-256, in the Secure Enclave, which signs with no unlock;
/// - the **approval key**, P-256, in the Secure Enclave, which signs only after Face ID or Touch
///   ID, a fresh one each time, and never after the passcode in its place (ADR 0136 as amended
///   2026-12-26). iOS ends it when the enrolled face or fingerprints change. A phone with neither
///   makes none, and is reading only. A pairing from before approval keys has a **signing key**
///   until its step is taken, and the two are kept in two places, so one can take over from the
///   other.
///
/// A pairing under way is pinned **aside** from the computer's pairing, so a code that does not
/// pair leaves the pairing the phone had. Only a pairing that pairs takes its place.
///
/// No private key leaves the phone: the Secure Enclave's never leave it at all, and the link key's
/// bytes go only to the Rust in this app, for the handshake.
struct Keys {
    /// The Keychain's service for what is kept here.
    var service = "dev.purlis.phone.pairing"
    /// What marks the Secure Enclave keys made here, so a new install finds them.
    var label = "purlis pairing"
    var defaults = UserDefaults.standard
    var enclave: any Enclave = SecureEnclave()
    /// Deletes a Keychain item, and says what came of it: the tests say it was refused.
    var deleteItem: (CFDictionary) -> OSStatus = { SecItemDelete($0) }
    /// Reads what is pinned from the Keychain: the tests say it did not answer.
    var readPins: (CFDictionary, inout CFTypeRef?) -> OSStatus = { SecItemCopyMatching($0, &$1) }

    static let standard = Keys()

    /// Why keys could not be made or used.
    enum Failure: Error, Equatable {
        /// The phone has no passcode, so no signing key can be made.
        case noPasscode
        /// The person did not unlock.
        case unlockCancelled
        /// A key that approves was to sign with no Face ID or Touch ID given for it.
        case noUnlock
        /// The phone has a pairing with this computer, under another key of the computer's.
        case otherKey
        /// The Keychain or the Secure Enclave refused.
        case refused(OSStatus)
    }

    /// Which of a key set's Secure Enclave keys. `signing` and `approval` are two places for keys
    /// that approve: a new one is made in the place the one in use does not have.
    enum Kind: String, Codable {
        case device, signing, approval

        /// The other place for a key that approves.
        var other: Kind { self == .signing ? .approval : .signing }
    }

    // MARK: What is pinned

    /// Every computer this phone is paired with, in the order they were first paired, so one
    /// added never takes the place of the one the phone shows.
    func homes() -> [PinnedHome] {
        (try? readHomes()) ?? []
    }

    /// `homes`, or why the Keychain did not say.
    func readHomes() throws -> [PinnedHome] {
        try pins(endingWith: "/home")
    }

    /// The pairings under way, or introduced and not heard of since.
    func aside() -> [PinnedHome] {
        (try? pins(endingWith: "/aside")) ?? []
    }

    /// What is pinned under a name ending with `suffix`, in order. Throws where the Keychain does
    /// not say, which is not the same as nothing pinned.
    private func pins(endingWith suffix: String) throws -> [PinnedHome] {
        let query: [String: Any] = [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: service,
            kSecMatchLimit as String: kSecMatchLimitAll,
            kSecReturnAttributes as String: true,
            kSecReturnData as String: true,
        ]
        var found: CFTypeRef?
        let status = readPins(query as CFDictionary, &found)
        if status == errSecItemNotFound { return [] }
        guard status == errSecSuccess, let items = found as? [[String: Any]] else {
            throw Failure.refused(status)
        }
        return items.compactMap { item in
            guard (item[kSecAttrAccount as String] as? String)?.hasSuffix(suffix) == true,
                let data = item[kSecValueData as String] as? Data
            else { return nil }
            return try? JSONDecoder().decode(PinnedHome.self, from: data)
        }
        .sorted { ($0.order ?? 0, $0.home) < ($1.order ?? 0, $1.home) }
    }

    /// Pins a pairing under way, aside from the computer's pairing.
    func pinAside(_ home: PinnedHome) throws {
        try keep(try JSONEncoder().encode(home), as: "\(home.keys)/aside")
    }

    /// **Makes `home` the computer's pairing**, and gives it as it is kept: the pairing under way
    /// is no longer aside, and every other pairing kept aside for the same computer goes with its
    /// keys, so none can come back in its place. Paired again under the same key of the computer's,
    /// it takes the place and the name of the pairing before, whose key set is forgotten. Under
    /// another key it is refused (`otherKey`) and nothing changes: the person removes the pairing
    /// they have first.
    @discardableResult
    func pair(_ home: PinnedHome) throws -> PinnedHome {
        let had = try readHomes()
        let before = had.first { $0.home == home.home }
        var home = home
        if let before {
            guard before.key == home.key else { throw Failure.otherKey }
            home.order = before.order
            home.name = home.name ?? before.name
        } else {
            home.order = (had.compactMap(\.order).max() ?? 0) + 1
        }
        try keep(try JSONEncoder().encode(home), as: "\(home.home)/home")
        delete(account: "\(home.keys)/aside")
        if let before, before.keys != home.keys { forgetKeySet(before.keys) }
        for other in aside() where other.home == home.home && other.keys != home.keys {
            forgetAside(other)
        }
        return home
    }

    /// **Makes a pairing kept aside the computer's, where nothing else is** (ADR 0136 §4, step 10):
    /// it introduced itself and the computer let its keys in. Never in place of a pairing the phone
    /// has: one that works stays, and the aside goes. Whether it became the pairing.
    @discardableResult
    func promote(_ pinned: PinnedHome) throws -> Bool {
        guard !homes().contains(where: { $0.home == pinned.home }) else {
            forgetAside(pinned)
            return false
        }
        var paired = pinned
        paired.introduced = false
        paired.pairedAt = paired.pairedAt ?? Date()
        try pair(paired)
        return true
    }

    /// Keeps the name the computer of the pairing `pinned` says it has, where the phone still has
    /// that pairing. The pairing as it is kept now.
    func rename(_ pinned: PinnedHome, to name: String) throws -> PinnedHome {
        guard var kept = homes().first(where: { $0.keys == pinned.keys }) else { return pinned }
        kept.name = name
        try keep(try JSONEncoder().encode(kept), as: "\(kept.home)/home")
        return kept
    }

    /// The keys the pairing `pinned` approves with. One made before approval keys has its signing
    /// key alone.
    func approvals(_ pinned: PinnedHome) -> ApprovalKeys {
        if let kept = pinned.approvals { return kept }
        let half = try? publicKey(.signing, of: pinned.keys)
        return ApprovalKeys(signing: half.map { ApprovalKey(slot: .signing, half: $0) })
    }

    /// Changes the keys the computer's pairing of key set `id` approves with, as they are kept. The
    /// pairing as it is kept now, or none where the phone has it no more.
    @discardableResult
    func changeApprovals(of id: String, _ change: (inout ApprovalKeys) -> Void) throws
        -> PinnedHome?
    {
        guard var kept = try readHomes().first(where: { $0.keys == id }) else { return nil }
        var approvals = approvals(kept)
        change(&approvals)
        kept.approvals = approvals
        try keep(try JSONEncoder().encode(kept), as: "\(kept.home)/home")
        return kept
    }

    /// Forgets a pairing under way, keys and all, unless a pairing holds the same key set: then
    /// only what was pinned aside goes, and the pairing keeps its keys. Whether it is all gone.
    @discardableResult
    func forgetAside(_ home: PinnedHome) -> Bool {
        guard let homes = try? readHomes() else { return false }
        if !homes.contains(where: { $0.keys == home.keys }) {
            // What is pinned goes last: it names the keys, for another try.
            guard forgetKeySet(home.keys) else { return false }
        }
        return delete(account: "\(home.keys)/aside")
    }

    /// Forgets the pairing with the computer `home` on this phone: its keys and what was pinned,
    /// and every pairing kept aside for it, so a removed pairing never comes back. Whether it is
    /// all gone: where something of it could not be deleted the pairing stays listed, so it can be
    /// removed again.
    @discardableResult
    func forget(_ home: String) -> Bool {
        guard let homes = try? readHomes(),
            let asides = try? pins(endingWith: "/aside")
        else { return false }
        var gone = true
        for pinned in homes where pinned.home == home { gone = forgetKeySet(pinned.keys) && gone }
        for pinned in asides where pinned.home == home { gone = forgetAside(pinned) && gone }
        return gone && delete(account: "\(home)/home")
    }

    /// **The answers kept for a day for the computer of key set `id`** (#9765), as Rust wrote
    /// them, where any are. They are the key set's, so forgetting the pairing forgets them.
    func keptAnswers(of id: String) -> String? {
        let query: [String: Any] = [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: service,
            kSecAttrAccount as String: "\(id)/kept",
            kSecReturnData as String: true,
        ]
        var found: CFTypeRef?
        guard SecItemCopyMatching(query as CFDictionary, &found) == errSecSuccess,
            let data = found as? Data
        else { return nil }
        return String(data: data, encoding: .utf8)
    }

    /// Keeps `kept`, the answers Rust keeps for a day, for the key set `id`, through a close of
    /// the app: on this device only, never synced.
    func keepAnswers(_ kept: String, of id: String) throws {
        try keep(Data(kept.utf8), as: "\(id)/kept")
    }

    /// Forgets every pairing under way that a run of the app left unfinished, and keeps those that
    /// introduced themselves (`PinnedHome.introduced`).
    func forgetUnfinished() {
        for pinned in aside() where !pinned.introduced { forgetAside(pinned) }
    }

    // MARK: Key sets

    /// A new link key's private half: 32 bytes, for the handshake and for `makeKeySet`.
    func makeLinkKey() -> Data {
        Curve25519.KeyAgreement.PrivateKey().rawRepresentation
    }

    /// **Makes a key set**: keeps `linkKey`, and makes the device key and, where the phone
    /// `approves`, a key to approve with. Its id.
    func makeKeySet(linkKey: Data, approves: Bool = true) throws -> String {
        let id = UUID().uuidString
        do {
            try enclave.make(.device, tag: tag(.device, id), label: label)
            if approves { try enclave.make(.signing, tag: tag(.signing, id), label: label) }
            try keep(linkKey, as: "\(id)/link")
            return id
        } catch {
            forgetKeySet(id)
            throw error
        }
    }

    /// The link key of the key set `id`, where it is kept.
    func linkKey(_ id: String) -> Data? {
        let query: [String: Any] = [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: service,
            kSecAttrAccount as String: "\(id)/link",
            kSecReturnData as String: true,
        ]
        var found: CFTypeRef?
        guard SecItemCopyMatching(query as CFDictionary, &found) == errSecSuccess else {
            return nil
        }
        return found as? Data
    }

    /// The public half of the key set `id`'s `kind` key, in SEC1's uncompressed form.
    func publicKey(_ kind: Kind, of id: String) throws -> Data {
        try enclave.publicKey(tag: tag(kind, id))
    }

    /// Makes a key to approve with in the place `slot` of the key set `id`, where the phone's
    /// enrolment state is `enrolled`.
    func makeApprovalKey(_ slot: Kind, of id: String, under enrolled: Data?) throws -> ApprovalKey {
        try enclave.make(slot, tag: tag(slot, id), label: label)
        return ApprovalKey(slot: slot, half: try publicKey(slot, of: id), madeUnder: enrolled)
    }

    /// Forgets the key in the place `slot` of the key set `id`.
    func forgetKey(_ slot: Kind, of id: String) {
        enclave.forget(tag: tag(slot, id))
    }

    /// `bytes` signed by the key set `id`'s `kind` key (ECDSA over SHA-256, DER). A key that
    /// approves signs only with `unlock`, the Face ID or Touch ID the person gave for this one act
    /// (`Biometrics.ask`), and throws without it; the device key needs none.
    func sign(_ bytes: Data, with kind: Kind, of id: String, unlock: LAContext? = nil) throws -> Data {
        guard kind == .device || unlock != nil else { throw Failure.noUnlock }
        return try enclave.sign(bytes, tag: tag(kind, id), unlock: unlock)
    }

    /// Forgets all it can of the key set `id`. Whether nothing of it is left.
    @discardableResult
    private func forgetKeySet(_ id: String) -> Bool {
        let gone = [
            enclave.forget(tag: tag(.device, id)),
            enclave.forget(tag: tag(.signing, id)),
            enclave.forget(tag: tag(.approval, id)),
            delete(account: "\(id)/link"),
            delete(account: "\(id)/kept"),
        ]
        return gone.allSatisfy { $0 }
    }

    private func tag(_ kind: Kind, _ id: String) -> Data {
        Data("dev.purlis.phone.\(id).\(kind.rawValue)".utf8)
    }

    // MARK: The Keychain

    /// Keeps `data` under `account`: updated in place where it is kept, so no moment holds
    /// neither the old nor the new, and added where it is not.
    private func keep(_ data: Data, as account: String) throws {
        let item: [String: Any] = [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: service,
            kSecAttrAccount as String: account,
        ]
        let changed: [String: Any] = [
            kSecValueData as String: data,
            kSecAttrAccessible as String: kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly,
        ]
        let updated = SecItemUpdate(item as CFDictionary, changed as CFDictionary)
        if updated == errSecSuccess { return }
        guard updated == errSecItemNotFound else { throw Failure.refused(updated) }
        var adding = item.merging(changed) { _, new in new }
        adding[kSecAttrSynchronizable as String] = false
        let status = SecItemAdd(adding as CFDictionary, nil)
        guard status == errSecSuccess else { throw Failure.refused(status) }
    }

    /// Whether nothing is kept under `account` now.
    @discardableResult
    private func delete(account: String) -> Bool {
        let status = deleteItem(
            [
                kSecClass as String: kSecClassGenericPassword,
                kSecAttrService as String: service,
                kSecAttrAccount as String: account,
            ] as CFDictionary)
        return status == errSecSuccess || status == errSecItemNotFound
    }

    /// **What an install of the app before this one left, wiped** (ADR 0136 §8). The Keychain
    /// outlives the app, and its settings do not, so a first start finds no mark in them and wipes
    /// every key and pin, then sets the mark.
    func wipeWhatAnOldInstallLeft() {
        let mark = "\(service).installed"
        guard !defaults.bool(forKey: mark) else { return }
        SecItemDelete(
            [
                kSecClass as String: kSecClassGenericPassword,
                kSecAttrService as String: service,
            ] as CFDictionary)
        enclave.forgetAll(label: label)
        defaults.set(true, forKey: mark)
    }
}

/// **Where a key set's P-256 keys are made and used.** The app's is the Secure Enclave; a
/// simulator has none, so the tests bring keys of their own.
protocol Enclave {
    func make(_ kind: Keys.Kind, tag: Data, label: String) throws
    func publicKey(tag: Data) throws -> Data
    func sign(_ bytes: Data, tag: Data, unlock: LAContext?) throws -> Data
    /// Whether nothing of the key is left.
    @discardableResult
    func forget(tag: Data) -> Bool
    func forgetAll(label: String)
}

/// **The phone's Secure Enclave**: its keys never leave it.
struct SecureEnclave: Enclave {
    func make(_ kind: Keys.Kind, tag: Data, label: String) throws {
        forget(tag: tag)
        let (protection, flags): (CFString, SecAccessControlCreateFlags) =
            switch kind {
            case .device:
                (kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly, [.privateKeyUsage])
            case .signing, .approval:
                (
                    kSecAttrAccessibleWhenPasscodeSetThisDeviceOnly,
                    [.privateKeyUsage, .biometryCurrentSet]
                )
            }
        var failed: Unmanaged<CFError>?
        guard let access = SecAccessControlCreateWithFlags(nil, protection, flags, &failed) else {
            throw Keys.Failure.refused(errSecParam)
        }
        let attributes: [String: Any] = [
            kSecAttrKeyType as String: kSecAttrKeyTypeECSECPrimeRandom,
            kSecAttrKeySizeInBits as String: 256,
            kSecAttrTokenID as String: kSecAttrTokenIDSecureEnclave,
            kSecAttrLabel as String: label,
            kSecPrivateKeyAttrs as String: [
                kSecAttrIsPermanent as String: true,
                kSecAttrApplicationTag as String: tag,
                kSecAttrAccessControl as String: access,
            ] as [String: Any],
        ]
        guard SecKeyCreateRandomKey(attributes as CFDictionary, &failed) != nil else {
            if kind != .device,
                !LAContext().canEvaluatePolicy(.deviceOwnerAuthentication, error: nil)
            {
                throw Keys.Failure.noPasscode
            }
            let code = failed.map { CFErrorGetCode($0.takeRetainedValue()) } ?? Int(errSecParam)
            throw Keys.Failure.refused(OSStatus(truncatingIfNeeded: code))
        }
    }

    func publicKey(tag: Data) throws -> Data {
        let key = try found(tag: tag, unlock: nil)
        guard let half = SecKeyCopyPublicKey(key),
            let bytes = SecKeyCopyExternalRepresentation(half, nil)
        else { throw Keys.Failure.refused(errSecItemNotFound) }
        return bytes as Data
    }

    func sign(_ bytes: Data, tag: Data, unlock: LAContext?) throws -> Data {
        let key = try found(tag: tag, unlock: unlock)
        var failed: Unmanaged<CFError>?
        guard
            let signature = SecKeyCreateSignature(
                key, .ecdsaSignatureMessageX962SHA256, bytes as CFData, &failed)
        else {
            let error = failed?.takeRetainedValue()
            if let error, CFErrorGetDomain(error) as String == LAErrorDomain {
                throw Keys.Failure.unlockCancelled
            }
            let code = error.map(CFErrorGetCode) ?? Int(errSecParam)
            if code == Int(errSecUserCanceled) { throw Keys.Failure.unlockCancelled }
            throw Keys.Failure.refused(OSStatus(truncatingIfNeeded: code))
        }
        return signature as Data
    }

    private func found(tag: Data, unlock: LAContext?) throws -> SecKey {
        var query: [String: Any] = [
            kSecClass as String: kSecClassKey,
            kSecAttrApplicationTag as String: tag,
            kSecAttrKeyType as String: kSecAttrKeyTypeECSECPrimeRandom,
            kSecReturnRef as String: true,
        ]
        if let unlock { query[kSecUseAuthenticationContext as String] = unlock }
        var found: CFTypeRef?
        let status = SecItemCopyMatching(query as CFDictionary, &found)
        guard status == errSecSuccess, let found else { throw Keys.Failure.refused(status) }
        // A key reference is what this query returns.
        return found as! SecKey
    }

    @discardableResult
    func forget(tag: Data) -> Bool {
        let status = SecItemDelete(
            [
                kSecClass as String: kSecClassKey,
                kSecAttrApplicationTag as String: tag,
            ] as CFDictionary)
        return status == errSecSuccess || status == errSecItemNotFound
    }

    func forgetAll(label: String) {
        SecItemDelete(
            [
                kSecClass as String: kSecClassKey,
                kSecAttrLabel as String: label,
            ] as CFDictionary)
    }
}
