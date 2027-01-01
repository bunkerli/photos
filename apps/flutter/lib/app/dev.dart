import 'dart:io';

/// Options for trying the app: `--dart-define=BUNKERLI_DEV="--auto <server> <user> <password>"`, or
/// at launch as the entrypoint arguments (Android: the `bunkerli_dev` intent extra, which the UI
/// tests set). A dev run keeps its own data folder and secure-storage names, so trying accounts
/// never replaces the session in real use.
abstract final class DevArgs {
  static const _defined = String.fromEnvironment('BUNKERLI_DEV');
  static String _raw = _defined;

  /// Takes the options given at launch, if any, in place of the build's: on the desktop
  /// `BUNKERLI_DEV` in the environment, as the native Mac app reads them (the process arguments there
  /// also carry AppKit's own, such as `-NSAppSleepDisabled`), else the entrypoint arguments.
  static void init(List<String> args) {
    final desktop = Platform.isMacOS || Platform.isWindows || Platform.isLinux;
    final env = desktop ? (Platform.environment['BUNKERLI_DEV'] ?? '').trim() : '';
    final given = env.isNotEmpty ? env : args.join(' ').trim();
    if (given.isNotEmpty) {
      _raw = given;
      all = _split(given);
    }
  }

  static List<String> _split(String text) => text.split(' ').where((s) => s.isNotEmpty).toList();

  static bool get isDev => _raw.isNotEmpty;
  static List<String> all = _split(_defined);

  /// `--ui-test`: a dev run for the UI tests (`tests/ui`), with its own data folder, emptied at
  /// launch, and its own secure-storage names, so every run starts signed out.
  static bool get isUITest => isDev && all.contains('--ui-test');

  /// `--no-welcome`: no welcome after the first sign-in.
  static bool get noWelcome => all.contains('--no-welcome');

  /// `-server <url>`: the server the sign-in screen starts with.
  static String? get server {
    final i = all.indexOf('-server');
    return i < 0 || i + 1 >= all.length ? null : all[i + 1];
  }

  /// `--auto <server> <user> <password>`: signs in at launch when nobody is remembered, or makes
  /// the account first with `--register`.
  static ({String server, String username, String password, bool register})? get auto {
    final i = all.indexOf('--auto');
    if (i < 0 || i + 3 >= all.length) return null;
    return (server: all[i + 1], username: all[i + 2], password: all[i + 3], register: all.contains('--register'));
  }
}
