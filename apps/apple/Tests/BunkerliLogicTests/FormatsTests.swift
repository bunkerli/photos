import Foundation
import Testing
@testable import BunkerliUI

@Suite struct FormatsTests {
    @Test func takenLabelReadsTheWallClockAsWritten() {
        #expect(takenLabel(wallMs: 1_789_746_120_000) == "Sep 18, 2026 · 3:42 PM")
        #expect(takenLabel(wallMs: 1_767_312_300_000) == "Jan 2, 2026 · 12:05 AM")
        #expect(takenLabel(wallMs: nil) == "Unknown date")
    }

    @Test(arguments: [
        (nil, ""),
        (0, "0 B"),
        (1023, "1023 B"),
        (1536, "1.5 KB"),
        (10 * 1024, "10 KB"),
        (1_258_291, "1.2 MB"),
        (5 * 1024 * 1024 * 1024 * 1024 * 1024, "5120 TB"),
    ] as [(Int64?, String)])
    func bytes(_ bytes: Int64?, _ shown: String) {
        #expect(formatBytes(bytes) == shown)
    }

    @Test func coordinatesNameTheHemispheres() {
        #expect(coordinatesLabel(-33.8688, 151.2093) == "33.8688° S, 151.2093° E")
        #expect(coordinatesLabel(40.7128, -74.006) == "40.7128° N, 74.0060° W")
        #expect(coordinatesLabel(nil, 1) == nil)
        #expect(coordinatesLabel(1, nil) == nil)
    }

    @Test func timestampsParseWithMicrosecondsOrNone() throws {
        let plain = try #require(parseTimestamp("2026-09-18T15:42:07Z"))
        let micro = try #require(parseTimestamp("2026-09-18T15:42:07.123456Z"))
        #expect(plain.timeIntervalSince1970 == 1_789_746_127)
        #expect(abs(micro.timeIntervalSince(plain) - 0.123) < 0.0005)
        #expect(parseTimestamp("yesterday") == nil)
    }

    @Test func unreadableTimestampsAreShownAsGiven() {
        #expect(formatTimestamp("soon") == "soon")
        #expect(formatShortDateTime("soon") == "soon")
        #expect(formatFullTimestamp("soon") == "soon")
    }

    @Test func fullTimestampsSpellTheMonth() {
        let text = formatFullTimestamp("2026-06-15T12:00:00Z")
        #expect(text.wholeMatch(of: #/June 1[456], 2026 at (1[0-2]|[1-9]):\d\d (AM|PM)/#) != nil, "\(text)")
    }
}
