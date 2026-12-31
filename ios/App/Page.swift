// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import SwiftUI
import WebKit

/// **The page, from the bundle and nowhere else.** Its files are served under the app's own
/// scheme, since a page opened as a file may load no module; any other address is refused.
struct Page: UIViewRepresentable {
    func makeCoordinator() -> Guard { Guard() }

    func makeUIView(context: Context) -> WKWebView {
        let configuration = WKWebViewConfiguration()
        configuration.setURLSchemeHandler(BundleFiles(), forURLScheme: BundleFiles.scheme)
        configuration.userContentController.addScriptMessageHandler(
            Bridge(), contentWorld: .page, name: "purlis")
        // Nothing the page keeps outlives the app's run: what lasts is kept by the native half.
        configuration.websiteDataStore = .nonPersistent()
        let view = WKWebView(frame: .zero, configuration: configuration)
        view.navigationDelegate = context.coordinator
        // The page scrolls its own list and draws its own insets.
        view.scrollView.isScrollEnabled = false
        view.scrollView.bounces = false
        view.scrollView.bouncesZoom = false
        view.scrollView.contentInsetAdjustmentBehavior = .never
        view.isOpaque = false
        view.load(URLRequest(url: URL(string: BundleFiles.home)!))
        return view
    }

    func updateUIView(_ view: WKWebView, context: Context) {}

    /// Lets the web view go to the bundle's own page only.
    final class Guard: NSObject, WKNavigationDelegate {
        func webView(
            _ webView: WKWebView, decidePolicyFor action: WKNavigationAction
        ) async -> WKNavigationActionPolicy {
            action.request.url?.scheme == BundleFiles.scheme ? .allow : .cancel
        }

        /// The page's viewport allows one scale; the pinch, which the view makes as it loads a
        /// page, is off besides.
        func webView(_ webView: WKWebView, didFinish navigation: WKNavigation!) {
            webView.scrollView.pinchGestureRecognizer?.isEnabled = false
        }
    }
}

/// The page's files, read from `web` in the app bundle.
final class BundleFiles: NSObject, WKURLSchemeHandler {
    static let scheme = "purlis-app"
    static let home = "\(scheme)://page/index.html"

    private static let types = [
        "html": "text/html", "js": "text/javascript", "css": "text/css", "svg": "image/svg+xml",
    ]

    func webView(_ webView: WKWebView, start task: WKURLSchemeTask) {
        guard let url = task.request.url,
            let root = Bundle.main.url(forResource: "web", withExtension: nil)?.standardizedFileURL
        else { return task.didFailWithError(URLError(.badURL)) }
        let file = root.appendingPathComponent(url.path).standardizedFileURL
        guard file.path.hasPrefix(root.path + "/"),
            let type = Self.types[file.pathExtension],
            let data = try? Data(contentsOf: file)
        else { return task.didFailWithError(URLError(.fileDoesNotExist)) }
        // The module script is asked for with CORS, so the answer has to be an HTTP one.
        let answer = HTTPURLResponse(
            url: url, statusCode: 200, httpVersion: "HTTP/1.1",
            headerFields: ["Content-Type": type, "Content-Length": String(data.count)])!
        task.didReceive(answer)
        task.didReceive(data)
        task.didFinish()
    }

    func webView(_ webView: WKWebView, stop task: WKURLSchemeTask) {}
}
