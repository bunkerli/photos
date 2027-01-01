import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';

import 'package:bunkerli_photos/theme/app_platform.dart';

/// ⌘K on desktop runs [onSearch] while this widget is mounted and its screen is the one on
/// top (not under a dialog, menu or another screen). Place it where the screen's search
/// action is built, so the shortcut exists exactly when the action does.
class SearchShortcut extends StatefulWidget {
  static const hint = '⌘K';

  final VoidCallback onSearch;
  final Widget child;

  const SearchShortcut({super.key, required this.onSearch, required this.child});

  @override
  State<SearchShortcut> createState() => _SearchShortcutState();
}

class _SearchShortcutState extends State<SearchShortcut> {
  @override
  void initState() {
    super.initState();
    if (AppPlatform.isDesktop) HardwareKeyboard.instance.addHandler(_onKey);
  }

  @override
  void dispose() {
    if (AppPlatform.isDesktop) HardwareKeyboard.instance.removeHandler(_onKey);
    super.dispose();
  }

  bool _onKey(KeyEvent event) {
    if (event is! KeyDownEvent ||
        event.logicalKey != LogicalKeyboardKey.keyK ||
        !HardwareKeyboard.instance.isMetaPressed ||
        !mounted) {
      return false;
    }
    if (ModalRoute.of(context)?.isCurrent == false) return false;
    widget.onSearch();
    return true;
  }

  @override
  Widget build(BuildContext context) => widget.child;
}
