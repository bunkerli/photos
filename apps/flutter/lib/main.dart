import 'dart:async';
import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter_rust_bridge/flutter_rust_bridge_for_generated.dart';

import 'app/dev.dart';
import 'app/files_provider.dart';
import 'app/photos_model.dart';
import 'app/vault_lifecycle.dart';
import 'app/search_models.dart' show bundledLibrary;
import 'app/snapshot.dart';
import 'app/stall_watch.dart';
import 'app/storage.dart';
import 'root.dart';
import 'src/rust/api/bunkerli.dart' show initLogging;
import 'src/rust/frb_generated.dart';

Future<void> main(List<String> args) async {
  WidgetsFlutterBinding.ensureInitialized();
  DevArgs.init(args);
  await RustLib.init(
    externalLibrary: Platform.isIOS || Platform.isMacOS
        ? ExternalLibrary.process(iKnowHowToUseIt: true)
        : Platform.isLinux || Platform.isWindows
        ? ExternalLibrary.open(
            bundledLibrary(
              Platform.isLinux ? 'libbunkerli_dart.so' : 'bunkerli_dart.dll',
            ),
          )
        : null,
  );
  await initLogging(
    level: int.tryParse(Platform.environment['BUNKERLI_LOG'] ?? '') ?? 3,
  );
  await AppStorage.init();
  startFilesProvider();
  final model = PhotosModel();
  if (DevArgs.isDev) {
    StallWatch.start();
    LinuxSnapshot.start();
    var last = '';
    model.addListener(() {
      final line =
          'BUNKERLI phase=${model.phase.name} count=${model.count} error=${model.vault.error}';
      if (line != last) debugPrint(last = line);
    });
  }
  runApp(PhotosRoot(model: model));
  await model.vault.restore();
  final auto = DevArgs.auto;
  if (auto != null && model.phase == VaultPhase.signedOut) {
    unawaited(
      model.vault.signIn(
        server: auto.server,
        username: auto.username,
        password: auto.password,
        create: auto.register,
      ),
    );
  }
}
