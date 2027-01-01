// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import Foundation
import LocalAuthentication

/// **The phone's Face ID or Touch ID, as iOS says it** (ADR 0136 as amended 2026-12-26): how it
/// stands now, and the one prompt every approval is signed after. The prompt takes Face ID or Touch
/// ID alone, and has no button for the passcode. A simulator has no enrolled face to try, so the
/// tests bring answers of their own.
struct Biometrics {
    /// What iOS says of it, looked at without asking the person anything.
    struct Found: Equatable {
        var biometry = Biometry.face
        var stands = BiometryStands.ready
        /// The enrolment state: another one once a face or a fingerprint is added or removed.
        var enrolled: Data?
        /// Whether the phone has a passcode: one without can't pair.
        var hasPasscode = true

        /// What the page calls how it stands.
        var word: String {
            switch stands {
            case .ready: return "ready"
            case .locked: return "locked"
            case .notSetUp: return "not_set_up"
            case .offForPurlis: return "off_for_purlis"
            case .noneHere: return "none_here"
            case .unavailable: return "unavailable"
            }
        }

        /// What it is called on this phone.
        var name: String { biometry == .touch ? "Touch ID" : "Face ID" }
    }

    /// Why the prompt gave nothing to sign with.
    enum Refused: Error, Equatable {
        /// The person cancelled it, or it did not know them.
        case declined
        /// It can't be used now: how it stands says why.
        case unusable
    }

    var look: () -> Found = Self.lookAtThePhone
    /// Asks the person, for `reason`: what signs until it is let go of, for this one act.
    var ask: (_ reason: String) async throws -> LAContext = Self.askThePerson

    private static func lookAtThePhone() -> Found {
        let context = LAContext()
        var why: NSError?
        let isReady = context.canEvaluatePolicy(
            .deviceOwnerAuthenticationWithBiometrics, error: &why)
        var found = Found()
        // iOS says which one the phone has whether or not it may be used now.
        found.biometry = context.biometryType == .touchID ? .touch : .face
        found.enrolled = context.evaluatedPolicyDomainState
        found.hasPasscode = LAContext().canEvaluatePolicy(.deviceOwnerAuthentication, error: nil)
        found.stands =
            isReady ? .ready : stands(why?.code, hasNone: context.biometryType == .none)
        return found
    }

    /// How it stands where iOS says that it can't be used, by the error's `code`.
    static func stands(_ code: Int?, hasNone: Bool) -> BiometryStands {
        if hasNone { return .noneHere }
        switch code.flatMap(LAError.Code.init(rawValue:)) {
        case .biometryLockout: return .locked
        case .biometryNotEnrolled, .passcodeNotSet: return .notSetUp
        case .biometryNotAvailable: return .offForPurlis
        // A reason of the moment, as while the app is not in front, or one this app does not know:
        // it is looked at again as the app comes to the front.
        default: return .unavailable
        }
    }

    private static func askThePerson(for reason: String) async throws -> LAContext {
        let context = LAContext()
        // No button for the passcode.
        context.localizedFallbackTitle = ""
        context.touchIDAuthenticationAllowableReuseDuration = 0
        do {
            try await context.evaluatePolicy(
                .deviceOwnerAuthenticationWithBiometrics, localizedReason: reason)
        } catch let error as LAError {
            throw refusal(error.code)
        }
        // What signs with it asks for nothing more: the person gave Face ID or Touch ID already.
        context.interactionNotAllowed = true
        return context
    }

    static func refusal(_ code: LAError.Code) -> Refused {
        switch code {
        case .userCancel, .appCancel, .systemCancel, .userFallback, .authenticationFailed:
            return .declined
        default:
            return .unusable
        }
    }
}
