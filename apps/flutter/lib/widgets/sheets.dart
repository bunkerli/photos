import 'package:flutter/material.dart' show AlertDialog, Checkbox, TextButton, showDialog, StatefulBuilder;
import 'package:flutter/widgets.dart';

import 'package:bunkerli_photos/theme/app_colors.dart';
import 'package:bunkerli_photos/theme/app_dimens.dart';
import 'package:bunkerli_photos/theme/app_icons.dart';
import 'package:bunkerli_photos/theme/app_text.dart';
import 'package:bunkerli_photos/widgets/app_dialog.dart';
import 'package:bunkerli_photos/widgets/app_text_field.dart';

class SheetAction {
  final String key;
  final String label;
  final AppIconType icon;
  final bool destructive;

  /// The current choice in a list of choices: drawn in the accent colour.
  final bool selected;

  /// Starts a new group: menus draw a divider above it.
  final bool separatorBefore;

  const SheetAction({
    required this.key,
    required this.label,
    required this.icon,
    this.destructive = false,
    this.selected = false,
    this.separatorBefore = false,
  });

  Color get color => destructive
      ? AppColors.alert
      : selected
      ? AppColors.cipher
      : AppColors.paper;
}

/// A centred dialog listing actions, for a list with no button to hang a menu from. Returns the
/// selected action's key, or null if dismissed. Menus opened from a … button use
/// [ActionMenuButton] instead.
Future<String?> showActionDialog(BuildContext context, List<SheetAction> actions) => showAppDialog<String>(
  context,
  builder: (context) => AppDialog(
    children: [
      for (final action in actions) ...[
        if (action.separatorBefore)
          Container(
            height: 0.5,
            margin: const EdgeInsets.symmetric(vertical: AppSpacing.xs),
            color: AppColors.hairline,
          ),
        Semantics(
          button: true,
          label: action.label,
          excludeSemantics: true,
          child: GestureDetector(
            behavior: HitTestBehavior.opaque,
            onTap: () => Navigator.of(context).pop(action.key),
            child: Container(
              height: 44,
              padding: const EdgeInsets.symmetric(horizontal: AppSpacing.lg),
              child: Row(
                children: [
                  AppIcon(action.icon, size: 18, color: action.color),
                  const SizedBox(width: AppSpacing.md),
                  Expanded(
                    child: Text(
                      action.label,
                      style: action.selected ? AppText.row(color: action.color) : AppText.body(color: action.color),
                    ),
                  ),
                ],
              ),
            ),
          ),
        ),
      ],
    ],
  ),
);

/// A dialog with a single text field, used for "new folder" and "rename". Returns the entered
/// text, or null if cancelled or empty.
Future<String?> showTextPromptDialog(
  BuildContext context, {
  required String title,
  required String confirmLabel,
  String initialValue = '',
}) => showAppDialog<String>(
  context,
  builder: (_) => _TextPrompt(title: title, confirmLabel: confirmLabel, initialValue: initialValue),
);

class _TextPrompt extends StatefulWidget {
  final String title;
  final String confirmLabel;
  final String initialValue;

  const _TextPrompt({required this.title, required this.confirmLabel, required this.initialValue});

  @override
  State<_TextPrompt> createState() => _TextPromptState();
}

class _TextPromptState extends State<_TextPrompt> {
  late final _controller = TextEditingController(text: widget.initialValue);

  @override
  void dispose() {
    _controller.dispose();
    super.dispose();
  }

  void _confirm() {
    final value = _controller.text.trim();
    Navigator.of(context).pop(value.isEmpty ? null : value);
  }

  @override
  Widget build(BuildContext context) => AppDialog(
    children: [
      AppDialogTitle(widget.title),
      AppDialogPadding(
        child: AppTextField(
          controller: _controller,
          placeholder: 'Name',
          autofocus: true,
          onSubmitted: (_) => _confirm(),
        ),
      ),
      AppDialogButtons(confirmLabel: widget.confirmLabel, onConfirm: _confirm),
    ],
  );
}

/// A dialog for changing the account password: the current one, then the new one typed twice
/// (to catch typos before it's the only way in). Returns both, or null if cancelled.
Future<({String current, String next})?> showChangePasswordDialog(BuildContext context, {int minLength = 8}) =>
    showAppDialog<({String current, String next})>(context, builder: (_) => _ChangePassword(minLength: minLength));

class _ChangePassword extends StatefulWidget {
  final int minLength;

  const _ChangePassword({required this.minLength});

  @override
  State<_ChangePassword> createState() => _ChangePasswordState();
}

class _ChangePasswordState extends State<_ChangePassword> {
  final _current = TextEditingController();
  final _new = TextEditingController();
  final _confirm = TextEditingController();
  String? _error;

  @override
  void dispose() {
    _current.dispose();
    _new.dispose();
    _confirm.dispose();
    super.dispose();
  }

  void _submit() {
    final value = _new.text;
    if (_current.text.isEmpty) {
      setState(() => _error = 'Enter your current password.');
    } else if (value.length < widget.minLength) {
      setState(() => _error = 'Use at least ${widget.minLength} characters for the new password.');
    } else if (value != _confirm.text) {
      setState(() => _error = 'The passwords don\'t match.');
    } else {
      Navigator.of(context).pop((current: _current.text, next: value));
    }
  }

  @override
  Widget build(BuildContext context) => AppDialog(
    children: [
      const AppDialogTitle('Change password'),
      AppDialogPadding(
        child: AppTextField(controller: _current, placeholder: 'Current password', obscureText: true, autofocus: true),
      ),
      AppDialogPadding(
        child: AppTextField(controller: _new, placeholder: 'New password', obscureText: true),
      ),
      AppDialogPadding(
        child: AppTextField(
          controller: _confirm,
          placeholder: 'Confirm new password',
          obscureText: true,
          onSubmitted: (_) => _submit(),
        ),
      ),
      AppDialogPadding(
        child: Text(
          _error ?? 'Your other devices are signed out and need the new password.',
          style: AppText.caption(color: _error == null ? AppColors.inkFaint : AppColors.alert),
        ),
      ),
      AppDialogButtons(confirmLabel: 'Change', onConfirm: _submit),
    ],
  );
}

/// A yes/no dialog in the app's style. Returns true only if the user
/// confirmed; dismissing it counts as no.
Future<bool> showConfirmDialog(
  BuildContext context, {
  required String title,
  required String message,
  required String confirmLabel,
  bool destructive = false,
  String cancelLabel = 'Cancel',
}) async {
  final confirmed = await showDialog<bool>(
    context: context,
    builder: (context) => AlertDialog(
      backgroundColor: AppColors.raised,
      title: Text(title, style: AppText.heading()),
      content: Text(message, style: AppText.body(color: AppColors.inkDim)),
      actions: [
        TextButton(
          onPressed: () => Navigator.of(context).pop(false),
          child: Text(cancelLabel, style: AppText.row(color: AppColors.inkDim)),
        ),
        TextButton(
          onPressed: () => Navigator.of(context).pop(true),
          child: Text(confirmLabel, style: AppText.row(color: destructive ? AppColors.alert : AppColors.cipher)),
        ),
      ],
    ),
  );
  return confirmed == true;
}

/// A dialog with several actions, plus an "apply to all" tick. Returns null if dismissed.
Future<({T choice, bool all})?> showChoiceDialog<T>(
  BuildContext context, {
  required String title,
  required String message,
  required List<({String label, T value, bool destructive})> choices,
  String applyAllLabel = 'Do this for all conflicts',
}) {
  var all = false;
  return showDialog<({T choice, bool all})>(
    context: context,
    builder: (context) => StatefulBuilder(
      builder: (context, setState) => AlertDialog(
        backgroundColor: AppColors.raised,
        title: Text(title, style: AppText.heading()),
        content: Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Text(message, style: AppText.body(color: AppColors.inkDim)),
            const SizedBox(height: AppSpacing.md),
            Row(
              children: [
                Checkbox(value: all, onChanged: (v) => setState(() => all = v ?? false)),
                Expanded(
                  child: Text(applyAllLabel, style: AppText.body(color: AppColors.inkDim)),
                ),
              ],
            ),
          ],
        ),
        actions: [
          for (final c in choices)
            TextButton(
              onPressed: () => Navigator.of(context).pop((choice: c.value, all: all)),
              child: Text(c.label, style: AppText.row(color: c.destructive ? AppColors.alert : AppColors.cipher)),
            ),
        ],
      ),
    ),
  );
}
