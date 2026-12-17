// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import Foundation
import Security

/// **A P-256 key the app can use and never read**: in the Secure Enclave, or, where there is
/// none, in the Keychain, saying so. It is the device key's kind (ADR 0136 §3), used with no
/// unlock. The signing key adds `.userPresence` to the same flags, which needs a person to pass.
struct PhoneKey {
    struct Trouble: Error, CustomStringConvertible {
        let description: String
    }

    let kept: String
    /// Why it is not in the Secure Enclave, where it is not.
    let trouble: String?
    private let key: SecKey
    private static let tag = Data("dev.purlis.phone.trial.device-key".utf8)

    /// Makes a new key, kept in this device's Keychain alone.
    static func make() throws -> PhoneKey {
        remove()
        do {
            return PhoneKey(kept: "secure-enclave", trouble: nil, key: try create(enclave: true))
        } catch {
            return PhoneKey(
                kept: "keychain", trouble: String(describing: error),
                key: try create(enclave: false))
        }
    }

    private init(kept: String, trouble: String?, key: SecKey) {
        self.kept = kept
        self.trouble = trouble
        self.key = key
    }

    private static func create(enclave: Bool) throws -> SecKey {
        var trouble: Unmanaged<CFError>?
        guard
            let access = SecAccessControlCreateWithFlags(
                nil, kSecAttrAccessibleWhenUnlockedThisDeviceOnly,
                enclave ? .privateKeyUsage : [], &trouble)
        else { throw said(trouble) }
        var asked: [CFString: Any] = [
            kSecAttrKeyType: kSecAttrKeyTypeECSECPrimeRandom,
            kSecAttrKeySizeInBits: 256,
            kSecPrivateKeyAttrs: [
                kSecAttrIsPermanent: true,
                kSecAttrApplicationTag: tag,
                kSecAttrAccessControl: access,
            ] as [CFString: Any],
        ]
        if enclave { asked[kSecAttrTokenID] = kSecAttrTokenIDSecureEnclave }
        guard let key = SecKeyCreateRandomKey(asked as CFDictionary, &trouble) else {
            throw said(trouble)
        }
        return key
    }

    /// The public key in SEC1 form, as the client protocol writes one.
    func publicKey() throws -> Data {
        var trouble: Unmanaged<CFError>?
        guard let known = SecKeyCopyPublicKey(key),
            let sec1 = SecKeyCopyExternalRepresentation(known, &trouble)
        else { throw Self.said(trouble) }
        return sec1 as Data
    }

    /// The signature over `bytes`: ECDSA over SHA-256, in DER.
    func sign(_ bytes: Data) throws -> Data {
        var trouble: Unmanaged<CFError>?
        guard
            let der = SecKeyCreateSignature(
                key, .ecdsaSignatureMessageX962SHA256, bytes as CFData, &trouble)
        else { throw Self.said(trouble) }
        return der as Data
    }

    func forget() { Self.remove() }

    private static func remove() {
        SecItemDelete([kSecClass: kSecClassKey, kSecAttrApplicationTag: tag] as CFDictionary)
    }

    private static func said(_ trouble: Unmanaged<CFError>?) -> Trouble {
        Trouble(description: trouble.map { "\($0.takeRetainedValue())" } ?? "no reason given")
    }
}
