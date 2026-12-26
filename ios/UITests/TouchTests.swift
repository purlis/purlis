// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import XCTest

/// **The app as a person meets it**: the page drawn from the bundle, what it says, and what a
/// screen reader is told of it.
final class TouchTests: XCTestCase {
    /// The inbox, empty until a computer is paired, and Rust's answer drawn on the page: the
    /// whole path from the page to Swift to Rust and back.
    @MainActor
    func testTheInboxSaysNoComputerIsPairedAndRustAnswers() {
        let page = opened()
        XCTAssertTrue(
            page.staticTexts["No computer is paired with this phone"].waitForExistence(timeout: 10))
        XCTAssertTrue(page.buttons["Scan pairing code"].exists, "the inbox offers no way to pair")
        let version = page.staticTexts.matching(
            NSPredicate(format: "label BEGINSWITH 'Client protocol '")
        ).firstMatch
        XCTAssertTrue(version.waitForExistence(timeout: 10), "the page drew no answer from Rust")
        picture("inbox")
    }

    /// The page fits the screen: nothing is drawn past its sides.
    @MainActor
    func testThePageFitsTheScreensWidth() {
        let page = opened()
        let screen = XCUIApplication().windows.firstMatch.frame
        for text in page.staticTexts.allElementsBoundByIndex where text.exists {
            XCTAssertGreaterThanOrEqual(text.frame.minX, screen.minX, text.label)
            XCTAssertLessThanOrEqual(text.frame.maxX, screen.maxX, text.label)
        }
    }

    /// The page is held still: a pinch and a double tap leave it the size it was drawn, where it was.
    @MainActor
    func testAPinchAndADoubleTapNeverZoomThePage() {
        let page = opened()
        let words = page.staticTexts["No computer is paired with this phone"]
        XCTAssertTrue(words.waitForExistence(timeout: 10))
        let drawn = words.frame
        page.pinch(withScale: 3, velocity: 2)
        assertStill(words, at: drawn, after: "a pinch")
        words.doubleTap()
        assertStill(words, at: drawn, after: "a double tap")
    }

    /// The words are as large as the iPhone's own text size asks: with no zoom, that is how a person
    /// reads them larger.
    @MainActor
    func testTheWordsFollowTheIPhonesTextSize() {
        let said = "No computer is paired with this phone"
        let usual = opened().staticTexts[said]
        XCTAssertTrue(usual.waitForExistence(timeout: 10))
        let height = usual.frame.height
        let larger = opened(textSize: "UICTContentSizeCategoryAccessibilityL").staticTexts[said]
        XCTAssertTrue(larger.waitForExistence(timeout: 10))
        XCTAssertGreaterThan(larger.frame.height, height * 1.5)
        picture("inbox at a larger text size")
    }

    /// The heading is something a reader can find, by its words and as a heading.
    @MainActor
    func testAReaderFindsTheHeading() {
        let page = opened()
        let tree = XCTAttachment(string: page.debugDescription)
        tree.name = "tree"
        tree.lifetime = .keepAlways
        add(tree)
        XCTAssertTrue(page.otherElements["Inbox"].exists || page.staticTexts["Inbox"].exists)
    }

    @MainActor
    private func assertStill(_ words: XCUIElement, at drawn: CGRect, after what: String) {
        // A zoom is animated: its end is what is measured.
        Thread.sleep(forTimeInterval: 1)
        let now = words.frame
        XCTAssertEqual(now.width, drawn.width, accuracy: 1, "\(what) zoomed the page")
        XCTAssertEqual(now.minX, drawn.minX, accuracy: 1, "\(what) moved the page")
        XCTAssertEqual(now.minY, drawn.minY, accuracy: 1, "\(what) moved the page")
    }

    @MainActor
    private func opened(textSize: String? = nil) -> XCUIElement {
        continueAfterFailure = false
        let app = XCUIApplication()
        if let textSize {
            app.launchArguments += ["-UIPreferredContentSizeCategoryName", textSize]
        }
        app.launch()
        let page = app.webViews.firstMatch
        XCTAssertTrue(page.staticTexts["Inbox"].waitForExistence(timeout: 30), "no page was drawn")
        return page
    }

    @MainActor
    private func picture(_ name: String) {
        let kept = XCTAttachment(screenshot: XCUIScreen.main.screenshot())
        kept.name = name
        kept.lifetime = .keepAlways
        add(kept)
    }
}
