// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import Foundation
import Network
import UIKit

/// **Pairs this phone with a computer** (#9911, ADR 0136 §4): scans the computer's code, makes
/// this phone's keys for it and keeps them with what it read, before it connects; carries the
/// connection with Network's TCP, the bytes on it all Rust's (`Pairing`); signs with the Secure
/// Enclave's keys, the signing key after the phone's unlock; shows the number once the computer
/// waits for it; and keeps the pairing, or forgets the keys of one that did not pair.
///
/// The page asks in two steps, each answered when it has come to something: `pair` scans and goes
/// as far as the number, and `pairWait` waits for the person to type it on the computer.
@MainActor
final class Pairer {
    static let shared = Pairer()

    /// What a step of pairing came to, as the page is answered.
    enum Outcome: Equatable {
        case number(String)
        case paired(PinnedHome)
        /// Not paired: why, as a word the page has words for, and what the computer said.
        case ended(String, said: String?)
        case cancelled

        var answer: [String: Any] {
            switch self {
            case .number(let number):
                return ["says": "number", "number": number]
            case .paired(let home):
                return ["says": "paired", "home": Pairer.shown(home)]
            case .ended(let why, let said):
                var answer: [String: Any] = ["says": "ended", "why": why]
                if let said { answer["said"] = said }
                return answer
            case .cancelled:
                return ["says": "cancelled"]
            }
        }
    }

    private let keys: Keys
    private var going: Going?

    init(keys: Keys = .standard) {
        self.keys = keys
    }

    /// The computers this phone is paired with, as the page shows them.
    func paired() -> [[String: Any]] {
        keys.homes().filter(\.paired).map(Self.shown)
    }

    nonisolated static func shown(_ home: PinnedHome) -> [String: Any] {
        var shown: [String: Any] = ["home": home.home, "address": home.address, "port": home.port]
        if let pairedAt = home.pairedAt { shown["pairedAt"] = pairedAt.timeIntervalSince1970 }
        return shown
    }

    /// Forgets `home` on this phone: its keys and what was pinned. The computer keeps its record
    /// until the person removes it there.
    func unpair(_ home: String) {
        keys.forget(home)
    }

    /// Scans a code, and pairs as far as the number to show.
    func pair(from presenter: UIViewController) async -> Outcome {
        cancel()
        switch await Scanner.scan(from: presenter) {
        case .cancelled: return .cancelled
        case .cameraRefused: return .ended("camera_refused", said: nil)
        case .noCamera: return .ended("no_camera", said: nil)
        case .code(let text): return await pair(scanned: text)
        }
    }

    /// Pairs with the computer the scanned `text` names, as far as the number to show.
    func pair(scanned text: String) async -> Outcome {
        cancel()
        let linkKey = keys.makeLinkKey()
        guard let pairing = try? Pairing(scanned: text, linkKey: linkKey) else {
            return .ended("not_a_code", said: nil)
        }
        let read = pairing.home()
        // A computer paired again is paired as a new phone, with new keys.
        keys.forget(read.home)
        let pinned = PinnedHome(
            home: read.home, key: read.key, address: read.address, port: read.port)
        do {
            try keys.makeEnclaveKeys(for: read.home)
            try keys.keepLinkKey(linkKey, for: read.home)
            try keys.pin(pinned)
        } catch Keys.Failure.noPasscode {
            keys.forget(read.home)
            return .ended("no_passcode", said: nil)
        } catch {
            keys.forget(read.home)
            return .ended("keys_failed", said: nil)
        }
        let going = Going(pairing: pairing, pinned: pinned, keys: keys)
        self.going = going
        going.start()
        return await going.next()
    }

    /// Waits for the person to type the number on the computer.
    func pairWait() async -> Outcome {
        guard let going else { return .cancelled }
        return await going.next()
    }

    /// Ends the pairing under way, and forgets its keys.
    func cancel() {
        going?.end(.cancelled)
        going = nil
    }
}

/// **One pairing under way**: its connection, and what it came to, for the page to take.
@MainActor
private final class Going {
    private let pairing: Pairing
    private var pinned: PinnedHome
    private let keys: Keys
    private let connection: NWConnection
    private var outcomes: [Pairer.Outcome] = []
    private var waiting: CheckedContinuation<Pairer.Outcome, Never>?
    private var over = false

    /// How long a pairing may take, from the scan: the computer's code lives two minutes.
    private static let within: TimeInterval = 150

    init(pairing: Pairing, pinned: PinnedHome, keys: Keys) {
        self.pairing = pairing
        self.pinned = pinned
        self.keys = keys
        let port = NWEndpoint.Port(rawValue: pinned.port) ?? .any
        connection = NWConnection(
            host: NWEndpoint.Host(pinned.address), port: port, using: .tcp)
    }

    func start() {
        connection.stateUpdateHandler = { [weak self] state in
            MainActor.assumeIsolated { self?.moved(to: state) }
        }
        connection.start(queue: .main)
        DispatchQueue.main.asyncAfter(deadline: .now() + Self.within) { [weak self] in
            MainActor.assumeIsolated { self?.end(.ended("went_away", said: nil)) }
        }
    }

    /// The next thing the pairing came to.
    func next() async -> Pairer.Outcome {
        if !outcomes.isEmpty { return outcomes.removeFirst() }
        if over { return .cancelled }
        return await withCheckedContinuation { continuation in
            // Run at once, on the main actor this was called on.
            MainActor.assumeIsolated { waiting = continuation }
        }
    }

    private func told(_ outcome: Pairer.Outcome) {
        if let waiting {
            self.waiting = nil
            waiting.resume(returning: outcome)
        } else {
            outcomes.append(outcome)
        }
    }

    /// Ends it with `outcome`; a pairing that did not pair forgets its keys.
    func end(_ outcome: Pairer.Outcome) {
        guard !over else { return }
        over = true
        connection.cancel()
        if case .paired = outcome {} else { keys.forget(pinned.home) }
        told(outcome)
    }

    private func moved(to state: NWConnection.State) {
        switch state {
        case .ready:
            send(pairing.opening())
            receive()
        // Waiting is no network to the computer, or the local network not allowed.
        case .waiting, .failed:
            end(.ended("unreachable", said: nil))
        default:
            break
        }
    }

    private func send(_ bytes: Data) {
        guard !bytes.isEmpty, !over else { return }
        connection.send(content: bytes, completion: .contentProcessed { _ in })
    }

    private func receive() {
        connection.receive(minimumIncompleteLength: 1, maximumLength: 70_000) {
            [weak self] data, _, complete, error in
            MainActor.assumeIsolated {
                guard let self, !self.over else { return }
                if let data, !data.isEmpty { self.heard(data) }
                if self.over { return }
                if complete || error != nil {
                    self.ended(self.pairing.closed())
                } else {
                    self.receive()
                }
            }
        }
    }

    private func heard(_ data: Data) {
        let step = pairing.heard(bytes: data)
        send(step.send)
        for event in step.events {
            switch event {
            case .sign(let deviceBytes, let signingBytes):
                sign(device: deviceBytes, signing: signingBytes)
            case .number(let number):
                told(.number(number))
            case .paired(let device, let service, let host):
                pinned.device = device
                pinned.service = service
                pinned.host = host
                pinned.pairedAt = Date()
                do {
                    try keys.pin(pinned)
                    end(.paired(pinned))
                } catch {
                    end(.ended("keys_failed", said: nil))
                }
            case .ended(let why):
                ended(why)
            }
        }
    }

    private func ended(_ why: PairingEnded) {
        switch why {
        case .codeUsed: end(.ended("code_used", said: nil))
        case .codeExpired: end(.ended("code_expired", said: nil))
        case .noCode: end(.ended("no_code", said: nil))
        case .notAccepted: end(.ended("not_accepted", said: nil))
        case .refused(let said): end(.ended("refused", said: said))
        case .notUnderstood: end(.ended("not_understood", said: nil))
        case .wentAway: end(.ended("went_away", said: nil))
        }
    }

    /// Signs the handshake with both Secure Enclave keys, off the main thread since the signing
    /// key waits for the person's unlock, and introduces the phone.
    private func sign(device deviceBytes: Data, signing signingBytes: Data) {
        let (keys, home) = (keys, pinned.home)
        DispatchQueue.global(qos: .userInitiated).async {
            let signed = Result {
                (
                    deviceKey: try keys.publicKey(.device, for: home),
                    device: try keys.sign(
                        deviceBytes, with: .device, for: home, reason: ""),
                    signingKey: try keys.publicKey(.signing, for: home),
                    signing: try keys.sign(
                        signingBytes, with: .signing, for: home,
                        reason: "Pair this phone with your computer")
                )
            }
            DispatchQueue.main.async {
                MainActor.assumeIsolated { self.introduce(signed) }
            }
        }
    }

    private func introduce(
        _ signed: Result<(deviceKey: Data, device: Data, signingKey: Data, signing: Data), Error>
    ) {
        guard !over else { return }
        switch signed {
        case .success(let made):
            let introduction = try? pairing.introduce(
                deviceKey: made.deviceKey, deviceSignature: made.device,
                signingKey: made.signingKey, signingSignature: made.signing,
                name: UIDevice.current.name, app: Self.version)
            guard let introduction else { return end(.ended("not_understood", said: nil)) }
            send(introduction)
        case .failure(let failure):
            let cancelled = (failure as? Keys.Failure) == .unlockCancelled
            end(.ended(cancelled ? "unlock_cancelled" : "keys_failed", said: nil))
        }
    }

    private static var version: String {
        Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String ?? "0"
    }
}
