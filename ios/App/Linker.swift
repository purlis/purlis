// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import Foundation
import LocalAuthentication
import Network
import UIKit

/// **This phone's live link to the computer it is paired with** (#9912; ADR 0135, ADR 0136 §3 and
/// §6). It connects with Network's TCP, never over a cellular network, to the address the phone
/// pinned and, failing that, to the computer's Bonjour name; every byte on it is Rust's
/// (`Client`). The page reads what the computer shows and asks for what to do; it never sees a key
/// and opens no socket.
///
/// - **While the app is in front it stays linked**, connecting again after a lost link, waiting
///   longer each time up to half a minute, and the page is told whether the computer is reached.
/// - **A short switch to another app keeps the link** (#10363), for 25 seconds at most and only while
///   the phone is unlocked. The computer is still heard and its pings answered, but nothing is sent
///   by itself: the page is told what came, and asks for more, once the app is in front again. A
///   screen watched ends as the app leaves the front.
/// - **A Deny or a reply is kept for a day, through a close of the app** (#9765): Rust says what
///   it keeps, and it is written in the Keychain item of the pairing's key set, so it goes with
///   the pairing, and handed back to Rust when the app opens again. It goes on the next link the
///   app makes while in front. An Allow is never kept.
/// - **The words the unlock asks for are drawn here, from what the computer sent** (ADR 0136 §6):
///   the page names an ask and a choice, Rust makes the action from its own view, and the approval
///   key signs it after Face ID or Touch ID. The page's text can never change what is signed.
/// - **While Face ID or Touch ID can't be used the phone is reading only** (ADR 0136 as amended
///   2026-12-26), and the page is told why. The passcode is never asked for in its place. Which key
///   signs, and which goes, Rust says from what the computer holds.
/// - **A pairing that introduced itself and never heard back** is tried on an ordinary link where
///   the phone has no pairing for that computer (ADR 0136 §4, step 10): let in, it is paired. None
///   is tried while a pairing is under way, whose key set is kept aside too until it pairs.
/// - **A close at the link's first message is not taken at once as keys that changed**: it may be
///   another computer at the address, or a link cut short. Only one after another, each tried
///   again later, ends the link as such, or lets an aside go.
@MainActor
final class Linker {
    static let shared = Linker()

    /// What the page is told of the link.
    struct Said {
        var version = 0
        var reached = false
        /// The computer the link is to, by its device id: none while an aside is only tried.
        var home: String?
        /// When that computer was last heard.
        var heard: Date?
        /// Why the link will not come back by itself: a word the page has words for.
        var ended: String?
        var snapshot: String?
        /// The answers kept for a day (#9765), waiting or with what they came to, as Rust gives
        /// them in JSON.
        var answers: String?
        /// What this phone approves with there, or why it is reading only, as Rust says it in JSON.
        var approval: String?
        /// How often the page was to let go of the conversations it keeps, but the one it follows.
        var forgotten = 0
    }

    /// **What the page has yet to take of the conversation it follows** (#10351): every batch
    /// matters, so each is held until the page asks for what is after it. Past `most` they are let
    /// go of, and the conversation is followed afresh once the page asks: its new start takes the
    /// place of them all.
    struct Conversation {
        /// The most batches held for a page that takes none.
        static let most = 32

        /// Which follow it is: none is 0.
        var follow = 0
        var chat = ""
        var version = 0
        /// The page's `FollowSaid`s not taken yet, oldest first, each with its number: the last ever
        /// said is number `version`.
        var waiting: [(number: Int, said: [String: Any])] = []
        /// Whether batches were let go of, and no start has taken their place yet.
        private(set) var lacksSome = false
        /// Whether that start was asked for, or is not to be, as the follow is over.
        private(set) var isStartingAfresh = false

        var said: [[String: Any]] { waiting.map(\.said) }

        static var ended: [String: Any] { ["is": "ended"] }

        /// Whether it is to be followed afresh now that the page asks: batches were let go of. Said
        /// once, and it lacks them until the new start comes.
        mutating func isToStartAfresh() -> Bool {
            guard lacksSome, !isStartingAfresh else { return false }
            isStartingAfresh = true
            return true
        }

        /// Takes what it says next, and answers whether the page has more to hear.
        mutating func hears(_ next: [String: Any]) -> Bool {
            var next = next
            switch next["is"] as? String {
            case "start", "withheld":
                // They replace whatever the page has yet to take: it is not to be drawn any more.
                waiting = []
                lacksSome = false
                isStartingAfresh = false
            case "moved":
                if lacksSome { return false }
                let rest = waiting.filter { $0.said["is"] as? String != "moved" }
                if waiting.count - rest.count >= Self.most {
                    // A start not taken yet stays: what the page draws is to go.
                    waiting = rest
                    lacksSome = true
                    return false
                }
            case let kind:
                // The follow is over. A chat gone is told as whole, which it is not where some of
                // it was let go of: the page then reads it by page.
                if lacksSome, kind == "gone" { next = ["is": "refused"] }
                // Nothing more comes of it, so no start is asked for.
                isStartingAfresh = lacksSome
            }
            version += 1
            waiting.append((number: version, said: next))
            return true
        }
    }

    /// What a watch of a chat's screen shows now.
    struct Screen {
        /// Which watch it is: none is 0.
        var watch = 0
        var version = 0
        /// The page's `ScreenSaid`, once there is one.
        var said: [String: Any]?

        static var ended: [String: Any] { ["is": "ended"] }
    }

    /// **What iOS gives an app that leaves the front** (#10363): its unfinished work a little time,
    /// about 30 seconds and never promised, and whether the phone is unlocked, as far as it says.
    struct Behind {
        /// How long a link is kept: short of the time iOS gives, and of the 30 seconds after which
        /// each end takes a silent link as gone.
        var keepsFor: TimeInterval = 25
        /// Asks for the time. iOS calls the handler where it ends it early.
        var begins: @MainActor (@escaping @MainActor () -> Void) -> UIBackgroundTaskIdentifier = { over in
            UIApplication.shared.beginBackgroundTask(withName: "keep the link") {
                MainActor.assumeIsolated(over)
            }
        }
        var ends: @MainActor (UIBackgroundTaskIdentifier) -> Void = {
            UIApplication.shared.endBackgroundTask($0)
        }
        var isUnlocked: @MainActor () -> Bool = { UIApplication.shared.isProtectedDataAvailable }
    }

    /// The time iOS gave to keep a link while the app is behind others. It is handed back once: iOS
    /// ends an app that keeps it.
    @MainActor
    private final class Grace {
        let from = Date()
        var time = UIBackgroundTaskIdentifier.invalid
        var closes: DispatchWorkItem?

        func handBack(_ behind: Behind) {
            closes?.cancel()
            // It holds this in turn.
            closes = nil
            guard time != .invalid else { return }
            behind.ends(time)
            time = .invalid
        }
    }

    private let keys: Keys
    private let biometrics: Biometrics
    /// How Face ID or Touch ID stood when last looked at: as the app came to the front, and after
    /// each prompt.
    private var found = Biometrics.Found()
    /// Whether a new approval key is being made and given.
    private var isChangingKey = false
    /// Whether a pairing is under way (`Pairer.isGoing`).
    private let pairing: @MainActor () -> Bool
    private let behind: Behind
    /// Hears what the person did that the computer took: this phone's own Usage data.
    private let did: @MainActor (Did) -> Void
    /// The client of a pairing's computer: the tests bring one of their own.
    private let clientOf: @MainActor (PinnedHome) -> Client?
    private var pinned: PinnedHome?
    /// Whether `pinned` is a pairing kept aside, tried on an ordinary link (step 10).
    private var trying = false
    private var client: Client? {
        // What the old client held is never answered, nor gone on with, by the new one.
        didSet {
            guard client !== oldValue else { return }
            answerEveryRead()
            settleEveryAct()
            conversationEnded()
        }
    }
    private var connection: NWConnection?
    /// Counts connections, so what an old one says late is not taken as the new one's.
    private(set) var generation = 0
    private var attempts = 0
    /// Closes at the first message in a row, since the link was last let in.
    private var closedAtFirst = 0
    private var retry: DispatchWorkItem?
    private(set) var ticking: Timer?
    private var inFront = true
    private var grace: Grace?
    /// Whether the app is behind others with its link kept: the page is told nothing, and what it
    /// asks waits.
    private var isHeld: Bool { !inFront && said.reached }
    /// Whether the page was to be told of the link meanwhile.
    private var isUntold = false
    /// What the page asked meanwhile, until the app is in front or the link is closed.
    private var held: [CheckedContinuation<Void, Never>] = []
    private(set) var said = Said() {
        // A screen is watched on one link alone, and never by itself on the next.
        didSet { if !said.reached { screenEnded() } }
    }
    /// **The screen the page watches** (#9918, ADR 0139 §2): the newest, in memory only, and none
    /// once its watch is over.
    private var screen = Screen()
    private var watches = 0
    private var screenFollowers:
        [(watch: Int, after: Int, continuation: CheckedContinuation<Screen, Never>)] = []
    /// **The conversation the page follows**, in memory only. It outlives a link: Rust goes on with
    /// it on the next.
    private var conversation = Conversation()
    private var conversations = 0
    private var readers:
        [(follow: Int, after: Int, continuation: CheckedContinuation<Conversation, Never>)] = []
    private var followers: [(after: Int, continuation: CheckedContinuation<Said, Never>)] = []
    private var outcomes: [String: CheckedContinuation<[String: Any], Never>] = [:]
    /// Reads asked for, by their id, until Rust answers each.
    private var reads: [UInt64: CheckedContinuation<[String: Any]?, Never>] = [:]
    /// Signatures made after an unlock, by the action they are for, until the page sends it.
    private var signed: [String: Data] = [:]

    /// The longest wait between two tries.
    private static let waits: [TimeInterval] = [1, 2, 5, 10, 30]

    /// How many closes at the first message in a row say the computer no longer takes this key.
    static let closesThatSayNotThisComputer = 3

    /// How long after a pairing introduced itself the computer may still confirm it: its pairing
    /// waits 120 s for the six digits, and a little more is allowed for the two clocks.
    static let mayStillConfirmFor: TimeInterval = 130

    init(
        keys: Keys = .standard,
        biometrics: Biometrics = Biometrics(),
        pairing: @escaping @MainActor () -> Bool = { Pairer.shared.isGoing },
        behind: Behind = Behind(),
        center: NotificationCenter = .default,
        did: @escaping @MainActor (Did) -> Void = { UsageDataHere.shared.told($0) },
        clientOf: @escaping @MainActor (PinnedHome) -> Client? = { home in
            try? Client(
                home: home.home, homeKey: home.key, address: home.address, port: home.port,
                device: home.device)
        }
    ) {
        self.keys = keys
        self.biometrics = biometrics
        self.pairing = pairing
        self.behind = behind
        self.did = did
        self.clientOf = clientOf
        center.addObserver(
            forName: UIApplication.didEnterBackgroundNotification, object: nil, queue: .main
        ) { [weak self] _ in
            MainActor.assumeIsolated { self?.wentBehind() }
        }
        center.addObserver(
            forName: UIApplication.willEnterForegroundNotification, object: nil, queue: .main
        ) { [weak self] _ in
            MainActor.assumeIsolated { self?.cameToFront() }
        }
        // Also after a prompt, and after iOS's own unlock, which brings a locked Face ID back.
        center.addObserver(
            forName: UIApplication.didBecomeActiveNotification, object: nil, queue: .main
        ) { [weak self] _ in
            MainActor.assumeIsolated { self?.lookAgain() }
        }
        // iOS says nothing of the lock itself: this is as near to it as it tells an app.
        center.addObserver(
            forName: UIApplication.protectedDataWillBecomeUnavailableNotification, object: nil,
            queue: .main
        ) { [weak self] _ in
            MainActor.assumeIsolated {
                guard let self, self.isHeld else { return }
                self.stop()
            }
        }
    }

    // MARK: What the page asks

    /// What the link says once its version passes `after`, or at once where it has.
    func follow(after: Int) async -> Said {
        await untilNotHeld()
        if said.version > after { return said }
        return await withCheckedContinuation { continuation in
            MainActor.assumeIsolated { followers.append((after, continuation)) }
        }
    }

    /// **Face ID or Touch ID for the action the page names** (the protocol's `Doing`, in JSON):
    /// Rust makes it from what the computer showed, and the approval key signs it once the person
    /// gave it for the computer's own words. The answer is the page's `Unlocked`: its proof is
    /// the action's id.
    func unlock(_ doing: String) async -> [String: Any] {
        guard let client, let pinned else { return ["is": "failed", "why": Self.notLinked] }
        let made = client.prepare(doing: doing)
        guard let prepared = made.prepared else {
            return ["is": "failed", "why": Self.notMadeSaid(made.refused)]
        }
        guard prepared.needsUnlock else { return ["is": "unlocked", "proof": prepared.action] }
        guard let key = keyThatSigns(for: client) else {
            client.forget(action: prepared.action)
            return ["is": "failed", "why": Self.notMadeSaid("reads_only")]
        }
        let signature = await signatures(
            [(prepared.signs, key)], of: pinned.keys, reason: prepared.reason)
        // Its computer was removed while the person was asked: nothing is kept to send.
        guard self.client === client else { return ["is": "failed", "why": Self.notLinked] }
        switch signature {
        case .made(let made):
            signed[prepared.action] = made.first
            return ["is": "unlocked", "proof": prepared.action]
        case .declined:
            client.forget(action: prepared.action)
            return ["is": "declined"]
        case .refused(let why):
            client.forget(action: prepared.action)
            return ["is": "failed", "why": why]
        }
    }

    // MARK: What this phone approves with

    /// What asking for signatures came to.
    enum Signatures {
        case made([Data])
        case declined
        case refused(String)
    }

    /// The key whose signature the computer takes now, where the phone holds it.
    private func keyThatSigns(for client: Client) -> ApprovalKey? {
        guard let pinned else { return nil }
        let approvals = keys.approvals(pinned)
        switch client.keys(held: approvals.held).signs {
        case .signing: return approvals.signing
        case .next: return approvals.next
        case nil: return nil
        }
    }

    /// Each of `bytes` signed by its key of the key set `id`, all after one Face ID or Touch ID,
    /// asked for with `reason`. A key that can't sign though it was given is looked at: it may have
    /// ended with the enrolled face.
    func signatures(
        _ bytes: [(Data, ApprovalKey)], of id: String, reason: String
    ) async -> Signatures {
        let (keys, biometrics) = (keys, biometrics)
        enum Came {
            case made([Data])
            case refused(Error, ApprovalKey?)
        }
        let came: Came = await Task.detached(priority: .userInitiated) {
            let unlock: LAContext
            do { unlock = try await biometrics.ask(reason) } catch { return .refused(error, nil) }
            defer { unlock.invalidate() }
            var made: [Data] = []
            for (one, key) in bytes {
                do {
                    made.append(try keys.sign(one, with: key.slot, of: id, unlock: unlock))
                } catch {
                    return .refused(error, key)
                }
            }
            return .made(made)
        }.value
        lookAgain()
        switch came {
        case .made(let made):
            return .made(made)
        case .refused(let error, nil):
            if (error as? Biometrics.Refused) == .declined { return .declined }
            return .refused("\(found.name) can't be used now")
        case .refused(let error, let key?):
            guard hasEnded(key, error) else { return .refused("this phone's keys refused it") }
            ended(key, of: id)
            return .refused("\(found.name) changed on this iPhone")
        }
    }

    /// **Whether iOS ended `key`**, which gave `error` for a signature though Face ID or Touch ID
    /// was given: it finds the key no more, or the enrolled face or fingerprints are not the ones it
    /// was made with. Any other failure is only a failed signature. A key made before approval keys
    /// says no enrolment, so it has ended only where iOS finds it no more.
    private func hasEnded(_ key: ApprovalKey, _ error: Error) -> Bool {
        guard found.stands == .ready else { return false }
        if (error as? Keys.Failure) == .refused(errSecItemNotFound) { return true }
        guard let madeUnder = key.madeUnder else { return false }
        return found.enrolled != madeUnder
    }

    /// `key` of the key set `id` is gone: the phone lets go of it and tells the computer, now or on
    /// the next link. It is reading only until it pairs again.
    private func ended(_ key: ApprovalKey, of id: String) {
        changeApprovals(of: id) { approvals in
            if approvals.signing == key { approvals.signing = nil }
            if approvals.next == key { approvals.next = nil }
            approvals.gone = key.half
        }
        keys.forgetKey(key.slot, of: id)
        reportTheKeyThatEnded()
        tell()
    }

    private func reportTheKeyThatEnded() {
        guard said.reached, !trying, let client, let pinned,
            let gone = keys.approvals(pinned).gone
        else { return }
        // Rust says it once, and only of a key the computer still holds.
        took(client.keyGone(key: gone))
    }

    /// Whether the change is kept: a key it lets go of is deleted only then.
    @discardableResult
    private func changeApprovals(
        of id: String, _ change: (inout ApprovalKeys) -> Void
    ) -> Bool {
        guard let kept = try? keys.changeApprovals(of: id, change), pinned?.keys == id else {
            return false
        }
        pinned = kept
        return true
    }

    /// **Goes over to the key the computer uses, and lets go of one it takes no more**, as Rust
    /// says from what the computer holds. What is pinned moves first, and a key is deleted only once
    /// that is kept: a key left behind signs nothing, and is made anew in its place.
    private func settleKeys() {
        guard !trying, let client, let pinned else { return }
        settle(client.keys(held: keys.approvals(pinned).held))
    }

    /// Does with the keys what Rust says to do `now`. Until the computer has said, on the link open
    /// now, that the first key is over, the new one may sign and both stay as they are.
    func settle(_ now: KeysNow) {
        guard let pinned else { return }
        let approvals = keys.approvals(pinned)
        if now.signs == .next, let next = approvals.next {
            guard now.forgetSigning || approvals.signing == nil,
                changeApprovals(of: pinned.keys, { $0 = ApprovalKeys(signing: next) })
            else { return }
            if let old = approvals.signing { keys.forgetKey(old.slot, of: pinned.keys) }
            return
        }
        if now.forgetSigning, let old = approvals.signing,
            changeApprovals(of: pinned.keys, { $0.signing = nil })
        {
            keys.forgetKey(old.slot, of: pinned.keys)
        }
        if now.forgetNext { forgetTheNext(of: pinned.keys) }
    }

    private func forgetTheNext(of id: String) {
        guard let pinned, pinned.keys == id, let next = keys.approvals(pinned).next,
            changeApprovals(of: id, { $0.next = nil })
        else { return }
        keys.forgetKey(next.slot, of: id)
    }

    /// Looks at how Face ID or Touch ID stands now, and tells the page where that moved.
    private func lookAgain() {
        let now = biometrics.look()
        guard now != found else { return }
        found = now
        if client != nil { tell() }
    }

    /// What the page is told of this phone's approvals now.
    private func approvalNow() -> String? {
        guard !trying, let client, let pinned else { return nil }
        let approvals = keys.approvals(pinned)
        // iOS deletes every key that approves as the passcode is turned off.
        let outlasts =
            found.hasPasscode && approvals.signing.map { $0.madeUnder == nil } ?? false
        return client.approval(
            held: approvals.held, biometry: found.biometry, stands: found.stands,
            gone: approvals.gone != nil, outlasts: outlasts)
    }

    /// **Changes the old key for an approval key** (ADR 0136 as amended 2026-12-26, §4), as the
    /// person asked: makes it, signs with both after one Face ID or Touch ID, and gives it to the
    /// computer, which holds it until the person presses there. The old key signs until then. The
    /// answer is the page's `KeyGiven`.
    func changeKey() async -> [String: Any] {
        func failed(_ why: String) -> [String: Any] { ["is": "failed", "why": why] }
        guard !isChangingKey else { return failed("the new key is being made already") }
        guard said.reached, !trying, let client, let pinned else { return failed(Self.notLinked) }
        isChangingKey = true
        defer { isChangingKey = false }
        lookAgain()
        guard found.stands == .ready else { return failed("\(found.name) can't be used now") }
        let id = pinned.keys
        let approvals = keys.approvals(pinned)
        guard let old = approvals.signing, approvals.next == nil else {
            return failed("your computer takes no new key from this phone now")
        }
        guard let new = try? keys.makeApprovalKey(old.slot.other, of: id, under: found.enrolled)
        else { return failed("this phone couldn't make the key") }
        // From here Rust counts the key as wanted, so nothing the computer says deletes it.
        guard let giving = client.giveKey(key: new.half, biometry: found.biometry) else {
            keys.forgetKey(new.slot, of: id)
            return failed("your computer takes no new key from this phone now")
        }
        changeApprovals(of: id) { $0.next = new }
        let keys = keys
        /// Nothing was sent: the new key goes, and the old one is as it was.
        func givesUp(_ answer: [String: Any]) -> [String: Any] {
            client.forget(action: giving.action)
            guard self.client === client else { return failed(Self.notLinked) }
            forgetTheNext(of: id)
            tell()
            return answer
        }
        guard self.pinned.map({ keys.approvals($0).next }) == new else {
            keys.forgetKey(new.slot, of: id)
            return givesUp(failed("this phone couldn't keep the key"))
        }
        let unlock: LAContext
        do {
            unlock = try await biometrics.ask("Make a new key for approvals")
        } catch {
            lookAgain()
            let declined = (error as? Biometrics.Refused) == .declined
            return givesUp(
                declined ? ["is": "declined"] : failed("\(found.name) can't be used now"))
        }
        defer { unlock.invalidate() }
        let proof = await Task.detached(priority: .userInitiated) {
            try? keys.sign(giving.signs, with: new.slot, of: id, unlock: unlock)
        }.value
        guard self.client === client, let proof,
            let made = client.proveKey(action: giving.action, proof: proof).prepared
        else { return givesUp(failed("this phone's keys refused it")) }
        let whole = await Task.detached(priority: .userInitiated) {
            try? keys.sign(made.signs, with: old.slot, of: id, unlock: unlock)
        }.value
        guard self.client === client, let whole else {
            return givesUp(failed("this phone's keys refused it"))
        }
        let outcome = await outcome(ofAction: made.action) {
            client.act(action: made.action, signature: whole)
        }
        return Self.keyGiven(outcome)
    }

    /// What giving the new key came to, from the computer's `outcome`, as the page reads it.
    static func keyGiven(_ outcome: [String: Any]) -> [String: Any] {
        if outcome["class"] as? String == "done" { return ["is": "given"] }
        let said = outcome["outcome"] as? [String: Any]
        for word in ["refused", "no_approval_key"] {
            if let why = (said?[word] as? [String: Any])?["why"] as? String {
                return ["is": "failed", "why": why]
            }
        }
        return ["is": "failed", "why": "your computer didn't answer in time"]
    }

    /// **Sends the action**: the one the unlock made, by its `proof`, or one that needs none,
    /// made now. Answers with the protocol's outcome once the computer gives it, on this link or
    /// a later one.
    func act(_ doing: String, proof: String?) async -> [String: Any] {
        guard let client else { return Self.refused(Self.notLinked) }
        let action: String
        if let proof {
            action = proof
        } else {
            let made = client.prepare(doing: doing)
            guard let prepared = made.prepared else {
                return Self.notMade(made.refused)
            }
            // An act that needs the unlock never goes without its proof.
            guard !prepared.needsUnlock else {
                client.forget(action: prepared.action)
                return Self.refused("it needs this phone's unlock")
            }
            action = prepared.action
        }
        let signature = signed.removeValue(forKey: action)
        return await outcome(ofAction: action) { client.act(action: action, signature: signature) }
    }

    /// What the action `action` came to, once `send` has given it to Rust.
    func outcome(ofAction action: String, send: @MainActor () -> ClientStep) async -> [String: Any] {
        await withCheckedContinuation { continuation in
            MainActor.assumeIsolated {
                outcomes[action] = continuation
                took(send())
            }
        }
    }

    /// **Reads `what` (`report`, `changes`, `conversation` or `history`) of the chat `chat`**, and
    /// of a conversation or a screen's history the page `page` names, in JSON: Rust names the run the computer showed. The answer is the page's `Read`, or none where the computer did not
    /// answer, which the page offers to try again. Rust answers every read, on the link or once
    /// it goes; one asked with no client is answered here.
    func read(chat: String, what: String, page: String?) async -> [String: Any]? {
        await untilNotHeld()
        guard let client else { return nil }
        return await withCheckedContinuation { continuation in
            MainActor.assumeIsolated {
                let asked = client.read(chat: chat, what: what, page: page)
                reads[asked.read] = continuation
                took(asked.step)
            }
        }
    }

    /// **Watches the terminal screen of the chat `chat`**, in place of any before it, and answers
    /// the watch's number: what it shows is heard by `followScreen`.
    func watch(chat: String) async -> Int {
        await untilNotHeld()
        watches += 1
        screen = Screen(watch: watches)
        if let client, said.reached { took(client.watch(chat: chat)) } else { screenEnded() }
        tellScreen()
        return watches
    }

    /// The screen of the watch `watch` once its version passes `after`. A watch replaced or over
    /// says it ended.
    func followScreen(watch: Int, after: Int) async -> Screen {
        if watch != screen.watch { return Screen(version: after + 1, said: Screen.ended) }
        if screen.version > after { return screen }
        return await withCheckedContinuation { continuation in
            MainActor.assumeIsolated { screenFollowers.append((watch, after, continuation)) }
        }
    }

    /// The page watches `watch` no more. Nothing where another took its place.
    func unwatch(_ watch: Int) {
        guard watch == screen.watch else { return }
        screen = Screen()
        if let client { took(client.unwatch()) }
        tellScreen()
    }

    /// Whether what a chat's terminal shows is drawn now: the app covers it before iOS keeps a
    /// picture of the app.
    var showsAScreen: Bool { screen.said?["is"] as? String == "shown" }

    /// The watch is over, and nothing of what it showed is kept.
    private func screenEnded() {
        guard screen.watch != 0, screen.said?["is"] as? String != "ended" else { return }
        screen.version += 1
        screen.said = Screen.ended
        tellScreen()
    }

    /// Tells each follow that has something to hear: the newest screen, or that its watch ended.
    private func tellScreen() {
        let waiting = screenFollowers
        screenFollowers = []
        for one in waiting {
            if one.watch != screen.watch {
                one.continuation.resume(
                    returning: Screen(version: one.after + 1, said: Screen.ended))
            } else if screen.version > one.after {
                one.continuation.resume(returning: screen)
            } else {
                screenFollowers.append(one)
            }
        }
    }

    /// **Follows the conversation of the chat `chat`**, in place of any before it, from `since`, the
    /// protocol's `ChatCursor` in JSON, where the page holds some of it. Answers the follow's
    /// number: what it says is heard by `nextOf`.
    func converse(chat: String, since: String?) async -> Int {
        await untilNotHeld()
        conversations += 1
        conversation = Conversation(follow: conversations, chat: chat)
        if let client {
            took(client.follow(chat: chat, since: since))
        } else {
            conversationEnded()
        }
        tellReaders()
        return conversations
    }

    /// What the follow `follow` said past `after`, once it has said something. The page has taken
    /// what is before it. A follow replaced or over says it ended.
    func nextOf(follow: Int, after: Int) async -> Conversation {
        await untilNotHeld()
        if follow == conversation.follow { startAfresh() }
        if let now = batches(past: after, of: follow) { return now }
        return await withCheckedContinuation { continuation in
            MainActor.assumeIsolated { readers.append((follow, after, continuation)) }
        }
    }

    /// Follows the conversation afresh where batches of it were let go of.
    private func startAfresh() {
        guard let client, conversation.isToStartAfresh() else { return }
        took(client.follow(chat: conversation.chat, since: nil))
    }

    /// The page follows `follow` no more. Nothing where another took its place.
    func unfollow(_ follow: Int) async {
        await untilNotHeld()
        guard follow == conversation.follow else { return }
        conversation = Conversation()
        if let client { took(client.unfollow()) }
        tellReaders()
    }

    private func batches(past after: Int, of follow: Int) -> Conversation? {
        guard follow == conversation.follow else {
            return Conversation(
                follow: follow, version: after + 1, waiting: [(after + 1, Conversation.ended)])
        }
        conversation.waiting.removeAll { $0.number <= after }
        return conversation.waiting.isEmpty ? nil : conversation
    }

    /// Takes what the conversation followed says next.
    func converses(_ said: [String: Any]) {
        guard conversation.follow != 0, conversation.hears(said) else { return }
        tellReaders()
    }

    private func conversationEnded() {
        converses(Conversation.ended)
    }

    /// Tells each reader that has something to hear.
    private func tellReaders() {
        guard !isHeld else { return }
        let waiting = readers
        readers = []
        for one in waiting {
            if let now = batches(past: one.after, of: one.follow) {
                one.continuation.resume(returning: now)
            } else {
                readers.append(one)
            }
        }
        // One that waited while the app was behind asks no more, so what was let go of is made good
        // here.
        if readers.contains(where: { $0.follow == conversation.follow }) { startAfresh() }
    }

    /// Answers every read still waiting with none.
    private func answerEveryRead() {
        let waiting = reads
        reads = [:]
        for one in waiting.values { one.resume(returning: nil) }
    }

    /// Answers every act still waiting for its outcome that no one can say what came of it: the
    /// client that would have heard is gone. What was signed for it is let go too.
    private func settleEveryAct() {
        signed = [:]
        let waiting = outcomes
        outcomes = [:]
        for one in waiting.values {
            one.resume(returning: ["class": "not_known", "outcome": ["not_known": [String: Any]()]])
        }
    }

    /// **Removes this phone from the computer, then forgets the pairing here** (ADR 0136 §8). The
    /// removal is signed after the phone's unlock. A computer not reached keeps its record until
    /// the person removes it there. The answer says which: `removed`; `not_reached`, where the
    /// computer was not reached or gave no outcome in time; `unconfirmed`, where it was reached
    /// and did not say it removed the phone, or the removal could not be signed; `declined`, when
    /// nothing was forgotten; or `failed`, where the phone could not delete all it keeps of the
    /// pairing, which stays listed to be removed again. The other pairings stay: where the link was
    /// to this computer, it goes on to one of theirs.
    func removeThisPhone(_ home: String) async -> String {
        var computer = "not_reached"
        if said.reached, pinned?.home == home, !trying {
            let doing = #"{"remove_this_phone":{}}"#
            let unlocked = await unlock(doing)
            if unlocked["is"] as? String == "declined" { return "declined" }
            if let proof = unlocked["proof"] as? String {
                let outcome = await outcome(of: doing, proof: proof, within: 15)
                if let outcome {
                    computer = (outcome["class"] as? String) == "done" ? "removed" : "unconfirmed"
                }
            } else {
                computer = "unconfirmed"
            }
        }
        // Another computer's link stays as it is.
        guard pinned?.home == home else {
            return keys.forget(home) ? computer : "failed"
        }
        stop()
        let forgotten = keys.forget(home)
        pinned = nil
        // The removed pairing's client goes too, and a read it held is answered.
        client = nil
        said = Said(version: said.version, forgotten: said.forgotten + 1)
        tell()
        // On with a computer the phone is still paired with, if any.
        attempts = 0
        start()
        return forgotten ? computer : "failed"
    }

    /// What sending the action came to, or none where the computer gave no outcome within
    /// `seconds`. The action stays sent: its outcome is only not waited for.
    private func outcome(of doing: String, proof: String, within seconds: TimeInterval) async
        -> [String: Any]?
    {
        final class Once {
            var done = false
        }
        let once = Once()
        return await withCheckedContinuation { continuation in
            let finish: @MainActor ([String: Any]?) -> Void = { outcome in
                guard !once.done else { return }
                once.done = true
                continuation.resume(returning: outcome)
            }
            Task { @MainActor in finish(await self.act(doing, proof: proof)) }
            DispatchQueue.main.asyncAfter(deadline: .now() + seconds) {
                MainActor.assumeIsolated { finish(nil) }
            }
        }
    }

    // MARK: The link

    /// Starts linking to the computer this phone is paired with, where it is not linked.
    func start() {
        guard inFront, connection == nil, retry == nil else { return }
        found = biometrics.look()
        guard let (home, aside) = chosen() else {
            pinned = nil
            client = nil
            trying = false
            return
        }
        if pinned?.keys != home.keys {
            pinned = home
            trying = aside
            closedAtFirst = 0
            client = clientOf(home)
            // A pairing kept aside has no device id, so it made no answer to keep.
            if !aside, let kept = keys.keptAnswers(of: home.keys) {
                client?.restore(kept: kept)
            }
            said = Said(version: said.version, forgotten: said.forgotten + 1)
            said.answers = client?.answers()
            said.home = aside ? nil : home.home
            tell()
        }
        tickWhileInFront()
        connect()
    }

    /// Ends the link, and tries no more until `start`.
    func stop() {
        retry?.cancel()
        retry = nil
        ticking?.invalidate()
        ticking = nil
        generation += 1
        connection?.cancel()
        connection = nil
        _ = client?.closed()
        if said.reached {
            said.reached = false
            tell()
        }
    }

    /// **A pairing is under way**: a pairing kept aside and tried now is let go, its keys kept,
    /// so the live link never holds a key set while a pairing may still pair it.
    func pairingBegins() {
        guard trying else { return }
        stop()
        pinned = nil
        client = nil
        trying = false
        said = Said(version: said.version, forgotten: said.forgotten + 1)
        tell()
    }

    /// **A pairing came to its end**: the link goes on with the pairing the phone has now, at
    /// once, where it is not already linked with it.
    func pairingEnded() {
        attempts = 0
        let now = chosen()?.0
        if now != nil, now?.keys == pinned?.keys, connection != nil || retry != nil { return }
        stop()
        start()
    }

    /// The pairing to link with: the computer's, or one kept aside for a computer the phone has
    /// no pairing with, and whether it is the second. While a pairing is under way none kept
    /// aside is tried: its own is kept aside too, and the computer would refuse it until it
    /// pairs.
    func chosen() -> (PinnedHome, Bool)? {
        if let home = keys.homes().first { return (home, false) }
        guard !pairing() else { return nil }
        if let aside = keys.aside().first(where: \.introduced) { return (aside, true) }
        return nil
    }

    /// Ticks the client every second while the app is in front, linked or not, so what it holds
    /// with no outcome is dropped in time even with no link.
    private func tickWhileInFront() {
        guard ticking == nil else { return }
        ticking = Timer.scheduledTimer(withTimeInterval: 1, repeats: true) { [weak self] _ in
            MainActor.assumeIsolated {
                guard let self, let client = self.client else { return }
                self.took(client.tick())
            }
        }
    }

    private func wentBehind() {
        inFront = false
        guard said.reached, keepsTheLink() else { return stop() }
        // What waits is sent again only in front.
        ticking?.invalidate()
        ticking = nil
        if screen.watch != 0, let client { took(client.unwatch()) }
        screenEnded()
    }

    /// Asks iOS for the time to keep the link while the app is behind others. The link is closed as
    /// that is over, by the app's own time or by iOS's word. Answers whether it is kept.
    private func keepsTheLink() -> Bool {
        guard behind.isUnlocked() else { return false }
        let mine = Grace()
        mine.time = behind.begins { [weak self] in
            guard let self else { return }
            if self.grace === mine { self.stop() }
            // iOS waits for this to return, and no longer.
            mine.handBack(self.behind)
        }
        guard mine.time != .invalid else { return false }
        let closes = DispatchWorkItem { [weak self] in
            MainActor.assumeIsolated {
                guard let self, self.grace === mine else { return }
                self.stop()
            }
        }
        mine.closes = closes
        grace = mine
        DispatchQueue.main.asyncAfter(deadline: .now() + behind.keepsFor, execute: closes)
        return true
    }

    private func cameToFront() {
        // The app may have been suspended before the link's time was over: the clock says so then.
        let isOver = grace.map {
            !(0..<behind.keepsFor).contains(Date().timeIntervalSince($0.from))
        }
        inFront = true
        attempts = 0
        if isOver == true { stop() }
        if connection != nil { tickWhileInFront() }
        letGo()
        lookAgain()
        start()
    }

    /// Waits while the link is kept behind others: what the page asks by itself goes only in front,
    /// or finds the link closed.
    private func untilNotHeld() async {
        while isHeld {
            await withCheckedContinuation { continuation in
                MainActor.assumeIsolated { held.append(continuation) }
            }
        }
    }

    /// The link is held no more: the time iOS gave is handed back, and the page is told what came
    /// meanwhile and asks again.
    private func letGo() {
        if let grace {
            self.grace = nil
            grace.closes?.cancel()
            if inFront {
                grace.handBack(behind)
            } else {
                // A moment more, so the connection's close goes out and the page hears of it.
                let behind = behind
                DispatchQueue.main.asyncAfter(deadline: .now() + 1) {
                    MainActor.assumeIsolated { grace.handBack(behind) }
                }
            }
        }
        if isUntold { tellFollowers() }
        let asking = held
        held = []
        for one in asking { one.resume() }
        tellReaders()
    }

    private func connect() {
        guard let pinned else { return }
        // Without its key the pairing cannot link, now or later: the page says so.
        guard let client, let linkKey = keys.linkKey(pinned.keys) else { return lostTheKeys() }
        generation += 1
        let mine = generation
        let parameters = NWParameters.tcp
        // A route is on the person's own network, never reached over a cellular one.
        parameters.prohibitedInterfaceTypes = [.cellular]
        // Every other try goes by the computer's Bonjour name, where the address it had has moved.
        let endpoint: NWEndpoint
        if attempts % 2 == 1, let service = pinned.service {
            endpoint = .service(name: service, type: "_purlis._tcp", domain: "local.", interface: nil)
        } else {
            endpoint = .hostPort(
                host: NWEndpoint.Host(pinned.address),
                port: NWEndpoint.Port(rawValue: pinned.port) ?? .any)
        }
        let connection = NWConnection(to: endpoint, using: parameters)
        self.connection = connection
        connection.stateUpdateHandler = { [weak self] state in
            MainActor.assumeIsolated { self?.moved(to: state, of: mine) }
        }
        connection.start(queue: .main)
        DispatchQueue.main.asyncAfter(deadline: .now() + 10) { [weak self] in
            MainActor.assumeIsolated {
                guard let self, self.generation == mine, !self.said.reached else { return }
                if case .ready = connection.state { return }
                self.lost()
            }
        }
        guard let opening = try? client.connect(linkKey: linkKey) else { return lost() }
        pendingOpening = opening
    }

    /// The upgrade request, sent once the connection is ready.
    private var pendingOpening: Data?

    private func moved(to state: NWConnection.State, of mine: Int) {
        guard mine == generation else { return }
        switch state {
        case .ready:
            if let opening = pendingOpening { send(opening) }
            pendingOpening = nil
            receive(mine)
        case .failed:
            lost()
        default:
            break
        }
    }

    private func send(_ bytes: Data) {
        guard !bytes.isEmpty, let connection else { return }
        connection.send(content: bytes, completion: .contentProcessed { _ in })
    }

    private func receive(_ mine: Int) {
        connection?.receive(minimumIncompleteLength: 1, maximumLength: 70_000) {
            [weak self] data, _, complete, error in
            MainActor.assumeIsolated {
                guard let self, self.generation == mine, let client = self.client else { return }
                if let data, !data.isEmpty {
                    // Told with the link's next move: while it is reached, it was heard just now.
                    if self.said.reached { self.said.heard = Date() }
                    self.took(client.heard(bytes: data))
                }
                guard self.generation == mine else { return }
                if complete || error != nil {
                    self.ended(client.closed())
                } else {
                    self.receive(mine)
                }
            }
        }
    }

    /// Sends what a step says to, and takes in what happened.
    func took(_ step: ClientStep) {
        send(step.send)
        for event in step.events {
            switch event {
            case .sign(let bytes):
                prove(bytes)
            case .linked:
                attempts = 0
                closedAtFirst = 0
                if trying, let pinned {
                    trying = false
                    if (try? keys.promote(pinned)) != true { return lostTheAside() }
                    self.pinned = keys.homes().first { $0.keys == pinned.keys }
                }
                said.home = pinned?.home
                said.reached = true
                said.heard = Date()
                said.ended = nil
                tell()
                reportTheKeyThatEnded()
            case .shown(let snapshot):
                said.snapshot = snapshot
                // Kept with the pairing, so Settings names the computer when it is not linked.
                if let pinned, !trying, let name = client?.homeName(), name != pinned.name,
                    let kept = try? keys.rename(pinned, to: name)
                {
                    self.pinned = kept
                }
                settleKeys()
                tell()
            case .acted(let action, let acted):
                let outcome =
                    (try? JSONSerialization.jsonObject(with: Data(acted.utf8))) as? [String: Any]
                // A new key that the computer refused goes, and another act may have waited for this
                // one before the step was offered.
                settleKeys()
                tell()
                outcomes.removeValue(forKey: action)?.resume(returning: outcome ?? [:])
            case .read(let read, let answer):
                let shown = answer.flatMap {
                    (try? JSONSerialization.jsonObject(with: Data($0.utf8))) as? [String: Any]
                }
                reads.removeValue(forKey: read)?.resume(returning: shown)
            case .screen(let shown):
                screen.version += 1
                screen.said =
                    (try? JSONSerialization.jsonObject(with: Data(shown.utf8))) as? [String: Any]
                    ?? Screen.ended
                tellScreen()
            case .conversation(let shown):
                converses(
                    (try? JSONSerialization.jsonObject(with: Data(shown.utf8))) as? [String: Any]
                        ?? Conversation.ended)
            case .forget:
                said.forgotten += 1
                tell()
            case .did(let what):
                did(what)
            case .ended(let why):
                ended(why)
            case .kept(let kept, let answers):
                // Only for the pairing linked now: one removed since is never written again.
                if let pinned, !trying { try? keys.keepAnswers(kept, of: pinned.keys) }
                said.answers = answers
                tell()
            }
        }
    }

    /// Signs the link's handshake with the device key, which needs no unlock, and proves it.
    private func prove(_ bytes: Data) {
        guard let pinned else { return }
        let (keys, id, mine) = (keys, pinned.keys, generation)
        DispatchQueue.global(qos: .userInitiated).async {
            let signature = try? keys.sign(bytes, with: .device, of: id)
            DispatchQueue.main.async {
                MainActor.assumeIsolated {
                    guard self.generation == mine, let client = self.client else { return }
                    guard let signature else { return self.lost() }
                    self.took(client.prove(signature: signature))
                }
            }
        }
    }

    func ended(_ why: LinkEnded) {
        generation += 1
        connection?.cancel()
        connection = nil
        said.reached = false
        switch why {
        case .noLongerPaired:
            // An aside the computer does not know is no pairing: it goes, and nothing is told. One
            // whose six digits the computer may still be waiting for is tried again later.
            if trying, mayStillBeConfirmed() {
                tell()
                return later()
            }
            if trying { return lostTheAside() }
            if pairedAgain() { return }
            said.ended = "no_longer_paired"
            tell()
        case .notThisComputer:
            // Another computer at the address, or a link cut short, closes there too: tried again
            // later, by the computer's Bonjour name in turn, before the key is taken as refused.
            closedAtFirst += 1
            guard closedAtFirst >= Self.closesThatSayNotThisComputer else {
                tell()
                return later()
            }
            if trying { return lostTheAside() }
            said.ended = "not_this_computer"
            tell()
        case .outdated:
            said.ended = "outdated"
            tell()
        case .refused, .notUnderstood, .wentAway, .silent:
            tell()
            later()
        }
    }

    /// **The computer may have paired this phone again and the phone not have heard it**: its new
    /// record took the old one's place there, so the pairing kept aside for it takes the old one's
    /// place here, and the link goes on with it. Whether there was one.
    private func pairedAgain() -> Bool {
        guard !pairing(), let old = pinned,
            var again = keys.aside().first(where: {
                $0.introduced && $0.home == old.home && $0.key == old.key
            })
        else { return false }
        again.introduced = false
        again.pairedAt = again.pairedAt ?? Date()
        guard (try? keys.pair(again)) != nil else { return false }
        stop()
        pinned = nil
        client = nil
        start()
        return true
    }

    /// Whether the pairing kept aside and tried now introduced itself so lately that the computer
    /// may still confirm it.
    private func mayStillBeConfirmed() -> Bool {
        guard let at = pinned?.introducedAt else { return false }
        // A clock set back since gives a time before the introduction: that says nothing.
        let elapsed = Date().timeIntervalSince(at)
        return elapsed >= 0 && elapsed < Self.mayStillConfirmFor
    }

    /// The connection did not open, or went: try again later.
    private func lost() {
        generation += 1
        connection?.cancel()
        connection = nil
        _ = client?.closed()
        if said.reached {
            said.reached = false
        }
        tell()
        later()
    }

    /// The pairing's link key is not kept: no link can be made with it, so the page is told, and
    /// nothing is tried until the pairing changes.
    private func lostTheKeys() {
        said.reached = false
        said.ended = "no_keys"
        tell()
    }

    private func later() {
        guard inFront else { return }
        retry?.cancel()
        let wait = Self.waits[min(attempts, Self.waits.count - 1)]
        attempts += 1
        let work = DispatchWorkItem { [weak self] in
            MainActor.assumeIsolated {
                self?.retry = nil
                self?.start()
            }
        }
        retry = work
        DispatchQueue.main.asyncAfter(deadline: .now() + wait, execute: work)
    }

    /// A pairing kept aside was not let in, or a pairing took its place: it goes, and the phone
    /// links with what it has, if anything.
    private func lostTheAside() {
        if let pinned { keys.forgetAside(pinned) }
        stop()
        pinned = nil
        client = nil
        trying = false
        said = Said(version: said.version, forgotten: said.forgotten + 1)
        tell()
        start()
    }

    /// Tells the page's waiting follows what the link says now.
    private func tell() {
        said.approval = approvalNow()
        said.version += 1
        isUntold = true
        guard !isHeld else { return }
        tellFollowers()
        letGo()
    }

    private func tellFollowers() {
        isUntold = false
        let waiting = followers
        followers = []
        for one in waiting { one.continuation.resume(returning: said) }
    }

    // MARK: Words

    private static let notLinked = "this phone isn't linked to your computer now"

    private static func notMadeSaid(_ word: String?) -> String {
        switch word {
        case "changed": return "it changed on your computer since you read it"
        case "gone": return "it's no longer on your computer"
        case "no_device":
            return "this phone was paired without hearing its name, so pair it again to answer from it"
        case "nothing_shown": return "nothing has come from your computer yet"
        case "not_reached":
            return "your computer can't be reached, and only a Deny is sent later"
        case "waiting": return "an answer to this is already waiting to be sent"
        case "too_many": return "too many answers are waiting to be sent"
        case "reads_only": return "this phone is reading only"
        default: return "this phone doesn't do that"
        }
    }

    /// An outcome where nothing was sent: the protocol's own where it has one.
    private static func notMade(_ word: String?) -> [String: Any] {
        switch word {
        case "changed": return ["class": "nothing_done", "outcome": ["changed": [String: Any]()]]
        case "gone": return ["class": "nothing_done", "outcome": ["gone": [String: Any]()]]
        default: return refused(notMadeSaid(word))
        }
    }

    private static func refused(_ why: String) -> [String: Any] {
        ["class": "nothing_done", "outcome": ["refused": ["why": why]]]
    }
}
