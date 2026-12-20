// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import Foundation
import UIKit
import WebKit

/// **What the page may ask**: a closed list. Each question is answered, or refused in words.
/// The answers come from Rust (`bridge/`), through the Swift UniFFI generates for it, and from the
/// pairing (`Pairer`), which keeps every key away from the page: the page hears only what to show.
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
            return (await pairer.pair(from: on).answer, nil)
        case "pair_wait":
            return (await pairer.pairWait().answer, nil)
        case "pair_cancel":
            pairer.cancel()
            return ([String: Any](), nil)
        case "unpair":
            guard let home = said["home"] as? String else { return (nil, "which computer?") }
            pairer.unpair(home)
            return ([String: Any](), nil)
        case let ask:
            return answer(ask)
        }
    }

    /// The answer to the question `ask`, which needs nothing but Rust, or why there is none.
    static func answer(_ ask: String?) -> (Any?, String?) {
        switch ask {
        case "hello":
            return (["protocol": protocolVersion()], nil)
        default:
            return (nil, "the app does not know this question")
        }
    }
}
