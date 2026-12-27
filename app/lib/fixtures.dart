/// Fictional stand-ins for tests and renders. Nothing here touches a disk, a
/// network, a microphone or a screen, and the running app uses none of it.
library;

import 'dart:async';

import 'catalog.dart';
import 'ports.dart';

/// Answers with [current], after [delay] when one is given.
class FixtureCatalog implements Catalog {
  FixtureCatalog(this.current, {this.delay});
  CatalogSnapshot current;
  final Duration? delay;
  final _changes = StreamController<CatalogSnapshot>.broadcast(sync: true);

  @override
  Stream<CatalogSnapshot> watch() {
    late final StreamController<CatalogSnapshot> out;
    Timer? timer;
    StreamSubscription<CatalogSnapshot>? sub;
    out = StreamController<CatalogSnapshot>(
      sync: true,
      onListen: () {
        sub = _changes.stream.listen(out.add);
        final wait = delay;
        if (wait == null) {
          out.add(current);
        } else {
          timer = Timer(wait, () => out.add(current));
        }
      },
      onCancel: () {
        timer?.cancel();
        return sub?.cancel();
      },
    );
    return out.stream;
  }

  void push(CatalogSnapshot next) {
    current = next;
    _changes.add(next);
  }
}

class FixtureFiles implements FileSource {
  FixtureFiles([this.next = const []]);
  List<IncomingFile> next;
  final _drops = StreamController<List<IncomingFile>>.broadcast(sync: true);

  @override
  Future<List<IncomingFile>> browse({bool pictures = false}) async => next;

  @override
  Stream<List<IncomingFile>> get drops => _drops.stream;

  final _over = StreamController<int>.broadcast(sync: true);

  @override
  Stream<int> get over => _over.stream;

  final _left = StreamController<int>.broadcast(sync: true);

  @override
  Stream<int> get leftOut => _left.stream;

  void leaveOut(int count) => _left.add(count);

  void hold(int count) => _over.add(count);

  void drop(List<IncomingFile> files) => _drops.add(files);
}

/// Pictures the files it was given a picture for, by their name.
class FixturePreviews implements Previewer {
  FixturePreviews(this.pictures);
  final Map<String, Preview> pictures;
  final asked = <String>[];

  @override
  Future<Preview?> preview(IncomingFile file) async {
    asked.add(file.name);
    return pictures[file.name];
  }
}

/// How one fixture file ends.
class FixtureOutcome {
  const FixtureOutcome.readable([this.detail = 'all']) : state = 'readable';
  const FixtureOutcome.available() : state = 'available', detail = null;
  const FixtureOutcome.failed(String this.detail) : state = 'failed';

  /// Stays part way through.
  const FixtureOutcome.stuck() : state = 'transferring', detail = null;
  final String state;
  final String? detail;
}

/// Moves through its states on timers, so a test drives it with its fake clock.
class FixtureTransfer implements Transfer {
  FixtureTransfer({
    this.outcomes = const {},
    this.computer = 'Studio Mac (example)',
    this.step = const Duration(milliseconds: 100),
  });

  /// By file name. Anything else becomes readable.
  Map<String, FixtureOutcome> outcomes;

  @override
  final String computer;
  final Duration step;
  final started = <String>[];
  final attempts = <String>[];
  final cancelled = <String>[];
  final _timers = <String, Timer>{};
  final _updates = StreamController<TransferUpdate>.broadcast(sync: true);

  @override
  Stream<TransferUpdate> get updates => _updates.stream;

  @override
  void start(String attempt, IncomingFile file) {
    started.add(file.name);
    attempts.add(attempt);
    final outcome = outcomes[file.name] ?? const FixtureOutcome.readable();
    var tick = 0;
    _timers[attempt]?.cancel();
    _updates.add(TransferUpdate(attempt, 'transferring'));
    _timers[attempt] = Timer.periodic(step, (timer) {
      tick++;
      if (tick < 3) {
        _updates.add(
          TransferUpdate(attempt, 'transferring', progress: tick * .3),
        );
        return;
      }
      timer.cancel();
      if (outcome.state == 'transferring') return;
      _updates.add(
        TransferUpdate(
          attempt,
          outcome.state,
          digest: outcome.state == 'failed'
              ? null
              : 'sha256:${attempt.padRight(64, '0')}',
          detail: outcome.detail,
        ),
      );
    });
  }

  @override
  void cancel(String attempt) {
    cancelled.add(attempt);
    _timers.remove(attempt)?.cancel();
  }

  /// News that arrives after all, as from a slow connection.
  void late(TransferUpdate update) => _updates.add(update);

  void dispose() {
    for (final timer in _timers.values) {
      timer.cancel();
    }
  }
}

class FixtureClipboard implements ClipboardPort {
  FixtureClipboard([this.data]);
  PasteData? data;

  @override
  Future<PasteData?> read() async => data;
}

class FixtureCapture implements Capture {
  FixtureCapture({
    this.deny = false,
    this.transcript = '',
    this.files = const [],
  });
  bool deny;
  final String transcript;
  final List<IncomingFile> files;
  CaptureKind _kind = CaptureKind.dictation;
  final _states = StreamController<CaptureState>.broadcast(sync: true);

  @override
  Set<CaptureKind> get kinds => CaptureKind.values.toSet();

  @override
  Stream<CaptureState> get states => _states.stream;

  final _levels = StreamController<double>.broadcast(sync: true);

  @override
  Stream<double> get levels => _levels.stream;

  void loud(double level) => _levels.add(level);

  /// Words that arrive while the person speaks. After [settled] letters they
  /// may still change.
  void hear(String words, {int? settled}) => _states.add(
    CaptureState(
      _kind,
      CapturePhase.recording,
      transcript: words,
      settled: settled,
    ),
  );

  /// Who gets the voice.
  String? company;

  @override
  Future<String?> listener(String language) async => company;

  void _emit(CapturePhase phase) => _states.add(
    CaptureState(
      _kind,
      phase,
      transcript: phase == CapturePhase.finished ? transcript : '',
      files: phase == CapturePhase.finished ? files : const [],
    ),
  );

  String? _allowed;

  /// Each start: its language, and whether it may send the voice away.
  final starts = <(String, bool)>[];

  @override
  void allowListener(String language) => _allowed = language;

  @override
  void start(CaptureKind kind, {String language = 'en'}) {
    starts.add((language, _allowed == language));
    _allowed = null;
    _kind = kind;
    _emit(deny ? CapturePhase.denied : CapturePhase.recording);
  }

  @override
  void pause() => _emit(CapturePhase.paused);
  @override
  void resume() => _emit(CapturePhase.recording);
  @override
  void finish() => _emit(CapturePhase.finished);
  @override
  void cancel() => _emit(CapturePhase.cancelled);
}

class FixtureSuggester implements Suggester {
  FixtureSuggester(this.byLanguage);
  final Map<String, String> byLanguage;

  @override
  String? suggest(String language) => byLanguage[language];
}
