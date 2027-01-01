import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';

import '../app/session_model.dart';
import '../src/rust/api/bunkerli.dart';
import '../theme/app_colors.dart';
import '../theme/app_dimens.dart';
import '../theme/app_icons.dart';
import '../theme/app_text.dart';
import '../widgets/action_panel.dart';
import '../widgets/app_dialog.dart';
import '../widgets/app_header.dart';
import '../widgets/app_screen.dart';
import '../widgets/app_text_field.dart';
import '../widgets/delayed_loading_indicator.dart';
import '../widgets/item_group.dart';
import '../widgets/message_state.dart';
import '../widgets/phone_tab_shell.dart';
import '../widgets/sheets.dart';

/// Makes a link with [create] and shows it: the form for a new link, then the link itself. Only
/// files that have reached the server can be shared.
Future<void> showShareLinkDialog(
  BuildContext context, {
  required ShareTargetInfo target,
  required String defaultTitle,
  required Future<MadeLinkInfo> Function(NewShareInfo request, CancelTicket ticket) create,
}) => showAppDialog<void>(
  context,
  builder: (_) => _ShareLinkDialog(target: target, defaultTitle: defaultTitle, create: create),
);

class _ShareLinkDialog extends StatefulWidget {
  const _ShareLinkDialog({required this.target, required this.defaultTitle, required this.create});

  final ShareTargetInfo target;
  final String defaultTitle;
  final Future<MadeLinkInfo> Function(NewShareInfo, CancelTicket) create;

  @override
  State<_ShareLinkDialog> createState() => _ShareLinkDialogState();
}

class _ShareLinkDialogState extends State<_ShareLinkDialog> {
  static const _expiries = <(String, int?)>[('Never', null), ('1 day', 1), ('7 days', 7), ('30 days', 30)];

  late final _title = TextEditingController(text: widget.defaultTitle);
  final _passcode = TextEditingController();
  final _changed = ValueNotifier(0);
  final _ticket = CancelTicket();
  bool _live = false;
  int _expiry = 0;
  bool _contributions = false;
  bool _passcodeOn = false;
  bool _busy = false;
  bool _copied = false;
  String? _error;
  MadeLinkInfo? _made;

  @override
  void initState() {
    super.initState();
    _passcode.addListener(() => setState(() {}));
  }

  @override
  void dispose() {
    _ticket.cancel();
    _title.dispose();
    _passcode.dispose();
    _changed.dispose();
    super.dispose();
  }

  void _set(VoidCallback change) {
    setState(change);
    _changed.value++;
  }

  Future<void> _make() async {
    setState(() {
      _busy = true;
      _error = null;
    });
    final trimmed = _title.text.trim();
    final days = _expiries[_expiry].$2;
    final request = NewShareInfo(
      target: widget.target,
      title: trimmed.isEmpty ? widget.defaultTitle : trimmed,
      live: _live,
      allowContributions: _contributions,
      expiresMs: days == null ? null : DateTime.now().add(Duration(days: days)).millisecondsSinceEpoch,
      passcode: _passcodeOn ? _passcode.text : null,
    );
    try {
      final made = await widget.create(request, _ticket);
      if (mounted) setState(() => _made = made);
    } catch (e) {
      if (mounted) setState(() => _error = SessionModel.describe(e));
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  @override
  Widget build(BuildContext context) {
    final made = _made;
    return AppDialog(width: 400, children: made == null ? _form() : _result(made));
  }

  List<Widget> _form() => [
    const AppDialogTitle('Share link'),
    AppDialogPadding(
      child: AppTextField(controller: _title, placeholder: 'Name'),
    ),
    PanelSegments(
      title: 'Files',
      listenable: _changed,
      options: () => const [PanelSegment(label: 'Frozen'), PanelSegment(label: 'Live')],
      selected: () => _live ? 1 : 0,
      onChanged: (i) => _set(() => _live = i == 1),
    ),
    PanelSegments(
      title: 'Expires',
      listenable: _changed,
      options: () => [for (final e in _expiries) PanelSegment(label: e.$1)],
      selected: () => _expiry,
      onChanged: (i) => _set(() => _expiry = i),
    ),
    const PanelDivider(),
    PanelToggle(
      label: 'Let visitors add files',
      icon: AppIconType.upload,
      listenable: _changed,
      value: () => _contributions,
      onToggle: () => _set(() => _contributions = !_contributions),
    ),
    PanelToggle(
      label: 'Passcode',
      icon: AppIconType.lock,
      listenable: _changed,
      value: () => _passcodeOn,
      onToggle: () => _set(() => _passcodeOn = !_passcodeOn),
    ),
    if (_passcodeOn)
      AppDialogPadding(
        child: AppTextField(controller: _passcode, placeholder: 'Passcode', autocorrect: false),
      ),
    if (_error != null)
      AppDialogPadding(
        child: Text(_error!, style: AppText.caption(color: AppColors.alert)),
      ),
    AppDialogButtons(
      confirmLabel: _busy ? 'Making…' : 'Create link',
      onConfirm: _busy || (_passcodeOn && _passcode.text.isEmpty) ? null : _make,
    ),
  ];

  List<Widget> _result(MadeLinkInfo link) => [
    const AppDialogTitle('Link ready'),
    AppDialogPadding(child: Text(link.url, style: AppText.data())),
    if (link.passcode != null)
      AppDialogPadding(
        child: Text('Passcode: ${link.passcode}', style: AppText.caption(color: AppColors.inkDim)),
      ),
    AppDialogButtons(
      confirmLabel: _copied ? 'Copied' : 'Copy link',
      cancelLabel: 'Done',
      onConfirm: () {
        Clipboard.setData(ClipboardData(text: link.url));
        setState(() => _copied = true);
      },
    ),
  ];
}

/// The links this account has made: copy one, update it now, or stop sharing.
class SharedLinksScreen extends StatefulWidget {
  const SharedLinksScreen({super.key, required this.session});

  final SessionModel session;

  @override
  State<SharedLinksScreen> createState() => _SharedLinksScreenState();
}

class _SharedLinksScreenState extends State<SharedLinksScreen> {
  List<SharedLinkInfo>? _links;
  bool _failed = false;
  String? _busy;
  CancelTicket? _updating;

  SessionModel get session => widget.session;

  @override
  void initState() {
    super.initState();
    _load();
  }

  @override
  void dispose() {
    _updating?.cancel();
    super.dispose();
  }

  Future<void> _load() async {
    final core = session.core;
    if (core == null) return;
    if (_links == null) {
      final known = await core.knownSharedLinks();
      if (mounted && known != null && _links == null) setState(() => _links = known);
    }
    try {
      final links = await core.sharedLinks();
      if (mounted) {
        setState(() {
          _links = links;
          _failed = false;
        });
      }
    } catch (_) {
      if (mounted) setState(() => _failed = true);
    }
  }

  String _detail(SharedLinkInfo link) {
    final n = link.memberCount.toInt();
    final parts = [link.live ? 'Live' : 'Frozen', '$n file${n == 1 ? '' : 's'}'];
    if (link.allowsContributions) parts.add('visitors can add files');
    if (link.inboxCount > 0) parts.add('${link.inboxCount} waiting');
    if (link.expired) parts.add('expired');
    return parts.join(' · ');
  }

  Future<void> _act(SharedLinkInfo link) async {
    final choice = await showActionDialog(context, const [
      SheetAction(key: 'copy', label: 'Copy link', icon: AppIconType.share),
      SheetAction(key: 'update', label: 'Update now', icon: AppIconType.refresh),
      SheetAction(
        key: 'stop',
        label: 'Stop sharing',
        icon: AppIconType.trash,
        destructive: true,
        separatorBefore: true,
      ),
    ]);
    final core = session.core;
    if (choice == null || core == null || !mounted) return;
    final id = link.id;
    switch (choice) {
      case 'copy':
        try {
          await Clipboard.setData(ClipboardData(text: await core.sharedLinkUrl(id: id)));
          session.showToast('Link copied');
        } catch (_) {
          session.showToast('Could not copy the link');
        }
      case 'update':
        final ticket = CancelTicket();
        setState(() {
          _busy = id;
          _updating = ticket;
        });
        try {
          await core.sharedLinkUpdate(id: id, ticket: ticket);
        } catch (_) {
          if (mounted) session.showToast('Could not update the link');
        }
        if (!mounted) return;
        setState(() {
          _busy = null;
          _updating = null;
        });
        await _load();
      case 'stop':
        final ok = await showConfirmDialog(
          context,
          title: 'Stop sharing',
          message: 'Anyone with the link loses access.',
          confirmLabel: 'Stop sharing',
          destructive: true,
        );
        if (!ok) return;
        try {
          await core.sharedLinkStop(id: id);
        } catch (_) {}
        await _load();
    }
  }

  @override
  Widget build(BuildContext context) {
    final links = _links;
    return AppScreen(
      header: AppHeader(title: 'Shared links', onBack: AppHeader.popOf(context)),
      body: links == null
          ? (_failed
                ? const MessageState('Links could not be loaded.')
                : const Center(child: DelayedLoadingIndicator()))
          : links.isEmpty
          ? const MessageState('No links yet')
          : ListView(
              padding: EdgeInsets.fromLTRB(
                AppSpacing.lg,
                AppSpacing.md,
                AppSpacing.lg,
                PhoneTabShell.roomBelow(context, other: AppSpacing.xxl),
              ),
              children: [
                ItemGroup(null, [
                  for (final link in links)
                    Semantics(
                      button: true,
                      container: true,
                      excludeSemantics: true,
                      label: '${link.title}, ${_busy == link.id ? 'Updating…' : _detail(link)}',
                      hint: 'Link actions',
                      child: GestureDetector(
                        behavior: HitTestBehavior.opaque,
                        onTap: () => _act(link),
                        child: Padding(
                          padding: const EdgeInsets.symmetric(vertical: AppSpacing.md),
                          child: Row(
                            children: [
                              Expanded(
                                child: Column(
                                  crossAxisAlignment: CrossAxisAlignment.start,
                                  children: [
                                    Text(link.title, style: AppText.row()),
                                    Text(
                                      _busy == link.id ? 'Updating…' : _detail(link),
                                      style: AppText.caption(color: AppColors.inkFaint),
                                    ),
                                  ],
                                ),
                              ),
                              AppIcon(AppIconType.more, size: 16, color: AppColors.inkFaint),
                            ],
                          ),
                        ),
                      ),
                    ),
                ]),
              ],
            ),
    );
  }
}
