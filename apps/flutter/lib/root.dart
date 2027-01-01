import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import 'app/photos_model.dart';
import 'app/snapshot.dart';
import 'app/vault_lifecycle.dart';
import 'screens/sign_in_screen.dart';
import 'shell/desktop_shell.dart';
import 'shell/phone_shell.dart';
import 'theme/app_colors.dart';
import 'theme/app_platform.dart';
import 'theme/app_text.dart';
import 'theme/app_theme.dart';
import 'ui/eula.dart';
import 'widgets/read_only_bar.dart';
import 'widgets/toast_host.dart';

/// The app: sign-in while nobody is signed in, the shell once a vault is open.
class PhotosRoot extends StatefulWidget {
  const PhotosRoot({super.key, required this.model});

  final PhotosModel model;

  @override
  State<PhotosRoot> createState() => _PhotosRootState();
}

/// Follows the system's appearance: the color tokens are read at build time, so a change rebuilds
/// every element.
class _PhotosRootState extends State<PhotosRoot> with WidgetsBindingObserver {
  PhotosModel get model => widget.model;

  // Only on the way out: coming back from the device's own lock screen passes `inactive` too.
  late final _lifecycle = AppLifecycleListener(
    onInactive: () => model.lockHidden(),
  );

  @override
  void initState() {
    super.initState();
    AppColors.syncBrightness(
      WidgetsBinding.instance.platformDispatcher.platformBrightness,
    );
    WidgetsBinding.instance.addObserver(this);
    _lifecycle;
  }

  @override
  void dispose() {
    _lifecycle.dispose();
    WidgetsBinding.instance.removeObserver(this);
    super.dispose();
  }

  @override
  void didChangePlatformBrightness() {
    final brightness =
        WidgetsBinding.instance.platformDispatcher.platformBrightness;
    if (brightness == AppColors.brightness) return;
    AppColors.syncBrightness(brightness);
    void rebuild(Element element) {
      element.markNeedsBuild();
      element.visitChildren(rebuild);
    }

    (context as Element).visitChildren(rebuild);
    setState(() {});
  }

  @override
  Widget build(BuildContext context) {
    return MaterialApp(
      title: 'Bunkerli Photos',
      debugShowCheckedModeBanner: false,
      theme: buildAppTheme(),
      navigatorKey: model.session.navigator,
      builder: (context, child) => LinuxSnapshot.wrap(
        AnnotatedRegion<SystemUiOverlayStyle>(
          value: AppColors.brightness == Brightness.dark
              ? SystemUiOverlayStyle.light
              : SystemUiOverlayStyle.dark,
          child: DefaultTextStyle(
            style: AppText.body(),
            child: EulaGate(
              child: ToastHost(session: model.session, child: child!),
            ),
          ),
        ),
      ),
      home: ListenableBuilder(
        listenable: model,
        builder: (context, _) => switch (model.phase) {
          VaultPhase.ready || VaultPhase.opening => Column(
            children: [
              Expanded(
                child: MediaQuery.removePadding(
                  context: context,
                  removeBottom: model.session.isMirror,
                  child: AppPlatform.isDesktop
                      ? DesktopShell(
                          key: ValueKey(model.session.vaultId),
                          model: model,
                        )
                      : PhoneShell(
                          key: ValueKey(model.session.vaultId),
                          model: model,
                        ),
                ),
              ),
              if (model.session.isMirror) ReadOnlyBar(vault: model.vault),
            ],
          ),
          VaultPhase.signingIn || VaultPhase.signedOut => SignInScreen(
            vault: model.vault,
            appName: 'Bunkerli Photos',
          ),
        },
      ),
    );
  }
}
