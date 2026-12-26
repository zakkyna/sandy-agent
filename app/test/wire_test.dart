import 'dart:convert';

import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:sandy/draft.dart';

import 'support.dart';

/// The same request as it is kept on the device: references carry the label.
List<Object?> withLabels(List<Object?> parts) => [
  for (final part in parts.cast<Map<String, Object?>>())
    part['kind'] == 'reference' ? {...part, 'label': 'Private name'} : part,
];

void main() {
  test('the frozen request matches every agreed part and mark kind', () {
    final fixtureParts = (fixture('message-parts.json')! as Map)['parts']!;
    final draft = ComposerDraft(
      draftId: 'd1',
      replyTo: {'kind': 'reply', 'id': 'm7'},
      content: Content.fromParts(withLabels(fixtureParts as List)),
    );
    final frozen = draft.freeze(
      commandId: 'c1',
      authorityGeneration: '1',
      clientMessageId: 'm1',
    );
    expect(frozen['parts'], fixtureParts);
    expect(frozen['replyTo'], 'm7');
    expect(jsonEncode(frozen), isNot(contains('Private name')));
    // The label stays on the device and survives a restart.
    final again = ComposerDraft.fromJson(
      (jsonDecode(jsonEncode(draft.toJson())) as Map).cast(),
    );
    expect(again.content.refs[1].label, 'Private name');
    expect(again.content.parts(forHost: true), fixtureParts);
  });

  // Fault: an update of Sandy meets a draft that the older one saved (U31).
  test('a draft saved before references had a target still opens', () {
    final parts = (fixture('message-parts.json')! as Map)['parts']! as List;
    final draft = ComposerDraft(
      draftId: 'd1',
      content: Content.fromParts(withLabels(parts)),
    );
    final saved = jsonEncode(draft.toJson())
        .replaceAll('"target":', '"refKind":');
    expect(saved, contains('"refKind":'));
    final again = ComposerDraft.fromJson((jsonDecode(saved) as Map).cast());
    expect(again.content.parts(forHost: true), parts);
    expect(jsonEncode(again.toJson()), isNot(contains('refKind')));
  });

  testWidgets('Send is a full button, not a squashed pill', (tester) async {
    await pumpApp(tester, DraftStore(tempDir()));
    final send = find.byKey(const Key('send'));
    final visible = find.descendant(of: send, matching: find.byType(Material));
    expect(tester.getSize(visible).height, 40);
    final shape =
        tester.widget<Material>(visible).shape! as RoundedRectangleBorder;
    expect(shape.borderRadius, BorderRadius.circular(10));
    expect(tester.getSize(find.byKey(const Key('add'))).height, 40);
  }, variant: TargetPlatformVariant.only(TargetPlatform.macOS));

  // Use: Send is pressed with a finger on a phone (U36).
  testWidgets('Send is 48 high on touch', (tester) async {
    await pumpApp(tester, DraftStore(tempDir()), size: const Size(360, 780));
    final visible = find.descendant(
      of: find.byKey(const Key('send')),
      matching: find.byType(Material),
    );
    expect(tester.getSize(visible).height, 48);
  }, variant: TargetPlatformVariant.only(TargetPlatform.android));
}
