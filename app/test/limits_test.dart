import 'dart:io';

import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:sandy/draft.dart';
import 'package:sandy/general.dart';

import 'support.dart';

final sendButton = find.byKey(const Key('send'));

bool canSend(WidgetTester tester) =>
    tester.state<GeneralScreenState>(find.byType(GeneralScreen)).canSend;

Future<void> load(WidgetTester tester, state, Content content) async {
  state.composer.load(content);
  await tester.pumpAndSettle();
}

void main() {
  // Fault: more is typed or pasted than one request can hold (U33).
  testWidgets('a request over the text limit cannot be sent and says why', (
    tester,
  ) async {
    final state = await pumpApp(tester, DraftStore(tempDir()));
    // Two bytes to a letter.
    final most = 'é' * (maxTextBytes ~/ 2);
    await load(tester, state, Content('${most}a'));
    expect(canSend(tester), isFalse);
    expect(
      find.text('This is 48.1 KB long. One request can hold 48.0 KB'),
      findsOneWidget,
    );
    state.send();
    await tester.pumpAndSettle();
    expect(state.composer.text, '${most}a', reason: 'nothing is cut off');
    expect(state.outbox.requests, isEmpty);

    await load(tester, state, Content(most));
    expect(canSend(tester), isTrue);
    expect(find.byKey(const Key('shorten')), findsNothing);
  });

  // Fault: a very long paste is folded away and still too large (U33).
  testWidgets('a folded paste counts with its whole text', (tester) async {
    final state = await pumpApp(tester, DraftStore(tempDir()));
    final long = 'sourdough price line\n' * 3000;
    await load(
      tester,
      state,
      Content(placeholder, const [], [
        Ref(
          kind: 'paste',
          id: 'p1',
          version: '1',
          label: 'sourdough price line',
          size: long.length,
          fold: Content(long),
        ),
      ]),
    );
    expect(canSend(tester), isFalse);
    await tester.tap(find.byKey(const Key('shorten')));
    await tester.pumpAndSettle();
    expect(state.composer.text, long);
    expect(find.byIcon(Icons.close_fullscreen), findsOneWidget);
    expect(
      tester
          .widget<TextField>(find.byKey(const Key('composer')))
          .focusNode!
          .hasFocus,
      isTrue,
    );
    state.composer.undo();
    await tester.pumpAndSettle();
    expect(state.composer.text, placeholder);
  });

  // Fault: a pasted document has more formatting than one request can hold
  // (U33).
  testWidgets('too many parts and too long a line are refused too', (
    tester,
  ) async {
    final state = await pumpApp(
      tester,
      DraftStore(tempDir()),
      languages: ['id-ID'],
    );
    await load(
      tester,
      state,
      Content('x' * 201, [
        for (var i = 0; i < 201; i += 2) Mark('bold', i, i + 1),
      ]),
    );
    expect(canSend(tester), isFalse);
    expect(
      find.text(
        'Ini terdiri dari 201 bagian. Satu permintaan muat 200. Kurangi file '
        'atau format',
      ),
      findsOneWidget,
    );

    await load(tester, state, Content('"\n' * (20 * 1024)));
    expect(canSend(tester), isFalse);
    expect(find.textContaining('Satu permintaan muat 63,0 KB'), findsOneWidget);
  });

  // Use: large letters on a phone, with the keyboard up (U17).
  testWidgets('the line that explains leaves Send above the keyboard', (
    tester,
  ) async {
    tester.platformDispatcher.textScaleFactorTestValue = 2;
    addTearDown(tester.platformDispatcher.clearAllTestValues);
    addTearDown(tester.view.resetViewInsets);
    // The letters of the app: the test letters are far wider than any of them.
    await tester.runAsync(() async {
      final loader = FontLoader('Atkinson')
        ..addFont(
          File('assets/fonts/AtkinsonHyperlegibleNext-Regular.ttf')
              .readAsBytes()
              .then(ByteData.sublistView),
        );
      await loader.load();
    });
    for (final language in ['en-US', 'id-ID']) {
      final state = await pumpApp(
        tester,
        DraftStore(tempDir()),
        languages: [language],
        size: const Size(360, 780),
      );
      tester.view.viewInsets = const FakeViewPadding(bottom: 320);
      await tester.pumpAndSettle();
      await load(tester, state, Content('a ' * maxTextBytes));
      expect(tester.takeException(), isNull, reason: language);
      expect(tester.getRect(sendButton).bottom, lessThanOrEqualTo(460));
      expect(
        tester.getSize(find.byKey(const Key('composer'))).height,
        greaterThanOrEqualTo(48),
        reason: 'what is written stays in sight',
      );
      await tester.ensureVisible(find.byKey(const Key('shorten')));
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const Key('shorten')));
      await tester.pumpAndSettle();
      expect(tester.takeException(), isNull, reason: language);
      expect(find.byIcon(Icons.close_fullscreen), findsOneWidget);
      tester.view.resetViewInsets();
    }
  }, variant: TargetPlatformVariant.only(TargetPlatform.android));

  // Owner: the host and the app agree on every message (AGENTS.md).
  test("the limits are the host's", () {
    final protocol = File('../crates/core/src/protocol.rs').readAsStringSync();
    final body = protocol.substring(protocol.indexOf('fn valid_parts'));
    int found(RegExp pattern, String text) =>
        int.parse(pattern.firstMatch(text)![1]!);
    expect(found(RegExp(r'parts\.len\(\) <= (\d+)'), body), maxParts);
    expect(found(RegExp(r'<= (\d+) \* 1024'), body) * 1024, maxTextBytes);
    final frames = File('../crates/host/src/frames.rs').readAsStringSync();
    expect(
      found(RegExp(r'self\.0\.len\(\) == (\d+)'), frames) - 1024,
      maxPartsBytes,
    );
  });
}
