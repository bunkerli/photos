import Foundation
import BunkerliKit
import Testing
@testable import BunkerliPhotosUI
@testable import BunkerliUI

@Suite struct AlbumSortTests {
    let albums = [AlbumInfo(name: "beach", count: 3), AlbumInfo(name: "Alps", count: 9), AlbumInfo(name: "City", count: nil), AlbumInfo(name: "dunes", count: 3)]
    let previews = ["dunes": AlbumPreviewInfo(count: 4, covers: [], newestWallMs: 200), "Alps": AlbumPreviewInfo(count: 9, covers: [], newestWallMs: 100)]

    func names(_ sort: String, _ ascending: Bool) -> [String] {
        sortedEntries(albums, previews, AlbumSortInfo(sort: sort, ascending: ascending)).map(\.name)
    }

    @Test func byNameIgnoresCase() {
        #expect(names("name", true) == ["Alps", "beach", "City", "dunes"])
        #expect(names("name", false) == ["dunes", "City", "beach", "Alps"])
    }

    @Test func byCountPrefersWhatWasReadAndPutsUnknownLast() {
        #expect(names("count", true) == ["beach", "dunes", "Alps", "City"])
        #expect(names("count", false) == ["Alps", "dunes", "beach", "City"])
    }

    @Test func byNewestPutsAlbumsWithoutDatesLastInEitherDirection() {
        #expect(names("newest", false) == ["dunes", "Alps", "beach", "City"])
        #expect(names("newest", true) == ["Alps", "dunes", "beach", "City"])
    }
}

@Suite struct MapBoundsTests {
    let europe = GeoBoundsInfo(south: 35, west: -10, north: 70, east: 40)
    let pacific = GeoBoundsInfo(south: -30, west: 170, north: 10, east: -170)

    @Test func containsAPoint() {
        #expect(boundsContains(europe, 48.85, 2.35))
        #expect(!boundsContains(europe, 40.7, -74))
        #expect(!boundsContains(europe, 80, 2))
    }

    @Test func boundsAcrossTheDateLineWrap() {
        #expect(boundsWraps(pacific))
        #expect(boundsContains(pacific, -17.7, 178.1))
        #expect(boundsContains(pacific, -14.3, -170.7))
        #expect(!boundsContains(pacific, 0, 0))
    }

    @Test func containsOtherBoundsOnlyWhenNeitherWraps() {
        #expect(containsBounds(europe, GeoBoundsInfo(south: 40, west: 0, north: 50, east: 10)))
        #expect(!containsBounds(europe, GeoBoundsInfo(south: 30, west: 0, north: 50, east: 10)))
        #expect(!containsBounds(pacific, GeoBoundsInfo(south: 0, west: 175, north: 5, east: 178)))
    }

    @Test func expandingGrowsEverySideAndStopsAtTheMapsEdges() {
        #expect(expanded(europe, 0.5) == GeoBoundsInfo(south: 17.5, west: -35, north: 85, east: 65))
        #expect(expanded(GeoBoundsInfo(south: -80, west: -10, north: 80, east: 10), 0.5) == GeoBoundsInfo(south: -85, west: -20, north: 85, east: 20))
        #expect(expanded(GeoBoundsInfo(south: 0, west: -170, north: 10, east: 170), 0.1) == GeoBoundsInfo(south: -1, west: -180, north: 11, east: 180))
    }

    @Test func expandingAcrossTheDateLineWrapsTheEdges() {
        let grown = expanded(GeoBoundsInfo(south: 0, west: 175, north: 10, east: -175), 0.5)
        #expect(grown.west == 170)
        #expect(grown.east == -170)
    }
}

@Suite struct VideoTimeTests {
    @Test(arguments: [(0.0, "0:00"), (65.4, "1:05"), (3725, "1:02:05"), (-3, "0:00"), (.nan, "0:00"), (.infinity, "0:00")] as [(Double, String)])
    func playbackTime(_ seconds: Double, _ shown: String) {
        #expect(VideoControls.time(seconds) == shown)
    }
}

@Suite struct AcknowledgementsTests {
    @Test func sectionsHeadingsAndTablesBecomeGroupsAndRows() {
        let groups = AcknowledgementsScreen.parse("""
        # Third-party notices
        ## Rust crates
        ### [serde](https://serde.rs) 1.0
        MIT or Apache-2.0
        - `Copyright` the serde authors
        ## Models
        | Name | License | Source |
        |---|---|---|
        | SFace | Apache-2.0 | OpenCV Zoo |
        """)
        #expect(groups.map(\.title) == ["Rust crates", "Models"])
        #expect(groups[0].rows.map(\.title) == ["serde 1.0"])
        #expect(groups[0].rows[0].detail == "MIT or Apache-2.0\nCopyright the serde authors")
        #expect(groups[1].rows.map(\.title) == ["SFace"])
        #expect(groups[1].rows[0].detail == "Apache-2.0 · OpenCV Zoo")
    }
}

/// Where the arrow keys go in the photo grid.
@Suite struct GridNeighbourTests {
    @Test func aRowAboveAndBelow() {
        let grid = GridMetrics(columns: 4, cell: 100, width: 403, count: 10)
        #expect(grid.neighbour(of: 1, below: true) == 5)
        #expect(grid.neighbour(of: 5, below: false) == 1)
        #expect(grid.neighbour(of: 1, below: false) == 1)
        #expect(grid.neighbour(of: 7, below: true) == 9)
        #expect(grid.neighbour(of: 9, below: true) == 9)
    }

    @Test func acrossMonthsOfDifferentLengths() {
        let pitch = Double(100 + tileGap), header = Double(groupHeaderHeight)
        let grid = GridMetrics(columns: 4, cell: 100, width: 403, count: 7, sections: [
            GridSection(title: "May", start: 0, len: 2, top: 0), GridSection(title: "April", start: 2, len: 5, top: header + pitch),
        ], sectionsHeight: CGFloat(2 * header + 3 * pitch))
        #expect(grid.neighbour(of: 1, below: true) == 3)
        #expect(grid.neighbour(of: 5, below: false) == 1)
        #expect(grid.neighbour(of: 3, below: true) == 6)
    }
}
