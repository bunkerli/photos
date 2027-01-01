import 'dart:async';
import 'dart:io';

import 'dev.dart';

/// Starts the provider of the vault's Files folder in Windows Explorer (`bunkerli_files.exe`, beside
/// the app; features.md "Files in the system's file manager"). It keeps itself to one instance, also
/// starts at sign-in, and runs on after the app quits. A dev run's folder is never served.
void startFilesProvider() {
  if (!Platform.isWindows || DevArgs.isDev) return;
  final exe = '${File(Platform.resolvedExecutable).parent.path}\\bunkerli_files.exe';
  unawaited(Process.start(exe, const [], mode: ProcessStartMode.detached).then((_) {}, onError: (Object _) {}));
}
