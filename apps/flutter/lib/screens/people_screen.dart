import 'dart:io';
import 'dart:math' as math;

import 'package:flutter/widgets.dart';

import '../app/photos_model.dart';
import '../src/rust/api/bunkerli.dart';
import '../theme/app_colors.dart';
import '../theme/app_dimens.dart';
import '../theme/app_icons.dart';
import '../theme/app_route.dart';
import '../theme/app_text.dart';
import '../widgets/job_refresh.dart';
import '../widgets/zoom_row.dart';
import '../widgets/app_header.dart';
import '../widgets/app_screen.dart';
import '../widgets/app_scrollbar.dart';
import '../widgets/message_state.dart';
import '../widgets/phone_tab_shell.dart';
import '../widgets/pill_button.dart';
import '../widgets/sheets.dart';
import '../models/selection.dart';
import '../widgets/anchored_menu.dart';
import '../widgets/app_dialog.dart';
import '../widgets/mac_icon_button.dart';
import '../widgets/settings_layout.dart';
import '../widgets/number_field.dart';
import '../widgets/select_mark.dart';
import '../widgets/selectable_grid.dart';
import 'photo_list_screen.dart';

const _tileBase = 128.0;
const _gap = 12.0;

String _label(PersonInfo person) => person.named ? person.name ?? '' : 'Unnamed';

/// The consent People asks for before it first looks at faces.
Future<bool> confirmTurnOnPeople(BuildContext context) => showConfirmDialog(
  context,
  title: 'Turn on People?',
  message: "Bunkerli Photos will look for faces in your photos and group them by person. It happens on this device: no photo or face ever leaves the device unencrypted. What it finds is stored as encrypted files in your vault, so your other devices see the same people without repeating the work.\n\nFaces are biometric data, so this stays off until you turn it on. By default it only runs while the device is charging. People settings apply to every device using this vault.",
  confirmLabel: 'Turn on',
);

Future<bool> _edit(PhotosModel model, Future<void> Function(PhotosApp app) work) async {
  final done = await model.runEdit('Could not save changes to people.', (a) async {
    await work(a);
    return true;
  });
  return done == true;
}

/// Asks for a name and gives it to [person]. True when saved.
Future<bool> renamePerson(BuildContext context, PhotosModel model, PersonInfo person) async {
  final name = await showTextPromptDialog(
    context,
    title: 'Name this person',
    confirmLabel: 'Save',
    initialValue: person.name ?? '',
  );
  if (name == null) return false;
  return _edit(model, (a) => a.personRename(id: person.id, name: name));
}

Future<bool> setPeopleHidden(PhotosModel model, List<String> ids, bool hidden) => _edit(model, (a) async {
  for (final id in ids) {
    await a.personSetHidden(id: id, hidden: hidden);
  }
});

/// Merges [chosen] into one person: with one chosen, someone else it is merged with; with several,
/// the one of them that is kept. Asks first. True when merged.
Future<bool> mergePeople(
  BuildContext context,
  PhotosModel model,
  List<PersonInfo> chosen,
  List<PersonInfo> everyone,
) async {
  final first = chosen.firstOrNull;
  if (first == null) return false;
  final ids = {for (final p in chosen) p.id};
  final choices = [
    for (final p in everyone)
      if (p.model == first.model && (chosen.length == 1 ? !ids.contains(p.id) : ids.contains(p.id))) p,
  ];
  if (choices.isEmpty) {
    model.session.showToast('There is nobody else to merge with yet.');
    return false;
  }
  final into = await pickPerson(
    context,
    model,
    choices,
    title: chosen.length == 1 ? 'Merge with' : 'Choose the person to keep',
  );
  if (into == null || !context.mounted) return false;
  final ok = await showConfirmDialog(
    context,
    title: 'Merge ${chosen.length == 1 ? 2 : chosen.length} people?',
    message: 'Their photos will be grouped together. This cannot be undone.',
    confirmLabel: 'Merge',
  );
  if (!ok) return false;
  return _edit(model, (a) async {
    for (final id in ids) {
      if (id != into && !await a.personMerge(from: id, into: into)) throw StateError('merge failed');
    }
  });
}

/// A list of people to pick one from: a face, a name and a count each.
Future<String?> pickPerson(BuildContext context, PhotosModel model, List<PersonInfo> people, {required String title}) =>
    showAppDialog<String>(
      context,
      builder: (context) => AppDialog(
        children: [
          AppDialogTitle(title),
          ConstrainedBox(
            constraints: BoxConstraints(maxHeight: MediaQuery.sizeOf(context).height * 0.5),
            child: ListView(
              shrinkWrap: true,
              children: [
                for (final person in people)
                  InteractiveItem(
                    onTap: () => Navigator.of(context).pop(person.id),
                    child: Padding(
                      padding: const EdgeInsets.symmetric(horizontal: AppSpacing.lg, vertical: AppSpacing.sm),
                      child: Row(
                        children: [
                          FaceAvatar(model: model, person: person, size: 48),
                          const SizedBox(width: AppSpacing.md),
                          Expanded(
                            child: Text(
                              _label(person),
                              style: person.named ? AppText.row() : AppText.body(color: AppColors.inkFaint),
                            ),
                          ),
                          Text('${person.photos}', style: AppText.data(color: AppColors.inkFaint)),
                        ],
                      ),
                    ),
                  ),
              ],
            ),
          ),
          AppDialogPadding(
            child: Align(
              alignment: Alignment.centerRight,
              child: PillButton(
                label: 'Cancel',
                kind: PillButtonKind.secondary,
                onPressed: () => Navigator.of(context).pop(),
              ),
            ),
          ),
        ],
      ),
    );

/// Follows the core's people while a screen that shows them is open: the status, the people and
/// the hidden ones, read again whenever the core says they changed.
class _PeopleReader {
  _PeopleReader(this.model, this.onRead) {
    final app = model.app;
    if (app == null) return;
    _app = app;
    app.watchPeople(listenerChanged: reload);
    app.peopleSync();
    reload();
  }

  final PhotosModel model;
  final VoidCallback onRead;
  PhotosApp? _app;
  PeopleStatusInfo? status;
  List<PersonInfo> people = const [];
  List<PersonInfo> hidden = const [];
  bool _reading = false;
  bool _again = false;
  bool _closed = false;

  Future<void> reload() async {
    final app = _app;
    if (app == null || _closed) return;
    if (_reading) {
      _again = true;
      return;
    }
    _reading = true;
    try {
      final read = (await app.peopleStatus(), await app.people(), await app.hiddenPeople());
      if (_closed) return;
      status = read.$1;
      people = read.$2;
      hidden = read.$3;
      onRead();
    } catch (_) {
    } finally {
      _reading = false;
      if (_again && !_closed) {
        _again = false;
        reload();
      }
    }
  }

  void close() {
    _closed = true;
    _app?.unwatchPeople();
  }
}

/// The People section: who is in this library, the named first, then most photos first. Turned
/// off it explains the feature and asks first.
class PeopleScreen extends StatefulWidget {
  const PeopleScreen({super.key, required this.model});

  final PhotosModel model;

  @override
  State<PeopleScreen> createState() => _PeopleScreenState();
}

class _PeopleScreenState extends State<PeopleScreen> {
  late final _PeopleReader _reader = _PeopleReader(widget.model, () {
    if (mounted) setState(() {});
  });
  bool _hiddenExpanded = false;
  bool _busy = false;
  final _selection = SelectionController();

  PhotosModel get model => widget.model;

  List<PersonInfo> get _shown => [..._reader.people, if (_hiddenExpanded) ..._reader.hidden];

  @override
  void dispose() {
    _reader.close();
    _selection.dispose();
    super.dispose();
  }

  Future<void> _act(Future<bool> Function() work) async {
    if (_busy) return;
    _busy = true;
    if (await work()) _selection.clear();
    _busy = false;
    _reader.reload();
  }

  SelectionContext? _selectionContext() {
    final shown = _shown;
    final chosen = [
      for (final p in shown)
        if (_selection.selected.contains(p.id)) p,
    ];
    final n = chosen.length;
    if (n == 0) return null;
    final canMerge = n == 1 || chosen.every((p) => p.model == chosen.first.model);
    return SelectionContext(
      onCancel: _selection.clear,
      count: n,
      noun: 'person',
      pluralNoun: 'people',
      allSelected: n >= shown.length,
      onSelectAll: () => n >= shown.length ? _selection.clear() : _selection.selectAll([for (final p in shown) p.id]),
      contextActions: [
        if (n == 1) const SheetAction(key: 'rename', label: 'Name this person', icon: AppIconType.pencil),
        if (chosen.any((p) => !p.hidden))
          const SheetAction(key: 'hide', label: 'Hide from People', icon: AppIconType.lock),
        if (chosen.any((p) => p.hidden))
          const SheetAction(key: 'show', label: 'Show in People', icon: AppIconType.people),
        if (canMerge) const SheetAction(key: 'merge', label: 'Merge people…', icon: AppIconType.people),
      ],
      onAction: (key) => switch (key) {
        'rename' => _act(() => renamePerson(context, model, chosen.first)),
        'hide' => _act(() => setPeopleHidden(model, [for (final p in chosen) p.id], true)),
        'show' => _act(() => setPeopleHidden(model, [for (final p in chosen) p.id], false)),
        'merge' => _act(() => mergePeople(context, model, chosen, [..._reader.people, ..._reader.hidden])),
        _ => null,
      },
    );
  }

  Future<void> _turnOn() async {
    if (!await confirmTurnOnPeople(context)) return;
    await model.runEdit('Could not change People.', (a) => a.peopleSetEnabled(on_: true));
    _reader.reload();
  }

  void _open(PersonInfo person) => Navigator.of(context).push(
    AppRoute(
      builder: (_) => PersonScreen(model: model, person: person),
    ),
  );

  @override
  Widget build(BuildContext context) => ListenableBuilder(
    listenable: _selection,
    builder: (context, _) {
      final ids = {for (final p in _shown) p.id};
      if (!_selection.selected.every(ids.contains)) {
        WidgetsBinding.instance.addPostFrameCallback((_) => _selection.retainOnly(ids));
      }
      return AppScreen(
        header: AppHeader(
          title: 'People',
          onBack: Navigator.of(context).canPop() ? AppHeader.popOf(context) : null,
          selectionContext: _selectionContext(),
          baseContextActions: _reader.status?.enabled == true && !(_reader.people.isEmpty && _reader.hidden.isEmpty)
              ? zoomActions(widget.model, GridKind.people)
              : const [],
        ),
        body: _content(),
      );
    },
  );

  Widget _content() {
    final status = _reader.status;
    if (status == null) return const SizedBox.shrink();
    if (!status.enabled) {
      return Center(
        child: Column(
          mainAxisSize: MainAxisSize.min,
          children: [
            AppIcon(AppIconType.people, size: 30, color: AppColors.inkFaint),
            const SizedBox(height: AppSpacing.lg),
            Text('Find the people in your photos', style: AppText.heading()),
            const SizedBox(height: AppSpacing.lg),
            PillButton(label: 'Turn on People', onPressed: _turnOn),
          ],
        ),
      );
    }
    final people = _reader.people;
    final hidden = _reader.hidden;
    if (!status.loaded) {
      return status.statusLine.isEmpty ? const SizedBox.shrink() : MessageState(status.statusLine);
    }
    if (people.isEmpty && hidden.isEmpty) {
      return MessageState(
        status.running && status.statusLine.isNotEmpty ? status.statusLine : 'No people yet',
        icon: AppIconType.people,
      );
    }
    return LayoutBuilder(builder: (context, constraints) => _grid(context, constraints.maxWidth, people, hidden));
  }

  Widget _grid(BuildContext context, double outer, List<PersonInfo> people, List<PersonInfo> hidden) {
    final inner = outer - AppSpacing.lg * 2;
    final columns = math.max(1, model.columns(GridKind.people, ((inner + _gap) / (_tileBase + _gap)).ceil()));
    final side = (inner - _gap * (columns - 1)) / columns;
    final status = _reader.status;
    Widget tiles(List<PersonInfo> list) => Wrap(
      spacing: _gap,
      runSpacing: _gap,
      children: [
        for (final person in list)
          SizedBox(
            width: side,
            child: SelectableItem(
              id: person.id,
              onOpen: () => _open(person),
              child: _PersonTile(
                model: model,
                person: person,
                side: side,
                selected: _selection.selected.contains(person.id),
                selecting: _selection.isActive,
              ),
            ),
          ),
      ],
    );
    return JobRefresh(
      core: model.session.core,
      job: BackgroundJob.faces,
      child: AppScrollbar(
        builder: (controller) => SelectableGrid(
          selection: _selection,
          ordered: () => [for (final p in _shown) p.id],
          child: ListView(
            controller: controller,
            physics: const AlwaysScrollableScrollPhysics(),
            padding: EdgeInsets.fromLTRB(
              AppSpacing.lg,
              AppSpacing.md,
              AppSpacing.lg,
              PhoneTabShell.roomBelow(context, other: AppSpacing.xxl),
            ),
            children: [
              if (status != null && status.running && status.statusLine.isNotEmpty)
                Padding(
                  padding: const EdgeInsets.only(bottom: AppSpacing.md),
                  child: Text(status.statusLine, style: AppText.data(color: AppColors.inkFaint)),
                ),
              tiles(people),
              if (hidden.isNotEmpty) ...[
                const SizedBox(height: AppSpacing.xl),
                GestureDetector(
                  onTap: () => setState(() => _hiddenExpanded = !_hiddenExpanded),
                  child: Text(
                    _hiddenExpanded ? 'Hide hidden people' : 'Show ${hidden.length} hidden',
                    style: AppText.row(color: AppColors.cipher),
                  ),
                ),
                if (_hiddenExpanded) ...[const SizedBox(height: AppSpacing.md), tiles(hidden)],
              ],
            ],
          ),
        ),
      ),
    );
  }
}

class _PersonTile extends StatelessWidget {
  const _PersonTile({
    required this.model,
    required this.person,
    required this.side,
    required this.selected,
    required this.selecting,
  });

  final PhotosModel model;
  final PersonInfo person;
  final double side;
  final bool selected;
  final bool selecting;

  @override
  Widget build(BuildContext context) {
    final face = math.min(side, 96 * side / _tileBase);
    return Semantics(
      button: true,
      container: true,
      excludeSemantics: true,
      selected: selected,
      label: '${_label(person)}, ${person.photos} appearances',
      child: ColoredBox(
        color: const Color(0x00000000),
        child: Column(
          children: [
            Stack(
              children: [
                FaceAvatar(model: model, person: person, size: face),
                if (selecting) Positioned(right: 0, bottom: 0, child: SelectMark(selected: selected)),
              ],
            ),
            const SizedBox(height: AppSpacing.sm),
            Text(
              person.named ? person.name ?? '' : 'Unnamed',
              style: AppText.row(color: person.named ? null : AppColors.inkFaint),
              maxLines: 1,
              overflow: TextOverflow.ellipsis,
            ),
            Text('${person.photos}', style: AppText.data(color: AppColors.inkFaint)),
          ],
        ),
      ),
    );
  }
}

/// A round crop of one face from its photo's thumbnail: a square 1.7 times the face around its
/// centre. The thumbnail is fetched like a grid tile and the request dropped when the avatar goes.
class FaceAvatar extends StatefulWidget {
  const FaceAvatar({super.key, required this.model, required this.person, this.size = 88});

  final PhotosModel model;
  final PersonInfo? person;
  final double size;

  @override
  State<FaceAvatar> createState() => _FaceAvatarState();
}

class _FaceAvatarState extends State<FaceAvatar> {
  TileTicket? _ticket;
  String? _path;
  String? _requested;

  @override
  void initState() {
    super.initState();
    _request();
  }

  @override
  void didUpdateWidget(FaceAvatar old) {
    super.didUpdateWidget(old);
    _request();
  }

  void _request() {
    final key = widget.person?.coverKey;
    if (key == _requested) return;
    _ticket?.cancel();
    _requested = key;
    _path = null;
    final app = widget.model.app;
    if (key == null || app == null) return;
    _ticket = app.requestBrowseThumbnail(
      key: key,
      high: false,
      sinkLoaded: (_, path) {
        if (mounted && _requested == key) setState(() => _path = path);
      },
      sinkDeferred: () {},
      sinkFailed: (_, _) {},
    );
  }

  @override
  void dispose() {
    _ticket?.cancel();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final size = widget.size;
    final path = _path;
    final box = widget.person?.coverBox;
    Widget content;
    if (path == null) {
      content = Center(
        child: AppIcon(AppIconType.people, size: size * 0.32, color: AppColors.inkFaint),
      );
    } else {
      var scale = 1.0;
      var alignment = Alignment.center;
      if (box != null && box.length == 4) {
        scale = math.max(1.0, 1 / (math.max(box[2], box[3]) * 1.7));
        double axis(double centre) => scale <= 1 ? 0 : ((centre - 0.5) / (0.5 - 0.5 / scale)).clamp(-1.0, 1.0);
        alignment = Alignment(axis(box[0] + box[2] / 2), axis(box[1] + box[3] / 2));
      }
      content = RotatedBox(
        quarterTurns: (widget.person?.coverTurns.toInt() ?? 0) & 3,
        child: OverflowBox(
          alignment: alignment,
          minWidth: size * scale,
          maxWidth: size * scale,
          minHeight: size * scale,
          maxHeight: size * scale,
          child: Image.file(File(path), fit: BoxFit.cover, cacheWidth: (size * scale * 3).ceil()),
        ),
      );
    }
    return Container(
      width: size,
      height: size,
      decoration: BoxDecoration(
        color: AppColors.raised,
        shape: BoxShape.circle,
        border: Border.all(color: AppColors.hairlineStrong),
      ),
      child: ClipOval(child: content),
    );
  }
}

/// One person's photos in the shared grid.
class PersonScreen extends StatefulWidget {
  const PersonScreen({super.key, required this.model, required this.person});

  final PhotosModel model;
  final PersonInfo person;

  @override
  State<PersonScreen> createState() => _PersonScreenState();
}

class _PersonScreenState extends State<PersonScreen> {
  List<PhotoInfo> _photos = const [];
  bool _loaded = false;
  int _readVersion = -1;

  PhotosModel get model => widget.model;

  @override
  void initState() {
    super.initState();
    model.addListener(_load);
    _load();
  }

  @override
  void dispose() {
    model.removeListener(_load);
    super.dispose();
  }

  Future<void> _load() async {
    final app = model.app;
    final version = model.version;
    if (app == null || version == _readVersion) return;
    _readVersion = version;
    final photos = await app.personPhotos(id: widget.person.id);
    if (!mounted || version != _readVersion) return;
    setState(() {
      _photos = photos;
      _loaded = true;
    });
  }

  Future<void> _menu(PersonInfo person, String key) async {
    final app = model.app;
    if (app == null) return;
    switch (key) {
      case 'rename':
        await renamePerson(context, model, person);
      case 'hide':
        await setPeopleHidden(model, [person.id], !person.hidden);
      case 'merge':
        final everyone = [...await app.people(), ...await app.hiddenPeople()];
        if (!mounted) return;
        if (await mergePeople(context, model, [person], everyone) && mounted) Navigator.of(context).maybePop();
    }
    if (mounted) setState(() {});
  }

  @override
  Widget build(BuildContext context) {
    final person = model.app?.person(id: widget.person.id) ?? widget.person;
    final named = person.named && (person.name ?? '').isNotEmpty;
    final n = _photos.length;
    return PhotoListScreen(
      model: model,
      photos: _photos,
      loaded: _loaded,
      empty: 'No photos',
      refreshJob: BackgroundJob.faces,
      header: AppHeader(
        title: named ? person.name : 'Add a name',
        secondaryText: n == 1 ? '1 photo' : '$n photos',
        onBack: AppHeader.popOf(context),
        baseContextActions: [
          ActionMenuButton(
            semanticLabel: 'More',
            actions: () => [
              SheetAction(key: 'rename', label: named ? 'Rename' : 'Add a name', icon: AppIconType.pencil),
              const SheetAction(key: 'merge', label: 'Merge with…', icon: AppIconType.people),
              SheetAction(
                key: 'hide',
                label: person.hidden ? 'Show in People' : 'Hide from People',
                icon: AppIconType.lock,
              ),
            ],
            onSelected: (key) => _menu(person, key),
            builder: (context, open) => HeaderIconAction(icon: AppIconType.more, label: 'More', onTap: open),
          ),
        ],
      ),
    );
  }
}

/// The Face recognition group in Settings: the switch for People and the smallest number of
/// appearances a person needs to be listed.
class PeopleSettingsGroup extends StatefulWidget {
  const PeopleSettingsGroup({super.key, required this.model});

  final PhotosModel model;

  @override
  State<PeopleSettingsGroup> createState() => _PeopleSettingsGroupState();
}

class _PeopleSettingsGroupState extends State<PeopleSettingsGroup> {
  late final _PeopleReader _reader = _PeopleReader(widget.model, () {
    if (!mounted) return;
    setState(() {
      if (_reader.status?.minimumAppearances.toInt() == _pending) _pending = null;
    });
  });
  int? _pending;
  Future<void> _saving = Future.value();

  @override
  void initState() {
    super.initState();
    _reader;
  }

  @override
  void dispose() {
    _reader.close();
    super.dispose();
  }

  Future<void> _setEnabled(bool on) async {
    if (on && !await confirmTurnOnPeople(context)) return;
    await widget.model.runEdit('Could not change People.', (a) async {
      await a.peopleSetEnabled(on_: on);
      return true;
    });
    _reader.reload();
  }

  void _save(int value) {
    final app = widget.model.app;
    if (app == null) return;
    setState(() => _pending = value);
    _saving = _saving.then((_) async {
      try {
        await app.peopleSetMinimumAppearances(value: value);
        _reader.reload();
      } catch (_) {
        if (mounted && _pending == value) setState(() => _pending = null);
        widget.model.session.showToast('Could not save this setting.');
      }
    });
  }

  @override
  Widget build(BuildContext context) {
    final status = _reader.status;
    final shown = _pending ?? status?.minimumAppearances.toInt() ?? 0;
    return ItemGroup('Face recognition', [
      SettingsSwitchRow(title: 'Find people', value: status?.enabled ?? false, onChanged: _setEnabled),
      Padding(
        padding: const EdgeInsets.symmetric(vertical: 8),
        child: Row(
          children: [
            Expanded(child: Text('Hide people with fewer than', style: AppText.row())),
            const SizedBox(width: AppSpacing.sm),
            NumberField(value: shown, min: 0, max: 999, label: 'Minimum appearances', onChanged: _save),
            const SizedBox(width: AppSpacing.sm),
            Text(shown == 1 ? 'appearance' : 'appearances', style: AppText.body(color: AppColors.inkDim)),
          ],
        ),
      ),
    ]);
  }
}
