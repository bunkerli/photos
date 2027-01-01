import 'dart:async';

import 'package:flutter/material.dart';

import '../theme/app_colors.dart';

class DelayedLoadingIndicator extends StatefulWidget {
  const DelayedLoadingIndicator({super.key});

  @override
  State<DelayedLoadingIndicator> createState() => _DelayedLoadingIndicatorState();
}

class _DelayedLoadingIndicatorState extends State<DelayedLoadingIndicator> {
  Timer? _timer;
  bool _visible = false;

  @override
  void initState() {
    super.initState();
    _timer = Timer(const Duration(milliseconds: 200), () {
      if (mounted) setState(() => _visible = true);
    });
  }

  @override
  void dispose() {
    _timer?.cancel();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    return Center(
      child: _visible
          ? SizedBox(
              width: 22,
              height: 22,
              child: CircularProgressIndicator(strokeWidth: 2, color: AppColors.cipher, semanticsLabel: 'Loading'),
            )
          : const SizedBox.shrink(),
    );
  }
}
