import 'dart:math' as math;
import 'dart:typed_data';
import 'dart:ui' as ui;

import 'package:flutter/material.dart' show Tooltip;
import 'package:flutter/widgets.dart';

import '../app/originals.dart';
import '../app/photos_model.dart';
import '../src/rust/api/bunkerli.dart';
import '../theme/app_colors.dart';
import '../theme/app_dimens.dart';
import '../theme/app_icons.dart';
import '../theme/app_text.dart';
import '../ui/formats.dart';
import '../widgets/app_header.dart';
import '../widgets/app_screen.dart';
import '../widgets/mac_icon_button.dart';
import '../widgets/message_state.dart';
import '../widgets/settings_layout.dart';

const _modes = ['Side by side', 'Flip', 'Difference', 'Signed', 'SSIM', 'Spectrum', 'Noise'];
const _modeTips = [
  'Show both photos next to each other, zooming together',
  'Tap the photo to switch between them',
  'Show where the photos differ',
  'Show which photo is brighter where: red for A, blue for B',
  'Show where the structure differs (structural similarity)',
  'Show how much fine detail each photo has (frequency spectrum)',
  'Show where each photo is noisy',
];
const _gainModes = {2, 3, 4, 6};
const _gains = [1, 4, 16];
const _viewNames = {2: 'diff', 3: 'signed', 4: 'ssim', 5: 'spectrum', 6: 'noise'};

const _heatStops = [Color(0xFF000000), Color(0xFF141EC8), Color(0xFFBE28BE), Color(0xFFFA8C1E), Color(0xFFFFF050)];
const _signedPositive = [Color(0xFF000000), Color(0xFFE62828), Color(0xFFFFD75A)];
const _signedNegative = [Color(0xFF000000), Color(0xFF285AEB), Color(0xFF5AE1FF)];

/// Two photos of a group, drawn from their originals so compression shows: side by side with one
/// shared zoom and pan, flipped between with a tap, or as a map of where they differ, with what is
/// stored about each and how far apart they are.
class CompareScreen extends StatefulWidget {
  const CompareScreen({super.key, required this.model, required this.keys});

  final PhotosModel model;
  final List<String> keys;

  @override
  State<CompareScreen> createState() => _CompareScreenState();
}

class _CompareScreenState extends State<CompareScreen> {
  late final List<String> _names = [for (final key in widget.keys) widget.model.app?.photoByKey(key: key)?.name ?? key];
  int _a = 0;
  int _b = 1;
  int _mode = 0;
  int _gain = 1;
  bool _showB = false;
  final _zoom = TransformationController();
  final _pictures = <String, LoadedPicture>{};
  PictureComparison? _comparison;
  ComparedPictureInfo? _infoA;
  ComparedPictureInfo? _infoB;
  ComparedDifferenceInfo? _difference;
  Float64List? _fineShares;
  final _views = <String, List<ui.Image>>{};
  final _computing = <String>{};
  bool _failed = false;
  int _generation = 0;
  final _requests = <OriginalRequest>[];

  List<String> get keys => widget.keys;

  String? get _viewKey {
    final name = _viewNames[_mode];
    if (name == null) return null;
    return const {'diff', 'signed', 'ssim', 'noise'}.contains(name) ? '$name:$_gain' : name;
  }

  @override
  void initState() {
    super.initState();
    _load();
  }

  @override
  void dispose() {
    _generation++;
    for (final r in _requests) {
      r.cancel();
    }
    _zoom.dispose();
    super.dispose();
  }

  void _resetZoom() => _zoom.value = Matrix4.identity();

  void _pick({int? a, int? b}) {
    var na = a ?? _a, nb = b ?? _b;
    if (na == nb) {
      if (a != null) {
        nb = _a;
      } else {
        na = _b;
      }
    }
    setState(() {
      _a = na;
      _b = nb;
    });
    _resetZoom();
    _load();
  }

  void _setMode(int index) {
    setState(() => _mode = index);
    _ensureView();
  }

  void _setGain(int index) {
    setState(() => _gain = _gains[index]);
    _ensureView();
  }

  Future<String?> _originalFile(PhotosApp app, String key) async {
    final held = _pictures[key]?.path;
    if (held != null) return held;
    final request = OriginalRequest(app, key);
    _requests.add(request);
    final path = await request.path;
    _requests.remove(request);
    return path;
  }

  Future<void> _load() async {
    final run = ++_generation;
    setState(() {
      _failed = false;
      _comparison = null;
      _difference = null;
      _fineShares = null;
      _views.clear();
      _computing.clear();
    });
    final app = widget.model.app;
    if (app == null) return;
    final ka = keys[_a], kb = keys[_b];
    for (final key in [ka, kb]) {
      if (_pictures[key] != null) continue;
      final path = await _originalFile(app, key);
      if (!mounted || run != _generation) return;
      final decoded = path == null ? null : await decodePicture(path);
      if (!mounted || run != _generation) return;
      if (decoded == null) {
        setState(() => _failed = true);
        return;
      }
      _pictures[key] = decoded;
    }
    final pa = _pictures[ka]!, pb = _pictures[kb]!;
    try {
      final comparison = await PictureComparison.newInstance(
        aPath: pa.path,
        aRgba: pa.rgba,
        aWidth: pa.width,
        aHeight: pa.height,
        bPath: pb.path,
        bRgba: pb.rgba,
        bWidth: pb.width,
        bHeight: pb.height,
      );
      final infoA = await comparison.pictureA();
      final infoB = await comparison.pictureB();
      final difference = await comparison.difference();
      if (!mounted || run != _generation) return;
      setState(() {
        _comparison = comparison;
        _infoA = infoA;
        _infoB = infoB;
        _difference = difference;
      });
      _ensureView();
    } catch (_) {
      if (mounted && run == _generation) setState(() => _failed = true);
    }
  }

  /// Works out the picture the current mode shows, once per pair and gain.
  Future<void> _ensureView() async {
    final key = _viewKey, comparison = _comparison, name = _viewNames[_mode];
    if (key == null || comparison == null || name == null || _views.containsKey(key) || !_computing.add(key)) return;
    final run = _generation;
    final maps = await comparison.view(mode: name, gain: _gain);
    final images = [for (final m in maps) await imageFromRgba(m.rgba, m.width, m.height)];
    final fine = name == 'spectrum' ? await comparison.fineShares() : null;
    _computing.remove(key);
    if (!mounted || run != _generation) return;
    setState(() {
      _views[key] = images;
      if (fine != null) _fineShares = fine;
    });
  }

  @override
  Widget build(BuildContext context) {
    return AppScreen(
      header: AppHeader(
        title: 'Compare',
        onBack: AppHeader.popOf(context),
        baseContextActions: [HeaderIconAction(icon: AppIconType.refresh, label: 'Reset zoom', onTap: _resetZoom)],
      ),
      body: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          _controls(),
          if (_mode >= 2) _legend(),
          if (keys.length > 2) _picker(),
          Expanded(child: _viewer()),
          _facts(),
        ],
      ),
    );
  }

  Widget _controls() => Padding(
    padding: const EdgeInsets.symmetric(horizontal: AppSpacing.lg, vertical: AppSpacing.sm),
    child: Row(
      children: [
        Expanded(
          child: SingleChildScrollView(
            scrollDirection: Axis.horizontal,
            child: _FlatSegments(labels: _modes, index: _mode, tips: _modeTips, onChanged: _setMode),
          ),
        ),
        if (_gainModes.contains(_mode)) ...[
          const SizedBox(width: AppSpacing.md),
          _FlatSegments(
            labels: [for (final g in _gains) '$g×'],
            index: math.max(0, _gains.indexOf(_gain)),
            tips: [for (final g in _gains) 'Make differences $g times stronger'],
            onChanged: _setGain,
          ),
        ],
      ],
    ),
  );

  Widget _picker() => Padding(
    padding: const EdgeInsets.fromLTRB(AppSpacing.lg, 0, AppSpacing.lg, AppSpacing.sm),
    child: Row(
      children: [
        Expanded(child: _choice('A', _a, (i) => _pick(a: i))),
        const SizedBox(width: AppSpacing.md),
        Expanded(child: _choice('B', _b, (i) => _pick(b: i))),
      ],
    ),
  );

  Widget _choice(String label, int current, ValueChanged<int> pick) => Row(
    children: [
      Text(label, style: AppText.data(color: AppColors.inkFaint)),
      const SizedBox(width: AppSpacing.sm),
      Expanded(
        child: SingleChildScrollView(
          scrollDirection: Axis.horizontal,
          child: _FlatSegments(
            labels: [for (var i = 0; i < keys.length; i++) '${i + 1}'],
            index: current,
            tips: _names,
            onChanged: pick,
          ),
        ),
      ),
    ],
  );

  String _number(double value, [int places = 1]) =>
      value == value.roundToDouble() ? '${value.toInt()}' : value.toStringAsFixed(places);

  Widget _legend() {
    final gain = _gain.toDouble();
    final last = _heatStops.length - 1;
    final List<Color> colors;
    final List<String> labels;
    final String caption;
    switch (_mode) {
      case 3:
        colors = [
          _signedNegative[2],
          _signedNegative[1],
          const Color(0xFF000000),
          _signedPositive[1],
          _signedPositive[2],
        ];
        labels = ['B +${_number(64 / gain)}', '', '0', '', 'A +${_number(64 / gain)}'];
        caption = 'Brightness levels, of 255, by which A (red) or B (blue) is brighter';
      case 4:
        colors = _heatStops;
        labels = [for (var i = 0; i <= last; i++) (i * 16 / gain / 255).toStringAsFixed(3) + (i == last ? '+' : '')];
        caption = '1 − SSIM per 8×8 window: 0 is the same structure';
      case 5:
        colors = _heatStops;
        labels = ['less', '', '', '', 'more'];
        caption = 'Detail by scale: coarse in the middle, fine at the edges; both on one scale';
      case 6:
        colors = _heatStops;
        labels = [for (var i = 0; i <= last; i++) _number(i / gain, 2) + (i == last ? '+' : '')];
        caption = 'Estimated noise (σ, in levels of 255) per 16×16 block';
      default:
        colors = _heatStops;
        labels = [for (var i = 0; i <= last; i++) _number(i * 16 / gain) + (i == last ? '+' : '')];
        caption = 'Brightness levels changed, out of 255';
    }
    final faint = AppText.data(color: AppColors.inkFaint);
    return Semantics(
      label: 'Colour key: $caption, from ${labels.first} to ${labels.last}',
      excludeSemantics: true,
      child: Padding(
        padding: const EdgeInsets.fromLTRB(AppSpacing.lg, 0, AppSpacing.lg, AppSpacing.sm),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Container(
              height: 8,
              decoration: BoxDecoration(
                borderRadius: BorderRadius.circular(2),
                gradient: LinearGradient(colors: colors),
              ),
            ),
            const SizedBox(height: 2),
            Row(
              mainAxisAlignment: MainAxisAlignment.spaceBetween,
              children: [for (final l in labels) Text(l, style: faint)],
            ),
            Text(caption, style: faint),
          ],
        ),
      ),
    );
  }

  Widget _viewer() {
    final pa = _pictures[keys[_a]], pb = _pictures[keys[_b]];
    if (_failed) return const MessageState("Couldn't load the photos");
    if (pa == null || pb == null || _difference == null) return const SizedBox.shrink();
    final labelA = 'A · ${_names[_a]}', labelB = 'B · ${_names[_b]}';
    switch (_mode) {
      case 0:
        return _sideBySide(pa.image, pb.image, labelA, labelB);
      case 1:
        return GestureDetector(
          onTap: () => setState(() => _showB = !_showB),
          child: _pane(_showB ? pb.image : pa.image, _showB ? labelB : labelA),
        );
      default:
        final key = _viewKey;
        final images = key == null ? null : _views[key];
        if (images == null) return const SizedBox.shrink();
        if (images.length == 2) return _sideBySide(images[0], images[1], labelA, labelB);
        if (images.isNotEmpty) return _pane(images.first, _modes[_mode]);
        return MessageState(_mode == 4 ? 'The photos are too small for this view' : 'Nothing to show');
    }
  }

  Widget _sideBySide(ui.Image a, ui.Image b, String labelA, String labelB) => Row(
    crossAxisAlignment: CrossAxisAlignment.stretch,
    children: [
      Expanded(child: _pane(a, labelA)),
      Container(width: 0.5, color: AppColors.hairline),
      Expanded(child: _pane(b, labelB)),
    ],
  );

  /// A picture that zooms (pinch, up to 16×) and pans together with its sibling pane.
  Widget _pane(ui.Image image, String label) => ClipRect(
    child: Stack(
      fit: StackFit.expand,
      children: [
        InteractiveViewer(
          transformationController: _zoom,
          minScale: 1,
          maxScale: 16,
          child: SizedBox.expand(
            child: RawImage(image: image, fit: BoxFit.contain, filterQuality: FilterQuality.medium),
          ),
        ),
        Positioned(
          left: AppSpacing.sm,
          top: AppSpacing.sm,
          child: IgnorePointer(
            child: Container(
              padding: const EdgeInsets.symmetric(horizontal: AppSpacing.sm, vertical: 2),
              decoration: BoxDecoration(
                color: const Color(0x99000000),
                borderRadius: BorderRadius.circular(AppRadius.s),
              ),
              child: Text(label, style: AppText.data(color: const Color(0xFFFFFFFF))),
            ),
          ),
        ),
      ],
    ),
  );

  Widget _facts() {
    final a = _infoA, b = _infoB;
    if (a == null || b == null) return const SizedBox.shrink();
    final difference = _difference;
    return ConstrainedBox(
      constraints: const BoxConstraints(maxHeight: 230),
      child: SingleChildScrollView(
        padding: const EdgeInsets.symmetric(horizontal: AppSpacing.lg, vertical: AppSpacing.sm),
        child: ItemGroup('Compared', [
          _factRow('A', _names[_a], a),
          _factRow('B', _names[_b], b),
          _noiseRow(a, b),
          if (difference != null) _differenceRow(difference),
        ]),
      ),
    );
  }

  Widget _block(String title, List<String> lines) => Padding(
    padding: const EdgeInsets.symmetric(vertical: AppSpacing.sm),
    child: Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Text(title, style: AppText.row(), maxLines: 1, overflow: TextOverflow.ellipsis),
        for (final line in lines) Text(line, style: AppText.data(color: AppColors.inkFaint)),
      ],
    ),
  );

  Widget _factRow(String label, String name, ComparedPictureInfo p) {
    final quality = p.jpegQuality;
    final facts = [
      '${p.width} × ${p.height}',
      formatBytes(p.fileBytes),
      '${p.bitsPerPixel.toStringAsFixed(2)} bits per pixel',
      if (quality != null) 'JPEG quality about $quality',
    ];
    final measured = [
      'noise ${p.noise.toStringAsFixed(2)}',
      'blockiness ${p.blockiness.toStringAsFixed(3)}',
      'detail ${p.detail.toStringAsFixed(0)}',
    ];
    return _block('$label · $name', [facts.join(' · '), measured.join(' · ')]);
  }

  Widget _noiseRow(ComparedPictureInfo a, ComparedPictureInfo b) {
    String which(double x, double y, String what) {
      final ratio = x > y ? x / y : y / x;
      if (y <= 0 || x <= 0 || ratio < 1.05) return 'About the same $what';
      return '${x > y ? 'A' : 'B'} has more $what (${x.toStringAsFixed(2)} against ${y.toStringAsFixed(2)})';
    }

    final fine = _fineShares;
    return _block('Noisier', [
      which(a.noise, b.noise, 'noise'),
      which(a.blockiness - 1, b.blockiness - 1, 'visible block grid'),
      if (fine != null && fine.length >= 2)
        'Energy in the finest detail: A ${(fine[0] * 100).toStringAsFixed(1)}%, B ${(fine[1] * 100).toStringAsFixed(1)}%',
    ]);
  }

  Widget _differenceRow(ComparedDifferenceInfo d) {
    final ssim = d.ssimMean;
    final facts = [
      'Average difference ${d.meanDifference.toStringAsFixed(2)} of 255',
      '${(d.changedShare * 100).toStringAsFixed(1)}% of pixels differ by more than ${d.changedThreshold}',
      d.psnr.isInfinite ? 'identical' : 'PSNR ${d.psnr.toStringAsFixed(1)} dB',
      if (ssim != null) 'SSIM ${ssim.toStringAsFixed(4)}',
      if (d.resampled) 'B was resized to match A',
    ];
    return _block('Difference', [facts.join(' · ')]);
  }
}

/// A flat segmented control: one soft container, the chosen segment tinted, no outlines.
class _FlatSegments extends StatelessWidget {
  const _FlatSegments({required this.labels, required this.index, required this.onChanged, this.tips});

  final List<String> labels;
  final int index;
  final List<String>? tips;
  final ValueChanged<int> onChanged;

  @override
  Widget build(BuildContext context) => Container(
    padding: const EdgeInsets.all(2),
    decoration: BoxDecoration(color: AppColors.hairline, borderRadius: BorderRadius.circular(AppRadius.s)),
    child: Row(
      mainAxisSize: MainAxisSize.min,
      children: [
        for (final (i, label) in labels.indexed)
          Tooltip(
            message: tips?[i] ?? label,
            excludeFromSemantics: true,
            child: Semantics(
              button: true,
              selected: i == index,
              label: tips?[i] ?? label,
              excludeSemantics: true,
              child: GestureDetector(
                behavior: HitTestBehavior.opaque,
                onTap: () => onChanged(i),
                child: Container(
                  constraints: const BoxConstraints(minHeight: 28),
                  padding: const EdgeInsets.symmetric(horizontal: AppSpacing.md, vertical: AppSpacing.xs),
                  decoration: BoxDecoration(
                    color: i == index ? AppColors.cipherDim : null,
                    borderRadius: BorderRadius.circular(AppRadius.s - 2),
                  ),
                  alignment: Alignment.center,
                  child: Text(
                    label,
                    maxLines: 1,
                    style: AppText.row(color: i == index ? AppColors.cipher : AppColors.inkDim),
                  ),
                ),
              ),
            ),
          ),
      ],
    ),
  );
}
