import 'dart:convert';
import 'dart:io';

import '../src/rust/api/bunkerli.dart';
import 'storage.dart';

/// Where a remembered account belongs; its vault key and session token are secrets of their own.
class AccountMeta {
  const AccountMeta({required this.serverUrl, required this.username, required this.vaultId});

  final String serverUrl;
  final String username;
  final String vaultId;

  Map<String, Object> toJson() => {'serverUrl': serverUrl, 'username': username, 'vaultId': vaultId};

  static AccountMeta fromJson(Map<String, dynamic> j) => AccountMeta(
    serverUrl: j['serverUrl'] as String,
    username: j['username'] as String,
    vaultId: j['vaultId'] as String,
  );
}

/// What staying signed in keeps, for every account on this device: each vault key and session
/// token as a secret, and where they belong in `session.json`. Never the password.
abstract final class SessionStore {
  static File get _file => File('${AppStorage.directory}/session.json');

  static String _account(String vaultId) => 'session.$vaultId';

  static ({String? active, List<AccountMeta> accounts}) _index() {
    try {
      final j = jsonDecode(_file.readAsStringSync()) as Map<String, dynamic>;
      return (
        active: j['active'] as String?,
        accounts: [for (final a in j['accounts'] as List) AccountMeta.fromJson(a as Map<String, dynamic>)],
      );
    } catch (_) {
      return (active: null, accounts: const []);
    }
  }

  static void _write(String? active, List<AccountMeta> accounts) {
    _file.writeAsStringSync(
      jsonEncode({
        'active': active,
        'accounts': [for (final a in accounts) a.toJson()],
      }),
    );
  }

  /// Remembers this account and makes it the one opened at launch.
  static Future<void> save(Credentials c) async {
    await AppStorage.writeSecret(_account(c.vaultId), jsonEncode({'key': c.vaultKeyHex, 'token': c.token}));
    final index = _index();
    final accounts = [
      ...index.accounts.where((a) => a.vaultId != c.vaultId),
      AccountMeta(serverUrl: c.serverUrl, username: c.username, vaultId: c.vaultId),
    ];
    _write(c.vaultId, accounts);
  }

  /// The remembered account `vaultId`, or the active one.
  static Future<Credentials?> load([String? vaultId]) async {
    final index = _index();
    final id = vaultId ?? index.active;
    if (id == null) return null;
    final meta = index.accounts.where((a) => a.vaultId == id).firstOrNull;
    if (meta == null) return null;
    final secret = await AppStorage.readSecret(_account(id));
    if (secret == null) return null;
    final s = jsonDecode(secret) as Map<String, dynamic>;
    return Credentials(
      serverUrl: meta.serverUrl,
      username: meta.username,
      vaultId: meta.vaultId,
      vaultKeyHex: s['key'] as String,
      token: s['token'] as String,
    );
  }

  static List<AccountMeta> accounts() => _index().accounts;

  /// Forgets one account; another remembered one becomes the active one.
  static Future<void> remove(String vaultId) async {
    await AppStorage.writeSecret(_account(vaultId), null);
    final index = _index();
    final accounts = index.accounts.where((a) => a.vaultId != vaultId).toList();
    _write(index.active == vaultId ? accounts.lastOrNull?.vaultId : index.active, accounts);
  }
}
