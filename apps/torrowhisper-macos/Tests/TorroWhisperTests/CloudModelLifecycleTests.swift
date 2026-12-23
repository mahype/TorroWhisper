import Foundation
import XCTest
@testable import TorroWhisper

/// Outdated and retired cloud language models (#133). `L()` finds no tables in
/// the test bundle, so the expectations are the English keys.
final class CloudModelLifecycleTests: XCTestCase {
    private let locale = Locale(identifier: "en_US")

    private func entry(_ lifecycle: String, shutdownDate: String? = nil) throws -> LlmRegistryEntryDTO {
        let date = shutdownDate.map { ",\"shutdown_date\":\"\($0)\"" } ?? ""
        let json = """
        {"stable_id":"openai:gpt-4o",
         "model_ref":{"kind":"open_ai_compatible","provider":"open_ai","model_name":"gpt-4o"},
         "backend_kind":"open_ai","display_name":"GPT-4o","detail":"Cloud · OpenAI",
         "availability":"ready","enabled":true,"lifecycle":"\(lifecycle)"\(date)}
        """
        let decoder = JSONDecoder()
        decoder.keyDecodingStrategy = .convertFromSnakeCase
        return try decoder.decode(LlmRegistryEntryDTO.self, from: Data(json.utf8))
    }

    func testCurrentModelHasNoMark() throws {
        let current = try entry("current")
        XCTAssertEqual(current.pickerLabel(locale: locale), "GPT-4o")
        XCTAssertNil(current.lifecycleNotice(locale: locale))
    }

    func testOutdatedModelNamesItsShutdownDate() throws {
        let outdated = try entry("outdated", shutdownDate: "2027-01-14")
        XCTAssertEqual(outdated.pickerLabel(locale: locale), "GPT-4o (outdated)")
        let notice = try XCTUnwrap(outdated.lifecycleNotice(locale: locale))
        XCTAssertTrue(notice.contains("January 14, 2027"), notice)
    }

    func testOutdatedModelWithoutDateStillWorks() throws {
        let notice = try XCTUnwrap(entry("outdated").lifecycleNotice(locale: locale))
        XCTAssertEqual(notice, "Outdated. Still works, but newer models are available.")
    }

    func testRetiredModelIsMarkedAndExplained() throws {
        let retired = try entry("retired")
        XCTAssertEqual(retired.pickerLabel(locale: locale), "GPT-4o (no longer offered)")
        XCTAssertNotNil(retired.lifecycleNotice(locale: locale))
    }
}
