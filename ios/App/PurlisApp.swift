// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import SwiftUI

/// **The app's shell** (#9910): one web view over the page in this bundle, edge to edge, on the
/// theme's ground, which the launch screen is drawn in too (`LaunchGround`, made by
/// `launch-ground.mjs`), so nothing flashes between the two.
@main
struct PurlisApp: App {
    init() {
        // Keys a deleted install left in the Keychain are not this install's (ADR 0136 §8).
        Keys.standard.wipeWhatAnOldInstallLeft()
        // A pairing a run of the app left unfinished, before the phone introduced itself.
        Keys.standard.forgetUnfinished()
        // Linked while the app is in front (#9912).
        Linker.shared.start()
    }

    var body: some Scene {
        WindowGroup {
            Page()
                .ignoresSafeArea()
                .background(Color("LaunchGround").ignoresSafeArea())
        }
    }
}
