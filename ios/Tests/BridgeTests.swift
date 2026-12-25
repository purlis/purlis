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

    func testHelloSaysTheAppsVersionAndTheThemeItKeeps() throws {
        let said = try XCTUnwrap(Bridge.answer("hello").0 as? [String: String])
        let version = Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString")
        XCTAssertEqual(said["version"], try XCTUnwrap(version as? String))
        XCTAssertEqual(said["look"], Look.kept())
    }

    func testAThemeIsKeptOnlyWhereThePageDrawsIt() throws {
        let suite = "dev.purlis.phone.look-tests"
        let defaults = try XCTUnwrap(UserDefaults(suiteName: suite))
        defaults.removePersistentDomain(forName: suite)
        XCTAssertEqual(Look.kept(in: defaults), "phone")
        XCTAssertTrue(Look.keep("classic", in: defaults))
        XCTAssertFalse(Look.keep("solarized", in: defaults))
        XCTAssertEqual(Look.kept(in: defaults), "classic")
        XCTAssertNil(Look.scheme("phone"), "the phone's own light and dark are not followed")
        XCTAssertEqual(Look.scheme("classic"), .dark)
        defaults.removePersistentDomain(forName: suite)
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
