import 'package:flutter/material.dart' show CircularProgressIndicator;
import 'package:flutter/widgets.dart';

import '../app/session_model.dart';
import '../theme/app_colors.dart';
import '../theme/app_text.dart';
import 'app_header.dart';
import 'app_screen.dart';

/// A data screen while this device fetches the vault for the very first time: "Catching up"
/// under the screen's header in place of an empty screen. Being behind later shows the screen as
/// it is.
class FirstCatchUp extends StatelessWidget {
  const FirstCatchUp({super.key, required this.session, required this.title, required this.child});

  final SessionModel session;
  final String title;
  final Widget child;

  @override
  Widget build(BuildContext context) => ListenableBuilder(
    listenable: session,
    builder: (context, _) => session.firstCatchUp
        ? AppScreen(
            header: AppHeader(title: title, onBack: Navigator.of(context).canPop() ? AppHeader.popOf(context) : null),
            body: LoadingState(
              title: 'Catching up',
              detail: session.online ? 'Getting your vault onto this device' : 'Waiting for a connection',
            ),
          )
        : child,
  );
}

/// A screen whose data is still being made, centred: a spinner, [title] and [detail].
class LoadingState extends StatelessWidget {
  const LoadingState({super.key, required this.title, this.detail});

  final String title;
  final String? detail;

  @override
  Widget build(BuildContext context) => Semantics(
    container: true,
    label: detail == null ? title : '$title, $detail',
    child: ExcludeSemantics(
      child: Center(
        child: Padding(
          padding: const EdgeInsets.all(24),
          child: Column(
            mainAxisSize: MainAxisSize.min,
            children: [
              SizedBox(
                width: 16,
                height: 16,
                child: CircularProgressIndicator(strokeWidth: 2, color: AppColors.inkFaint),
              ),
              const SizedBox(height: 10),
              Text(title, textAlign: TextAlign.center, style: AppText.body().copyWith(fontSize: 20, height: 1.25)),
              if (detail != null) ...[
                const SizedBox(height: 10),
                Text(detail!, textAlign: TextAlign.center, style: AppText.body(color: AppColors.inkDim)),
              ],
            ],
          ),
        ),
      ),
    ),
  );
}
