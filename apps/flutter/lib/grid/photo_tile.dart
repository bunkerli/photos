import 'package:flutter/material.dart' show Tooltip;
import 'package:flutter/foundation.dart' show ValueListenable;
import 'package:flutter/rendering.dart' show RenderAbstractViewport;
import 'package:flutter/widgets.dart';

import '../src/rust/api/bunkerli.dart';
import '../theme/app_colors.dart';
import '../theme/app_icons.dart';
import '../theme/patterns.dart';
import '../widgets/fade_in.dart';
import '../widgets/select_mark.dart';
import 'rotated_photo.dart';

/// A suggested stack as one of its tiles shows it: a bar along the tile's bottom edge, run on
/// into the neighbouring tiles of the same suggestion across the gap between them, and, on the
/// suggestion's first tile, a stack mark that opens its menu ([onMenu], given the mark to open
/// the menu from). Both are in [color], which differs between suggestions that follow one
/// another.
class StackSuggestionBar {
  final bool joinsPrevious;
  final bool joinsNext;
  final double gap;
  final Color color;
  final void Function(BuildContext anchor)? onMenu;

  const StackSuggestionBar({
    required this.joinsPrevious,
    required this.joinsNext,
    required this.gap,
    required this.color,
    this.onMenu,
  });

  @override
  bool operator ==(Object other) =>
      other is StackSuggestionBar &&
      other.joinsPrevious == joinsPrevious &&
      other.joinsNext == joinsNext &&
      other.gap == gap &&
      other.color == color &&
      other.onMenu == onMenu;

  @override
  int get hashCode => Object.hash(joinsPrevious, joinsNext, gap, color, onMenu);
}

const _barHeight = 4.0;

/// One square of the photo grid: a dots-textured placeholder until the thumbnail is on this
/// device, then the thumbnail, faded in. [load] asks the core for it; the tile cancels the
/// ticket when it goes, and asks again when the core deferred it during a fast scroll and
/// [fast] settles.
class PhotoTile extends StatefulWidget {
  final PhotoInfo photo;
  final String? Function() cached;
  final TileTicket Function({
    required bool high,
    required void Function(String path) loaded,
    required void Function() deferred,
  })?
  load;
  final ValueListenable<bool> fast;
  final bool selecting;
  final bool selected;
  final bool stacked;
  final StackSuggestionBar? suggestion;
  final bool highlighted;
  final int decodeWidth;
  final bool badges;
  final VoidCallback? onTap;

  const PhotoTile({
    super.key,
    required this.photo,
    required this.cached,
    required this.load,
    required this.fast,
    required this.decodeWidth,
    this.selecting = false,
    this.selected = false,
    this.stacked = false,
    this.suggestion,
    this.highlighted = false,
    this.badges = true,
    this.onTap,
  });

  @override
  State<PhotoTile> createState() => _PhotoTileState();
}

bool _isVisible(BuildContext context) {
  final box = context.findRenderObject();
  if (box is! RenderBox || !box.hasSize) return true;
  final viewport = RenderAbstractViewport.maybeOf(box);
  if (viewport is! RenderBox) return true;
  final view = viewport as RenderBox;
  final top = box.localToGlobal(Offset.zero, ancestor: view).dy;
  return top + box.size.height >= 0 && top <= view.size.height;
}

class _PhotoTileState extends State<PhotoTile> {
  String? _image;
  bool _fadeIn = false;
  TileTicket? _ticket;
  bool _deferred = false;

  @override
  void initState() {
    super.initState();
    _image = widget.cached();
    if (_image == null) WidgetsBinding.instance.addPostFrameCallback((_) => _request());
  }

  @override
  void didUpdateWidget(PhotoTile old) {
    super.didUpdateWidget(old);
    if (old.photo.thumb == widget.photo.thumb && old.photo.key == widget.photo.key) return;
    _cancel();
    final cached = widget.cached();
    _image = cached ?? (old.photo.key == widget.photo.key ? _image : null);
    if (cached == null) WidgetsBinding.instance.addPostFrameCallback((_) => _request());
  }

  @override
  void dispose() {
    _cancel();
    super.dispose();
  }

  void _cancel() {
    _ticket?.cancel();
    _ticket = null;
    if (_deferred) widget.fast.removeListener(_settled);
    _deferred = false;
  }

  void _request() {
    final load = widget.load;
    if (!mounted || load == null || _ticket != null) return;
    final asked = widget.photo.key;
    _ticket = load(
      high: _isVisible(context),
      loaded: (path) {
        if (!mounted || widget.photo.key != asked) return;
        setState(() {
          _fadeIn = _image == null;
          _image = path;
        });
      },
      deferred: () {
        if (!mounted || widget.photo.key != asked || _deferred) return;
        _ticket = null;
        _deferred = true;
        widget.fast.addListener(_settled);
      },
    );
  }

  void _settled() {
    if (widget.fast.value) return;
    widget.fast.removeListener(_settled);
    _deferred = false;
    _request();
  }

  @override
  Widget build(BuildContext context) {
    final image = _image;
    final photo = widget.photo;
    final suggestion = widget.suggestion;
    final tile = Stack(
      fit: StackFit.expand,
      // The suggestion's bar reaches over the gap to the next tile.
      clipBehavior: Clip.none,
      children: [
        ColoredBox(
          color: AppColors.sunken,
          child: image == null ? PatternBackground(pattern: BgPattern.dots, opacity: 0.1) : null,
        ),
        if (image != null)
          FadeIn(
            animate: _fadeIn,
            // No `key` here, deliberately: keying by path made an upload finishing (same
            // photo, now read from the synced preview cache instead of the staged copy)
            // look like a brand new image, so Flutter discarded the decoded one instead of
            // letting `gaplessPlayback` bridge to the new file — that's the blank flash
            // between "still uploading" and "uploaded".
            child: PhotoPicture(path: image, quarterTurns: photo.quarterTurns, cacheWidth: widget.decodeWidth),
          ),
        if (widget.selected)
          DecoratedBox(
            decoration: BoxDecoration(
              color: AppColors.cipherDim,
              border: Border.fromBorderSide(BorderSide(color: AppColors.cipher, width: 2)),
            ),
          ),
        if (widget.highlighted && suggestion != null)
          DecoratedBox(
            decoration: BoxDecoration(
              color: suggestion.color.withValues(alpha: 0.25),
              border: Border.fromBorderSide(BorderSide(color: suggestion.color, width: 3)),
            ),
          ),
        if (suggestion != null)
          Positioned(
            left: suggestion.joinsPrevious ? -suggestion.gap : 0,
            right: suggestion.joinsNext ? -suggestion.gap : 0,
            bottom: 0,
            height: _barHeight,
            child: DecoratedBox(
              decoration: BoxDecoration(
                color: suggestion.color,
                borderRadius: BorderRadius.horizontal(
                  left: Radius.circular(suggestion.joinsPrevious ? 0 : 2),
                  right: Radius.circular(suggestion.joinsNext ? 0 : 2),
                ),
              ),
            ),
          ),
        if (widget.badges && (photo.isPending || photo.pendingError != null))
          Positioned(
            right: 6,
            bottom: 6 + (suggestion == null ? 0 : _barHeight),
            child: _Badge(
              icon: photo.pendingError != null ? AppIconType.alertCircle : AppIconType.clock,
              color: photo.pendingError != null ? AppColors.alert : AppColors.onScrim,
            ),
          ),
        if (widget.badges && (widget.stacked || photo.isVideo || suggestion?.onMenu != null))
          Positioned(
            left: 6,
            bottom: 6 + (suggestion == null ? 0 : _barHeight),
            child: Row(
              mainAxisSize: MainAxisSize.min,
              spacing: 4,
              children: [
                if (suggestion?.onMenu case final onMenu?) _SuggestionMark(color: suggestion!.color, onMenu: onMenu),
                if (widget.stacked) _Badge(icon: AppIconType.stack, color: AppColors.onScrim),
                if (photo.isVideo) _Badge(icon: AppIconType.play, color: AppColors.onScrim),
              ],
            ),
          ),
        if (widget.selecting) Positioned(left: 6, top: 6, child: SelectMark(selected: widget.selected, onScrim: true)),
      ],
    );
    final onTap = widget.onTap;
    return onTap == null ? tile : GestureDetector(behavior: HitTestBehavior.opaque, onTap: onTap, child: tile);
  }
}

/// The stack mark on a suggestion's first tile: in the bar's [color], and a button that opens
/// the suggestion's menu (also on a right click).
class _SuggestionMark extends StatelessWidget {
  final Color color;
  final void Function(BuildContext anchor) onMenu;
  const _SuggestionMark({required this.color, required this.onMenu});

  @override
  Widget build(BuildContext context) {
    return Builder(
      builder: (anchor) => Tooltip(
        message: 'Suggested stack',
        child: Semantics(
          button: true,
          label: 'Suggested stack',
          child: GestureDetector(
            behavior: HitTestBehavior.opaque,
            onTap: () => onMenu(anchor),
            onSecondaryTap: () => onMenu(anchor),
            child: Container(
              width: 22,
              height: 22,
              alignment: Alignment.center,
              decoration: BoxDecoration(color: color, shape: BoxShape.circle),
              child: AppIcon(AppIconType.stack, size: 14, color: AppColors.void_),
            ),
          ),
        ),
      ),
    );
  }
}

class _Badge extends StatelessWidget {
  final AppIconType icon;
  final Color color;
  const _Badge({required this.icon, required this.color});

  @override
  Widget build(BuildContext context) {
    return Container(
      width: 22,
      height: 22,
      alignment: Alignment.center,
      decoration: const BoxDecoration(color: AppColors.scrim, shape: BoxShape.circle),
      child: AppIcon(icon, size: 14, color: color),
    );
  }
}
