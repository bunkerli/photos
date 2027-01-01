import 'package:flutter/material.dart' show SelectionArea;
import 'package:flutter/services.dart' show Clipboard, ClipboardData;
import 'package:flutter/widgets.dart';

import '../app/session_model.dart';
import '../src/rust/api/bunkerli.dart';
import '../theme/app_colors.dart';
import '../theme/app_dimens.dart';
import '../theme/app_icons.dart';
import '../theme/app_text.dart';
import '../widgets/app_dialog.dart';
import '../widgets/app_text_field.dart';
import '../widgets/pill_button.dart';

/// Makes a recovery phrase: asks for the password (or, right after an account is made, offers to
/// make one with the password just chosen), then makes it, staying open while it works so a wrong
/// password can be typed again. Pops with the 12 words.
class RecoveryPhraseMakeDialog extends StatefulWidget {
  const RecoveryPhraseMakeDialog({super.key, required this.core, required this.knownPassword, required this.replacing});

  final VaultCore core;
  final String? knownPassword;
  final bool replacing;

  @override
  State<RecoveryPhraseMakeDialog> createState() => _RecoveryPhraseMakeDialogState();
}

class _RecoveryPhraseMakeDialogState extends State<RecoveryPhraseMakeDialog> {
  final _controller = TextEditingController();
  String? _error;
  int? _attempt;
  int _attempts = 0;

  String get _title {
    if (widget.knownPassword != null) return 'Make a recovery phrase?';
    return widget.replacing ? 'Replace recovery phrase' : 'Make a recovery phrase';
  }

  String get _note {
    if (widget.knownPassword != null) return '12 words that get you back into your vault if you forget your password.';
    return widget.replacing ? 'Your current phrase stops working.' : 'Enter your password to make one.';
  }

  @override
  void dispose() {
    _attempt = null;
    _controller.dispose();
    super.dispose();
  }

  Future<void> _submit() async {
    if (_attempt != null) return;
    final typed = widget.knownPassword ?? _controller.text;
    if (typed.isEmpty) {
      setState(() => _error = 'Enter your password.');
      return;
    }
    final attempt = ++_attempts;
    setState(() {
      _error = null;
      _attempt = attempt;
    });
    try {
      final words = await widget.core.createRecoveryPhrase(password: typed);
      if (!mounted || _attempt != attempt) return;
      Navigator.of(context).pop(words);
    } catch (error) {
      if (!mounted || _attempt != attempt) return;
      final text = SessionModel.describe(error);
      setState(() {
        _error = text.toLowerCase().contains('password is wrong') ? "That isn't your password." : "Couldn't make it: $text";
        _attempt = null;
      });
    }
  }

  @override
  Widget build(BuildContext context) => AppDialog(
    children: [
      AppDialogTitle(_title),
      if (widget.knownPassword == null)
        AppDialogPadding(
          child: AppTextField(
            controller: _controller,
            placeholder: 'Password',
            obscureText: true,
            autofocus: true,
            onSubmitted: (_) => _submit(),
          ),
        ),
      AppDialogPadding(
        child: Text(_error ?? _note, style: AppText.caption(color: _error == null ? AppColors.inkDim : AppColors.alert)),
      ),
      AppDialogButtons(
        confirmLabel: _attempt == null ? (widget.knownPassword == null ? 'Make' : 'Make one') : 'Making…',
        onConfirm: _attempt == null ? _submit : null,
        cancelLabel: widget.knownPassword == null ? 'Cancel' : 'Not now',
      ),
    ],
  );
}

/// The 12 words, shown once: numbered in a grid, with Copy and a warning. Only its button closes it.
class RecoveryWordsDialog extends StatefulWidget {
  const RecoveryWordsDialog({super.key, required this.words});

  final List<String> words;

  @override
  State<RecoveryWordsDialog> createState() => _RecoveryWordsDialogState();
}

class _RecoveryWordsDialogState extends State<RecoveryWordsDialog> {
  bool _copied = false;

  @override
  Widget build(BuildContext context) => AppDialog(
    width: 440,
    children: [
      const AppDialogTitle('Your recovery phrase'),
      AppDialogPadding(
        child: Row(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            AppIcon(AppIconType.alertCircle, size: 14, color: AppColors.alert),
            const SizedBox(width: AppSpacing.sm),
            Expanded(
              child: Text(
                "Write these words down and keep them safe. Anyone with them can open your vault. They won't be shown again.",
                style: AppText.caption(color: AppColors.alert),
              ),
            ),
          ],
        ),
      ),
      AppDialogPadding(
        child: Semantics(
          container: true,
          identifier: 'recovery.words',
          child: Container(
            padding: const EdgeInsets.all(AppSpacing.md),
            decoration: BoxDecoration(color: AppColors.sunken, borderRadius: BorderRadius.circular(AppRadius.s)),
            child: SelectionArea(
              child: LayoutBuilder(
                builder: (context, box) {
                  final width = (box.maxWidth - AppSpacing.sm * 2) / 3;
                  return Wrap(
                    spacing: AppSpacing.sm,
                    runSpacing: AppSpacing.sm,
                    children: [
                      for (final (i, word) in widget.words.indexed)
                        SizedBox(
                          width: width,
                          child: Row(
                            children: [
                              SizedBox(
                                width: 18,
                                child: Text('${i + 1}', textAlign: TextAlign.right, style: AppText.data(color: AppColors.inkFaint)),
                              ),
                              const SizedBox(width: 6),
                              Expanded(
                                child: FittedBox(
                                  fit: BoxFit.scaleDown,
                                  alignment: Alignment.centerLeft,
                                  child: Text(word, maxLines: 1, style: AppText.data().copyWith(fontSize: 14)),
                                ),
                              ),
                            ],
                          ),
                        ),
                    ],
                  );
                },
              ),
            ),
          ),
        ),
      ),
      AppDialogPadding(
        child: Row(
          children: [
            Expanded(
              child: PillButton(
                label: _copied ? 'Copied' : 'Copy',
                kind: PillButtonKind.secondary,
                onPressed: () {
                  Clipboard.setData(ClipboardData(text: widget.words.join(' ')));
                  setState(() => _copied = true);
                },
              ),
            ),
            const SizedBox(width: AppSpacing.sm),
            Expanded(
              child: PillButton(label: "I've saved it", onPressed: () => Navigator.of(context).pop(true)),
            ),
          ],
        ),
      ),
    ],
  );
}

extension RecoveryPhraseFlows on SessionModel {
  /// Settings' "Recovery phrase": asks for the password, makes a new phrase (replacing any) and
  /// shows its words. Whether one was made.
  Future<bool> makeRecoveryPhrase({required bool replacing}) async {
    final words = await _make(null, replacing);
    if (words == null) return false;
    await _showWords(words);
    return true;
  }

  /// Right after an account is made: offers a recovery phrase, made with the password just chosen.
  Future<void> offerRecoveryPhrase(String password) async {
    final words = await _make(password, false);
    if (words != null) await _showWords(words);
  }

  Future<List<String>?> _make(String? password, bool replacing) async {
    final core = this.core;
    final context = navigator.currentContext;
    if (core == null || context == null) return null;
    return showAppDialog<List<String>>(
      context,
      barrierDismissible: false,
      builder: (_) => RecoveryPhraseMakeDialog(core: core, knownPassword: password, replacing: replacing),
    );
  }

  Future<void> _showWords(List<String> words) async {
    final context = navigator.currentContext;
    if (context == null) return;
    await showAppDialog<bool>(context, barrierDismissible: false, builder: (_) => RecoveryWordsDialog(words: words));
  }
}
