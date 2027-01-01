import 'package:flutter/widgets.dart';

import '../app/photos_model.dart';
import '../src/rust/api/bunkerli.dart';
import '../theme/app_colors.dart';
import '../theme/app_icons.dart';
import '../theme/app_platform.dart';
import 'anchored_menu.dart';
import 'mac_icon_button.dart';
import 'sheets.dart';

/// A grid's zoom as the first row of its header's ⋯ menu on the phone: Zoom out (smaller photos,
/// more per row) and Zoom in, each disabled at its end of the five steps. The menu stays open.
class ZoomRow extends StatelessWidget {
  const ZoomRow({super.key, required this.model, required this.grid});

  static const range = (min: -2, max: 2);

  final PhotosModel model;
  final GridKind grid;

  @override
  Widget build(BuildContext context) => ListenableBuilder(
    listenable: model,
    builder: (context, _) {
      final zoom = model.zoom(grid);
      return Row(
        children: [
          _button('Zoom out', AppIconType.minus, zoom > range.min ? () => model.setZoom(grid, zoom - 1) : null),
          Container(width: 0.5, color: AppColors.hairline),
          _button('Zoom in', AppIconType.plus, zoom < range.max ? () => model.setZoom(grid, zoom + 1) : null),
        ],
      );
    },
  );

  Widget _button(String label, AppIconType icon, VoidCallback? onTap) => Expanded(
    child: Semantics(
      button: true,
      enabled: onTap != null,
      label: label,
      child: GestureDetector(
        behavior: HitTestBehavior.opaque,
        onTap: onTap,
        child: Center(child: AppIcon(icon, size: 20, color: onTap == null ? AppColors.inkFaint : AppColors.paper)),
      ),
    ),
  );
}

/// A grid's header actions for its zoom: on the phone one ⋯ menu with [ZoomRow] first and then
/// [actions]; on desktop Zoom out and Zoom in as header buttons (and [actions] in a ⋯ menu).
List<Widget> zoomActions(
  PhotosModel model,
  GridKind grid, {
  List<SheetAction> Function()? actions,
  ValueChanged<String>? onSelected,
}) {
  final menu = ActionMenuButton(
    semanticLabel: 'More',
    header: AppPlatform.isDesktop ? null : ZoomRow(model: model, grid: grid),
    actions: actions ?? () => const [],
    onSelected: onSelected ?? (_) {},
    builder: (context, open) => HeaderIconAction(icon: AppIconType.more, label: 'More', onTap: open),
  );
  if (!AppPlatform.isDesktop) return [menu];
  final zoom = model.zoom(grid);
  return [
    HeaderIconAction(
      icon: AppIconType.minus,
      label: 'Zoom out',
      onTap: zoom > ZoomRow.range.min ? () => model.setZoom(grid, zoom - 1) : null,
    ),
    HeaderIconAction(
      icon: AppIconType.plus,
      label: 'Zoom in',
      onTap: zoom < ZoomRow.range.max ? () => model.setZoom(grid, zoom + 1) : null,
    ),
    if (actions != null) menu,
  ];
}
