import '../src/rust/api/bunkerli.dart';

/// What a tile or row shows of an album: its name, its count and what was read of its photos.
class AlbumEntry {
  const AlbumEntry(this.name, this.count, this.preview);

  final String name;
  final int? count;
  final AlbumPreviewInfo? preview;

  int? get shownCount => preview?.count ?? count;
}

String albumSortLabel(String sort, bool ascending) => switch (sort) {
  'name' => ascending ? 'Name, A to Z' : 'Name, Z to A',
  'count' => ascending ? 'Fewest photos first' : 'Most photos first',
  _ => ascending ? 'Oldest photo first' : 'Newest photo first',
};

/// The albums sorted as asked: albums missing what is sorted on come last in either direction,
/// and ties fall back to the name. Run off the UI isolate.
List<AlbumEntry> sortedAlbumEntries(
  List<AlbumInfo> albums,
  Map<String, AlbumPreviewInfo> previews,
  AlbumSortInfo sort,
) {
  final entries = [for (final a in albums) AlbumEntry(a.name, a.count, previews[a.name])];
  final lower = {for (final e in entries) e.name: e.name.toLowerCase()};
  int byName(AlbumEntry a, AlbumEntry b) => lower[a.name]!.compareTo(lower[b.name]!);
  num? value(AlbumEntry e) => sort.sort == 'count' ? e.shownCount : e.preview?.newestWallMs;
  entries.sort((a, b) {
    if (sort.sort == 'name') return sort.ascending ? byName(a, b) : byName(b, a);
    final x = value(a), y = value(b);
    if (x == null && y == null) return byName(a, b);
    if (x == null) return 1;
    if (y == null) return -1;
    if (x == y) return byName(a, b);
    return sort.ascending ? x.compareTo(y) : y.compareTo(x);
  });
  return entries;
}
