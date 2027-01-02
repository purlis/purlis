// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import SwiftUI

/// **The app's shell** (#9910): one web view over the page in this bundle, edge to edge, on the
/// theme's ground, which the launch screen is drawn in too (`LaunchGround`, made by
/// `launch-ground.mjs`), so nothing flashes between the two.
@main
struct PurlisApp: App {
    @AppStorage(Look.key) private var look = Look.phones

    init() {
        // Keys a deleted install left in the Keychain are not this install's (ADR 0136 §8).
        Keys.standard.wipeWhatAnOldInstallLeft()
        // A pairing a run of the app left unfinished, before the phone introduced itself.
        Keys.standard.forgetUnfinished()
        // Linked while the app is in front (#9912).
        Linker.shared.start()
        Cover.shared.start()
        // What this phone said yes to sending, looked for while the app is in front (#10713).
        UsageDataHere.shared.start()
    }

    var body: some Scene {
        WindowGroup {
            Page()
                .ignoresSafeArea()
                .background(Color("LaunchGround").ignoresSafeArea())
                .preferredColorScheme(Look.scheme(look))
        }
    }
}

/// **Covers a chat's terminal screen as the app leaves the front** (#9918, ADR 0139 §2), so the
/// picture iOS keeps for the app switcher never holds one. Only then: the phone's unlock and the
/// Control Center take the app from the front too, and nothing else here needs a cover.
@MainActor
final class Cover {
    static let shared = Cover()
    private var covers: [UIView] = []

    func start() {
        let center = NotificationCenter.default
        center.addObserver(
            forName: UIApplication.willResignActiveNotification, object: nil, queue: .main
        ) { _ in MainActor.assumeIsolated { Cover.shared.cover() } }
        center.addObserver(
            forName: UIApplication.didBecomeActiveNotification, object: nil, queue: .main
        ) { _ in MainActor.assumeIsolated { Cover.shared.uncover() } }
    }

    func cover() {
        guard Linker.shared.showsAScreen, covers.isEmpty else { return }
        let windows = UIApplication.shared.connectedScenes
            .compactMap { ($0 as? UIWindowScene)?.windows }
            .flatMap { $0 }
        for window in windows {
            let cover = UIView(frame: window.bounds)
            cover.autoresizingMask = [.flexibleWidth, .flexibleHeight]
            cover.backgroundColor = UIColor(named: "LaunchGround") ?? .systemBackground
            window.addSubview(cover)
            covers.append(cover)
        }
    }

    func uncover() {
        for cover in covers { cover.removeFromSuperview() }
        covers = []
    }
}
