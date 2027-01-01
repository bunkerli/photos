import 'package:flutter/widgets.dart';

import '../app/dev_goto.dart';
import '../app/photos_model.dart';
import '../screens/page_screen.dart';
import '../screens/section_screen.dart';
import '../theme/app_dimens.dart';
import '../theme/app_route.dart';
import '../widgets/mac_sidebar.dart';
import '../src/rust/api/bunkerli.dart';

/// A wide window: the libraries, their sections and the pages in a sidebar, beside a navigator
/// of its own so what opens from a section fills the area to its right while the sidebar stays.
class DesktopShell extends StatefulWidget {
  const DesktopShell({super.key, required this.model});

  final PhotosModel model;

  @override
  State<DesktopShell> createState() => _DesktopShellState();
}

class _DesktopShellState extends State<DesktopShell> {
  final _navigator = GlobalKey<NavigatorState>();
  late final _observer = TopRouteObserver(_onTopRoute);
  String? _top;
  double? _width;
  late String? _libraryId = model.currentLibrary?.id;

  PhotosModel get model => widget.model;

  /// Another library leaves nothing of the one before open.
  void _libraryChanged() {
    final id = model.currentLibrary?.id;
    if (id == _libraryId) return;
    final first = _libraryId == null;
    _libraryId = id;
    if (!first) _toRoot();
  }

  @override
  void dispose() {
    model.removeListener(_libraryChanged);
    super.dispose();
  }

  @override
  void initState() {
    super.initState();
    model.addListener(_libraryChanged);
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (!mounted) return;
      runDesktopDevGoto(
        model,
        this,
        section: _section,
        page: _page,
        push: (build) => _navigator.currentState?.push(AppRoute(builder: (_) => build())),
      );
    });
  }

  void _onTopRoute(String? name) {
    if (name == _top) return;
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (mounted) setState(() => _top = name);
    });
  }

  void _toRoot() => _navigator.currentState?.popUntil((r) => r.isFirst);

  void _section(PhotoSection section) {
    _toRoot();
    model.select(section);
  }

  void _library(LibraryInfo library) {
    _toRoot();
    model.select(PhotoSection.library_);
    model.selectLibrary(library);
  }

  void _page(PageKind kind) {
    if (_top == kind.name) return;
    _toRoot();
    _navigator.currentState?.push(
      AppRoute(
        settings: RouteSettings(name: kind.name),
        builder: (_) => pageScreen(model, kind),
      ),
    );
  }

  @override
  Widget build(BuildContext context) => ListenableBuilder(
    listenable: model,
    builder: (context, _) {
      final onLibrary = PageKind.values.every((k) => k.name != _top);
      final current = model.currentLibrary;
      final mirror = model.session.isMirror;
      return MacSidebar(
        width: _width,
        onWidthChanged: (w) => setState(() => _width = w),
        content: Navigator(
          key: _navigator,
          observers: [_observer],
          pages: [
            AppPage(
              key: ValueKey('${current?.id}|${model.section.name}'),
              child: SectionScreen(model: model, section: model.section),
            ),
          ],
          onDidRemovePage: (_) {},
        ),
        children: [
          for (final library in model.libraries) ...[
            MacSidebarItem(
              icon: library.navIcon,
              label: library.navLabel,
              selected: onLibrary && library.id == current?.id && model.section == PhotoSection.library_,
              onTap: () => _library(library),
            ),
            if (library.id == current?.id)
              for (final nested in PhotoSection.nested)
                if (!mirror || nested.inMirror)
                  MacSidebarItem(
                    icon: nested.icon,
                    label: nested.label,
                    hint: nested.hint,
                    nested: true,
                    selected: onLibrary && model.section == nested,
                    onTap: () => _section(nested),
                  ),
          ],
          const SizedBox(height: AppSpacing.xl),
          for (final kind in PageKind.values)
            if (!mirror)
              MacSidebarItem(
                icon: kind.icon,
                label: kind.title,
                hint: kind.hint,
                id: 'nav.${kind.name}',
                selected: _top == kind.name,
                onTap: () => _page(kind),
              ),
        ],
      );
    },
  );
}
