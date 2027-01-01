import 'package:flutter/widgets.dart';

import '../app/photos_model.dart';
import '../widgets/first_catch_up.dart';
import 'acknowledgements_screen.dart';
import 'history_screen.dart';
import 'photo_conflicts.dart';
import 'imports_screen.dart';
import 'settings_screen.dart';
import 'shared_links_screen.dart';
import 'sync_screen.dart';

/// The screen for a page outside the library.
Widget pageScreen(PhotosModel model, PageKind kind) => switch (kind) {
  PageKind.settings => SettingsScreen(model: model),
  PageKind.history => FirstCatchUp(session: model.session, title: 'History', child: HistoryScreen(model: model)),
  PageKind.sharedLinks => SharedLinksScreen(session: model.session),
  PageKind.sync => SyncScreen(session: model.session, appGroups: PhotoConflictsGroup(model: model)),
  PageKind.imports => ImportsScreen(model: model),
};

/// The licences of what the app is built with.
Widget acknowledgementsScreen() => const AcknowledgementsScreen();
