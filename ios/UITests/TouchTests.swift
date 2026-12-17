// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import XCTest

/// **Real touches on the page**: a press on an answer, a swipe through the list, a press on a row.
final class TouchTests: XCTestCase {
    @MainActor
    func testThePageTakesTouches() {
        continueAfterFailure = false
        let app = XCUIApplication()
        app.launch()
        let page = app.webViews.firstMatch
        XCTAssertTrue(page.staticTexts["Inbox"].waitForExistence(timeout: 30))
        XCTAssertTrue(page.staticTexts["Sample data"].exists)
        picture("inbox")

        let allow = page.buttons["Allow once"].firstMatch
        XCTAssertGreaterThanOrEqual(allow.frame.height, 44)
        allow.tap()
        XCTAssertTrue(
            page.staticTexts["You pressed Allow once. This is a demo, so nothing was sent."]
                .waitForExistence(timeout: 5))

        let heading = page.staticTexts["Waiting on you"]
        let before = heading.frame.minY
        page.swipeUp(velocity: .fast)
        XCTAssertLessThan(heading.frame.minY, before - 100, "a swipe did not scroll the list")
        picture("scrolled")

        let last = page.staticTexts["Chat 60"]
        for _ in 0..<15 where !last.isHittable { page.swipeUp() }
        XCTAssertTrue(last.isHittable, "the list's end was not reached")
        last.tap()
        let opened = page.staticTexts["Opened chat 59"]
        XCTAssertTrue(opened.waitForExistence(timeout: 5), "a press on a row did nothing")
        picture("opened")
    }

    @MainActor
    private func picture(_ name: String) {
        let kept = XCTAttachment(screenshot: XCUIScreen.main.screenshot())
        kept.name = name
        kept.lifetime = .keepAlways
        add(kept)
    }
}
