// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import SwiftUI

/// **The trial's shell** (#9761): one web view over the page in this bundle, edge to edge.
@main
struct PurlisApp: App {
    init() { Measured.shared.mark("app-started") }

    var body: some Scene {
        WindowGroup { Page().ignoresSafeArea() }
    }
}
