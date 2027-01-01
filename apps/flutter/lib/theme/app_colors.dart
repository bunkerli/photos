import 'package:flutter/widgets.dart';

/// Color tokens from design-system.md §2, taken from the logo: cool
/// blue-black neutrals, `primary` royal blue for filled controls and
/// `cipher` a lighter blue for accents (active items, links, checkmarks,
/// encrypted/verified states). If a new state needs distinguishing, derive it
/// from those or `alert`; don't add a hue.
///
/// Dark and light variants share the same structural roles (void/raised/
/// sunken background-tone steps, paper/inkDim/inkFaint text emphasis steps);
/// [syncBrightness] switches which set the getters below resolve to, driven
/// by the OS appearance setting (see `BunkerliRoot`/`PhotosRoot`). Tokens are
/// getters rather than `static const` so they can react to that switch —
/// call sites that need a compile-time constant instead can't use them.
abstract final class AppColors {
  static Brightness _brightness = Brightness.dark;

  static Brightness get brightness => _brightness;

  static void syncBrightness(Brightness value) => _brightness = value;

  static bool get _dark => _brightness == Brightness.dark;

  static const _darkVoid = Color(0xFF0A0B10);
  static const _darkRaised = Color(0xFF13151C);
  static const _darkSunken = Color(0xFF05060A);
  static const _darkPaper = Color(0xFFF3F5FA);
  static const _darkInkDim = Color(0xFFB3B7C2);
  static const _darkInkFaint = Color(0xFF6B6F7B);
  static const _darkHairline = Color(0x1FF3F5FA); // rgba(243,245,250,0.12)
  static const _darkHairlineStrong = Color(0x38F3F5FA); // rgba(243,245,250,0.22)
  static const _darkPrimary = Color(0xFF2F5BEA);
  static const _darkCipher = Color(0xFF7EB0FF);
  static const _darkCipherDim = Color(0x247EB0FF); // rgba(126,176,255,0.14)
  static const _darkAlert = Color(0xFFE8A0A0);
  static const _darkFolder = Color(0xFFE6BE5A);

  static const _lightVoid = Color(0xFFF5F6F9);
  static const _lightRaised = Color(0xFFFFFFFF);
  static const _lightSunken = Color(0xFFE8EAF0);
  static const _lightPaper = Color(0xFF14161F);
  static const _lightInkDim = Color(0xFF585C69);
  static const _lightInkFaint = Color(0xFF9A9EAA);
  static const _lightHairline = Color(0x1F14161F); // rgba(20,22,31,0.12)
  static const _lightHairlineStrong = Color(0x3814161F); // rgba(20,22,31,0.22)
  static const _lightPrimary = Color(0xFF2350DC);
  static const _lightCipher = Color(0xFF2F6CE8);
  static const _lightCipherDim = Color(0x242F6CE8); // rgba(47,108,232,0.14)
  static const _lightAlert = Color(0xFFC1504D);
  static const _lightFolder = Color(0xFFBD8730);

  static const _darkWarningFill = Color(0x29F2B544);
  static const _darkWarningInk = Color(0xFFF2C777);
  static const _lightWarningFill = Color(0xFFFFF0CF);
  static const _lightWarningInk = Color(0xFF7A4A00);

  static ({Color light, Color dark})? _system;

  /// macOS: the background tones follow the system window background instead of the app's own,
  /// with [raised] and [sunken] a step either side of it. See `initMacWindow`.
  static void useSystemBackground({required Color light, required Color dark}) => _system = (light: light, dark: dark);

  static Color get void_ => switch (_system) {
    final s? => _dark ? s.dark : s.light,
    null => _dark ? _darkVoid : _lightVoid,
  };

  static Color get raised => switch (_system) {
    final s? => _dark ? Color.alphaBlend(const Color(0x14FFFFFF), s.dark) : _lightRaised,
    null => _dark ? _darkRaised : _lightRaised,
  };

  static Color get sunken => switch (_system) {
    final s? => Color.alphaBlend(_dark ? const Color(0x33000000) : const Color(0x0D000000), _dark ? s.dark : s.light),
    null => _dark ? _darkSunken : _lightSunken,
  };

  static Color get paper => _dark ? _darkPaper : _lightPaper;
  static Color get inkDim => _dark ? _darkInkDim : _lightInkDim;
  static Color get inkFaint => _dark ? _darkInkFaint : _lightInkFaint;

  static Color get hairline => _dark ? _darkHairline : _lightHairline;
  static Color get hairlineStrong => _dark ? _darkHairlineStrong : _lightHairlineStrong;

  /// Royal blue: filled primary controls. Text and icons on it use [onPrimary].
  static Color get primary => _dark ? _darkPrimary : _lightPrimary;
  static const onPrimary = Color(0xFFFFFFFF);

  /// The lighter blue accent: active items, links, checkmarks, encrypted/verified states.
  static Color get cipher => _dark ? _darkCipher : _lightCipher;
  static Color get cipherDim => _dark ? _darkCipherDim : _lightCipherDim;

  static Color get alert => _dark ? _darkAlert : _lightAlert;

  /// A warning box: an amber fill with no outline, and the darker amber its text and icon use.
  static Color get warningFill => _dark ? _darkWarningFill : _lightWarningFill;
  static Color get warningInk => _dark ? _darkWarningInk : _lightWarningInk;

  /// Folders only: a warm yellow, so they read apart from files at a glance.
  static Color get folder => _dark ? _darkFolder : _lightFolder;

  /// Four colours, told apart from one another, for marks on photos that group them (the
  /// timeline's suggested stacks): blue and yellow follow the theme, green and pink are fixed.
  static List<Color> get groupMarks => [cipher, folder, const Color(0xFF34C759), const Color(0xFFFF4D8D)];

  /// Fixed — deliberately *not* brightness-dependent. For icons/text placed
  /// on the app's own translucent dark scrim over arbitrary photo or map
  /// content (grid badges, viewer overlay controls, map chips): that scrim
  /// is always dark regardless of the app's own appearance, so what sits on
  /// it must always be light, or light mode makes it unreadable.
  static const onScrim = Color(0xFFF3F5FA);

  /// [onScrim]'s hairline: a fixed light-tinted border for outlines drawn on
  /// that same dark scrim (e.g. `_RoundButton` in the photo viewer).
  static const onScrimHairline = Color(0x38F3F5FA); // rgba(243,245,250,0.22)

  /// The translucent black the app lays over photo and map content under badges and
  /// overlay controls; what sits on it uses [onScrim].
  static const scrim = Color(0x99000000);
}
