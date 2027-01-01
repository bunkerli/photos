import 'package:flutter/foundation.dart';

/// What a build was made with (`--dart-define`).
abstract final class BuildFlags {
  /// The server sign-in uses unless a custom one is asked for (`BUNKERLI_DEFAULT_SERVER`).
  static final String? defaultServer = () {
    const value = String.fromEnvironment('BUNKERLI_DEFAULT_SERVER');
    final v = value.trim();
    if (v.isEmpty) return null;
    return v.contains('://') ? v : 'https://$v';
  }();

  /// The server a debug build fills in when none was typed.
  static const debugServer = 'http://127.0.0.1:5080';

  static bool get isDebug => kDebugMode;

  /// Whether People (face recognition) is built in (`BUNKERLI_FACE_RECOGNITION`, off unless true).
  static const faceRecognition = bool.fromEnvironment('BUNKERLI_FACE_RECOGNITION');

  /// Whether photo search is built in (`BUNKERLI_SEMANTIC_SEARCH`, off unless true). Its
  /// model is left out by default: `tool/models.sh` adds it.
  static const semanticSearch = bool.fromEnvironment('BUNKERLI_SEMANTIC_SEARCH');
}
