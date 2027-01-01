import 'package:flutter/widgets.dart';

import '../app/dev_goto.dart';
import '../app/photos_model.dart';
import '../src/rust/api/bunkerli.dart' show LibraryInfo;
import '../screens/favorites_screen.dart';
import '../screens/page_screen.dart';
import '../screens/section_screen.dart';
import '../theme/app_icons.dart';
import '../theme/app_route.dart';
import '../widgets/anchored_menu.dart';
import '../widgets/item_group.dart';
import '../widgets/more_screen.dart';
import '../widgets/settings_layout.dart';
import '../widgets/sheets.dart';
import '../theme/app_colors.dart';
import '../theme/app_dimens.dart';
import '../theme/app_text.dart';
import '../widgets/phone_tab_shell.dart';

/// The phone: Library, Albums, Map and People as tabs, everything else under More (Trips first).
/// Each tab keeps its own navigator; choosing another library rebuilds the shell on Library.
class PhoneShell extends StatelessWidget {
  const PhoneShell({super.key, required this.model});

  final PhotosModel model;

  static const _tabs = [PhotoSection.library_, PhotoSection.albums, PhotoSection.map, PhotoSection.people];

  /// The library the first tab shows when it is not the main one: the tab is named after it.
  LibraryInfo? _otherLibrary(PhotoSection section) {
    final library = model.currentLibrary;
    return section == PhotoSection.library_ && library != null && !library.isMain ? library : null;
  }

  static void _push(BuildContext context, WidgetBuilder builder) =>
      Navigator.of(context).push(AppRoute(builder: builder));

  @override
  Widget build(BuildContext context) => PhoneTabShell(
    key: ValueKey(model.currentLibrary?.id),
    onReady: (shell) => runDevGoto(model, shell, _tabs),
    tabs: [
      for (final section in _tabs)
        PhoneTab(
          icon: _otherLibrary(section)?.navIcon ?? section.icon,
          label: _otherLibrary(section)?.navLabel ?? section.label,
          root: (_) => SectionScreen(model: model, section: section),
        ),
      PhoneTab(
        icon: AppIconType.more,
        label: 'More',
        root: (_) => ListenableBuilder(listenable: model, builder: (context, _) => _more(context)),
      ),
    ],
  );

  Widget _more(BuildContext context) {
    final current = model.currentLibrary;
    return MoreScreen(
      sections: [
        MoreSection([
          for (final section in [
            PhotoSection.trips,
            PhotoSection.favorites,
            PhotoSection.duplicates,
            PhotoSection.deleted,
          ])
            if (!model.session.isMirror || section.inMirror)
              MoreEntry(
                icon: section.icon,
                label: section.label,
                hint: section.hint,
                onTap: (context) => _push(
                  context,
                  (_) => section == PhotoSection.favorites
                      ? FavoritesScreen(model: model)
                      : SectionScreen(model: model, section: section),
                ),
              ),
        ]),
        MoreSection(title: 'Libraries', [
          for (final library in model.libraries)
            MoreEntry(
              icon: library.navIcon,
              label: library.navLabel,
              selected: library.id == current?.id,
              onTap: (context) async {
                final shell = PhoneTabShell.maybeOf(context);
                if (library.id != current?.id) {
                  await model.selectLibrary(library);
                  if (model.currentLibrary?.id != library.id) return;
                }
                shell?.reset(0);
              },
            ),
        ]),
        MoreSection([
          for (final kind in PageKind.values)
            if (!model.session.isMirror)
              MoreEntry(
                icon: kind.icon,
                label: kind.title,
                hint: kind.hint,
                id: 'nav.${kind.name}',
                onTap: (context) => _push(context, (_) => pageScreen(model, kind)),
              ),
        ]),
      ],
      footer: model.session.isMirror ? null : _account(),
    );
  }

  /// Who is signed in, and a menu to switch to another remembered account or add one.
  Widget _account() {
    final session = model.session;
    final vault = model.vault;
    return ItemGroup(null, [
      ActionMenuButton(
        semanticLabel: 'Switch user: ${session.username}, ${session.serverName}',
        actions: () => [
          for (final a in vault.accounts)
            SheetAction(
              key: 'account:${a.vaultId}',
              label: '${a.username} · ${Uri.tryParse(a.serverUrl)?.host ?? a.serverUrl}',
              icon: a.vaultId == session.vaultId ? AppIconType.check : AppIconType.profile,
            ),
          if (session.vaultId.isNotEmpty)
            const SheetAction(key: 'add', label: 'Add user', icon: AppIconType.plus, separatorBefore: true),
        ],
        onSelected: (key) {
          if (key == 'add') {
            vault.addAccount();
          } else if (key.startsWith('account:')) {
            vault.switchAccount(key.substring(8));
          }
        },
        builder: (context, open) => InteractiveItem(
          onTap: open,
          child: Semantics(
            button: true,
            excludeSemantics: true,
            label: 'Switch user: ${session.username}, ${session.serverName}',
            child: Padding(
              padding: settingsRowPadding,
              child: Row(
                children: [
                  AppIcon(AppIconType.profile, size: 22, color: AppColors.inkDim),
                  const SizedBox(width: AppSpacing.md),
                  Expanded(
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: [
                        Text(session.username, style: AppText.row()),
                        Text(session.serverName, style: AppText.caption(color: AppColors.inkDim)),
                      ],
                    ),
                  ),
                  AppIcon(AppIconType.more, size: 16, color: AppColors.inkFaint),
                ],
              ),
            ),
          ),
        ),
      ),
    ]);
  }
}
