import BunkerliUI
import BunkerliKit
import SwiftUI

private let tileExtent: CGFloat = 170
private let columnGap: CGFloat = 12
private let rowGap: CGFloat = 16

private func photoCount(_ n: Int) -> String { n == 1 ? "1 photo" : "\(n) photos" }

/// The Trips section: the trips found from where the photos were taken, newest first, a group
/// for each year (`TripsBody`); or the trip that is open.
struct TripsScreen: View {
    let model: PhotosModel
    /// The grid's width as laid out, inside the side padding.
    @State private var width: CGFloat = 0

    var body: some View {
        if let trip = model.openTrip {
            TripScreen(model: model, trip: trip)
        } else {
            Screen {
                Header(title: "Trips", group: model.trips?.isEmpty == false ? AnyView(ZoomButtons(model: model, grid: .trips)) : nil) { EmptyView() }
            } content: {
                content
            }
            .task(id: model.version) { await load() }
        }
    }

    @ViewBuilder
    private var content: some View {
        if let trips = model.trips {
            if trips.isEmpty {
                MessageState(symbol: "suitcase", text: "No trips yet")
            } else {
                let columns = model.columns(.trips, base: Int((width + columnGap) / (tileExtent + columnGap)))
                let side = (width - columnGap * CGFloat(columns - 1)) / CGFloat(columns)
                ScrollView {
                    LazyVStack(alignment: .leading, spacing: Theme.Space.xxl) {
                        ForEach(years(trips), id: \.year) { year in
                            VStack(alignment: .leading, spacing: Theme.Space.sm) {
                                Text(String(year.year)).font(Theme.Text.heading).padding(.leading, Theme.Space.xs)
                                LazyVGrid(columns: Array(repeating: GridItem(.flexible(), spacing: columnGap, alignment: .top), count: columns), spacing: rowGap) {
                                    ForEach(year.trips, id: \.firstDay) { trip in
                                        TripTile(model: model, trip: trip, side: side) { model.push(.trip(trip)) }
                                    }
                                }
                            }
                        }
                    }
                    .onGeometryChange(for: CGFloat.self) { $0.size.width } action: { width = $0 }
                    .padding(.horizontal, Theme.Space.lg).padding(.top, Theme.Space.md)
                }
            }
        } else {
            Color.clear
        }
    }

    private func years(_ trips: [TripInfo]) -> [(year: Int64, trips: [TripInfo])] {
        var out: [(year: Int64, trips: [TripInfo])] = []
        for trip in trips {
            if out.last?.year == trip.year { out[out.count - 1].trips.append(trip) } else { out.append((trip.year, [trip])) }
        }
        return out
    }

    private func load() async {
        guard let app = model.app else { return }
        do {
            let trips = try await app.trips()
            if !Task.isCancelled { model.trips = trips }
            if let i = DevArgs.all.firstIndex(of: "--open-trip"), DevArgs.all.count > i + 1, let n = Int(DevArgs.all[i + 1]), n < trips.count, model.openTrip == nil { model.openTrip = trips[n] }
        } catch {
            Log.error("trips: \(PhotosModel.describe(error))")
            if model.trips == nil { model.trips = [] }
        }
    }
}

/// A trip as a tile: its cover in a rounded square, the title and dates under it.
private struct TripTile: View {
    let model: PhotosModel
    let trip: TripInfo
    let side: CGFloat
    let open: () -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            Theme.sunken
                .aspectRatio(1, contentMode: .fit)
                .overlay {
                    if let cover = trip.cover {
                        ThumbView(model: model, key: cover.key, thumbHash: cover.thumb, side: max(tileExtent, side) * 1.5, turns: cover.quarterTurns)
                    } else {
                        Image(systemName: "suitcase").font(.app(size: 28, weight: .light)).foregroundStyle(Theme.inkFaint)
                    }
                }
                .clipShape(RoundedRectangle(cornerRadius: Theme.Radius.m))
            Text(trip.title).font(Theme.Text.row).lineLimit(1).padding(.top, Theme.Space.sm)
            Text("\(trip.dates)  ·  \(photoCount(Int(trip.photos)))").font(Theme.Text.data).foregroundStyle(Theme.inkFaint).lineLimit(1)
        }
        .contentShape(Rectangle())
        .onTapGesture(perform: open)
        .accessibilityElement(children: .combine)
        .accessibilityAddTraits(.isButton)
        .accessibilityIdentifier("trips.trip")
    }
}

/// One trip's photos, in the order the library shows them (`TripScreen`).
struct TripScreen: View {
    let model: PhotosModel
    let trip: TripInfo
    @State private var photos: [PhotoInfo] = []
    @State private var loaded = 0

    var body: some View {
        PhotoListScreen(model: model, photos: photos, version: loaded, empty: "No photos on these days") {
            Header(title: trip.title, subtitle: "\(trip.dates)  ·  \(photoCount(photos.count))", back: { model.pop() }) { EmptyView() }
        }
        .task(id: model.version) { await load() }
    }

    private func load() async {
        guard let app = model.app else { return }
        let (first, last) = (trip.firstDay, trip.lastDay)
        photos = await app.tripPhotos(firstDay: first, lastDay: last)
        loaded += 1
    }
}
