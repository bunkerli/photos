import 'package:flutter/widgets.dart';

import '../app/photos_model.dart';
import '../src/rust/api/bunkerli.dart';
import '../theme/app_colors.dart';
import '../theme/app_dimens.dart';
import '../theme/app_text.dart';
import '../ui/formats.dart';
import '../widgets/item_group.dart';
import '../widgets/pill_button.dart';
import 'sync_screen.dart' show formatClockAndDate;

/// The Sync screen's Conflicts group in Photos: one row per photo two devices changed apart,
/// with every detail that clashed (features.md "Conflicting edits of a photo's details"). Read
/// from the core's `photo_conflicts` projection while the screen is shown; nothing is listed when
/// there are none.
class PhotoConflictsGroup extends StatefulWidget {
  const PhotoConflictsGroup({super.key, required this.model});

  final PhotosModel model;

  @override
  State<PhotoConflictsGroup> createState() => _PhotoConflictsGroupState();
}

class _PhotoConflictsGroupState extends State<PhotoConflictsGroup> {
  PhotosApp? _watched;
  List<PhotoConflictInfo> _conflicts = const [];
  bool _reading = false;
  bool _again = false;

  @override
  void initState() {
    super.initState();
    final app = widget.model.app;
    if (app == null) return;
    _watched = app;
    app.watchPhotoConflicts(
      listenerChanged: () {
        if (mounted) _read();
      },
    );
    _read();
  }

  @override
  void dispose() {
    _watched?.unwatchPhotoConflicts();
    super.dispose();
  }

  Future<void> _read() async {
    final app = _watched;
    if (app == null) return;
    if (_reading) {
      _again = true;
      return;
    }
    _reading = true;
    try {
      do {
        _again = false;
        final read = await app.photoConflicts();
        if (!mounted) return;
        if (!_same(read)) setState(() => _conflicts = read);
      } while (_again && mounted);
    } catch (_) {
    } finally {
      _reading = false;
    }
  }

  bool _same(List<PhotoConflictInfo> read) {
    if (read.length != _conflicts.length) return false;
    for (var i = 0; i < read.length; i++) {
      if (read[i] != _conflicts[i]) return false;
    }
    return true;
  }

  Future<void> _keep(PhotoConflictInfo conflict, PhotoConflictDetailInfo detail, PhotoConflictValueInfo value) async {
    final app = _watched;
    if (app == null) return;
    try {
      await app.resolvePhotoConflict(
        library_: conflict.library_,
        id: conflict.id,
        field: detail.field,
        value: value.value,
        seen: [for (final v in detail.values) v.value],
      );
    } catch (_) {
      widget.model.session.showToast("Couldn't keep that version");
    }
  }

  @override
  Widget build(BuildContext context) {
    if (_conflicts.isEmpty) return const SizedBox.shrink();
    return Padding(
      padding: const EdgeInsets.only(bottom: AppSpacing.xxl),
      child: ItemGroup('Conflicts', [
        for (final c in _conflicts)
          _ConflictRow(
            key: ValueKey('${c.library_.join('/')}\u0000${c.id}'),
            conflict: c,
            onKeep: (detail, value) => _keep(c, detail, value),
          ),
      ]),
    );
  }
}

class _ConflictRow extends StatelessWidget {
  const _ConflictRow({super.key, required this.conflict, required this.onKeep});

  final PhotoConflictInfo conflict;
  final void Function(PhotoConflictDetailInfo, PhotoConflictValueInfo) onKeep;

  String get _title {
    final taken = conflict.capturedMs;
    if (taken != null) return 'Photo from ${takenLabel(taken.toInt())}';
    return conflict.name ?? 'Photo';
  }

  @override
  Widget build(BuildContext context) => Padding(
    padding: const EdgeInsets.symmetric(vertical: AppSpacing.md),
    child: Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Text(_title, style: AppText.row(), maxLines: 1, overflow: TextOverflow.ellipsis),
        const SizedBox(height: 2),
        Text(
          conflict.details.map((d) => _detailName(d.field)).join(', '),
          style: AppText.caption(color: AppColors.inkDim),
          maxLines: 1,
          overflow: TextOverflow.ellipsis,
        ),
        for (final detail in conflict.details) ...[
          const SizedBox(height: AppSpacing.md),
          Text(_detailName(detail.field), style: AppText.caption(color: AppColors.inkFaint)),
          for (final value in detail.values)
            Padding(
              padding: const EdgeInsets.only(top: AppSpacing.xs),
              child: Row(
                children: [
                  Expanded(
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: [
                        Text(_label(detail.field, value), style: AppText.caption(), maxLines: 2),
                        const SizedBox(height: 2),
                        Text(_when(value), style: AppText.caption(color: AppColors.inkDim), maxLines: 1),
                      ],
                    ),
                  ),
                  const SizedBox(width: AppSpacing.md),
                  PillButton(label: 'Keep', kind: PillButtonKind.tertiary, onPressed: () => onKeep(detail, value)),
                ],
              ),
            ),
        ],
      ],
    ),
  );
}

String _detailName(String field) => switch (field) {
  'loc' => 'Location',
  'stack' => 'Stack',
  'description' => 'Description',
  'rating' => 'Rating',
  'tags' => 'Tags',
  'rotation' => 'Rotation',
  'image' => 'Image',
  'sidecar' => 'Details file',
  _ => field,
};

String _label(String field, PhotoConflictValueInfo v) => switch (field) {
  'image' || 'sidecar' => formatBytes(v.size?.toInt()),
  'stack' => v.value == 'null' ? 'Not in a stack' : 'In a stack',
  'loc' => coordinatesLabel(v.latitude, v.longitude) ?? 'No location',
  _ => v.label ?? 'None',
};

String _when(PhotoConflictValueInfo v) {
  final at = v.at == null ? 'No date' : formatClockAndDate(v.at!.toInt());
  return v.shown ? 'Shown · $at' : at;
}
