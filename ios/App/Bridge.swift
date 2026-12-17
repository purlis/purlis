// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import Foundation
import WebKit

/// **What the page may ask**: a closed list. Each question is answered, or refused in words.
final class Bridge: NSObject, WKScriptMessageHandlerWithReply {
    func userContentController(
        _ controller: WKUserContentController, didReceive message: WKScriptMessage
    ) async -> (Any?, String?) {
        guard message.frameInfo.isMainFrame,
            message.frameInfo.securityOrigin.protocol == BundleFiles.scheme,
            let said = message.body as? [String: Any]
        else { return (nil, "only the app's own page may ask") }
        switch said["ask"] as? String {
        case "probe":
            let found = Probe.run(snapshot: said["snapshot"] as? String ?? "")
            Measured.shared.keep("probe", found)
            return (found, nil)
        case "measured":
            let what = said["what"] as? String ?? ""
            if what == "drawn" {
                Measured.shared.mark("page-drawn")
            } else {
                let found = Data((said["found"] as? String ?? "{}").utf8)
                Measured.shared.keep(
                    what, (try? JSONSerialization.jsonObject(with: found)) ?? [String: Any]())
            }
            return (true, nil)
        default:
            return (nil, "the app does not know this question")
        }
    }
}

/// **The trial's three native questions**, asked of Rust and of the phone's key.
enum Probe {
    /// A sample action, in the protocol's own words. It is signed and checked, and sent nowhere.
    static let act = """
        {"action":"01J0000000000000000000ACT0","store":"01J0000000000000000000STR0",
        "device":"01J0000000000000000000DEV0","seen_at":1780000000,"doing":{"answer":
        {"project":"bakery","chat":4,"ask":"ask-1","digest":"d1","answer":"allow-once"}}}
        """

    static func run(snapshot: String) -> [String: Any] {
        let read = try? readSnapshot(json: snapshot)
        return [
            "protocol": protocolVersion(),
            "snapshot": [
                "read": read != nil, "asks": Int(read?.asks ?? 0), "chats": Int(read?.chats ?? 0),
            ] as [String: Any],
            "key": key(),
        ]
    }

    private static func key() -> [String: Any] {
        do {
            let key = try PhoneKey.make()
            defer { key.forget() }
            let bytes = try actionBytes(home: "01J0000000000000000000HME0", actJson: act)
            let began = ContinuousClock.now
            let signature = try key.sign(bytes)
            let took = (ContinuousClock.now - began).components
            var changed = bytes
            changed[changed.count - 1] ^= 1
            let sec1 = try key.publicKey()
            return [
                "kept": key.kept,
                "verified": signatureHolds(sec1: sec1, bytes: bytes, der: signature),
                "refusedChanged": !signatureHolds(sec1: sec1, bytes: changed, der: signature),
                "signMs": Double(took.seconds) * 1000 + Double(took.attoseconds) / 1e15,
                "trouble": key.trouble ?? "",
            ]
        } catch {
            return [
                "kept": "none", "verified": false, "refusedChanged": false, "signMs": 0,
                "trouble": String(describing: error),
            ]
        }
    }
}
