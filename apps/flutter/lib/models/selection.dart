import 'package:flutter/foundation.dart';

/// Which rows of a folder are selected, by whatever key the caller gives each row (a file's
/// name in the file list, a photo's `Photo.key` in the photo grids). Pure state with no widgets,
/// so the click, shift-click and drag-to-select rules can be unit tested.
///
/// [anchor] is the row a range starts from (the last one clicked or where a
/// drag began), like Finder and Photos.
class SelectionController extends ChangeNotifier {
  final Set<String> _selected = {};
  String? _anchor;
  Set<String> _dragBase = const {};

  Set<String> get selected => Set.unmodifiable(_selected);
  bool get isActive => _selected.isNotEmpty;
  int get length => _selected.length;
  String? get anchor => _anchor;
  bool contains(String name) => _selected.contains(name);

  void toggle(String name) {
    if (!_selected.remove(name)) _selected.add(name);
    _anchor = name;
    notifyListeners();
  }

  /// Plain click: this row and nothing else.
  void only(String name) {
    if (_selected.length == 1 && _selected.contains(name)) {
      _anchor = name;
      return;
    }
    _selected
      ..clear()
      ..add(name);
    _anchor = name;
    notifyListeners();
  }

  /// Shift-click: everything from the anchor to [name] in [ordered]. With no
  /// usable anchor it behaves like a plain click. The anchor stays put, so
  /// repeated shift-clicks re-aim the same range.
  void rangeTo(List<String> ordered, String name) {
    final from = _anchor == null ? -1 : ordered.indexOf(_anchor!);
    if (from == -1) {
      only(name);
      return;
    }
    _selected
      ..clear()
      ..addAll(_slice(ordered, from, ordered.indexOf(name)));
    notifyListeners();
  }

  void selectAll(List<String> ordered) {
    _selected
      ..clear()
      ..addAll(ordered);
    _anchor ??= ordered.isEmpty ? null : ordered.first;
    notifyListeners();
  }

  void clear() {
    if (_selected.isEmpty) return;
    _selected.clear();
    _anchor = null;
    notifyListeners();
  }

  /// Long-press-and-drag (touch): the pressed row joins whatever was already
  /// selected, and [dragTo] then grows or shrinks a range from it. The
  /// earlier selection is remembered, so dragging back up un-selects only
  /// what the drag itself added.
  void beginDrag(String name) {
    _dragBase = {..._selected};
    _anchor = name;
    _selected.add(name);
    notifyListeners();
  }

  void dragTo(List<String> ordered, String name) {
    final from = _anchor == null ? -1 : ordered.indexOf(_anchor!);
    final to = ordered.indexOf(name);
    if (from == -1 || to == -1) return;
    final next = {..._dragBase, ..._slice(ordered, from, to)};
    if (setEquals(next, _selected)) return;
    _selected
      ..clear()
      ..addAll(next);
    notifyListeners();
  }

  /// Forget rows that no longer exist (moved, deleted, renamed).
  void retainOnly(Set<String> existing) => retainWhere(existing.contains);

  /// [retainOnly] by lookup, so the cost follows the selection, not the list it came from.
  void retainWhere(bool Function(String name) exists) {
    final before = _selected.length;
    _selected.removeWhere((n) => !exists(n));
    if (_anchor != null && !exists(_anchor!)) _anchor = null;
    if (_selected.length != before) notifyListeners();
  }

  static Iterable<String> _slice(List<String> ordered, int a, int b) {
    if (b == -1) return const [];
    final lo = a < b ? a : b;
    final hi = a < b ? b : a;
    return ordered.sublist(lo, hi + 1);
  }
}
