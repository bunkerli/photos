import 'package:flutter/widgets.dart';

import '../src/rust/api/bunkerli.dart';
import '../theme/app_colors.dart';
import '../theme/patterns.dart';
import '../widgets/fade_in.dart';
import 'rotated_photo.dart';

/// One photo's thumbnail outside a grid's order (an album cover): asked for while it is mounted,
/// the request cancelled if it leaves first.
class KeyThumb extends StatefulWidget {
  const KeyThumb({super.key, required this.app, required this.photo});

  final PhotosApp app;
  final PhotoInfo photo;

  @override
  State<KeyThumb> createState() => _KeyThumbState();
}

class _KeyThumbState extends State<KeyThumb> {
  TileTicket? _ticket;
  String? _path;

  @override
  void initState() {
    super.initState();
    _request();
  }

  /// Asked again whenever the photo's thumbnail changes (one not made yet when first asked).
  @override
  void didUpdateWidget(KeyThumb old) {
    super.didUpdateWidget(old);
    if (old.photo.key != widget.photo.key || old.photo.thumb != widget.photo.thumb) _request();
  }

  void _request() {
    _ticket?.cancel();
    final key = widget.photo.key;
    _ticket = widget.app.requestBrowseThumbnail(
      key: key,
      high: true,
      sinkLoaded: (_, path) {
        if (mounted && widget.photo.key == key) setState(() => _path = path);
      },
      sinkDeferred: () {},
      sinkFailed: (_, _) {},
    );
  }

  @override
  void dispose() {
    _ticket?.cancel();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final path = _path;
    return ColoredBox(
      color: AppColors.sunken,
      child: path == null
          ? PatternBackground(pattern: BgPattern.dots, opacity: 0.1)
          : FadeIn(
              animate: true,
              child: PhotoPicture(path: path, quarterTurns: widget.photo.quarterTurns, cacheWidth: 400),
            ),
    );
  }
}
