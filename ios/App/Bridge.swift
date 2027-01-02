// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import Foundation
import UIKit
import WebKit

/// **What the page may ask**: a closed list. Each question is answered, or refused in words.
/// The answers come from Rust (`bridge/`), through the Swift UniFFI generates for it, from the
/// pairing (`Pairer`) and from the live link (`Linker`), which keep every key away from the page:
/// the page hears only what to show, and names only what it acts on. This phone's own Usage data is
/// read and answered here too (`UsageDataHere`).
final class Bridge: NSObject, WKScriptMessageHandlerWithReply {
    func userContentController(
        _ controller: WKUserContentController, didReceive message: WKScriptMessage
    ) async -> (Any?, String?) {
        guard message.frameInfo.isMainFrame,
            message.frameInfo.securityOrigin.protocol == BundleFiles.scheme,
            let said = message.body as? [String: Any]
        else { return (nil, "only the app's own page may ask") }
        let presenter = await message.webView?.window?.rootViewController
        return await Self.answer(said, presenter: presenter)
    }

    /// The answer to what the page `said`, or why there is none.
    @MainActor
    static func answer(_ said: [String: Any], presenter: UIViewController?) async -> (Any?, String?) {
        let pairer = Pairer.shared
        switch said["ask"] as? String {
        case "paired":
            return (["homes": pairer.paired()], nil)
        case "pair":
            guard var on = presenter else { return (nil, "the app has no window to scan in") }
            while let shown = on.presentedViewController { on = shown }
            return (linked(await pairer.pair(from: on)).answer, nil)
        case "pair_wait":
            return (linked(await pairer.pairWait()).answer, nil)
        case "pair_cancel":
            pairer.cancel()
            Linker.shared.pairingEnded()
            return ([String: Any](), nil)
        case "unpair":
            guard let home = said["home"] as? String else { return (nil, "which computer?") }
            return (["computer": await Linker.shared.removeThisPhone(home)], nil)
        case "home_follow":
            let after = (said["after"] as? NSNumber)?.intValue ?? -1
            let link = await Linker.shared.follow(after: after)
            var answer: [String: Any] = ["version": link.version, "reached": link.reached]
            if let home = link.home { answer["home"] = home }
            if let heard = link.heard { answer["heard"] = heard.timeIntervalSince1970 }
            if let ended = link.ended { answer["ended"] = ended }
            if let snapshot = link.snapshot { answer["snapshot"] = snapshot }
            if let answers = link.answers { answer["answers"] = answers }
            if let approval = link.approval { answer["approval"] = approval }
            answer["forgotten"] = link.forgotten
            return (answer, nil)
        case "home_unlock":
            guard let doing = json(said["doing"]) else { return (nil, "which act?") }
            return (await Linker.shared.unlock(doing), nil)
        case "home_read":
            guard let chat = said["chat"] as? String, let what = said["what"] as? String else {
                return (nil, "which read?")
            }
            // Which page of a conversation or a screen's history: one that is not JSON is no page
            // Rust reads.
            let page = said["page"].map { json($0) ?? "" }
            guard let read = await Linker.shared.read(chat: chat, what: what, page: page) else {
                return (nil, "your computer didn't answer")
            }
            return (read, nil)
        case "screen_watch":
            guard let chat = said["chat"] as? String else { return (nil, "which chat?") }
            return (["watch": await Linker.shared.watch(chat: chat)], nil)
        case "screen_follow":
            guard let watch = (said["watch"] as? NSNumber)?.intValue else {
                return (nil, "which watch?")
            }
            let after = (said["after"] as? NSNumber)?.intValue ?? 0
            let screen = await Linker.shared.followScreen(watch: watch, after: after)
            return (["version": screen.version, "screen": screen.said ?? Linker.Screen.ended], nil)
        case "screen_unwatch":
            guard let watch = (said["watch"] as? NSNumber)?.intValue else {
                return (nil, "which watch?")
            }
            Linker.shared.unwatch(watch)
            return ([String: Any](), nil)
        case "chat_follow":
            guard let chat = said["chat"] as? String else { return (nil, "which chat?") }
            let follow = await Linker.shared.converse(chat: chat, since: said["since"] as? String)
            return (["follow": follow], nil)
        case "chat_next":
            guard let follow = (said["follow"] as? NSNumber)?.intValue else {
                return (nil, "which follow?")
            }
            let after = (said["after"] as? NSNumber)?.intValue ?? 0
            let next = await Linker.shared.nextOf(follow: follow, after: after)
            return (["version": next.version, "said": next.said], nil)
        case "chat_unfollow":
            guard let follow = (said["follow"] as? NSNumber)?.intValue else {
                return (nil, "which follow?")
            }
            await Linker.shared.unfollow(follow)
            return ([String: Any](), nil)
        case "home_act":
            guard let doing = json(said["doing"]) else { return (nil, "which act?") }
            return (await Linker.shared.act(doing, proof: said["proof"] as? String), nil)
        case "approval_step":
            return (await Linker.shared.changeKey(), nil)
        case "unlock_stands":
            // Asked before a code is scanned, so the page says that the phone would only read.
            let found = Biometrics().look()
            return (["unlock": found.biometry == .touch ? "touch" : "face", "stands": found.word], nil)
        case "open_settings":
            guard let settings = URL(string: UIApplication.openSettingsURLString) else {
                return (nil, "this phone has no Settings to open")
            }
            _ = await UIApplication.shared.open(settings)
            return ([String: Any](), nil)
        case "set_look":
            guard let look = said["look"] as? String, Look.keep(look) else {
                return (nil, "which theme?")
            }
            return ([String: Any](), nil)
        case "usage_data":
            return Self.said(await UsageDataHere.shared.standing())
        case "usage_data_answer":
            guard let yes = said["yes"] as? Bool else { return (nil, "yes or no?") }
            return Self.said(await UsageDataHere.shared.answer(yes))
        case "usage_data_looked_at_changes":
            guard let what = said["what"] as? String else { return (nil, "which changes?") }
            UsageDataHere.shared.lookedAtChanges(what)
            return ([String: Any](), nil)
        case "usage_data_stuck":
            guard let screen = said["screen"] as? String, let stuck = said["stuck"] as? String
            else { return (nil, "stuck where?") }
            UsageDataHere.shared.gotStuck(screen: screen, stuck: stuck)
            return ([String: Any](), nil)
        case let ask:
            return answer(ask)
        }
    }

    /// A pairing that came to its end lets the link go on at once: with the pairing it made, or
    /// with what the phone had, or with one it kept aside, which no pairing under way holds now.
    @MainActor
    private static func linked(_ outcome: Pairer.Outcome) -> Pairer.Outcome {
        if outcome.isLast { Linker.shared.pairingEnded() }
        return outcome
    }

    /// What Rust said in JSON, which the page reads, or why it said nothing.
    private static func said(_ result: Result<String, UsageDataError>) -> (Any?, String?) {
        switch result {
        case .success(let json): return (json, nil)
        case .failure(.Failed(let why)): return (nil, why)
        }
    }

    /// What the page sent as an object, in JSON, for Rust to read.
    private static func json(_ said: Any?) -> String? {
        guard let said, JSONSerialization.isValidJSONObject(said),
            let data = try? JSONSerialization.data(withJSONObject: said)
        else { return nil }
        return String(data: data, encoding: .utf8)
    }

    /// The answer to the question `ask`, which needs nothing but Rust, or why there is none.
    static func answer(_ ask: String?) -> (Any?, String?) {
        switch ask {
        case "hello":
            var said = ["protocol": protocolVersion(), "look": Look.kept()]
            let version = Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString")
            if let version = version as? String { said["version"] = version }
            return (said, nil)
        default:
            return (nil, "the app does not know this question")
        }
    }
}
