import 'package:flutter/material.dart' show SelectableText;
import 'package:flutter/widgets.dart';

import '../src/rust/api/bunkerli.dart';
import '../theme/app_colors.dart';
import '../theme/app_dimens.dart';
import '../theme/app_text.dart';
import '../ui/formats.dart';

/// The photo's details: name, when it was taken, size, where, and what its sidecar says.
class DetailsCard extends StatelessWidget {
  const DetailsCard({super.key, required this.photo, required this.details});

  final PhotoInfo photo;
  final PhotoDetails? details;

  @override
  Widget build(BuildContext context) {
    final d = details;
    final coordinates = coordinatesLabel(photo.latitude, photo.longitude);
    return Container(
      width: 320,
      padding: const EdgeInsets.all(14),
      decoration: BoxDecoration(
        color: AppColors.raised,
        borderRadius: BorderRadius.circular(AppRadius.l),
        border: Border.all(color: AppColors.hairlineStrong),
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        mainAxisSize: MainAxisSize.min,
        spacing: 4,
        children: [
          _row('Name', d?.name ?? photo.name),
          _row('Taken', takenLabel(photo.wallMs)),
          _row('Size', photo.size == null ? '—' : formatBytes(photo.size)),
          if (coordinates != null) _row('Location', coordinates),
          if (photo.hasMeta && d != null) ...[
            if (d.description case final v?) _row('About', v),
            if (d.place case final v?) _row('Place', v),
            if (d.camera case final v?) _row('Camera', v),
            if (d.tags.isNotEmpty) _row('Tags', d.tags.join(', ')),
          ],
        ],
      ),
    );
  }

  Widget _row(String label, String value) => Row(
    crossAxisAlignment: CrossAxisAlignment.start,
    children: [
      SizedBox(
        width: 76,
        child: Text(label, style: AppText.data(color: AppColors.inkDim)),
      ),
      Expanded(child: SelectableText(value, style: AppText.data())),
    ],
  );
}
