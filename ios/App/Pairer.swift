// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import Foundation
import Network
import UIKit

/// **Pairs this phone with a computer** (#9911, ADR 0136 §4): scans the computer's code, makes a
/// key set for it and keeps it aside, with what it read, before it connects; carries the
/// connection with Network's TCP, never over a cellular network, the bytes on it all Rust's
/// (`Pairing`); signs with the Secure Enclave's keys, the approval key after Face ID or Touch ID;
/// shows the number once the computer waits for it; and makes the pairing the computer's once it
/// is paired. A pairing that does not pair leaves the one the phone had, and a code with another
/// key for a computer the phone is paired with is refused before anything is made or sent.
///
/// The page asks in two steps, each answered when it has come to something: `pair` scans and goes
/// as far as the number, and `pairWait` waits for the person to type it on the computer.
@MainActor
final class Pairer {
    /// What a step of pairing came to, as the page is answered.
    enum Outcome: Equatable {
        case number(String)
        case paired(PinnedHome)
        /// Not paired: why, as a word the page has words for, and what the computer said.
        case ended(String, said: String?)
        case cancelled
        /// Another wait is under way: this one is answered at once, and the pairing goes on.
        case alreadyWaiting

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
            case .alreadyWaiting:
                return ["says": "waiting"]
            }
        }

        /// Whether nothing comes after it.
        var isLast: Bool {
            switch self {
            case .number, .alreadyWaiting: return false
            default: return true
            }
        }
    }

    private let keys: Keys
    private let biometrics: Biometrics
    private let connectsWithin: TimeInterval
    private let begins: @MainActor () -> Void
    private var going: Going?

    /// `connectsWithin` is how long the connection may take to open: the system may first ask the
    /// person to let the app use the local network. `begins` is called as a pairing makes its keys,
    /// before it connects.
    init(
        keys: Keys = .standard, biometrics: Biometrics = Biometrics(),
        connectsWithin: TimeInterval = 60,
        begins: @escaping @MainActor () -> Void = {}
    ) {
        self.keys = keys
        self.biometrics = biometrics
        self.connectsWithin = connectsWithin
        self.begins = begins
    }

    /// The page's word for a pairing that ended as Face ID or Touch ID, which stands so, could not
    /// be used: each reason that iOS gives has its own.
    nonisolated static func unusable(_ stands: BiometryStands) -> String {
        switch stands {
        case .locked: return "unlock_locked"
        case .notSetUp: return "unlock_not_set_up"
        case .offForPurlis: return "unlock_off"
        case .noneHere: return "unlock_none_here"
        case .ready, .unavailable: return "unlock_unavailable"
        }
    }

    static let shared = Pairer(begins: { Linker.shared.pairingBegins() })

    /// Whether a pairing is under way: its key set is kept aside, and nothing else may use it.
    var isGoing: Bool {
        going.map { !$0.isOver } ?? false
    }

    /// The computers this phone is paired with, as the page shows them: one a pairing kept aside
    /// became, on an ordinary link, too, though the phone never heard its device id there.
    func paired() -> [[String: Any]] {
        keys.homes().map(Self.shown)
    }

    nonisolated static func shown(_ home: PinnedHome) -> [String: Any] {
        var shown: [String: Any] = ["home": home.home, "address": home.address, "port": home.port]
        if let name = home.name { shown["name"] = name }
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
        guard isPairingCode(text: text) else { return .ended("not_a_code", said: nil) }
        guard pairingCodeIsOnAPrivateNetwork(text: text) else {
            return .ended("not_private", said: nil)
        }
        let found = biometrics.look()
        guard found.hasPasscode else { return .ended("no_passcode", said: nil) }
        // It comes back by itself, and a phone that paired without it would only read.
        if found.stands == .locked || found.stands == .unavailable {
            return .ended(Self.unusable(found.stands), said: nil)
        }
        let approves = found.stands == .ready
        let linkKey = keys.makeLinkKey()
        // Refused before the computer is asked for anything, so neither side has a new pairing.
        // Where the Keychain does not say what is paired, no pairing begins.
        guard let homes = try? keys.readHomes() else { return .ended("keys_failed", said: nil) }
        guard let read = (try? Pairing(scanned: text, linkKey: linkKey, replaces: nil))?.home()
        else { return .ended("not_a_code", said: nil) }
        let had = homes.first { $0.home == read.home }
        if let had, had.key != read.key { return .ended("other_key", said: nil) }
        // Paired again, its new record on the computer takes the place of the one it has there.
        guard
            let pairing = try? Pairing(scanned: text, linkKey: linkKey, replaces: had?.device)
        else { return .ended("not_a_code", said: nil) }
        // A pairing kept aside and tried on the live link is let go before this one's keys exist.
        begins()
        let id: String
        do {
            id = try keys.makeKeySet(linkKey: linkKey, approves: approves)
        } catch Keys.Failure.noPasscode {
            return .ended("no_passcode", said: nil)
        } catch {
            return .ended("keys_failed", said: nil)
        }
        var pinned = PinnedHome(
            home: read.home, key: read.key, address: read.address, port: read.port, keys: id)
        do {
            var approvals = ApprovalKeys()
            if approves {
                approvals.signing = ApprovalKey(
                    slot: .signing, half: try keys.publicKey(.signing, of: id),
                    madeUnder: found.enrolled)
            }
            pinned.approvals = approvals
            try keys.pinAside(pinned)
        } catch {
            keys.forgetAside(pinned)
            return .ended("keys_failed", said: nil)
        }
        let going = Going(
            pairing: pairing, pinned: pinned, keysItHad: had?.keys, keys: keys,
            biometrics: biometrics, found: found, connectsWithin: connectsWithin)
        self.going = going
        going.start()
        return took(await going.next(), from: going)
    }

    /// Waits for the person to type the number on the computer.
    func pairWait() async -> Outcome {
        guard let going else { return .cancelled }
        return took(await going.next(), from: going)
    }

    /// Lets go of a pairing that has come to its end.
    private func took(_ outcome: Outcome, from ended: Going) -> Outcome {
        if outcome.isLast, going === ended { going = nil }
        return outcome
    }

    /// Ends the pairing under way.
    func cancel() {
        going?.end(.cancelled)
        going = nil
    }
}

/// **One pairing under way**: its connection, and what it came to, for the page to take.
@MainActor
final class Going {
    private let pairing: Pairing
    private var pinned: PinnedHome
    /// The key set the phone has for this computer already, where it pairs again.
    private let keysItHad: String?
    private let keys: Keys
    private let biometrics: Biometrics
    /// How Face ID or Touch ID stood as the keys were made.
    private let found: Biometrics.Found
    private let connectsWithin: TimeInterval
    private let connection: NWConnection
    private var outcomes: [Pairer.Outcome] = []
    private var waiting: CheckedContinuation<Pairer.Outcome, Never>?
    private var over = false

    /// Whether it has come to its end.
    var isOver: Bool { over }

    /// How long a pairing may take, from the scan: the computer's code lives two minutes.
    private static let within: TimeInterval = 150

    init(
        pairing: Pairing, pinned: PinnedHome, keysItHad: String?, keys: Keys,
        biometrics: Biometrics, found: Biometrics.Found, connectsWithin: TimeInterval
    ) {
        self.pairing = pairing
        self.pinned = pinned
        self.keysItHad = keysItHad
        self.keys = keys
        self.biometrics = biometrics
        self.found = found
        self.connectsWithin = connectsWithin
        let parameters = NWParameters.tcp
        // A route is on the person's own network, never reached over a cellular one.
        parameters.prohibitedInterfaceTypes = [.cellular]
        let port = NWEndpoint.Port(rawValue: pinned.port) ?? .any
        connection = NWConnection(
            host: NWEndpoint.Host(pinned.address), port: port, using: parameters)
    }

    func start() {
        connection.stateUpdateHandler = { [weak self] state in
            MainActor.assumeIsolated { self?.moved(to: state) }
        }
        connection.start(queue: .main)
        // Waiting is not the end: the system may be asking the person about the local network.
        DispatchQueue.main.asyncAfter(deadline: .now() + connectsWithin) { [weak self] in
            MainActor.assumeIsolated {
                guard let self else { return }
                if case .ready = self.connection.state { return }
                self.end(.ended("unreachable", said: nil))
            }
        }
        DispatchQueue.main.asyncAfter(deadline: .now() + Self.within) { [weak self] in
            MainActor.assumeIsolated { self?.end(.ended("went_away", said: nil)) }
        }
    }

    /// The next thing the pairing came to. One step is waited for at a time: a second asking
    /// while one waits is answered at once that one waits, and ends nothing.
    func next() async -> Pairer.Outcome {
        if !outcomes.isEmpty { return outcomes.removeFirst() }
        if waiting != nil { return .alreadyWaiting }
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

    /// Ends it with `outcome`. A pairing that did not pair forgets its key set, unless the phone
    /// introduced itself and the connection ended before the computer said: then the computer may
    /// have paired it, and an ordinary link is how to find out (ADR 0136 §4, step 10).
    func end(_ outcome: Pairer.Outcome) {
        guard !over else { return }
        over = true
        connection.cancel()
        switch outcome {
        case .paired: break
        case .ended("went_away", _) where pinned.introduced: break
        default: keys.forgetAside(pinned)
        }
        told(outcome)
    }

    private func moved(to state: NWConnection.State) {
        switch state {
        case .ready:
            send(pairing.opening())
            receive()
        case .failed:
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
            case .sign(let deviceBytes, let signingBytes, let replacesBytes, let knowsKinds):
                // An older computer takes no phone that brings no key to approve with.
                guard knowsKinds || pinned.approvals?.signing != nil else {
                    return end(.ended("home_needs_update", said: nil))
                }
                sign(device: deviceBytes, signing: signingBytes, replaces: replacesBytes)
            case .number(let number):
                told(.number(number))
            case .paired(let device, let service, let host):
                pinned.device = device
                pinned.service = service
                pinned.host = host
                pinned.pairedAt = Date()
                pinned.introduced = false
                do {
                    pinned = try keys.pair(pinned)
                    end(.paired(pinned))
                } catch Keys.Failure.otherKey {
                    end(.ended("other_key", said: nil))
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

    /// What the phone introduces itself with.
    private struct Signed {
        var deviceKey: Data
        var device: Data
        var approval: BroughtKey?
        var replaces: Data?
    }

    /// Signs the handshake with the Secure Enclave's keys, off the main thread, the approval key
    /// once the person gave Face ID or Touch ID, and introduces the phone. A phone with no approval
    /// key asks for nothing.
    private func sign(device deviceBytes: Data, signing signingBytes: Data, replaces: Data?) {
        let (keys, id, had) = (keys, pinned.keys, keysItHad)
        let (biometrics, biometry) = (biometrics, found.biometry)
        let key = pinned.approvals?.signing
        Task.detached(priority: .userInitiated) {
            let signed: Result<Signed, Error>
            do {
                var made = Signed(
                    deviceKey: try keys.publicKey(.device, of: id),
                    device: try keys.sign(deviceBytes, with: .device, of: id))
                if let had, let replaces {
                    made.replaces = try keys.sign(replaces, with: .device, of: had)
                }
                if let key {
                    let unlock = try await biometrics.ask("Pair this phone with your computer")
                    defer { unlock.invalidate() }
                    made.approval = BroughtKey(
                        key: key.half,
                        signature: try keys.sign(
                            signingBytes, with: key.slot, of: id, unlock: unlock),
                        biometry: biometry)
                }
                signed = .success(made)
            } catch {
                signed = .failure(error)
            }
            await self.introduce(signed)
        }
    }

    private func introduce(_ signed: Result<Signed, Error>) {
        guard !over else { return }
        switch signed {
        case .success(let made):
            let introduction = try? pairing.introduce(
                deviceKey: made.deviceKey, deviceSignature: made.device,
                approval: made.approval, replacesSignature: made.replaces,
                name: UIDevice.current.name, app: Self.version)
            guard let introduction else { return end(.ended("not_understood", said: nil)) }
            send(introduction)
            pinned.introduced = true
            pinned.introducedAt = Date()
            try? keys.pinAside(pinned)
        case .failure(let failure):
            switch failure as? Biometrics.Refused {
            case .declined: end(.ended("unlock_cancelled", said: nil))
            case .unusable:
                end(.ended(Pairer.unusable(biometrics.look().stands), said: nil))
            case nil: end(.ended("keys_failed", said: nil))
            }
        }
    }

    private static var version: String {
        Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String ?? "0"
    }
}
