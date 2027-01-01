import 'dart:ui' as ui;

import 'package:flutter/widgets.dart';

import '../app/originals.dart';
import '../app/photos_model.dart';
import '../grid/key_thumb.dart';
import '../src/rust/api/bunkerli.dart';
import '../theme/app_colors.dart';
import '../theme/app_dimens.dart';
import '../theme/app_text.dart';
import '../widgets/app_header.dart';
import '../widgets/app_screen.dart';
import '../widgets/pill_button.dart';
import 'duplicates_screen.dart';

enum _Measure { loading, loaded, failed }

/// The phone's review of a group: a pager over its photos, drawn from their originals, each with
/// its facts and why it loses to the photo kept, and a bar pinned under them: `Keep this one` /
/// `Merge and delete others` (similar: `Make cover` / `Stack N`). Opening it fetches and decodes
/// the originals and has the core measure them, which can change the photo the core keeps (and
/// the group's key); leaving it cancels that.
class DuplicateReviewScreen extends StatefulWidget {
  const DuplicateReviewScreen({super.key, required this.model, required this.groupKey, required this.actions});

  final PhotosModel model;
  final String groupKey;
  final DuplicateActions actions;

  @override
  State<DuplicateReviewScreen> createState() => _DuplicateReviewScreenState();
}

class _DuplicateReviewScreenState extends State<DuplicateReviewScreen> {
  String? _page;
  final _originals = <String, ui.Image>{};
  _Measure _measure = _Measure.loading;
  DuplicateGroupRow? _measured;
  bool _acting = false;
  bool _gone = false;
  OriginalRequest? _request;
  PageController? _pager;

  DuplicateActions get actions => widget.actions;

  DuplicateGroupRow? get _row {
    final measured = _measured;
    if (measured != null) return actions.row(measured.id) ?? measured;
    return actions.row(widget.groupKey);
  }

  @override
  void initState() {
    super.initState();
    actions.revision.addListener(_changed);
    _run();
  }

  @override
  void dispose() {
    _gone = true;
    _request?.cancel();
    actions.revision.removeListener(_changed);
    _pager?.dispose();
    super.dispose();
  }

  void _changed() {
    if (mounted) setState(() {});
  }

  /// Fetches and decodes each original (showing it as it arrives), then has the core measure them
  /// all and rank the group again.
  Future<void> _run() async {
    final app = widget.model.app;
    final start = actions.row(widget.groupKey);
    if (app == null || start == null) {
      setState(() => _measure = _Measure.failed);
      return;
    }
    final pictures = <DuplicatePicture>[];
    for (final member in start.group.members) {
      final key = member.photo.key;
      final request = _request = OriginalRequest(app, key);
      final path = await request.path;
      if (_gone) return;
      final full = path == null ? null : await decodeFile(path);
      final shown = path == null ? null : await decodeFile(path, maxSide: 1600, pixels: false);
      if (_gone) return;
      if (full == null || shown == null) {
        setState(() => _measure = _Measure.failed);
        return;
      }
      setState(() => _originals[key] = shown.$1);
      pictures.add(DuplicatePicture(key: key, rgba: full.$2!, width: full.$1.width, height: full.$1.height));
      full.$1.dispose();
    }
    try {
      final info = await app.duplicateMeasurePixels(key: start.id, pictures: pictures);
      if (_gone) return;
      final group = info.group;
      setState(() {
        _measured = group == null ? null : DuplicateGroupRow(group);
        _measure = _Measure.loaded;
      });
    } catch (_) {
      if (!_gone) setState(() => _measure = _Measure.failed);
    }
  }

  @override
  Widget build(BuildContext context) {
    final row = _row;
    if (row == null) {
      return AppScreen(
        header: AppHeader(title: 'Duplicates', onBack: AppHeader.popOf(context)),
        body: const SizedBox.shrink(),
      );
    }
    final members = row.group.members;
    final keeper = actions.keeper(row);
    final shown = _page ?? keeper;
    final index = members.indexWhere((m) => m.photo.key == shown);
    final pager = _pager ??= PageController(initialPage: index < 0 ? 0 : index);
    return AppScreen(
      header: AppHeader(
        title: row.title,
        secondaryText: index < 0 ? null : '${index + 1} of ${members.length}',
        onBack: AppHeader.popOf(context),
      ),
      body: Column(
        children: [
          Expanded(
            child: PageView(
              controller: pager,
              onPageChanged: (i) => setState(() => _page = members[i].photo.key),
              children: [
                for (final member in members)
                  _ReviewPage(
                    key: ValueKey(member.photo.key),
                    model: widget.model,
                    row: row,
                    member: member,
                    keeper: keeper,
                    original: _originals[member.photo.key],
                  ),
              ],
            ),
          ),
          _dots(members.length, index),
          _bar(row, keeper, shown),
        ],
      ),
    );
  }

  Widget _dots(int count, int index) => Padding(
    padding: const EdgeInsets.only(bottom: AppSpacing.sm),
    child: ExcludeSemantics(
      child: Row(
        mainAxisAlignment: MainAxisAlignment.center,
        children: [
          for (var i = 0; i < count; i++)
            Container(
              width: 7,
              height: 7,
              margin: const EdgeInsets.symmetric(horizontal: 3),
              decoration: BoxDecoration(
                shape: BoxShape.circle,
                color: i == index ? AppColors.paper : AppColors.inkFaint,
              ),
            ),
        ],
      ),
    ),
  );

  Widget _bar(DuplicateGroupRow row, String keeper, String shown) {
    final n = row.group.members.length;
    String? status;
    switch (_measure) {
      case _Measure.loading:
        status = 'Measuring the originals…';
      case _Measure.failed:
        status = "Couldn't measure the originals";
      case _Measure.loaded:
        final reason = keeper == row.group.members.firstOrNull?.photo.key ? keeperReasonText(row.group) : null;
        if (reason != null) {
          status = (row.kind.merges && row.group.verdict == DuplicateVerdictKind.clear ? 'Kept: ' : '') + reason;
        }
    }
    return Container(
      padding: const EdgeInsets.symmetric(horizontal: AppSpacing.lg, vertical: AppSpacing.md),
      decoration: BoxDecoration(
        color: AppColors.raised,
        border: Border(top: BorderSide(color: AppColors.hairline, width: 0.5)),
      ),
      child: SafeArea(
        top: false,
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            if (status != null)
              Semantics(
                identifier: 'duplicates.review.status',
                child: Text(status, style: AppText.data(color: AppColors.inkFaint)),
              ),
            const SizedBox(height: AppSpacing.sm),
            Row(
              children: [
                PillButton(
                  label: row.kind.merges ? 'Keep this one' : 'Make cover',
                  kind: PillButtonKind.secondary,
                  testId: 'duplicates.review.keep',
                  onPressed: shown != keeper && !_acting ? () => actions.choose(shown, row) : null,
                ),
                const Spacer(),
                PillButton(
                  label: row.kind.merges ? 'Merge and delete others' : 'Stack $n',
                  testId: 'duplicates.review.primary',
                  onPressed: _acting
                      ? null
                      : () async {
                          setState(() => _acting = true);
                          await actions.primary(row, keeper);
                          if (!mounted) return;
                          setState(() => _acting = false);
                          if (actions.row(row.id) == null) Navigator.of(context).maybePop();
                        },
                ),
              ],
            ),
          ],
        ),
      ),
    );
  }
}

/// One photo of the review: its original (its thumbnail until that arrives), the Keep badge when it
/// is the one kept, its facts and, when it is not the core's choice, why it loses.
class _ReviewPage extends StatelessWidget {
  const _ReviewPage({
    super.key,
    required this.model,
    required this.row,
    required this.member,
    required this.keeper,
    required this.original,
  });

  final PhotosModel model;
  final DuplicateGroupRow row;
  final DuplicateMemberInfo member;
  final String keeper;
  final ui.Image? original;

  @override
  Widget build(BuildContext context) {
    final photo = member.photo;
    final app = model.app;
    final why = photo.key != row.group.members.firstOrNull?.photo.key ? loserReasonText(member) : null;
    final original = this.original;
    return Padding(
      padding: const EdgeInsets.symmetric(horizontal: AppSpacing.lg),
      child: Column(
        children: [
          Expanded(
            child: Stack(
              fit: StackFit.expand,
              children: [
                if (original != null)
                  RawImage(image: original, fit: BoxFit.contain)
                else if (app != null)
                  Center(
                    child: AspectRatio(
                      aspectRatio: 1,
                      child: KeyThumb(app: app, photo: photo),
                    ),
                  ),
                if (photo.key == keeper)
                  Positioned(left: 0, top: 0, child: DuplicateBadge(row.kind.merges ? 'Keep' : 'Cover')),
              ],
            ),
          ),
          const SizedBox(height: AppSpacing.md),
          DuplicateFactsText(row.facts[photo.key] ?? const []),
          if (why != null)
            Semantics(
              identifier: 'duplicates.review.why',
              child: Text(why, maxLines: 2, style: AppText.data(color: AppColors.inkFaint)),
            ),
          const SizedBox(height: AppSpacing.xxl),
        ],
      ),
    );
  }
}
