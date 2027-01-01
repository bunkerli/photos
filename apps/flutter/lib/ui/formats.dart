const List<String> _monthsShort = ['Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec'];

/// "Sep 18, 2026 · 3:42 PM" from a wall clock (`formatTimestamp`, `photoTakenLabel`).
String takenLabel(int? wallMs) {
  if (wallMs == null) return 'Unknown date';
  final d = DateTime.fromMillisecondsSinceEpoch(wallMs, isUtc: true);
  final hour12 = d.hour % 12 == 0 ? 12 : d.hour % 12;
  final minute = d.minute.toString().padLeft(2, '0');
  return '${_monthsShort[d.month - 1]} ${d.day}, ${d.year} · $hour12:$minute ${d.hour < 12 ? 'AM' : 'PM'}';
}

/// "1.2 MB" (`formatBytes`).
String formatBytes(int? bytes) {
  if (bytes == null) return '';
  if (bytes < 1024) return '$bytes B';
  const units = ['KB', 'MB', 'GB', 'TB'];
  var value = bytes.toDouble();
  var unit = -1;
  while (value >= 1024 && unit < units.length - 1) {
    value /= 1024;
    unit += 1;
  }
  final formatted = value < 10 ? value.toStringAsFixed(1) : value.toStringAsFixed(0);
  return '$formatted ${units[unit]}';
}

String? coordinatesLabel(double? latitude, double? longitude) {
  if (latitude == null || longitude == null) return null;
  final lat = latitude;
  final lon = longitude;
  final hemiLat = lat < 0 ? 'S' : 'N';
  final hemiLon = lon < 0 ? 'W' : 'E';
  return '${lat.abs().toStringAsFixed(4)}° $hemiLat, ${lon.abs().toStringAsFixed(4)}° $hemiLon';
}

String formatTimestamp(String text) {
  // TODO(qwen): parse the ISO-8601 [text] into a date and return "Sep 18, 2026 · 3:42 PM" in local time
  return text;
}

String formatShortDateTime(String text) {
  // TODO(qwen): parse the ISO-8601 [text] into a date and return "Sep 18, 3:42 PM", with the year when it is not this one
  return text;
}

String formatFullTimestamp(String text) {
  // TODO(qwen): parse the ISO-8601 [text] into a date and return "September 18, 2026 at 3:42 PM"
  return text;
}

/// "Nov 14, 2026", in local time.
String dateLabel(DateTime date) {
  final d = date.toLocal();
  return '${_monthsShort[d.month - 1]} ${d.day}, ${d.year}';
}
