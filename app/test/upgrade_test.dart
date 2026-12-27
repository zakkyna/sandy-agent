import 'dart:convert';
import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:sandy/draft.dart';

import 'support.dart';

void main() {
  // Use U31, U16. Read the v1 draft and local/general filename from 0632267.
  // Using today's writer or filename here would hide an incompatible change.
  testWidgets('an unsent draft opens after an upgrade and stays unsent', (
    tester,
  ) async {
    final dir = tempDir();
    final split = fixture('first-split.json')! as Map<String, Object?>;
    final draft = split['draft']! as Map<String, Object?>;
    expect(draft['formatVersion'], 1);
    final file = File(
      '${dir.path}/draft-WyJsb2NhbCIsImdlbmVyYWwiLG51bGxd.json',
    );
    file.writeAsStringSync(
      jsonEncode({
        ...draft,
        'selection': {'base': 7, 'extent': 13},
      }),
    );

    var state = await pumpApp(
      tester,
      DraftStore(dir),
      size: const Size(360, 780),
    );
    void unchanged() {
      final field = tester.widget<TextField>(find.byKey(const Key('composer')));
      expect(
        field.controller!.text,
        'Please review 📎${placeholder}Tolong periksa harga ini.$placeholder',
      );
      expect(field.controller!.selection.baseOffset, 7);
      expect(field.controller!.selection.extentOffset, 13);
      expect(find.text('prices.xlsx'), findsNWidgets(2));
      expect(
        state.snapshot().freeze(
          commandId: 'c1',
          authorityGeneration: '1',
          clientMessageId: 'm1',
        ),
        split['frozenRequest'],
      );
      expect(state.outbox.requests, isEmpty);
      expect(DraftStore(dir).outbox(), isEmpty);
    }

    unchanged();
    await chooseLanguage(tester, 'id');
    state = await restart(tester, dir);
    unchanged();
  });
}
