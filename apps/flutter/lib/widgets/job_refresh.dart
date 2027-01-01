import 'package:flutter/material.dart' show CircularProgressIndicator, RefreshIndicator;
import 'package:flutter/widgets.dart';

import 'package:flutter_rust_bridge/flutter_rust_bridge_for_generated.dart' show PlatformInt64;

import '../src/rust/api/bunkerli.dart';
import '../theme/app_colors.dart';
import '../theme/app_platform.dart';
import '../theme/app_text.dart';

/// A screen that shows the index [job] keeps: pulling down on the phone runs the job now and
/// spins until the pass has ended, with how far it has got in a capsule over the bottom. A
/// screen without a watch of its own on the index passes [reload], run after each pass ends.
class JobRefresh extends StatefulWidget {
  const JobRefresh({super.key, required this.core, required BackgroundJob this.job, required this.child, this.reload})
    : fromServer = null;

  /// A screen that shows what the store holds: pulling down runs [fromServer] (asks the server for
  /// changes) and spins until it has ended, saying how many of the server's new commits have been
  /// fetched once the core counts them.
  const JobRefresh.server({
    super.key,
    required this.core,
    required Future<void> Function() this.fromServer,
    required this.child,
  }) : job = null,
       reload = null;

  final VaultCore? core;
  final BackgroundJob? job;
  final Future<void> Function()? fromServer;
  final Widget child;
  final Future<void> Function()? reload;

  @override
  State<JobRefresh> createState() => _JobRefreshState();
}

class _JobRefreshState extends State<JobRefresh> {
  JobWatch? _watch;
  CancelTicket? _ticket;
  bool _refreshing = false;
  (int, int)? _progress;

  @override
  void initState() {
    super.initState();
    _startWatch();
  }

  @override
  void didUpdateWidget(JobRefresh old) {
    super.didUpdateWidget(old);
    if (!identical(old.core, widget.core) || old.job != widget.job) {
      _watch?.close();
      _startWatch();
    }
  }

  @override
  void dispose() {
    _watch?.close();
    _ticket?.cancel();
    super.dispose();
  }

  void _startWatch() {
    final core = widget.core;
    final job = widget.job;
    void progressed(PlatformInt64 done, PlatformInt64 total) {
      if (mounted) setState(() => _progress = (done.toInt(), total.toInt()));
    }

    void ended() {
      if (!mounted) return;
      if (job == null) {
        setState(() => _progress = null);
      } else {
        widget.reload?.call();
      }
    }

    _watch = core == null
        ? null
        : job == null
        ? core.watchCatchUp(listenerProgressed: progressed, listenerEnded: ended)
        : core.watchJob(job: job, listenerProgressed: progressed, listenerEnded: ended);
  }

  Future<void> _refresh() async {
    final core = widget.core;
    final job = widget.job;
    if (core == null) return;
    final ticket = CancelTicket();
    _ticket = ticket;
    setState(() {
      _progress = null;
      _refreshing = true;
    });
    try {
      if (job == null) {
        await widget.fromServer?.call();
      } else {
        await core.runJobNow(job: job, ticket: ticket);
      }
    } catch (_) {}
    if (identical(_ticket, ticket)) _ticket = null;
    if (mounted) {
      setState(() {
        _refreshing = false;
        _progress = null;
      });
    }
  }

  @override
  Widget build(BuildContext context) {
    if (!AppPlatform.isMobile) return widget.child;
    final progress = _progress;
    return Stack(
      children: [
        RefreshIndicator(onRefresh: _refresh, color: AppColors.cipher, child: widget.child),
        if (_refreshing && progress != null && progress.$2 > 0)
          Positioned(
            left: 0,
            right: 0,
            bottom: 20 + MediaQuery.paddingOf(context).bottom,
            child: Center(
              child: WorkCapsule(
                text:
                    '${widget.job == null ? 'Fetching' : 'Processing'} ${_grouped(progress.$1)} of ${_grouped(progress.$2)} changes',
              ),
            ),
          ),
      ],
    );
  }
}

/// A line about work under way, in a capsule floating over the bottom of a screen.
class WorkCapsule extends StatelessWidget {
  const WorkCapsule({super.key, required this.text});

  final String text;

  @override
  Widget build(BuildContext context) => Semantics(
    container: true,
    label: text,
    child: ExcludeSemantics(
      child: Container(
        padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 9),
        decoration: ShapeDecoration(
          color: AppColors.raised,
          shape: StadiumBorder(side: BorderSide(color: AppColors.hairlineStrong)),
        ),
        child: Row(
          mainAxisSize: MainAxisSize.min,
          children: [
            SizedBox(
              width: 14,
              height: 14,
              child: CircularProgressIndicator(strokeWidth: 2, color: AppColors.inkFaint),
            ),
            const SizedBox(width: 8),
            Text(text, style: AppText.body().copyWith(fontSize: 12.5)),
          ],
        ),
      ),
    ),
  );
}

String _grouped(int n) {
  final digits = n.toString();
  final out = StringBuffer();
  for (var i = 0; i < digits.length; i++) {
    if (i > 0 && (digits.length - i) % 3 == 0) out.write(',');
    out.write(digits[i]);
  }
  return out.toString();
}
