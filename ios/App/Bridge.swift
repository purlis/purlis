// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import Foundation
import WebKit

/// **What the page may ask**: a closed list. Each question is answered, or refused in words.
/// The answers come from Rust (`bridge/`), through the Swift UniFFI generates for it.
final class Bridge: NSObject, WKScriptMessageHandlerWithReply {
    func userContentController(
        _ controller: WKUserContentController, didReceive message: WKScriptMessage
    ) async -> (Any?, String?) {
        guard message.frameInfo.isMainFrame,
            message.frameInfo.securityOrigin.protocol == BundleFiles.scheme,
            let said = message.body as? [String: Any]
        else { return (nil, "only the app's own page may ask") }
        return Self.answer(said["ask"] as? String)
    }

    /// The answer to the question `ask`, or why there is none.
    static func answer(_ ask: String?) -> (Any?, String?) {
        switch ask {
        case "hello":
            return (["protocol": protocolVersion()], nil)
        default:
            return (nil, "the app does not know this question")
        }
    }
}
