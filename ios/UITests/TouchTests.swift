// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import XCTest

/// **Real touches on the page, and what a screen reader is told of it.**
final class TouchTests: XCTestCase {
    /// A press on an answer, swipes to the list's end, and a press on its last row.
    @MainActor
    func testThePageTakesTouches() {
        let page = opened()
        picture("inbox")

        let allow = page.buttons["Allow once"].firstMatch
        XCTAssertGreaterThanOrEqual(allow.frame.height, 44)
        allow.tap()
        XCTAssertTrue(
            page.staticTexts["You pressed Allow once. This is a demo, so nothing was sent."]
                .waitForExistence(timeout: 5), "a press on an answer did nothing")

        let heading = page.staticTexts["Waiting on you"]
        let before = heading.frame.minY
        page.swipeUp(velocity: .fast)
        XCTAssertLessThan(heading.frame.minY, before - 100, "a swipe did not scroll the list")
        picture("scrolled")

        // The line after the list, not a row: how a row is told to a reader is the other test's.
        let end = page.staticTexts["That is every chat."]
        XCTAssertTrue(end.exists, "the line after the list is not there")
        let screen = page.frame
        for _ in 0..<15 where end.frame.maxY > screen.maxY { page.swipeUp(velocity: .fast) }
        picture("end")
        XCTAssertLessThanOrEqual(end.frame.maxY, screen.maxY, "the list's end was not reached")

        // The last row ends where the line starts, so a press just above the line is on it.
        end.coordinate(withNormalizedOffset: .zero)
            .withOffset(CGVector(dx: 60, dy: -24)).tap()
        XCTAssertTrue(
            page.staticTexts["Opened chat 59"].waitForExistence(timeout: 5),
            "a press on the last row did nothing")
    }

    /// The last row is something a reader can find, by its words.
    @MainActor
    func testAReaderFindsTheRows() {
        let page = opened()
        let tree = XCTAttachment(string: page.debugDescription)
        tree.name = "tree"
        tree.lifetime = .keepAlways
        add(tree)
        let row = page.descendants(matching: .any)
            .matching(NSPredicate(format: "label CONTAINS 'Chat 60'")).firstMatch
        XCTAssertTrue(row.waitForExistence(timeout: 5), "no element says Chat 60")
    }

    @MainActor
    private func opened() -> XCUIElement {
        continueAfterFailure = false
        let app = XCUIApplication()
        app.launch()
        let page = app.webViews.firstMatch
        XCTAssertTrue(page.staticTexts["Inbox"].waitForExistence(timeout: 30))
        XCTAssertTrue(page.staticTexts["Sample data"].exists)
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
