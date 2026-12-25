// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import SwiftUI

/// **The theme the phone's Settings names** (#10101), kept through a close of the app: a word of
/// the page's (`app/src/phone/look.ts`), which draws it. A named theme is dark, so the status bar
/// and what the system draws over the page are dark with it, whatever the phone is.
enum Look {
    static let key = "look"
    /// The phone's own light and dark, until Settings says otherwise.
    static let phones = "phone"
    private static let all = [phones, "purlis", "classic"]

    static func kept(in defaults: UserDefaults = .standard) -> String {
        defaults.string(forKey: key) ?? phones
    }

    /// Keeps `look`. Whether it is one the page draws: another word is not kept.
    static func keep(_ look: String, in defaults: UserDefaults = .standard) -> Bool {
        guard all.contains(look) else { return false }
        defaults.set(look, forKey: key)
        return true
    }

    /// What the system draws in for `look`: the phone's own, or dark.
    static func scheme(_ look: String) -> ColorScheme? {
        look == phones ? nil : .dark
    }
}
