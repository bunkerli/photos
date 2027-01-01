import 'dart:async';
import 'dart:io' show Platform;

import 'package:flutter/gestures.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';

import 'package:bunkerli_photos/models/selection.dart';
import 'package:bunkerli_photos/theme/app_platform.dart';

/// The same selection gestures in every grid and list. Mobile: long-press starts a selection and
/// dragging on from it sweeps more items in. Desktop: right-click selects, modifier-click toggles
/// and modifier-click then drag sweeps (the modifier is Cmd on macOS, Shift elsewhere); Cmd/Ctrl-A selects everything (Esc cancels, through the header). Swept items are added to what was already selected. A tap
/// opens an item, or toggles it once something is selected.
///
/// Wrap the scrollable in a [SelectableGrid] and every item in a [SelectableItem].
class SelectableGrid extends StatefulWidget {
  final SelectionController selection;

  /// Every selectable key, in the order shown (what a swept range and Select all use).
  final List<String> Function() ordered;

  /// Space at the top of the viewport covered by a floating header, so dragging under it
  /// scrolls up.
  final double topInset;

  final Widget child;

  const SelectableGrid({
    super.key,
    required this.selection,
    required this.ordered,
    this.topInset = 0,
    required this.child,
  });

  static SelectableGridState? maybeOf(BuildContext context) => context.findAncestorStateOfType<SelectableGridState>();

  static bool get modifierPressed =>
      Platform.isMacOS ? HardwareKeyboard.instance.isMetaPressed : HardwareKeyboard.instance.isShiftPressed;

  @override
  State<SelectableGrid> createState() => SelectableGridState();
}

class _ItemTag {
  final String id;
  final BuildContext context;
  const _ItemTag(this.id, this.context);
}

class SelectableGridState extends State<SelectableGrid> {
  final _focus = FocusNode(skipTraversal: true);
  Offset? _pointer;
  bool _sweeping = false;
  bool _consumed = false;
  Timer? _autoScroll;
  ScrollPosition? _position;

  SelectionController get _selection => widget.selection;

  @override
  void dispose() {
    _stopSweep();
    _focus.dispose();
    super.dispose();
  }

  void tap(String id, VoidCallback onOpen) {
    if (_consumed) return;
    if (SelectableGrid.modifierPressed || _selection.isActive) {
      _selection.toggle(id);
    } else {
      onOpen();
    }
  }

  _ItemTag? _tagAt(Offset position) {
    final result = HitTestResult();
    WidgetsBinding.instance.hitTestInView(result, position, View.of(context).viewId);
    for (final entry in result.path) {
      final target = entry.target;
      if (target is RenderMetaData && target.metaData is _ItemTag) {
        return target.metaData as _ItemTag;
      }
    }
    return null;
  }

  void _beginSweep(_ItemTag tag, Offset position) {
    _sweeping = true;
    _pointer = position;
    _position = Scrollable.maybeOf(tag.context)?.position;
    _selection.beginDrag(tag.id);
  }

  void _sweepTo(Offset position) {
    _pointer = position;
    if (_tagAt(position) case final tag?) {
      _selection.dragTo(widget.ordered(), tag.id);
    }
    _updateAutoScroll();
  }

  void _stopSweep() {
    _sweeping = false;
    _pointer = null;
    _position = null;
    _autoScroll?.cancel();
    _autoScroll = null;
  }

  int _edgeDirection() {
    final pointer = _pointer;
    final box = context.findRenderObject() as RenderBox?;
    if (pointer == null || box == null) return 0;
    final top = box.localToGlobal(Offset.zero).dy + widget.topInset;
    final bottom = box.localToGlobal(Offset.zero).dy + box.size.height;
    const edge = 72.0;
    if (pointer.dy < top + edge) return -1;
    if (pointer.dy > bottom - edge) return 1;
    return 0;
  }

  void _updateAutoScroll() {
    if (_edgeDirection() == 0) {
      _autoScroll?.cancel();
      _autoScroll = null;
      return;
    }
    _autoScroll ??= Timer.periodic(const Duration(milliseconds: 16), (_) {
      final direction = _edgeDirection();
      final position = _position;
      if (direction == 0 || position == null || !position.hasPixels) return;
      position.jumpTo((position.pixels + direction * 14).clamp(position.minScrollExtent, position.maxScrollExtent));
      if (_pointer case final pointer?) {
        if (_tagAt(pointer) case final tag?) {
          _selection.dragTo(widget.ordered(), tag.id);
        }
      }
    });
  }

  void _pointerDown(PointerDownEvent event) {
    _consumed = false;
    if (!AppPlatform.isDesktop || event.kind != PointerDeviceKind.mouse) return;
    _focus.requestFocus();
    final tag = _tagAt(event.position);
    if (event.buttons == kSecondaryMouseButton) {
      if (tag != null) {
        _consumed = true;
        _selection.toggle(tag.id);
      }
    } else if (event.buttons == kPrimaryMouseButton) {
      if (SelectableGrid.modifierPressed && tag != null) {
        _consumed = true;
        if (_selection.contains(tag.id)) {
          _selection.toggle(tag.id);
        } else {
          _beginSweep(tag, event.position);
        }
      } else if (tag == null && _selection.isActive) {
        _selection.clear();
      }
    }
  }

  void _pointerMove(PointerMoveEvent event) {
    if (_sweeping && event.kind == PointerDeviceKind.mouse) {
      _sweepTo(event.position);
    }
  }

  KeyEventResult _key(FocusNode node, KeyEvent event) {
    if (event is! KeyDownEvent || !AppPlatform.isDesktop) {
      return KeyEventResult.ignored;
    }
    final keys = HardwareKeyboard.instance;
    if (event.logicalKey == LogicalKeyboardKey.keyA && (keys.isMetaPressed || keys.isControlPressed)) {
      _selection.selectAll(widget.ordered());
      return KeyEventResult.handled;
    }
    return KeyEventResult.ignored;
  }

  @override
  Widget build(BuildContext context) {
    return Focus(
      focusNode: _focus,
      onKeyEvent: _key,
      child: Listener(
        onPointerDown: _pointerDown,
        onPointerMove: _pointerMove,
        onPointerUp: (_) => _stopSweep(),
        onPointerCancel: (_) => _stopSweep(),
        child: RawGestureDetector(
          behavior: HitTestBehavior.translucent,
          gestures: {
            LongPressGestureRecognizer: GestureRecognizerFactoryWithHandlers<LongPressGestureRecognizer>(
              () => LongPressGestureRecognizer(
                supportedDevices: const {PointerDeviceKind.touch, PointerDeviceKind.stylus},
              ),
              (recognizer) => recognizer
                ..onLongPressStart = (details) {
                  final tag = _tagAt(details.globalPosition);
                  if (tag == null) return;
                  HapticFeedback.selectionClick();
                  _beginSweep(tag, details.globalPosition);
                }
                ..onLongPressMoveUpdate = (details) {
                  if (_sweeping) _sweepTo(details.globalPosition);
                }
                ..onLongPressEnd = (_) {
                  _stopSweep();
                }
                ..onLongPressCancel = _stopSweep,
            ),
          },
          child: widget.child,
        ),
      ),
    );
  }
}

/// One selectable item of a [SelectableGrid], found by [id] wherever it is drawn.
class SelectableItem extends StatelessWidget {
  final String id;
  final VoidCallback onOpen;
  final Widget child;

  const SelectableItem({super.key, required this.id, required this.onOpen, required this.child});

  @override
  Widget build(BuildContext context) {
    return MetaData(
      metaData: _ItemTag(id, context),
      behavior: HitTestBehavior.translucent,
      child: GestureDetector(
        behavior: HitTestBehavior.opaque,
        onTap: () => SelectableGrid.maybeOf(context)?.tap(id, onOpen),
        child: child,
      ),
    );
  }
}
