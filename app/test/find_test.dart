import 'dart:async';
import 'dart:convert';

import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:sandy/client.dart';
import 'package:sandy/draft.dart';
import 'package:sandy/general.dart';
import 'package:sandy/ports.dart';

import 'chat_test.dart' hide main;
import 'support.dart';

class FindHost extends FakeHost {
  final replies = <String, Future<HostReply>>{};
  Future<HostReply>? older;
  @override
  Future<HostReply> exchange(Map<String, Object?> request) {
    if (request['operation'] == 'Find') {
      asked.add(request);
      if (request['before'] != null && older != null) return older!;
      return replies[request['words']] ??
          Future.value(const FoundReply([], false, true));
    }
    return super.exchange(request);
  }
}

void main() {
  // Use U01: the wire holds the files and their original identities.
  test('find fixtures build and decode', () {
    final cases = (fixture('find-exchanges.json')! as List)
        .cast<Map<String, dynamic>>();
    for (final entry in cases.take(4)) {
      final request = entry['request'] as Map<String, dynamic>;
      expect(
        findRequests(request['words'] as String, request['before'] as String?),
        request,
      );
      expect(decodeReply(entry['reply']), isA<FoundReply>());
    }
    final first = decodeReply(cases.first['reply']) as FoundReply;
    expect(first.hits.single.files.last.id, 'item_1');
    expect(first.hits.single.files.first.id, 'file_1');
    expect(
      readFile(fileId: 'item_1', version: '1', offset: 0, length: 11),
      cases.last['request'],
    );
    final bad =
        jsonDecode(jsonEncode(cases.first['reply'])) as Map<String, dynamic>;
    bad['found']['hits'][0]['by'] = 'unknown';
    expect(decodeReply(bad), isA<UpdateNeededReply>());
  });

  Finder said(String words) => find.textContaining(words, findRichText: true);

  Future<void> type(WidgetTester tester, String words) async {
    await tester.enterText(find.byKey(const Key('find-words')), words);
    await tester.pump(const Duration(milliseconds: 250));
    await tester.pump();
  }

  Future<FindHost> open(
    WidgetTester tester, {
    Ports ports = const Ports(),
    bool full = false,
  }) async {
    final host = FindHost();
    host.replies[''] = Future.value(
      FoundReply(
        [
          FoundHit('m1', 1000, FoundBy.you, null, 'Please invite guests', [
            FoundFile.made(
              const MadeFile('made', 'invitation.pdf', 'application/pdf'),
            ),
            const FoundFile.given('item', 'guests.txt', '1', digestA, 11),
          ]),
        ],
        false,
        true,
      ),
    );
    await pumpApp(tester, DraftStore(tempDir()), host: host, ports: ports);
    host.show(turns: [turn('m1', 'Please invite guests')]);
    await tester.pumpAndSettle();
    if (full) {
      await tester.enterText(find.byType(TextField), 'One line\nand another');
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const Key('expand')));
      await tester.pumpAndSettle();
      expect(find.byKey(const Key('extras-chat')), findsNothing);
    }
    await tester.tap(find.byKey(const Key('find-open')));
    await tester.pumpAndSettle();
    return host;
  }

  // Use U01: the person sees files without typing, then finds a word.
  testWidgets('lists files and searches', (tester) async {
    final host = await open(tester);
    expect(find.text('invitation.pdf'), findsOneWidget);
    expect(find.text('guests.txt'), findsOneWidget);
    host.replies['guests'] = Future.value(
      const FoundReply(
        [FoundHit('m1', 1000, FoundBy.you, null, 'Invite GUESTS', [])],
        false,
        true,
      ),
    );
    await tester.enterText(find.byKey(const Key('find-words')), 'guests');
    await tester.pump(const Duration(milliseconds: 250));
    await tester.pump();
    expect(find.textContaining('GUESTS', findRichText: true), findsOneWidget);
    expect(host.asked.last['words'], 'guests');
  });

  // Fault: an older search answers after the newer one.
  testWidgets('late answer does not replace newer results', (tester) async {
    final host = await open(tester);
    final slow = Completer<HostReply>();
    host.replies['old'] = slow.future;
    host.replies['new'] = Future.value(
      const FoundReply(
        [FoundHit('m2', 1000, FoundBy.you, null, 'New words', [])],
        false,
        true,
      ),
    );
    await tester.enterText(find.byKey(const Key('find-words')), 'old');
    await tester.pump(const Duration(milliseconds: 250));
    await tester.enterText(find.byKey(const Key('find-words')), 'new');
    await tester.pump(const Duration(milliseconds: 250));
    await tester.pump();
    slow.complete(
      const FoundReply(
        [FoundHit('m1', 1000, FoundBy.you, null, 'Old words', [])],
        false,
        true,
      ),
    );
    await tester.pump();
    await tester.pump();
    expect(
      find.textContaining('New words', findRichText: true),
      findsOneWidget,
    );
    expect(find.textContaining('Old words', findRichText: true), findsNothing);
  });

  // Use U01: the same given file can be selected twice without another attachment.
  testWidgets('use again keeps one available attachment', (tester) async {
    await open(tester);
    await tester.tap(find.text('Use again').last);
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('find-open')));
    await tester.pumpAndSettle();
    await tester.tap(find.text('Use again').last);
    await tester.pumpAndSettle();
    final state = tester.state<GeneralScreenState>(find.byType(GeneralScreen));
    expect(state.composer.files.where((f) => f.id == 'item').length, 1);
    expect(state.composer.files.single.digest, digestA);
    // On another computer it would be missing.
    expect(state.composer.files.single.elsewhere('another'), isTrue);
    await tester.tap(find.byKey(const Key('find-open')));
    await tester.pumpAndSettle();
    await tester.tap(find.text('Use again').first);
    await tester.pumpAndSettle();
    final made = state.composer.files.last;
    expect((made.kind, made.id, made.version), ('reference', 'made', '1'));
  });

  // Use U01: the keyboard opens and closes the page.
  testWidgets('shortcut and escape', (tester) async {
    await open(tester);
    await tester.sendKeyEvent(LogicalKeyboardKey.escape);
    await tester.pumpAndSettle();
    expect(find.byKey(const Key('find-words')), findsNothing);
    await tester.sendKeyDownEvent(LogicalKeyboardKey.metaLeft);
    await tester.sendKeyEvent(LogicalKeyboardKey.keyF);
    await tester.sendKeyUpEvent(LogicalKeyboardKey.metaLeft);
    await tester.pumpAndSettle();
    expect(find.byKey(const Key('find-words')), findsOneWidget);
  }, variant: const TargetPlatformVariant({TargetPlatform.macOS}));
  // Use U01: older requests come below those that are there. Without an answer
  // these stay, and it can be asked again.
  testWidgets('older results come below', (tester) async {
    final host = await open(tester);
    const first = FoundHit('m1', 1000, FoundBy.you, null, 'First request', []);
    host.replies['older'] = Future.value(const FoundReply([first], true, true));
    host.older = Future.value(const UnreachableReply());
    await type(tester, 'older');
    await tester.tap(find.text('Show older ones'));
    await tester.pump();
    expect(find.text('Could not search'), findsOneWidget);
    expect(said('First request'), findsOneWidget);
    host.older = Future.value(
      const FoundReply(
        [FoundHit('m0', 900, FoundBy.you, null, 'Earlier request', [])],
        false,
        true,
      ),
    );
    await tester.tap(find.text('Try again'));
    await tester.pump();
    expect(host.asked.last['before'], 'm1');
    expect(said('First request'), findsOneWidget);
    expect(said('Earlier request'), findsOneWidget);
    expect(find.text('Show older ones'), findsNothing);
  });

  // Use U01: an approximate result and an empty search are explained.
  testWidgets('closest and empty results', (tester) async {
    final host = await open(tester);
    host.replies['almost'] = Future.value(
      const FoundReply(
        [FoundHit('m1', 1000, FoundBy.sandy, null, 'Almost ready', [])],
        false,
        false,
      ),
    );
    await tester.enterText(find.byKey(const Key('find-words')), 'almost');
    await tester.pump(const Duration(milliseconds: 250));
    await tester.pump();
    expect(
      find.text('No request has all these words. These come closest'),
      findsOneWidget,
    );
    await tester.enterText(find.byKey(const Key('find-words')), 'absent');
    await tester.pump(const Duration(milliseconds: 250));
    await tester.pump();
    expect(
      find.text('Nothing found. Try one word, or part of a file name'),
      findsOneWidget,
    );
  });

  // Fault: the program does not answer, then works when asked again.
  testWidgets('a failed search can be tried again', (tester) async {
    final host = await open(tester);
    host.replies['retry'] = Future.value(const UnreachableReply());
    await tester.enterText(find.byKey(const Key('find-words')), 'retry');
    await tester.pump(const Duration(milliseconds: 250));
    await tester.pump();
    expect(find.text('Could not search'), findsOneWidget);
    host.replies['retry'] = Future.value(const FoundReply([], false, true));
    await tester.tap(find.text('Try again'));
    await tester.pump();
    expect(
      find.text('Nothing found. Try one word, or part of a file name'),
      findsOneWidget,
    );
  });

  // Use U01: opening reads the original version and shows unknown kinds safely.
  testWidgets('opens made and given files', (tester) async {
    final opened = <(String, bool, List<int>)>[];
    final host = await open(
      tester,
      ports: Ports(
        open: (set, files, {pick, reveal = false, share}) async {
          opened.add((files.single.name, reveal, files.single.bytes));
        },
      ),
    );
    await tester.tap(find.text('invitation.pdf'));
    await tester.pump();
    await tester.tap(find.text('guests.txt'));
    await tester.pump();
    expect(opened.map((e) => e.$1), ['invitation.pdf', 'guests.txt']);
    expect(opened.every((e) => !e.$2 && e.$3.isNotEmpty), isTrue);
    expect(host.asked.last['version'], '1');
    host.replies['other'] = Future.value(
      const FoundReply(
        [
          FoundHit('m1', 1000, FoundBy.you, null, 'Other file', [
            FoundFile.given('other', 'program.bin', '2', digestA, 10),
          ]),
        ],
        false,
        true,
      ),
    );
    await tester.enterText(find.byKey(const Key('find-words')), 'other');
    await tester.pump(const Duration(milliseconds: 250));
    await tester.pump();
    await tester.tap(find.text('program.bin'));
    await tester.pump();
    expect(opened.last.$2, isTrue);
  });

  // Use U01: a request in the middle of a long chat stands at the top, also
  // when the message box covers the chat.
  for (final full in [false, true]) {
    testWidgets('shows a far request in the chat, full editor: $full', (
      tester,
    ) async {
      final host = await open(tester, full: full);
      host.show(
        turns: [for (var i = 0; i < 80; i++) turn('m$i', 'Request number $i')],
      );
      host.replies['far'] = Future.value(
        const FoundReply(
          [FoundHit('m30', 1000, FoundBy.you, null, 'Request number 30', [])],
          false,
          true,
        ),
      );
      await type(tester, 'far');
      await tester.tap(find.text('Show in chat'));
      await tester.pumpAndSettle();
      final chat = tester.getRect(find.byKey(const Key('extras-chat')));
      final request = tester.getRect(said('Request number 30'));
      expect(request.top, inInclusiveRange(chat.top, chat.top + 60));
    });
  }

  // Use U01: the file a person sent is opened where it stands in the chat.
  testWidgets('a given file is opened from the chat', (tester) async {
    final opened = <String>[];
    final host = FindHost();
    await pumpApp(
      tester,
      DraftStore(tempDir()),
      host: host,
      ports: Ports(
        open: (set, files, {pick, reveal = false, share}) async =>
            opened.add('${files.single.folder}/${files.single.name} $reveal'),
      ),
    );
    host.show(
      turns: [
        {
          'messageId': 'm1',
          'parts': [
            {
              'kind': 'attachment',
              'itemId': 'item',
              'version': '1',
              'name': 'guests.txt',
              'digest': digestA,
              'availability': 'available',
            },
          ],
        },
      ],
    );
    await tester.pumpAndSettle();
    await tester.tap(find.text('guests.txt'));
    await tester.pump();
    expect(host.asked.last['fileId'], 'item');
    expect(host.asked.last['version'], '1');
    expect(opened, ['From you/guests.txt false']);
  });
}
