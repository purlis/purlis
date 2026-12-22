// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import WebKit
import XCTest

@testable import Purlis

/// **The native half's answers**, asked without the page: Rust's, through the Swift UniFFI
/// generated, and the closed list around them.
final class BridgeTests: XCTestCase {
    func testHelloIsAnsweredByRustWithTheClientProtocolsVersion() throws {
        let (said, refused) = Bridge.answer("hello")
        XCTAssertNil(refused)
        let version = try XCTUnwrap((said as? [String: String])?["protocol"])
        XCTAssertEqual(version, protocolVersion())
        let parts = version.split(separator: ".", omittingEmptySubsequences: false)
        XCTAssertEqual(parts.count, 2, "\(version) is not major.minor")
        XCTAssertTrue(parts.allSatisfy { UInt($0) != nil }, "\(version) is not major.minor")
    }

    func testAQuestionOffTheListIsRefusedInWords() {
        let (said, refused) = Bridge.answer("open_a_shell")
        XCTAssertNil(said)
        XCTAssertEqual(refused, "the app does not know this question")
        XCTAssertEqual(Bridge.answer(nil).1, "the app does not know this question")
    }

    func testRustTellsAPairingCodeFromOtherText() {
        XCTAssertFalse(isPairingCode(text: "https://example.com"))
        XCTAssertFalse(isPairingCode(text: ""))
    }

    func testRustRefusesTextThatIsNoSnapshot() {
        XCTAssertThrowsError(try readSnapshot(json: "{}"))
    }
}
