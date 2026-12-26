import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:sandy/client.dart';
import 'package:sandy/composer.dart';
import 'package:sandy/draft.dart';
import 'package:sandy/general.dart';
import 'package:sandy/main.dart';
import 'package:sandy/ports.dart';

const digestA =
    'sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa';
const digestB =
    'sha256:bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb';

Directory tempDir() {
  final dir = Directory.systemTemp.createTempSync('sandy-test');
  addTearDown(() => dir.deleteSync(recursive: true));
  return dir;
}

Object? fixture(String name) =>
    jsonDecode(File('../protocol/fixtures/$name').readAsStringSync());

Future<GeneralScreenState> pumpApp(
  WidgetTester tester,
  DraftStore store, {
  List<String> languages = const ['en-US'],
  SendHandler? onSend,
  HostClient? host,
  Size size = const Size(1280, 800),
  Ports ports = const Ports(),
  ThemeMode themeMode = ThemeMode.system,
}) async {
  tester.view.physicalSize = size;
  tester.view.devicePixelRatio = 1;
  addTearDown(tester.view.reset);
  await tester.pumpWidget(
    SandyApp(
      key: UniqueKey(),
      store: store,
      deviceLanguages: languages,
      host: host,
      onSend: onSend,
      ports: ports,
      themeMode: themeMode,
    ),
  );
  await tester.pumpAndSettle();
  return tester.state<GeneralScreenState>(find.byType(GeneralScreen));
}

/// Closes the app as a process exit would, then opens it from disk.
Future<GeneralScreenState> restart(
  WidgetTester tester,
  Directory dir, {
  List<String> languages = const ['en-US'],
  SendHandler? onSend,
}) async {
  await tester.pumpWidget(const SizedBox());
  return pumpApp(
    tester,
    DraftStore(dir),
    languages: languages,
    onSend: onSend,
    size: tester.view.physicalSize,
  );
}

Future<void> chooseLanguage(WidgetTester tester, String code) async {
  await tester.tap(find.byKey(const Key('language')).first);
  await tester.pumpAndSettle();
  await tester.tap(find.byKey(Key('lang-$code')).last);
  await tester.pumpAndSettle();
}

/// A formatted reply that names a layout and two different prices.xlsx files.
Content formattedReply() {
  const lead = 'Use ';
  const layout = 'Menu layout';
  final text =
      '$lead$layout with $placeholder, $placeholder and $placeholder. Please check.';
  return Content(
    text,
    [
      Mark('bold', lead.length, lead.length + layout.length),
      Mark('italic', text.indexOf('Please'), text.length),
    ],
    const [
      Ref.reference('skill', 'skill-menu', '2', 'Menu layout'),
      Ref.attachment('a1', 'prices.xlsx', '1', digestA),
      Ref.attachment('a2', 'prices.xlsx', '1', digestB),
    ],
  );
}

List<String> identities(Content c) => [
  for (final r in c.refs) '${r.kind}:${r.id}@${r.version}',
];

ComposerController controllerOf(GeneralScreenState state) => state.composer;

Future<void> typeValue(WidgetTester tester, TextEditingValue value) async {
  await tester.showKeyboard(find.byKey(const Key('composer')));
  tester.testTextInput.updateEditingValue(value);
  await tester.pump();
}

class ManualTransfer implements Transfer {
  ManualTransfer({this.onStart});
  final void Function()? onStart;
  final started = <(String, IncomingFile)>[];
  final cancelled = <String>[];
  final _updates = StreamController<TransferUpdate>.broadcast(sync: true);
  @override
  String get computer => 'Test computer';
  @override
  Stream<TransferUpdate> get updates => _updates.stream;
  @override
  void start(String attempt, IncomingFile file) {
    started.add((attempt, file));
    onStart?.call();
  }

  @override
  void cancel(String attempt) => cancelled.add(attempt);
  void tell(TransferUpdate update) => _updates.add(update);
}

/// Chooses the files of [Ports.files] in the plus menu.
Future<void> chooseFiles(WidgetTester tester) async {
  await tester.tap(find.byKey(const Key('add')));
  await tester.pumpAndSettle();
  await tester.tap(find.byKey(const Key('menu-files')));
  await tester.pumpAndSettle();
}
