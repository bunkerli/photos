import 'dart:async';

import 'package:flutter/widgets.dart';

import '../src/rust/api/bunkerli.dart';
import '../theme/app_dimens.dart';
import '../theme/app_text.dart';
import '../ui/formats.dart';
import '../widgets/app_dialog.dart';
import '../widgets/pill_button.dart';
import '../widgets/progress_bar.dart';
import '../widgets/sheets.dart';
import 'session_model.dart';

/// A task run under [SessionDialogs.runWithProgress]; it checks [isCancelled] between steps.
class ProgressRun {
  bool _cancelled = false;
  final _whenCancelled = <VoidCallback>[];

  bool get isCancelled => _cancelled;

  void cancel() {
    if (_cancelled) return;
    _cancelled = true;
    for (final f in _whenCancelled) {
      f();
    }
  }
}

extension SessionDialogs on SessionModel {
  /// Reading from a mirror costs requests: a large read asks first, then the core is allowed that
  /// many. True when the read may go ahead (always outside a mirror).
  Future<bool> approveMirrorCost(MirrorCostInfo cost) async {
    final core = this.core;
    if (!isMirror || core == null) return true;
    if (cost.needsAsking) {
      final context = navigator.currentContext;
      if (context == null) return false;
      final ok = await showConfirmDialog(
        context,
        title: 'Read from the mirror?',
        message:
            'This reads about ${_grouped(cost.requests)} objects (${formatBytes(cost.bytes)}) from the mirror. Object stores charge per request and each one takes a moment.',
        confirmLabel: 'Continue',
      );
      if (!ok) return false;
    }
    await core.allowMirrorReads(requests: cost.requests);
    return true;
  }

  /// The core paused a mirror's reads after [requests]: asks whether to go on.
  Future<void> askToKeepReading(VaultCore core, int requests) async {
    final context = navigator.currentContext;
    if (context == null || !identical(this.core, core)) return;
    final go = await showConfirmDialog(
      context,
      title: 'Still reading from the mirror',
      message:
          '${_grouped(requests)} requests so far. Each one is billed by the store and takes a moment.',
      confirmLabel: 'Keep going',
      cancelLabel: 'Stop',
    );
    await (go ? core.continueMirrorReads() : core.stopMirrorReads());
  }

  /// Which version a mirror is being read up to, for its read-only bar.
  String? get mirrorReadingNote {
    final newest = mirrorInfo?.newest;
    return newest == null ? null : 'Reading version ${_grouped(newest)}…';
  }

  /// Runs [task], showing a dialog with Cancel if it takes longer than [showAfter]. Null when it
  /// was cancelled; its error otherwise reaches the caller.
  Future<T?> runWithProgress<T>(
    String title,
    Future<T> Function(ProgressRun run) task, {
    Duration showAfter = const Duration(milliseconds: 250),
  }) async {
    final run = ProgressRun();
    var finished = false;
    BuildContext? dialog;
    final timer = Timer(showAfter, () {
      final context = navigator.currentContext;
      if (finished || run.isCancelled || context == null) return;
      showAppDialog<void>(
        context,
        barrierDismissible: false,
        builder: (context) {
          dialog = context;
          return _ProgressDialog(title: title, run: run);
        },
      );
    });
    final cancelled = Completer<void>();
    run._whenCancelled.add(() {
      if (!cancelled.isCompleted) cancelled.complete();
    });
    T? result;
    Object? error;
    StackTrace? stack;
    await Future.any([
      task(run).then(
        (v) => result = v,
        onError: (Object e, StackTrace s) {
          error = e;
          stack = s;
        },
      ),
      cancelled.future,
    ]);
    finished = true;
    timer.cancel();
    final shown = dialog;
    if (shown != null && shown.mounted) Navigator.of(shown).pop();
    if (run.isCancelled) return null;
    if (error != null) Error.throwWithStackTrace(error!, stack!);
    return result;
  }
}

String _grouped(int n) {
  final digits = n.toString();
  final out = StringBuffer();
  for (var i = 0; i < digits.length; i++) {
    if (i > 0 && (digits.length - i) % 3 == 0) out.write(',');
    out.write(digits[i]);
  }
  return out.toString();
}

/// The dialog of `runWithProgress`: the bar, what it is doing, and Cancel. Only the button closes
/// it, so a stray tap can't abandon a half-finished download.
class _ProgressDialog extends StatefulWidget {
  const _ProgressDialog({required this.title, required this.run});

  final String title;
  final ProgressRun run;

  @override
  State<_ProgressDialog> createState() => _ProgressDialogState();
}

class _ProgressDialogState extends State<_ProgressDialog> {
  bool _cancelling = false;

  @override
  Widget build(BuildContext context) => PopScope(
    canPop: false,
    child: AppDialog(
      width: 360,
      children: [
        AppDialogTitle(widget.title),
        const AppDialogPadding(child: AppProgressBar(value: 0, label: 'Progress')),
        AppDialogPadding(child: Text('Downloading…', style: AppText.body())),
        const SizedBox(height: AppSpacing.sm),
        AppDialogPadding(
          child: PillButton(
            label: _cancelling ? 'Cancelling…' : 'Cancel',
            kind: PillButtonKind.destructive,
            onPressed: _cancelling
                ? null
                : () {
                    setState(() => _cancelling = true);
                    widget.run.cancel();
                  },
          ),
        ),
      ],
    ),
  );
}
