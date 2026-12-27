import 'dart:async';
import 'dart:developer';
import 'dart:ui';

import 'package:flutter/foundation.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter/scheduler.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:integration_test/integration_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:path_provider/path_provider.dart';
import 'package:sandy/catalog.dart';
import 'package:sandy/draft.dart';
import 'package:sandy/fixtures.dart';
import 'package:sandy/general.dart';
import 'package:sandy/main.dart';
import 'package:sandy/ports.dart';

const samples = 100;

/// Percentile 95 targets of docs/chat-composer.md, in milliseconds.
const targets = {'key': 50.0, 'trigger': 100.0, 'send': 100.0};

final _timings = <int, FrameTiming>{};

/// Milliseconds from [act] until the first frame showing [shown] is on screen.
Future<double> measure(void Function() act, bool Function() shown) async {
  final painted = Completer<int>();
  var start = 0;
  void check(Duration _) {
    if (painted.isCompleted) return;
    if (shown()) {
      painted.complete(PlatformDispatcher.instance.frameData.frameNumber);
    } else {
      SchedulerBinding.instance
        ..addPostFrameCallback(check)
        ..scheduleFrame();
    }
  }

  start = Timeline.now;
  act();
  SchedulerBinding.instance
    ..addPostFrameCallback(check)
    ..scheduleFrame();
  final int frame;
  try {
    frame = await painted.future.timeout(const Duration(seconds: 10));
  } on TimeoutException {
    // ignore: avoid_print
    print(
      'LATENCY stuck: frames ${SchedulerBinding.instance.framesEnabled}, '
      'state ${SchedulerBinding.instance.lifecycleState}',
    );
    rethrow;
  }
  final watch = Stopwatch()..start();
  while (_timings[frame] == null) {
    if (watch.elapsed > const Duration(seconds: 10)) {
      throw StateError('No timing for frame $frame');
    }
    await Future<void>.delayed(const Duration(milliseconds: 5));
  }
  final end = _timings[frame]!.timestampInMicroseconds(FramePhase.rasterFinish);
  return (end - start) / 1000;
}

/// An answer arriving beside the app, so that frames keep coming.
class _Answer extends StatefulWidget {
  const _Answer();
  @override
  State<_Answer> createState() => _AnswerState();
}

class _AnswerState extends State<_Answer> {
  late final Timer _timer;
  var _words = 0;

  @override
  void initState() {
    super.initState();
    _timer = Timer.periodic(
      const Duration(milliseconds: 30),
      (_) => setState(() => _words = (_words + 1) % 120),
    );
  }

  @override
  void dispose() {
    _timer.cancel();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => SizedBox(
    width: 200,
    child: Text(
      'harga ' * _words,
      textDirection: TextDirection.ltr,
      style: const TextStyle(fontSize: 12),
    ),
  );
}

RenderEditable editableOf(WidgetTester tester) => tester
    .state<EditableTextState>(
      // Saved requests have selectable text of their own.
      find.descendant(
        of: find.byKey(const Key('composer')),
        matching: find.byType(EditableText),
      ),
    )
    .renderEditable;

void main() {
  final binding = IntegrationTestWidgetsFlutterBinding.ensureInitialized();
  binding.framePolicy = LiveTestWidgetsFlutterBindingFramePolicy.fullyLive;

  // Use: typing and sending feel as quick as in other chat apps (U36).
  testWidgets('typing, suggesting and sending stay quick', (tester) async {
    SchedulerBinding.instance.addTimingsCallback((timings) {
      for (final timing in timings) {
        _timings[timing.frameNumber] = timing;
      }
    });
    // Keys come from the test's own keyboard, so none of them is lost to focus
    // changes on a shared desktop.
    tester.testTextInput.register();
    addTearDown(tester.testTextInput.unregister);
    final support = await getApplicationSupportDirectory();
    final dir = await support.createTemp('latency-test-');
    addTearDown(() => dir.delete(recursive: true));

    final catalog = FixtureCatalog(
      CatalogSnapshot(
        items: [
          for (var i = 0; i < 1000; i++)
            CatalogItem(
              const ['skill', 'result', 'project', 'conversation'][i % 4],
              'item-$i',
              {'en': 'Menu item $i', 'id': 'Menu $i'},
              aliases: ['daftar harga $i'],
              recent: i % 7,
            ),
        ],
        actions: const {'create', 'search'},
      ),
    );
    final line = 'Check the sourdough price against last week. ' * 2;
    final draft = ('$line\n' * 120).substring(0, 10000);
    final files = [
      for (var i = 0; i < 12; i++)
        Ref(
          kind: 'attachment',
          id: 'f$i',
          version: '1',
          label: 'prices-$i.xlsx',
          size: 20480,
          handle: '/f$i',
          state: 'readable',
          digest: 'sha256:${'$i'.padRight(64, '0')}',
        ),
    ];
    final content = Content(draft, const [], const [], files);

    await tester.pumpWidget(
      Stack(
        textDirection: TextDirection.ltr,
        children: [
          SandyApp(
            store: DraftStore(dir),
            deviceLanguages: const ['en-US'],
            ports: Ports(catalog: catalog),
            onSend: (_) async => null,
          ),
          const Positioned(
            top: 8,
            right: 8,
            child: IgnorePointer(child: _Answer()),
          ),
        ],
      ),
    );
    await tester.pump(const Duration(seconds: 1));
    final state = tester.state<GeneralScreenState>(find.byType(GeneralScreen));
    final field = find.byKey(const Key('composer'));
    final focus = tester.widget<TextField>(field).focusNode!;
    final scroll = tester.widget<TextField>(field).scrollController!;
    state.composer.load(content);
    await tester.showKeyboard(field);
    await tester.pump(const Duration(seconds: 1));
    scroll.jumpTo(scroll.position.maxScrollExtent);
    await tester.pump(const Duration(milliseconds: 300));

    int painted() => editableOf(tester).text!.toPlainText().length;
    void type(String text, int caret) =>
        tester.testTextInput.updateEditingValue(
          TextEditingValue(
            text: text,
            selection: TextSelection.collapsed(offset: caret),
          ),
        );

    final results = {
      'key': <double>[],
      'trigger': <double>[],
      'send': <double>[],
    };

    // Keys, 40 characters before the end.
    var caret = draft.length - 40;
    state.composer.selection = TextSelection.collapsed(offset: caret);
    await tester.pump(const Duration(milliseconds: 500));
    var offset = scroll.offset;
    expect(offset, greaterThan(0));
    for (var i = 0; i < samples; i++) {
      final text = state.composer.text.replaceRange(caret, caret, 'a');
      results['key']!.add(
        await measure(
          () => type(text, caret + 1),
          () => painted() == text.length,
        ),
      );
      caret++;
      expect(state.composer.text, text, reason: 'no lost character');
      expect(state.composer.selection.extentOffset, caret, reason: 'caret');
      expect(focus.hasFocus, isTrue);
      // Keeping the caret in view may nudge by a point or two. A reset would
      // jump by hundreds.
      expect(scroll.offset, greaterThanOrEqualTo(offset - 4), reason: 'scroll');
      offset = scroll.offset;
    }
    expect(state.composer.text.length, draft.length + samples);

    // The trigger, at the end of the draft.
    final suggestions = find.byKey(const Key('suggestions'));
    for (var i = 0; i < samples; i++) {
      final base = '${draft.substring(0, 9999)} ';
      state.composer.load(Content(base, const [], const [], files));
      await tester.pump(const Duration(milliseconds: 100));
      expect(suggestions, findsNothing);
      results['trigger']!.add(
        await measure(
          () => type('$base@', base.length + 1),
          () => suggestions.evaluate().isNotEmpty,
        ),
      );
      expect(state.picker.items, isNotEmpty);
      expect(focus.hasFocus, isTrue);
    }

    // Send until the request shows as saved and the editor is clear.
    for (var i = 0; i < samples; i++) {
      state.composer.load(content);
      await tester.pump(const Duration(milliseconds: 100));
      results['send']!.add(
        await measure(() => state.send(), () => painted() == 0),
      );
      expect(state.widget.store.outbox(), hasLength(1));
      expect(focus.hasFocus, isTrue);
      state.outbox.remove(state.outbox.requests.single.key);
    }

    final report = <String, Object>{
      'mode': kProfileMode
          ? 'profile'
          : kReleaseMode
          ? 'release'
          : 'debug',
    };
    final missed = <String>[];
    for (final MapEntry(:key, :value) in results.entries) {
      final sorted = [...value]..sort();
      double at(double p) => sorted[(p * sorted.length).ceil() - 1];
      expect(sorted.first, greaterThan(0), reason: 'clocks agree');
      final line =
          'n=${sorted.length} p50=${at(.5).toStringAsFixed(1)} '
          'p95=${at(.95).toStringAsFixed(1)} max=${sorted.last.toStringAsFixed(1)} ms';
      report[key] = line;
      // ignore: avoid_print
      print('LATENCY ${report['mode']} $key $line');
      if (at(.95) > targets[key]!) missed.add(key);
    }
    binding.reportData = report;
    expect(missed, isEmpty, reason: 'p95 over target');
  });
}
