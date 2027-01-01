import 'package:flutter/material.dart' show Scaffold;
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';

import '../app/build_flags.dart';
import '../app/dev.dart';
import '../app/storage.dart';
import '../app/vault_lifecycle.dart';
import '../src/rust/api/bunkerli.dart';
import '../theme/app_colors.dart';
import '../theme/app_dimens.dart';
import '../theme/app_icons.dart';
import '../theme/app_text.dart';
import '../widgets/anchored_menu.dart';
import '../widgets/app_text_field.dart';
import '../widgets/cipher_chains.dart';
import '../widgets/mac_icon_button.dart';
import '../widgets/pill_button.dart';
import '../widgets/sheets.dart';

enum _Mode { signIn, create, recover, openMirror }

extension RecoveryPhraseProblem on RecoveryPhraseCheck {
  String? get problem => switch (this) {
    RecoveryPhraseCheck_Valid() => null,
    RecoveryPhraseCheck_WordCount(:final count) => "A recovery phrase has 12 words; that's $count.",
    RecoveryPhraseCheck_UnknownWord(:final position, :final word) =>
      "Word $position, “$word”, isn't a recovery phrase word.",
    RecoveryPhraseCheck_Checksum() => "Those words aren't your recovery phrase. Check each one and their order.",
  };
}

/// The sign-in screen: royal blue fading darker downward under chains of ciphertext, a chain
/// ring round a lock, the app's name, and the account form on a raised card. One screen signs
/// in, creates an account, gets back in with the recovery phrase, and opens a mirror without the
/// server (where it is stored and the phrase). The server is the build's
/// default one unless the button at the top right asks for another; debug builds, and builds
/// without a default server, always show the field.
class SignInScreen extends StatefulWidget {
  const SignInScreen({super.key, required this.vault, required this.appName});

  final VaultLifecycle vault;
  final String appName;

  @override
  State<SignInScreen> createState() => _SignInScreenState();
}

class _SignInScreenState extends State<SignInScreen> {
  static const _minPasswordLength = 8;
  static const _formWidth = 380.0;

  final _server = TextEditingController(text: DevArgs.server ?? AppStorage.pref('server'));
  final _username = TextEditingController(text: AppStorage.pref('username'));
  final _password = TextEditingController();
  final _confirm = TextEditingController();
  final _invite = TextEditingController();
  final _phrase = TextEditingController();
  final _endpoint = TextEditingController();
  final _region = TextEditingController();
  final _bucket = TextEditingController();
  final _folder = TextEditingController();
  final _accessKey = TextEditingController();
  final _secretKey = TextEditingController();
  final _serverFocus = FocusNode();
  final _usernameFocus = FocusNode();
  final _passwordFocus = FocusNode();
  final _confirmFocus = FocusNode();
  final _inviteFocus = FocusNode();
  final _phraseFocus = FocusNode();

  _Mode _mode = _Mode.signIn;
  bool _customServer = false;
  String? _message;

  VaultLifecycle get vault => widget.vault;
  bool get _connecting => vault.signingIn;
  bool get _creating => _mode == _Mode.create;
  bool get _recovering => _mode == _Mode.recover;
  bool get _openingMirror => _mode == _Mode.openMirror;
  bool get _showServer => BuildFlags.isDebug || _customServer || BuildFlags.defaultServer == null;

  @override
  void initState() {
    super.initState();
    if (_server.text.isEmpty && BuildFlags.isDebug) _server.text = BuildFlags.debugServer;
    if (_server.text.isEmpty && BuildFlags.defaultServer != null) _server.text = BuildFlags.defaultServer!;
  }

  @override
  void dispose() {
    for (final c in [
      _server,
      _username,
      _password,
      _confirm,
      _invite,
      _phrase,
      _endpoint,
      _region,
      _bucket,
      _folder,
      _accessKey,
      _secretKey,
    ]) {
      c.dispose();
    }
    for (final f in [_serverFocus, _usernameFocus, _passwordFocus, _confirmFocus, _inviteFocus, _phraseFocus]) {
      f.dispose();
    }
    super.dispose();
  }

  static String _withScheme(String text) => text.isEmpty || text.contains('://') ? text : 'https://$text';

  String get _serverUrl => _showServer ? _withScheme(_server.text.trim()) : BuildFlags.defaultServer ?? '';

  void _toggleServer() {
    if (_connecting) return;
    setState(() {
      _customServer = !_customServer;
      if (!_customServer) {
        AppStorage.setPref('server', '');
        _server.text = BuildFlags.defaultServer ?? '';
      }
      _message = null;
    });
  }

  void _switchMode(_Mode next) {
    setState(() {
      _mode = next;
      _confirm.clear();
      _phrase.clear();
      _secretKey.clear();
      _message = null;
    });
    vault.clearError();
  }

  void _remember() {
    if (_showServer) AppStorage.setPref('server', _server.text.trim());
    AppStorage.setPref('username', _username.text.trim());
  }

  Future<void> _connect() async {
    if (_connecting) return;
    if (_recovering) return _recover();
    if (_openingMirror) return _openMirror();
    final server = _serverUrl;
    final name = _username.text.trim();
    final password = _password.text;
    final code = _invite.text.trim();
    setState(() => _message = null);
    if (server.isEmpty || name.isEmpty || password.isEmpty) {
      setState(
        () => _message = _showServer
            ? 'Server, username, and password are all required.'
            : 'Username and password are both required.',
      );
      return;
    }
    if (_creating) {
      if (password.length < _minPasswordLength) {
        setState(() => _message = 'Use at least $_minPasswordLength characters for the password.');
        return;
      }
      if (password != _confirm.text) {
        setState(() => _message = "The passwords don't match.");
        return;
      }
    }
    _remember();
    TextInput.finishAutofillContext();
    await vault.signIn(
      server: server,
      username: name,
      password: password,
      create: _creating,
      inviteCode: code.isEmpty ? null : code,
    );
  }

  Future<void> _recover() async {
    final server = _serverUrl;
    final name = _username.text.trim();
    final typed = _phrase.text;
    final newPassword = _password.text;
    setState(() => _message = null);
    if (server.isEmpty || name.isEmpty || typed.trim().isEmpty) {
      setState(
        () => _message = _showServer
            ? 'Server, username, and recovery phrase are all required.'
            : 'Username and recovery phrase are both required.',
      );
      return;
    }
    if (newPassword.length < _minPasswordLength) {
      setState(() => _message = 'Use at least $_minPasswordLength characters for the new password.');
      return;
    }
    if (newPassword != _confirm.text) {
      setState(() => _message = "The passwords don't match.");
      return;
    }
    final problem = (await checkRecoveryPhrase(phrase: typed)).problem;
    if (!mounted) return;
    if (problem != null) {
      setState(() => _message = problem);
      return;
    }
    _remember();
    await vault.recover(server: server, username: name, phrase: typed, newPassword: newPassword);
  }

  Future<void> _openMirror() async {
    final destination = MirrorDestinationInfo(
      endpoint: _endpoint.text,
      region: _region.text,
      bucket: _bucket.text,
      prefix: _folder.text,
      accessKey: _accessKey.text,
      secretKey: _secretKey.text,
      packKb: 0,
    );
    final typed = _phrase.text;
    setState(() => _message = null);
    final missing = await mirrorMissing(input: destination);
    if (!mounted) return;
    if (missing.isNotEmpty) {
      setState(() => _message = 'Endpoint, region, bucket, and both keys are all required.');
      return;
    }
    final problem = (await checkRecoveryPhrase(phrase: typed)).problem;
    if (!mounted) return;
    if (problem != null) {
      setState(() => _message = problem);
      return;
    }
    await vault.openMirror(destination, typed);
  }

  String get _submitLabel => switch (_mode) {
    _Mode.signIn => _connecting ? 'Signing in…' : 'Sign in',
    _Mode.create => _connecting ? 'Creating…' : 'Create account',
    _Mode.recover => _connecting ? 'Recovering…' : 'Recover',
    _Mode.openMirror => _connecting ? 'Opening…' : 'Open mirror',
  };

  @override
  Widget build(BuildContext context) {
    const onBlue = AppColors.onPrimary;
    return AnnotatedRegion<SystemUiOverlayStyle>(
      value: SystemUiOverlayStyle.light,
      child: Scaffold(
        backgroundColor: AppColors.primary,
        body: DecoratedBox(
          decoration: BoxDecoration(
            gradient: LinearGradient(
              begin: Alignment.topCenter,
              end: Alignment.bottomCenter,
              colors: [
                Color.lerp(AppColors.primary, const Color(0xFFFFFFFF), 0.07)!,
                Color.lerp(AppColors.primary, const Color(0xFF000000), 0.32)!,
              ],
            ),
          ),
          child: CipherChainsBackground(
            color: onBlue,
            child: GestureDetector(
              behavior: HitTestBehavior.translucent,
              onTap: () => FocusScope.of(context).unfocus(),
              child: Stack(
                children: [
                  SafeArea(
                    child: Center(
                      child: SingleChildScrollView(
                        padding: const EdgeInsets.all(AppSpacing.xxl),
                        child: ConstrainedBox(
                          constraints: const BoxConstraints(maxWidth: _formWidth),
                          child: ListenableBuilder(
                            listenable: vault,
                            builder: (context, _) => Column(
                              mainAxisSize: MainAxisSize.min,
                              children: [
                                CipherChainRing(
                                  color: onBlue.withValues(alpha: 0.85),
                                  diameter: 130,
                                  child: Container(
                                    width: 64,
                                    height: 64,
                                    decoration: BoxDecoration(
                                      shape: BoxShape.circle,
                                      color: onBlue.withValues(alpha: 0.14),
                                      border: Border.all(color: onBlue.withValues(alpha: 0.55)),
                                    ),
                                    child: const Center(child: AppIcon(AppIconType.lock, size: 26, color: onBlue)),
                                  ),
                                ),
                                const SizedBox(height: AppSpacing.lg),
                                Text(widget.appName, style: AppText.heading(color: onBlue)),
                                const SizedBox(height: AppSpacing.xxl),
                                _form(),
                              ],
                            ),
                          ),
                        ),
                      ),
                    ),
                  ),
                  if (!BuildFlags.isDebug && BuildFlags.defaultServer != null && !_openingMirror)
                    Positioned(
                      top: 0,
                      right: 0,
                      child: SafeArea(
                        child: Padding(
                          padding: const EdgeInsets.all(AppSpacing.md),
                          child: HeaderIconAction(
                            icon: AppIconType.mirror,
                            label: _customServer ? 'Use the default server' : 'Use a custom server',
                            color: onBlue.withValues(alpha: _customServer ? 1 : 0.75),
                            onTap: _connecting ? null : _toggleServer,
                          ),
                        ),
                      ),
                    ),
                ],
              ),
            ),
          ),
        ),
      ),
    );
  }

  Widget _field(Widget field) => Padding(
    padding: const EdgeInsets.only(bottom: AppSpacing.md),
    child: field,
  );

  List<Widget> _accountFields() => [
    if (_showServer)
      _field(
        AppTextField(
          controller: _server,
          testId: 'signin.server',
          focusNode: _serverFocus,
          placeholder: 'Server URL',
          textInputAction: TextInputAction.next,
          autofillHints: const [AutofillHints.url],
          keyboardType: TextInputType.url,
          autocorrect: false,
          onSubmitted: (_) => _usernameFocus.requestFocus(),
        ),
      ),
    _field(
      AppTextField(
        controller: _username,
        testId: 'signin.username',
        focusNode: _usernameFocus,
        placeholder: 'Username',
        textInputAction: TextInputAction.next,
        autofillHints: const [AutofillHints.username],
        autocorrect: false,
        onSubmitted: (_) => (_recovering ? _phraseFocus : _passwordFocus).requestFocus(),
      ),
    ),
    if (_recovering)
      _field(
        AppTextField(
          controller: _phrase,
          testId: 'signin.phrase',
          focusNode: _phraseFocus,
          placeholder: 'Recovery phrase (12 words)',
          textInputAction: TextInputAction.next,
          autocorrect: false,
          onSubmitted: (_) => _passwordFocus.requestFocus(),
        ),
      ),
    _field(
      AppTextField(
        controller: _password,
        testId: 'signin.password',
        focusNode: _passwordFocus,
        placeholder: _recovering ? 'New password' : 'Password',
        obscureText: true,
        textInputAction: _mode == _Mode.signIn ? TextInputAction.done : TextInputAction.next,
        autofillHints: [_mode == _Mode.signIn ? AutofillHints.password : AutofillHints.newPassword],
        onSubmitted: (_) => _mode == _Mode.signIn ? _connect() : _confirmFocus.requestFocus(),
      ),
    ),
    if (_mode != _Mode.signIn)
      _field(
        AppTextField(
          controller: _confirm,
          testId: 'signin.confirm',
          focusNode: _confirmFocus,
          placeholder: _recovering ? 'Confirm new password' : 'Confirm password',
          obscureText: true,
          textInputAction: _creating ? TextInputAction.next : TextInputAction.done,
          autofillHints: const [AutofillHints.newPassword],
          onSubmitted: (_) => _creating ? _inviteFocus.requestFocus() : _connect(),
        ),
      ),
    if (_creating)
      _field(
        AppTextField(
          controller: _invite,
          testId: 'signin.invite',
          focusNode: _inviteFocus,
          placeholder: 'Invite code (if the server has one)',
          textInputAction: TextInputAction.done,
          autocorrect: false,
          onSubmitted: (_) => _connect(),
        ),
      ),
  ];

  List<Widget> _mirrorFields() => [
    for (final (controller, id, placeholder) in [
      (_endpoint, 'endpoint', 'Endpoint'),
      (_region, 'region', 'Region'),
      (_bucket, 'bucket', 'Bucket'),
      (_folder, 'folder', 'Folder in the bucket (optional)'),
      (_accessKey, 'accessKey', 'Access key ID'),
      (_secretKey, 'secretKey', 'Secret access key'),
    ])
      _field(
        AppTextField(
          controller: controller,
          testId: 'signin.mirror.$id',
          placeholder: placeholder,
          obscureText: controller == _secretKey,
          textInputAction: TextInputAction.next,
          autocorrect: false,
        ),
      ),
    _field(
      AppTextField(
        controller: _phrase,
        testId: 'signin.phrase',
        focusNode: _phraseFocus,
        placeholder: 'Recovery phrase (12 words)',
        textInputAction: TextInputAction.done,
        autocorrect: false,
        onSubmitted: (_) => _connect(),
      ),
    ),
  ];

  Widget _form() {
    final error = _message ?? vault.error;
    final busy = _connecting;
    return Container(
      padding: const EdgeInsets.all(AppSpacing.xl),
      decoration: BoxDecoration(
        color: AppColors.raised,
        borderRadius: BorderRadius.circular(AppRadius.l),
        border: Border.all(color: AppColors.hairlineStrong),
      ),
      child: Column(
        mainAxisSize: MainAxisSize.min,
        children: [
          AutofillGroup(child: Column(children: [if (_openingMirror) ..._mirrorFields() else ..._accountFields()])),
          if (error != null)
            Padding(
              padding: const EdgeInsets.only(bottom: AppSpacing.md),
              child: Semantics(
                container: true,
                identifier: 'signin.error',
                child: Text(
                  error,
                  style: AppText.body(color: AppColors.alert),
                  textAlign: TextAlign.center,
                ),
              ),
            ),
          const SizedBox(height: AppSpacing.xs),
          Row(
            children: [
              PillButton(
                label: _mode == _Mode.signIn ? 'Create account' : 'Sign in',
                kind: PillButtonKind.tertiary,
                onPressed: busy ? null : () => _switchMode(_mode == _Mode.signIn ? _Mode.create : _Mode.signIn),
              ),
              if (vault.hasAccounts && !_recovering && !_openingMirror) ...[
                const SizedBox(width: AppSpacing.sm),
                ActionMenuButton(
                  semanticLabel: 'Switch user',
                  actions: () => [
                    for (final a in vault.accounts)
                      SheetAction(
                        key: a.vaultId,
                        label: '${a.username} · ${Uri.tryParse(a.serverUrl)?.host ?? a.serverUrl}',
                        icon: AppIconType.profile,
                      ),
                  ],
                  onSelected: (id) => vault.switchAccount(id),
                  builder: (context, open) =>
                      PillButton(label: 'Switch user', kind: PillButtonKind.tertiary, onPressed: busy ? null : open),
                ),
              ],
              const Spacer(),
              PillButton(label: _submitLabel, testId: 'signin.submit', onPressed: busy ? null : _connect),
            ],
          ),
          if (_mode == _Mode.signIn) ...[
            _link('signin.recover', 'Forgot password? Use recovery phrase', _Mode.recover),
            _link('signin.openMirror', 'Open a mirror with your recovery phrase', _Mode.openMirror),
          ],
        ],
      ),
    );
  }

  Widget _link(String id, String label, _Mode mode) => Padding(
    padding: const EdgeInsets.only(top: AppSpacing.md),
    child: GestureDetector(
      onTap: _connecting ? null : () => _switchMode(mode),
      child: Semantics(
        container: true,
        identifier: id,
        button: true,
        child: Text(label, style: AppText.body(color: AppColors.cipher)),
      ),
    ),
  );
}
