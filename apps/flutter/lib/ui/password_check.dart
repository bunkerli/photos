import 'package:flutter/widgets.dart';

import '../app/session_model.dart';
import '../src/rust/api/bunkerli.dart';
import '../theme/app_colors.dart';
import '../theme/app_text.dart';
import '../widgets/app_dialog.dart';
import '../widgets/app_text_field.dart';

/// Asks for the account's password and checks it; whether it was right.
Future<bool> showPasswordCheck(BuildContext context, VaultCore core, {required String title}) async =>
    await showAppDialog<bool>(
      context,
      builder: (_) => _PasswordCheck(core: core, title: title),
    ) ??
    false;

class _PasswordCheck extends StatefulWidget {
  const _PasswordCheck({required this.core, required this.title});

  final VaultCore core;
  final String title;

  @override
  State<_PasswordCheck> createState() => _PasswordCheckState();
}

class _PasswordCheckState extends State<_PasswordCheck> {
  final _controller = TextEditingController();
  String? _error;
  bool _checking = false;

  @override
  void dispose() {
    _controller.dispose();
    super.dispose();
  }

  Future<void> _submit() async {
    if (_checking) return;
    if (_controller.text.isEmpty) {
      setState(() => _error = 'Enter your password.');
      return;
    }
    setState(() {
      _error = null;
      _checking = true;
    });
    try {
      await widget.core.checkPassword(password: _controller.text);
      if (mounted) Navigator.of(context).pop(true);
    } catch (error) {
      if (!mounted) return;
      final text = SessionModel.describe(error);
      setState(() {
        _error = text.toLowerCase().contains('password is wrong')
            ? "That isn't your password."
            : "Couldn't check it: $text";
        _checking = false;
      });
    }
  }

  @override
  Widget build(BuildContext context) => AppDialog(
    children: [
      AppDialogTitle(widget.title),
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
        child: Text(
          _error ?? 'Enter your account password.',
          style: AppText.caption(color: _error == null ? AppColors.inkDim : AppColors.alert),
        ),
      ),
      AppDialogButtons(confirmLabel: _checking ? 'Checking…' : 'Open', onConfirm: _checking ? null : _submit),
    ],
  );
}
