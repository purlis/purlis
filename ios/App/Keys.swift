// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import CryptoKit
import Foundation
import LocalAuthentication
import Security

/// **What the phone keeps of a computer it pairs with** (#9911, ADR 0136 §8): what it read of the
/// computer, and, once paired, the device id the computer gave it.
struct PinnedHome: Codable, Equatable {
    /// The computer's device id.
    var home: String
    /// The computer's public link key.
    var key: Data
    var address: String
    var port: UInt16
    /// This phone's device id there, once paired.
    var device: String?
    /// The Bonjour names to find the computer by.
    var service: String?
    var host: String?
    var pairedAt: Date?

    var paired: Bool { device != nil }
}

/// **The phone's keys for each computer, and what it pinned of it** (ADR 0136 §6 and §8):
///
/// - the **link key**, X25519, in the Keychain, after the first unlock since the phone started, on
///   this device only and never synced;
/// - the **device key**, P-256, in the Secure Enclave, which signs with no unlock;
/// - the **signing key**, P-256, in the Secure Enclave, which signs only after the phone's unlock,
///   a fresh one each time, and which a phone with no passcode cannot make.
///
/// No private key leaves the phone: the Secure Enclave's never leave it at all, and the link key's
/// bytes go only to the Rust in this app, for the handshake. Each computer has keys of its own.
struct Keys {
    /// The Keychain's service for what is kept here.
    var service = "dev.purlis.phone.pairing"
    /// What marks the Secure Enclave keys made here, so a new install finds them.
    var label = "purlis pairing"
    var defaults = UserDefaults.standard

    static let standard = Keys()

    /// Why keys could not be made or used.
    enum Failure: Error, Equatable {
        /// The phone has no passcode, so no signing key can be made.
        case noPasscode
        /// The person did not unlock.
        case unlockCancelled
        /// The Keychain or the Secure Enclave refused.
        case refused(OSStatus)
    }

    // MARK: What is pinned

    /// Every computer this phone keeps, paired or still pairing.
    func homes() -> [PinnedHome] {
        let query: [String: Any] = [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: service,
            kSecMatchLimit as String: kSecMatchLimitAll,
            kSecReturnAttributes as String: true,
            kSecReturnData as String: true,
        ]
        var found: CFTypeRef?
        guard SecItemCopyMatching(query as CFDictionary, &found) == errSecSuccess,
            let items = found as? [[String: Any]]
        else { return [] }
        return items.compactMap { item in
            guard (item[kSecAttrAccount as String] as? String)?.hasSuffix("/home") == true,
                let data = item[kSecValueData as String] as? Data
            else { return nil }
            return try? JSONDecoder().decode(PinnedHome.self, from: data)
        }
        .sorted { $0.home < $1.home }
    }

    /// Keeps `home`, in place of what was kept of it.
    func pin(_ home: PinnedHome) throws {
        try keep(try JSONEncoder().encode(home), as: "\(home.home)/home")
    }

    // MARK: The link key

    /// A new link key's private half: 32 bytes, for the handshake and for `keepLinkKey`.
    func makeLinkKey() -> Data {
        Curve25519.KeyAgreement.PrivateKey().rawRepresentation
    }

    /// Keeps `linkKey` as `home`'s.
    func keepLinkKey(_ linkKey: Data, for home: String) throws {
        try keep(linkKey, as: "\(home)/link")
    }

    /// `home`'s link key, where one is kept.
    func linkKey(for home: String) -> Data? {
        let query: [String: Any] = [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: service,
            kSecAttrAccount as String: "\(home)/link",
            kSecReturnData as String: true,
        ]
        var found: CFTypeRef?
        guard SecItemCopyMatching(query as CFDictionary, &found) == errSecSuccess else {
            return nil
        }
        return found as? Data
    }

    private func keep(_ data: Data, as account: String) throws {
        let item: [String: Any] = [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: service,
            kSecAttrAccount as String: account,
        ]
        SecItemDelete(item as CFDictionary)
        var adding = item
        adding[kSecValueData as String] = data
        adding[kSecAttrAccessible as String] = kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly
        adding[kSecAttrSynchronizable as String] = false
        let status = SecItemAdd(adding as CFDictionary, nil)
        guard status == errSecSuccess else { throw Failure.refused(status) }
    }

    // MARK: The Secure Enclave's keys

    /// Which of a computer's two Secure Enclave keys.
    enum Kind: String {
        case device, signing
    }

    /// Makes `home`'s device and signing keys in the Secure Enclave, in place of any it had.
    func makeEnclaveKeys(for home: String) throws {
        forgetEnclaveKeys(for: home)
        do {
            try makeEnclaveKey(.device, for: home)
            try makeEnclaveKey(.signing, for: home)
        } catch {
            forgetEnclaveKeys(for: home)
            throw error
        }
    }

    private func makeEnclaveKey(_ kind: Kind, for home: String) throws {
        let (protection, flags): (CFString, SecAccessControlCreateFlags) =
            switch kind {
            case .device: (kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly, [.privateKeyUsage])
            case .signing: (kSecAttrAccessibleWhenPasscodeSetThisDeviceOnly, [.privateKeyUsage, .userPresence])
            }
        var failed: Unmanaged<CFError>?
        guard let access = SecAccessControlCreateWithFlags(nil, protection, flags, &failed) else {
            throw Failure.refused(errSecParam)
        }
        let attributes: [String: Any] = [
            kSecAttrKeyType as String: kSecAttrKeyTypeECSECPrimeRandom,
            kSecAttrKeySizeInBits as String: 256,
            kSecAttrTokenID as String: kSecAttrTokenIDSecureEnclave,
            kSecAttrLabel as String: label,
            kSecPrivateKeyAttrs as String: [
                kSecAttrIsPermanent as String: true,
                kSecAttrApplicationTag as String: tag(kind, for: home),
                kSecAttrAccessControl as String: access,
            ] as [String: Any],
        ]
        guard SecKeyCreateRandomKey(attributes as CFDictionary, &failed) != nil else {
            if kind == .signing, !LAContext().canEvaluatePolicy(.deviceOwnerAuthentication, error: nil) {
                throw Failure.noPasscode
            }
            let code = failed.map { CFErrorGetCode($0.takeRetainedValue()) } ?? Int(errSecParam)
            throw Failure.refused(OSStatus(truncatingIfNeeded: code))
        }
    }

    /// The public half of `home`'s `kind` key, in SEC1's uncompressed form.
    func publicKey(_ kind: Kind, for home: String) throws -> Data {
        let key = try enclaveKey(kind, for: home, unlock: nil)
        guard let half = SecKeyCopyPublicKey(key),
            let bytes = SecKeyCopyExternalRepresentation(half, nil)
        else { throw Failure.refused(errSecItemNotFound) }
        return bytes as Data
    }

    /// `bytes` signed by `home`'s `kind` key (ECDSA over SHA-256, DER). The signing key asks for
    /// the phone's unlock, with `reason` in the prompt, each time. Not on the main thread: it waits
    /// for the person.
    func sign(_ bytes: Data, with kind: Kind, for home: String, reason: String) throws -> Data {
        var unlock: LAContext?
        if kind == .signing {
            let fresh = LAContext()
            fresh.localizedReason = reason
            fresh.touchIDAuthenticationAllowableReuseDuration = 0
            unlock = fresh
        }
        let key = try enclaveKey(kind, for: home, unlock: unlock)
        var failed: Unmanaged<CFError>?
        guard
            let signature = SecKeyCreateSignature(
                key, .ecdsaSignatureMessageX962SHA256, bytes as CFData, &failed)
        else {
            let error = failed?.takeRetainedValue()
            if let error, CFErrorGetDomain(error) as String == LAErrorDomain {
                throw Failure.unlockCancelled
            }
            let code = error.map(CFErrorGetCode) ?? Int(errSecParam)
            if code == Int(errSecUserCanceled) { throw Failure.unlockCancelled }
            throw Failure.refused(OSStatus(truncatingIfNeeded: code))
        }
        return signature as Data
    }

    private func enclaveKey(_ kind: Kind, for home: String, unlock: LAContext?) throws -> SecKey {
        var query: [String: Any] = [
            kSecClass as String: kSecClassKey,
            kSecAttrApplicationTag as String: tag(kind, for: home),
            kSecAttrKeyType as String: kSecAttrKeyTypeECSECPrimeRandom,
            kSecReturnRef as String: true,
        ]
        if let unlock { query[kSecUseAuthenticationContext as String] = unlock }
        var found: CFTypeRef?
        let status = SecItemCopyMatching(query as CFDictionary, &found)
        guard status == errSecSuccess, let found else { throw Failure.refused(status) }
        // A key reference is what this query returns.
        return found as! SecKey
    }

    private func tag(_ kind: Kind, for home: String) -> Data {
        Data("dev.purlis.phone.\(home).\(kind.rawValue)".utf8)
    }

    private func forgetEnclaveKeys(for home: String) {
        for kind in [Kind.device, .signing] {
            SecItemDelete(
                [
                    kSecClass as String: kSecClassKey,
                    kSecAttrApplicationTag as String: tag(kind, for: home),
                ] as CFDictionary)
        }
    }

    // MARK: Forgetting

    /// Forgets `home` on this phone: its keys and what was pinned of it.
    func forget(_ home: String) {
        forgetEnclaveKeys(for: home)
        for account in ["\(home)/link", "\(home)/home"] {
            SecItemDelete(
                [
                    kSecClass as String: kSecClassGenericPassword,
                    kSecAttrService as String: service,
                    kSecAttrAccount as String: account,
                ] as CFDictionary)
        }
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
        SecItemDelete(
            [
                kSecClass as String: kSecClassKey,
                kSecAttrLabel as String: label,
            ] as CFDictionary)
        defaults.set(true, forKey: mark)
    }
}
