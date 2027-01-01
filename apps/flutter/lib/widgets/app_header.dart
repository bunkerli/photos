import 'package:flutter/foundation.dart' show kIsWeb;

import 'dart:async';
import 'dart:io' show Platform;
import 'dart:ui' show ImageFilter;

import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';

import 'package:bunkerli_photos/theme/app_colors.dart';
import 'package:bunkerli_photos/theme/app_dimens.dart';
import 'package:bunkerli_photos/theme/app_icons.dart';
import 'package:bunkerli_photos/theme/app_platform.dart';
import 'package:bunkerli_photos/theme/app_text.dart';
import 'package:bunkerli_photos/widgets/anchored_menu.dart';
import 'package:bunkerli_photos/widgets/app_back_button.dart';
import 'package:bunkerli_photos/widgets/header_breadcrumb.dart';
import 'package:bunkerli_photos/widgets/header_search.dart';
import 'package:bunkerli_photos/widgets/header_buttons.dart';
import 'package:bunkerli_photos/widgets/mac_icon_button.dart';
import 'package:bunkerli_photos/widgets/mac_title_bar.dart';
import 'package:bunkerli_photos/widgets/screen_header.dart';
import 'package:bunkerli_photos/widgets/sheets.dart';

/// What the header shows while something is selected: Cancel, how many, Select all, and the
/// actions that apply to the selection (icons on desktop, a menu on phones).
class SelectionContext {
  final VoidCallback onCancel;
  final List<SheetAction> contextActions;
  final ValueChanged<String> onAction;
  final int count;
  final bool canSelectAll;
  final bool allSelected;
  final VoidCallback? onSelectAll;
  final String noun;
  final String pluralNoun;

  const SelectionContext({
    required this.onCancel,
    required this.contextActions,
    required this.onAction,
    required this.count,
    this.canSelectAll = true,
    this.allSelected = false,
    this.onSelectAll,
    this.noun = 'item',
    String? pluralNoun,
  }) : pluralNoun = pluralNoun ?? '${noun}s';
}

/// The one header of every screen. Left side, first match wins: [breadcrumb]; otherwise the back
/// arrow ([onBack]) then [leftComponent] or [title]. Right side: [baseContextActions]. While
/// [selectionContext] is set it replaces all of that with the selection's controls, so a
/// selection's actions are always in the top right and never in a bottom bar.
/// A [floating] header sits over content that scrolls under it (blurred band on iOS and macOS):
/// content starts [extentOf] below the top when [floats].
class AppHeader extends StatelessWidget {
  static final floats = kIsWeb || Platform.isMacOS || Platform.isIOS;

  static const _iosHeight = AppDimens.headerControl + AppSpacing.sm;
  static const _selectAllKey = 'select-all';

  static VoidCallback popOf(BuildContext context) =>
      () => Navigator.of(context).maybePop();

  /// The height a floating header takes: exactly what [_mac] and [_ios] draw, so a body pushed
  /// down by it touches the header's hairline.
  static double extentOf(BuildContext context) =>
      AppPlatform.isDesktop ? MacTitleBarInset.inlineHeight : MediaQuery.paddingOf(context).top + _iosHeight;

  final VoidCallback? onBack;

  /// Whether the back arrow shows on desktop too (macOS usually has the sidebar or a breadcrumb).
  final bool backOnDesktop;
  final String? title;
  final Widget? leftComponent;

  /// A quiet line after the title, e.g. a count.
  final String? secondaryText;
  final HeaderBreadcrumb? breadcrumb;
  final List<Widget> baseContextActions;
  final SelectionContext? selectionContext;
  final bool floating;

  /// Floats over content like [floating] but on [ScreenHeader]'s blurred band (Files).
  final bool overlay;
  final double bottom;

  const AppHeader({
    super.key,
    this.onBack,
    this.backOnDesktop = true,
    this.title,
    this.leftComponent,
    this.secondaryText,
    this.breadcrumb,
    this.baseContextActions = const [],
    this.selectionContext,
    this.floating = false,
    this.overlay = false,
    this.bottom = 0,
  });

  @override
  Widget build(BuildContext context) {
    return _EscapeKey(onBack: onBack, onCancel: selectionContext?.onCancel, child: _build(context));
  }

  Widget _build(BuildContext context) {
    final row = selectionContext == null ? _row() : _selectionRow(selectionContext!);
    if (!floating) {
      return ScreenHeader(bottom: bottom, floating: overlay, child: row);
    }
    if (AppPlatform.isDesktop) return _mac(row);
    if (AppPlatform.isMobile) return _ios(context, row);
    return Padding(padding: const EdgeInsets.fromLTRB(AppSpacing.lg, AppSpacing.lg, AppSpacing.lg, 0), child: row);
  }

  Widget _row() {
    final left =
        breadcrumb ??
        leftComponent ??
        Text(
          title ?? '',
          maxLines: 1,
          overflow: TextOverflow.ellipsis,
          style: Platform.isAndroid ? AppText.weighted(AppText.screenTitle(), FontWeight.w600) : AppText.screenTitle(),
        );
    final titled = secondaryText == null
        ? left
        : Row(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.baseline,
            textBaseline: TextBaseline.alphabetic,
            children: [
              Flexible(child: left),
              const SizedBox(width: AppSpacing.md),
              Flexible(
                child: Text(
                  secondaryText!,
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: AppText.data(color: AppColors.inkFaint),
                ),
              ),
            ],
          );
    final back = breadcrumb == null && onBack != null && (backOnDesktop || !AppPlatform.isDesktop);
    if (Platform.isIOS && breadcrumb == null && leftComponent is! HeaderSearch) {
      return _CenteredBar(
        leading: back ? AppBackButton(showOnDesktop: true, onPressed: onBack) : const SizedBox.shrink(),
        title: titled,
        trailing: Row(mainAxisSize: MainAxisSize.min, children: baseContextActions),
      );
    }
    return Row(
      children: [
        if (back) AppBackButton(showOnDesktop: true, onPressed: onBack),
        Expanded(
          child: Align(alignment: Alignment.centerLeft, child: titled),
        ),
        ...baseContextActions,
      ],
    );
  }

  Widget _selectionRow(SelectionContext selection) {
    final count = selection.count;
    final label = '$count ${count == 1 ? selection.noun : selection.pluralNoun}';
    return Row(
      children: [
        HeaderTextButton(label: 'Cancel', onTap: selection.onCancel),
        Expanded(
          child: Text(
            '$label selected',
            textAlign: TextAlign.center,
            maxLines: 1,
            overflow: TextOverflow.ellipsis,
            style: AppText.screenTitle(),
          ),
        ),
        if (!AppPlatform.isMobile && selection.canSelectAll && selection.onSelectAll != null)
          HeaderTextButton(
            label: selection.allSelected ? 'Select none' : 'Select all',
            onTap: selection.allSelected ? selection.onCancel : selection.onSelectAll!,
          ),
        if (selection.contextActions.isNotEmpty) ...[
          const SizedBox(width: AppSpacing.sm),
          ..._contextActions(selection),
        ],
      ],
    );
  }

  List<Widget> _contextActions(SelectionContext selection) {
    if (AppPlatform.isDesktop) {
      return [
        for (final action in selection.contextActions)
          Padding(
            padding: const EdgeInsets.only(left: AppSpacing.xs),
            child: MacIconButton(
              icon: AppIcon(
                action.icon,
                size: MacIconButton.iconSize,
                color: action.destructive ? AppColors.alert : null,
              ),
              label: action.label,
              onTap: () => selection.onAction(action.key),
            ),
          ),
      ];
    }
    final canSelectAll = selection.canSelectAll && selection.onSelectAll != null;
    return [
      ActionMenuButton(
        semanticLabel: 'More',
        actions: () => [
          if (canSelectAll)
            SheetAction(
              key: _selectAllKey,
              label: selection.allSelected ? 'Select none' : 'Select all',
              icon: AppIconType.check,
            ),
          ...selection.contextActions.indexed.map(
            (e) => canSelectAll && e.$1 == 0 && !e.$2.separatorBefore
                ? SheetAction(
                    key: e.$2.key,
                    label: e.$2.label,
                    icon: e.$2.icon,
                    destructive: e.$2.destructive,
                    selected: e.$2.selected,
                    separatorBefore: true,
                  )
                : e.$2,
          ),
        ],
        onSelected: (key) {
          if (key != _selectAllKey) return selection.onAction(key);
          if (selection.allSelected) {
            selection.onCancel();
          } else {
            selection.onSelectAll!();
          }
        },
        builder: (context, open) => HeaderIconButton(icon: AppIconType.more, label: 'More', onTap: open),
      ),
    ];
  }

  static void _scrollToTop(BuildContext context) {
    final controller = PrimaryScrollController.maybeOf(context);
    if (controller == null) return;
    for (final position in [...controller.positions]) {
      unawaited(position.animateTo(0, duration: const Duration(milliseconds: 300), curve: Curves.easeOutCubic));
    }
  }

  Widget _band() => ClipRect(
    child: BackdropFilter(
      filter: ImageFilter.blur(sigmaX: 20, sigmaY: 20),
      child: DecoratedBox(
        decoration: BoxDecoration(
          color: AppColors.void_.withValues(alpha: 0.7),
          border: Border(bottom: BorderSide(color: AppColors.hairline, width: 0.5)),
        ),
      ),
    ),
  );

  Widget _ios(BuildContext context, Widget row) {
    final top = MediaQuery.paddingOf(context).top;
    return SizedBox(
      height: top + _iosHeight,
      child: Stack(
        fit: StackFit.expand,
        children: [
          Builder(
            builder: (context) => GestureDetector(onTap: () => _scrollToTop(context), child: _band()),
          ),
          Padding(padding: EdgeInsets.fromLTRB(AppSpacing.lg, top, AppSpacing.lg, AppSpacing.sm), child: row),
        ],
      ),
    );
  }

  Widget _mac(Widget row) => SizedBox(
    height: MacTitleBarInset.inlineHeight,
    child: Stack(
      fit: StackFit.expand,
      children: [
        _band(),
        const WindowDragArea(),
        Padding(
          padding: const EdgeInsets.symmetric(horizontal: AppSpacing.lg),
          child: row,
        ),
      ],
    ),
  );
}

/// Escape on a desktop screen: it cancels the selection when there is one, otherwise it goes
/// back, otherwise it is swallowed so macOS doesn't beep. It only listens while its screen is the one on top (not under a dialog or menu), and
/// leaves the key alone while a text field has focus, which uses it itself.
class _EscapeKey extends StatefulWidget {
  final VoidCallback? onBack;
  final VoidCallback? onCancel;
  final Widget child;

  const _EscapeKey({required this.onBack, required this.onCancel, required this.child});

  @override
  State<_EscapeKey> createState() => _EscapeKeyState();
}

class _EscapeKeyState extends State<_EscapeKey> {
  @override
  void initState() {
    super.initState();
    if (AppPlatform.isDesktop) HardwareKeyboard.instance.addHandler(_onKey);
  }

  @override
  void dispose() {
    if (AppPlatform.isDesktop) HardwareKeyboard.instance.removeHandler(_onKey);
    super.dispose();
  }

  bool _typing() {
    final focus = FocusManager.instance.primaryFocus;
    var editing = false;
    focus?.context?.visitAncestorElements((element) {
      if (element.widget is EditableText) editing = true;
      return !editing;
    });
    return editing || focus?.context?.widget is EditableText;
  }

  bool _onKey(KeyEvent event) {
    if (event is! KeyDownEvent || event.logicalKey != LogicalKeyboardKey.escape || !mounted) {
      return false;
    }
    if (ModalRoute.of(context)?.isCurrent == false || _typing()) return false;
    (widget.onCancel ?? widget.onBack)?.call();
    return true;
  }

  @override
  Widget build(BuildContext context) => widget.child;
}

/// A leading control, a title centred on the whole bar, and trailing controls. The title gets
/// the width left once both sides are the same width, so it stays centred whatever either holds.
class _CenteredBar extends StatelessWidget {
  final Widget leading;
  final Widget title;
  final Widget trailing;

  const _CenteredBar({required this.leading, required this.title, required this.trailing});

  @override
  Widget build(BuildContext context) => CustomMultiChildLayout(
    delegate: _CenteredBarDelegate(),
    children: [
      LayoutId(id: 0, child: leading),
      LayoutId(id: 1, child: title),
      LayoutId(id: 2, child: trailing),
    ],
  );
}

class _CenteredBarDelegate extends MultiChildLayoutDelegate {
  @override
  Size getSize(BoxConstraints constraints) =>
      Size(constraints.maxWidth, constraints.constrainHeight(AppDimens.headerControl));

  @override
  void performLayout(Size size) {
    final loose = BoxConstraints.loose(size);
    final leading = layoutChild(0, loose);
    final trailing = layoutChild(2, loose);
    final side = leading.width > trailing.width ? leading.width : trailing.width;
    final gap = side == 0 ? 0.0 : AppSpacing.sm;
    final room = (size.width - 2 * (side + gap)).clamp(0.0, size.width);
    final title = layoutChild(1, BoxConstraints(maxWidth: room, maxHeight: size.height));
    positionChild(0, Offset(0, (size.height - leading.height) / 2));
    positionChild(2, Offset(size.width - trailing.width, (size.height - trailing.height) / 2));
    positionChild(1, Offset((size.width - title.width) / 2, (size.height - title.height) / 2));
  }

  @override
  bool shouldRelayout(covariant MultiChildLayoutDelegate oldDelegate) => false;
}
