// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import Foundation

/// **What the trial measures**, written to `measured.json` in the app's own Documents, where
/// `run-trial.sh` reads it. A moment is in milliseconds since the system started the process.
final class Measured: @unchecked Sendable {
    static let shared = Measured()
    private let queue = DispatchQueue(label: "measured")
    private var found: [String: Any] = [:]
    private let began = Measured.processStart()

    func mark(_ moment: String) {
        let now = Date().timeIntervalSince1970
        queue.sync { if found[moment] == nil { found[moment] = (now - began) * 1000 } }
        write()
    }

    func keep(_ what: String, _ value: Any) {
        queue.sync { found[what] = value }
        write()
    }

    /// Written off the main thread, so measuring a start does not slow it.
    private func write() {
        queue.async { [self] in
            guard
                let folder = FileManager.default.urls(
                    for: .documentDirectory, in: .userDomainMask
                ).first,
                let data = try? JSONSerialization.data(
                    withJSONObject: found, options: [.prettyPrinted, .sortedKeys])
            else { return }
            try? data.write(to: folder.appendingPathComponent("measured.json"), options: .atomic)
        }
    }

    private static func processStart() -> Double {
        var info = kinfo_proc()
        var size = MemoryLayout<kinfo_proc>.stride
        var name: [Int32] = [CTL_KERN, KERN_PROC, KERN_PROC_PID, getpid()]
        guard sysctl(&name, 4, &info, &size, nil, 0) == 0 else {
            return Date().timeIntervalSince1970
        }
        let start = info.kp_proc.p_starttime
        return Double(start.tv_sec) + Double(start.tv_usec) / 1e6
    }
}
