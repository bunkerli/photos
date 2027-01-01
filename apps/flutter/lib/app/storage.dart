import 'dart:convert';
import 'dart:io';

import 'package:flutter_secure_storage/flutter_secure_storage.dart';
import 'package:path_provider/path_provider.dart';

import 'dev.dart';

/// Where the app keeps its data (`session.json` and every vault's folder) and its secrets (the
/// platform's keychain). A dev run keeps its own folder (`Dev`) and secret names (`.dev`).
abstract final class AppStorage {
  static late final String directory;
  // macOS: the login keychain, as the native app uses when it has no keychain-group entitlement
  // (the data protection keychain needs one, and a signing team).
  static const _secure = FlutterSecureStorage(mOptions: MacOsOptions(usesDataProtectionKeychain: false));

  static Future<void> init() async {
    final base = await getApplicationSupportDirectory();
    final dir = Directory(
      '${base.path}/${DevArgs.isUITest
          ? 'UITest'
          : DevArgs.isDev
          ? 'Dev'
          : 'Bunkerli'}',
    );
    if (DevArgs.isUITest && !DevArgs.all.contains('--keep-data') && await dir.exists()) {
      await dir.delete(recursive: true);
    }
    await dir.create(recursive: true);
    directory = dir.path;
    try {
      _prefs = Map<String, String>.from(jsonDecode(await File(_prefsPath).readAsString()) as Map);
    } catch (_) {}
  }

  static String get _prefsPath => '$directory/prefs.json';
  static Map<String, String> _prefs = {};

  /// A small remembered value (the last server and username typed at sign-in).
  static String pref(String key) => _prefs[key] ?? '';

  static Future<void> setPref(String key, String value) {
    if (value.isEmpty) {
      _prefs.remove(key);
    } else {
      _prefs[key] = value;
    }
    return File(_prefsPath).writeAsString(jsonEncode(_prefs));
  }

  static String _key(String account) =>
      'com.bunkerli${DevArgs.isUITest
          ? '.uitest'
          : DevArgs.isDev
          ? '.dev'
          : ''}.$account';

  static Future<String?> readSecret(String account) => _secure.read(key: _key(account));

  static Future<void> writeSecret(String account, String? value) =>
      value == null ? _secure.delete(key: _key(account)) : _secure.write(key: _key(account), value: value);
}
