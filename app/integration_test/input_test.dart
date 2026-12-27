import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:integration_test/integration_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:path_provider/path_provider.dart';
import 'package:sandy/general.dart';
import 'package:sandy/main.dart';

void main() {
  IntegrationTestWidgetsFlutterBinding.ensureInitialized();

  // Use: a half written request is there after the app is opened again (U31).
  testWidgets('type, relaunch from disk and find the draft', (tester) async {
    // A directory of its own, so a real draft is never touched.
    final support = await getApplicationSupportDirectory();
    final dir = await support.createTemp('input-test-');
    addTearDown(() => dir.delete(recursive: true));
    final composer = find.byKey(const Key('composer'));

    bool composerHasFocus() =>
        tester.widget<TextField>(composer).focusNode!.hasFocus;

    runSandy(dir);
    await tester.pumpAndSettle();
    expect(composerHasFocus(), isTrue);
    await tester.enterText(composer, 'Buatkan daftar harga 📎');
    await tester.pump(saveDelay * 2);
    expect(
      dir.listSync().whereType<File>().map((f) => f.path),
      contains(contains('draft-')),
    );

    await tester.pumpWidget(const SizedBox());
    runSandy(dir);
    await tester.pumpAndSettle();
    expect(
      tester.widget<TextField>(composer).controller!.text,
      'Buatkan daftar harga 📎',
    );
    expect(composerHasFocus(), isTrue);
  });
}
