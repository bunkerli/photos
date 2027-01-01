import 'package:flutter/foundation.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:bunkerli_photos/app/hidden_lock.dart';
import 'package:bunkerli_photos/src/rust/api/bunkerli.dart';

class _Core implements VaultCore {
  @override
  Future<void> checkPassword({required String password}) async {
    if (password != 'right') throw Exception('The password is wrong.');
  }

  @override
  dynamic noSuchMethod(Invocation invocation) => super.noSuchMethod(invocation);
}

void main() {
  Future<BuildContext> screen(WidgetTester tester) async {
    await tester.pumpWidget(const MaterialApp(home: Scaffold(body: SizedBox())));
    return tester.element(find.byType(SizedBox).first);
  }

  setUp(HiddenLock.lock);

  testWidgets('Android asks the device, once until locked again', (tester) async {
    var asked = 0;
    var answer = false;
    tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(const MethodChannel('bunkerli/device_lock'), (
      call,
    ) async {
      asked++;
      return answer;
    });
    final context = await screen(tester);
    expect(await HiddenLock.confirm(context, _Core()), false);
    answer = true;
    expect(await HiddenLock.confirm(context, _Core()), true);
    expect(await HiddenLock.confirm(context, _Core()), true);
    expect(asked, 2);
    HiddenLock.lock();
    expect(await HiddenLock.confirm(context, _Core()), true);
    expect(asked, 3);
  }, variant: TargetPlatformVariant.only(TargetPlatform.android));

  testWidgets('a desktop asks for the account password', (tester) async {
    final context = await screen(tester);
    bool? opened;
    HiddenLock.confirm(context, _Core()).then((ok) => opened = ok);
    await tester.pumpAndSettle();
    await tester.enterText(find.byType(EditableText), 'wrong');
    await tester.tap(find.text('Open'));
    await tester.pumpAndSettle();
    expect(opened, null);
    expect(find.text("That isn't your password."), findsOneWidget);
    await tester.enterText(find.byType(EditableText), 'right');
    await tester.tap(find.text('Open'));
    await tester.pumpAndSettle();
    expect(opened, true);

    HiddenLock.lock();
    opened = null;
    HiddenLock.confirm(context, _Core()).then((ok) => opened = ok);
    await tester.pumpAndSettle();
    await tester.tap(find.text('Cancel'));
    await tester.pumpAndSettle();
    expect(opened, false);
  }, variant: TargetPlatformVariant.only(TargetPlatform.linux));
}
