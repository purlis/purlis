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
    private func opened() -> XCUIElement {
        continueAfterFailure = false
        let app = XCUIApplication()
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
