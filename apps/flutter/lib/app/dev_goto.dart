import 'dart:async';

import 'package:flutter/widgets.dart';

import '../screens/favorites_screen.dart';
import '../screens/imports_screen.dart';
import '../screens/page_screen.dart';
import '../screens/section_screen.dart';
import '../screens/sync_screen.dart';
import '../theme/app_route.dart';
import '../viewer/photo_viewer.dart';
import '../widgets/phone_tab_shell.dart';
import 'dev.dart';
import 'photos_model.dart';

bool _done = false;

/// `--goto <step,step…>` and `--view <n>`: open a screen at launch for the screenshot tests
/// (`tests/ui/snapshots.sh`), once per run. Steps: `section:<PhotoSection>`, `screen:<PageKind>`,
/// `import:<owner>`, `mirror:add`, `tab:more` (the phone's More list). [tabs] are the sections
/// that have a tab of their own; More is the last tab.
Future<void> runDevGoto(PhotosModel model, PhoneTabShellState shell, List<PhotoSection> tabs) async {
  if (_done || !DevArgs.isDev) return;
  _done = true;
  final args = DevArgs.all;
  final more = tabs.length;
  void push(Widget Function() build) => shell.push(more, AppRoute(builder: (_) => build()));

  final goto = args.indexOf('--goto');
  if (goto >= 0 && goto + 1 < args.length) {
    for (final step in args[goto + 1].split(',')) {
      final at = step.indexOf(':');
      final kind = at < 0 ? step : step.substring(0, at);
      final value = at < 0 ? '' : step.substring(at + 1);
      switch (kind) {
        case 'section':
          final section = PhotoSection.values.where((s) => s.name.replaceAll('_', '') == value).firstOrNull;
          if (section == null) break;
          final tab = tabs.indexOf(section);
          if (tab >= 0) {
            shell.select(tab);
          } else {
            shell.select(more);
            push(
              () => section == PhotoSection.favorites
                  ? FavoritesScreen(model: model)
                  : SectionScreen(model: model, section: section),
            );
          }
        case 'screen':
          final page = PageKind.values.where((p) => p.name == value).firstOrNull;
          if (page == null) break;
          shell.select(more);
          push(() => pageScreen(model, page));
        case 'import':
          push(() => importRoute(model, value));
        case 'mirror':
          push(() => MirrorFormScreen(session: model.session, onSaved: () {}));
        case 'tab':
          if (value == 'more') shell.select(more);
      }
      await WidgetsBinding.instance.endOfFrame;
    }
  }
  _openView(model, shell);
}

/// The desktop shell's `--goto` and `--view`: the same steps, through its sidebar and its navigator, once
/// the vault is open (a screen that needs the core, such as Duplicates, reads it as it starts).
Future<void> runDesktopDevGoto(
  PhotosModel model,
  State shell, {
  required void Function(PhotoSection) section,
  required void Function(PageKind) page,
  required void Function(Widget Function()) push,
}) async {
  if (_done || !DevArgs.isDev) return;
  _done = true;
  if (model.app == null) {
    final open = Completer<void>();
    void check() {
      if (model.app != null && !open.isCompleted) open.complete();
    }

    model.addListener(check);
    await open.future;
    model.removeListener(check);
    if (!shell.mounted) return;
  }
  final args = DevArgs.all;
  final goto = args.indexOf('--goto');
  if (goto >= 0 && goto + 1 < args.length) {
    for (final step in args[goto + 1].split(',')) {
      final at = step.indexOf(':');
      final kind = at < 0 ? step : step.substring(0, at);
      final value = at < 0 ? '' : step.substring(at + 1);
      switch (kind) {
        case 'section':
          final found = PhotoSection.values.where((s) => s.name.replaceAll('_', '') == value).firstOrNull;
          if (found != null) section(found);
        case 'screen':
          final found = PageKind.values.where((p) => p.name == value).firstOrNull;
          if (found != null) page(found);
        case 'import':
          push(() => importRoute(model, value));
        case 'mirror':
          push(() => MirrorFormScreen(session: model.session, onSaved: () {}));
      }
      await WidgetsBinding.instance.endOfFrame;
    }
  }
  _openView(model, shell);
}

/// `--view <n>`: opens photo n in the viewer once the library has it.
void _openView(PhotosModel model, State shell) {
  final args = DevArgs.all;
  final view = args.indexOf('--view');
  final n = view < 0 || view + 1 >= args.length ? null : int.tryParse(args[view + 1]);
  if (n != null) {
    void open() {
      final key = model.app?.photo(index: n)?.key;
      if (key == null || !shell.mounted) return;
      model.removeListener(open);
      model.openPhoto(n, key);
      Navigator.of(shell.context, rootNavigator: true).push(AppRoute(builder: (_) => PhotoViewer(model: model)));
    }

    model.addListener(open);
    open();
  }
}
