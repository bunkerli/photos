import 'dart:async';

import 'package:flutter/widgets.dart';

import '../app/photos_model.dart';
import '../app/session_model.dart';
import '../src/rust/api/bunkerli.dart';
import 'photo_list_screen.dart';

/// The matches of [query] in the library on show, as the shared grid with the usual selection.
/// The search runs shortly after typing stops, and a newer query drops the one running. While
/// most of the index is still being made it says so.
class SearchResults extends StatefulWidget {
  const SearchResults({super.key, required this.model, required this.query, required this.header});

  final PhotosModel model;
  final String query;
  final Widget header;

  @override
  State<SearchResults> createState() => _SearchResultsState();
}

class _SearchResultsState extends State<SearchResults> {
  List<PhotoInfo> _photos = const [];
  String? _error;
  bool _searched = false;
  int _run = 0;
  Timer? _pause;
  String _key = '';
  JobWatch? _watch;

  PhotosModel get model => widget.model;

  String get _currentKey {
    final info = model.search.info;
    return '${widget.query}|${info?.enabled ?? false}|${info?.scanTotal == null}';
  }

  @override
  void initState() {
    super.initState();
    model.search.addListener(_infoChanged);
    _watch = model.session.core?.watchJob(
      job: BackgroundJob.search,
      listenerProgressed: (_, _) {},
      listenerEnded: () {
        if (mounted) _start();
      },
    );
    _start();
  }

  @override
  void didUpdateWidget(SearchResults old) {
    super.didUpdateWidget(old);
    if (_currentKey != _key) _start();
  }

  @override
  void dispose() {
    _run++;
    _pause?.cancel();
    _watch?.close();
    model.search.removeListener(_infoChanged);
    super.dispose();
  }

  void _infoChanged() {
    if (!mounted) return;
    setState(() {});
    if (_currentKey != _key) _start();
  }

  void _start() {
    _key = _currentKey;
    final run = ++_run;
    _pause?.cancel();
    final app = model.app;
    if (app == null || !model.search.enabled) {
      setState(() => _photos = const []);
      return;
    }
    final text = widget.query;
    _pause = Timer(const Duration(milliseconds: 150), () async {
      try {
        final found = await app.searchPhotos(query: text);
        if (!mounted || run != _run) return;
        setState(() {
          _photos = found;
          _error = null;
          _searched = true;
        });
      } catch (e) {
        if (!mounted || run != _run) return;
        debugPrint('search: ${SessionModel.describe(e)}');
        setState(() => _error = 'Could not search photos');
      }
    });
  }

  @override
  Widget build(BuildContext context) {
    final info = model.search.info;
    final trimmed = widget.query.trim();
    final total = info?.scanTotal;
    final rebuildLabel = total == null
        ? 'Rebuilding search index…'
        : 'Rebuilding search index · ${info?.scanDone ?? 0} of $total';
    final empty = _error ?? ((info?.rebuilding ?? false) ? rebuildLabel : (trimmed.isEmpty ? '' : 'No results'));
    return PhotoListScreen(
      model: model,
      photos: _photos,
      loaded: _searched || empty.isNotEmpty,
      empty: empty,
      header: widget.header,
      refreshJob: BackgroundJob.search,
    );
  }
}
