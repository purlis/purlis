// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import AVFoundation
import UIKit

/// **The camera, reading one pairing code** (#9911, ADR 0136 §4). The code is scanned inside the
/// app, never handed over by the system's camera, and only a whole purlis pairing code is taken:
/// Rust says which text is one (`isPairingCode`).
final class Scanner: UIViewController, AVCaptureMetadataOutputObjectsDelegate {
    /// What scanning came to.
    enum Scanned: Equatable {
        case code(String)
        case cancelled
        /// The person has not let the app use the camera.
        case cameraRefused
        /// This phone has no camera the app can use.
        case noCamera
    }

    private let session = AVCaptureSession()
    private let queue = DispatchQueue(label: "dev.purlis.phone.scanner")
    private var finished: ((Scanned) -> Void)?
    private let hint = UILabel()

    /// Shows the camera over `presenter` until a pairing code is read or the person cancels.
    @MainActor
    static func scan(from presenter: UIViewController) async -> Scanned {
        switch AVCaptureDevice.authorizationStatus(for: .video) {
        case .authorized: break
        case .notDetermined:
            guard await AVCaptureDevice.requestAccess(for: .video) else { return .cameraRefused }
        default: return .cameraRefused
        }
        guard let camera = AVCaptureDevice.default(for: .video),
            let input = try? AVCaptureDeviceInput(device: camera)
        else { return .noCamera }
        let scanner = Scanner()
        guard scanner.reads(from: input) else { return .noCamera }
        return await withCheckedContinuation { continuation in
            // Run at once, on the main actor this was called on.
            MainActor.assumeIsolated {
                scanner.finished = { continuation.resume(returning: $0) }
                scanner.modalPresentationStyle = .fullScreen
                presenter.present(scanner, animated: true)
            }
        }
    }

    private func reads(from input: AVCaptureDeviceInput) -> Bool {
        let output = AVCaptureMetadataOutput()
        guard session.canAddInput(input), session.canAddOutput(output) else { return false }
        session.addInput(input)
        session.addOutput(output)
        guard output.availableMetadataObjectTypes.contains(.qr) else { return false }
        output.metadataObjectTypes = [.qr]
        output.setMetadataObjectsDelegate(self, queue: .main)
        return true
    }

    override func viewDidLoad() {
        super.viewDidLoad()
        let preview = AVCaptureVideoPreviewLayer(session: session)
        preview.videoGravity = .resizeAspectFill
        preview.frame = view.bounds
        view.layer.addSublayer(preview)

        let title = UILabel()
        title.text = "Scan the code your computer shows"
        title.font = .preferredFont(forTextStyle: .headline)
        title.adjustsFontForContentSizeCategory = true
        title.numberOfLines = 0
        title.textAlignment = .center
        title.accessibilityTraits = .header

        hint.font = .preferredFont(forTextStyle: .subheadline)
        hint.adjustsFontForContentSizeCategory = true
        hint.numberOfLines = 0
        hint.textAlignment = .center

        var look = UIButton.Configuration.filled()
        look.title = "Cancel"
        let cancel = UIButton(configuration: look, primaryAction: UIAction { [weak self] _ in
            self?.end(.cancelled)
        })

        let words = UIStackView(arrangedSubviews: [title, hint])
        words.axis = .vertical
        words.spacing = 8
        let card = UIVisualEffectView(effect: UIBlurEffect(style: .systemMaterial))
        card.translatesAutoresizingMaskIntoConstraints = false
        card.layer.cornerRadius = 12
        card.clipsToBounds = true
        card.contentView.addSubview(words)
        words.translatesAutoresizingMaskIntoConstraints = false
        view.addSubview(card)
        view.addSubview(cancel)
        cancel.translatesAutoresizingMaskIntoConstraints = false
        let margins = view.safeAreaLayoutGuide
        NSLayoutConstraint.activate([
            card.topAnchor.constraint(equalTo: margins.topAnchor, constant: 16),
            card.leadingAnchor.constraint(equalTo: margins.leadingAnchor, constant: 16),
            card.trailingAnchor.constraint(equalTo: margins.trailingAnchor, constant: -16),
            words.topAnchor.constraint(equalTo: card.contentView.topAnchor, constant: 12),
            words.bottomAnchor.constraint(equalTo: card.contentView.bottomAnchor, constant: -12),
            words.leadingAnchor.constraint(equalTo: card.contentView.leadingAnchor, constant: 12),
            words.trailingAnchor.constraint(equalTo: card.contentView.trailingAnchor, constant: -12),
            cancel.centerXAnchor.constraint(equalTo: margins.centerXAnchor),
            cancel.bottomAnchor.constraint(equalTo: margins.bottomAnchor, constant: -24),
            cancel.heightAnchor.constraint(greaterThanOrEqualToConstant: 44),
        ])
    }

    override func viewDidLayoutSubviews() {
        super.viewDidLayoutSubviews()
        view.layer.sublayers?.first?.frame = view.bounds
    }

    override func viewWillAppear(_ animated: Bool) {
        super.viewWillAppear(animated)
        queue.async { [session] in session.startRunning() }
    }

    override func viewWillDisappear(_ animated: Bool) {
        super.viewWillDisappear(animated)
        queue.async { [session] in session.stopRunning() }
    }

    // Called on the main queue, which `reads(from:)` names.
    nonisolated func metadataOutput(
        _ output: AVCaptureMetadataOutput, didOutput objects: [AVMetadataObject],
        from connection: AVCaptureConnection
    ) {
        let texts = objects.compactMap { ($0 as? AVMetadataMachineReadableCodeObject)?.stringValue }
        MainActor.assumeIsolated { self.read(texts) }
    }

    private func read(_ texts: [String]) {
        for text in texts {
            if isPairingCode(text: text) {
                return end(.code(text))
            }
            hint.text = "This is not a purlis pairing code. On your computer, choose Pair a phone."
        }
    }

    private func end(_ scanned: Scanned) {
        guard let finished else { return }
        self.finished = nil
        dismiss(animated: true) { finished(scanned) }
    }
}
