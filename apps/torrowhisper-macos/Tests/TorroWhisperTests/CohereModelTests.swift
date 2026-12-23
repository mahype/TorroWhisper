import XCTest
@testable import TorroWhisper

/// Cohere Transcribe 2 (#71): settings value, status payload and languages.
final class CohereModelTests: XCTestCase {
    func testBackendRoundTripsAsCohere() throws {
        let data = try JSONEncoder().encode([TranscriptionBackend.cohere])
        XCTAssertEqual(String(bytes: data, encoding: .utf8), #"["cohere"]"#)
        XCTAssertEqual(try JSONDecoder().decode([TranscriptionBackend].self, from: data), [.cohere])
    }

    func testStatusDecodesTheRustPayload() throws {
        let json = """
        {"display_label":"Cohere Transcribe 2","tier":"experimental","summary":"Cohere Transcribe 2 is being downloaded.",
        "is_supported":true,"is_installed":false,"has_files":true,"is_active":false,"is_ready":true,"is_preparing":true,
        "progress_basis_points":4213,"error":null,"expected_size_bytes":4260000000,"supported_languages":["de","en"]}
        """
        let decoder = JSONDecoder()
        decoder.keyDecodingStrategy = .convertFromSnakeCase
        let status = try decoder.decode(CohereModelStatusDTO.self, from: Data(json.utf8))
        XCTAssertEqual(status.tier, .experimental)
        XCTAssertEqual(status.progressBasisPoints, 4213)
        XCTAssertTrue(status.isReady && status.isPreparing && !status.isInstalled)
        XCTAssertEqual(status.supportedLanguages, ["de", "en"])
    }

    func testLanguagesBeyondTheCommonListStaySelectable() {
        let vietnamese = TranscriptionLanguageOption(code: "vi")
        XCTAssertNil(TranscriptionLanguageOption.option(for: "vi"))
        XCTAssertEqual(TranscriptionLanguageOption.option(for: " VI ", additional: [vietnamese]), vietnamese)
        XCTAssertEqual(TranscriptionLanguageOption.option(for: "auto", additional: [vietnamese]), .automatic)
    }
}
