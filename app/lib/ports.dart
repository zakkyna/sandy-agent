/// Everything the composer asks of the world. Each port is optional: without it
/// the matching control is absent or says it is not available.
library;

import 'package:flutter/services.dart';

import 'catalog.dart';
import 'transcript.dart';

/// A file as a picker, a drop or a paste hands it over.
class IncomingFile {
  const IncomingFile(
    this.name,
    this.size,
    this.handle, {
    this.kind = 'file',
    this.id = '',
    this.version = '',
    this.expectedDigest,
  });
  final String name;

  /// Which item of a request this is, once it is one.
  final String id, version;

  /// When words were confirmed, a different recording must not be copied.
  final String? expectedDigest;

  /// In bytes.
  final int size;

  /// Where this device finds the bytes.
  final String handle;

  /// `file` or `image`.
  final String kind;
}

/// The system file picker and files dropped on the window.
abstract interface class FileSource {
  /// With [pictures] the window offers pictures only.
  Future<List<IncomingFile>> browse({bool pictures = false});
  Stream<List<IncomingFile>> get drops;

  /// How many files are held over the window, 0 when they are gone again.
  Stream<int> get over;

  /// How many of the dropped things could not be taken.
  Stream<int> get leftOut;
}

/// The first page of a file as this computer pictures it.
class Preview {
  const Preview(this.picture, {this.pages});
  final Uint8List picture;

  /// Only when it was counted.
  final int? pages;
}

/// Pictures attached files on this computer. Nothing leaves it.
abstract interface class Previewer {
  /// Null when this computer cannot picture the file.
  Future<Preview?> preview(IncomingFile file);
}

/// News about one file on its way to the computer.
class TransferUpdate {
  const TransferUpdate(
    this.attempt,
    this.state, {
    this.progress = 0,
    this.digest,
    this.detail,
  });
  final String attempt;

  /// transferring, available, readable or failed.
  final String state;
  final double progress;
  final String? digest;

  /// For readable: `all`, `sheets:3`, `textOnly` or `noReader`. For failed:
  /// `interrupted`, `tooLarge`, `damaged`, `locked` or `missing`.
  final String? detail;
}

/// The computer the app runs on. The screen words it.
const thisComputer = 'this-computer';

/// A made file to put on this computer. [folder] is empty for a file that lies
/// in no folder, and has "/" between levels.
typedef MadeCopy = ({String folder, String name, Uint8List bytes});

/// Puts copies of files of one answer on this computer, in their folders, below
/// one folder called [set]. Then opens the file at [pick], or with [reveal]
/// shows it in its folder, or with [share] shows the share menu for it there.
/// Without [pick] it shows the folder [set].
typedef Opener = Future<void> Function(
  String set,
  List<MadeCopy> files, {
  int? pick,
  bool reveal,
  Rect? share,
});

/// Shows the share menu of the computer at [at] of the window, for words or for
/// the file at [path]. The person chooses there who gets it.
typedef Sharer = Future<void> Function(Rect at, {String? text, String? path});

/// Where saved files went: the name of the folder as the person knows it, the
/// files that got another name than they were made with, each as it is called
/// now and with its folder, and what to show of it.
typedef SavedPlace = ({String folder, List<String> renamed, String show});

/// What came of saving: a place, or what stood in the way.
typedef Kept = ({SavedPlace? place, Object? trouble});

/// Puts made files where the person says, for them to keep.
abstract interface class Keeper {
  /// Asks for a place for the files of these [names] and then puts the
  /// [copies] of them there: one file by a name, several into a folder, each in
  /// its folders. Null when the person chose no place.
  Future<SavedPlace?> save(
    List<String> names,
    Future<List<MadeCopy>> Function() copies,
  );

  /// Shows [SavedPlace.show] in its folder. False when it is not there.
  Future<bool> show(String place);
}

/// Copies attached files to the computer that does the work.
abstract interface class Transfer {
  /// The computer that receives the files.
  String get computer;
  Stream<TransferUpdate> get updates;
  void start(String attempt, IncomingFile file);
  void cancel(String attempt);
}

/// What the device clipboard holds.
class PasteData {
  const PasteData({this.text, this.html, this.files = const []});
  final String? text;
  final String? html;
  final List<IncomingFile> files;
}

abstract interface class ClipboardPort {
  Future<PasteData?> read();
}

/// Flutter itself reads plain text only.
class SystemClipboard implements ClipboardPort {
  const SystemClipboard();

  @override
  Future<PasteData?> read() async {
    final data = await Clipboard.getData(Clipboard.kTextPlain);
    final text = data?.text;
    return text == null ? null : PasteData(text: text);
  }
}

enum CaptureKind { dictation, voice, screen }

enum CapturePhase { idle, recording, paused, cancelled, finished, denied }

class CaptureState {
  const CaptureState(
    this.kind,
    this.phase, {
    this.transcript = '',
    this.settled,
    this.files = const [],
    this.failed = false,
  });
  final CaptureKind kind;
  final CapturePhase phase;

  /// While recording, what was understood so far.
  final String transcript;

  /// How much of [transcript] will not change any more. Null for all of it.
  final int? settled;
  final List<IncomingFile> files;

  /// It finished because this computer cannot listen.
  final bool failed;
}

/// Microphone, live voice and screen capture.
abstract interface class Capture {
  /// What this computer can do. The rest is not offered.
  Set<CaptureKind> get kinds;
  Stream<CaptureState> get states;

  /// How loud it is while recording, from 0 to 1.
  Stream<double> get levels;

  /// The company that gets the voice to turn it into text in [language], null
  /// when it stays on this computer. The person is told before recording.
  Future<String?> listener(String language);

  /// The next [start] in [language] may send the voice to its [listener]. It
  /// holds for that one start only: without it the voice stays on this computer.
  void allowListener(String language);

  /// [language] is what the person speaks.
  void start(CaptureKind kind, {String language = 'en'});
  void pause();
  void resume();
  void finish();
  void cancel();
}

/// Why a voice note gave no words. Mirrors `VoiceNote.Problem` in
/// macos/Runner/VoiceNote.swift.
enum TranscribeProblem {
  denied,
  invalid,
  unavailable,
  silent,
  tooLong,
  cancelled,
}

/// Words, or the reason there are none.
class Transcribed {
  const Transcribed.words(Transcript this.words) : problem = null;
  const Transcribed.failed(TranscribeProblem this.problem) : words = null;
  final Transcript? words;
  final TranscribeProblem? problem;
}

/// Turns one voice note into words on this device. The voice never leaves it.
abstract interface class Transcriber {
  /// Reads exactly [bytes], which the caller says are the file [name] with this
  /// identity, and speaks of them in [language], `en` or `id`. A new call or
  /// [cancel] ends the one before with [TranscribeProblem.cancelled].
  Future<Transcribed> transcribe({
    required Uint8List bytes,
    required String name,
    required String itemId,
    required String version,
    required String digest,
    required String language,
  });

  void cancel();
}

/// One next message worked out on this device from permitted context.
abstract interface class Suggester {
  String? suggest(String language);
}

/// The ports of one running app.
/// What the computer does for the requests that the clock sends.
abstract interface class ClockPort {
  /// While [on], closing the window leaves Sandy running.
  Future<void> stay(bool on);

  /// Asks the person, only the first time, whether Sandy may show news.
  Future<void> askNews();

  /// Shows news outside the window. Pressing it opens Sandy.
  Future<void> news(String title, String text);

  /// Whether Sandy opens when the computer starts.
  Future<bool> opensAtStart();

  /// Changes that, and answers how it is now.
  Future<bool> openAtStart(bool on);
}

class Ports {
  const Ports({
    this.catalog,
    this.files,
    this.previews,
    this.transfer,
    this.clipboard = const SystemClipboard(),
    this.capture,
    this.suggester,
    this.open,
    this.share,
    this.keep,
    this.folder,
    this.browse,
    this.tidy,
    this.forget,
    this.backups,
    this.clock,
    this.voice,
  });

  /// Absent when this device cannot turn a voice note into words itself.
  final Transcriber? voice;
  final ClockPort? clock;
  final Backups? backups;
  final Catalog? catalog;
  final FileSource? files;
  final Previewer? previews;
  final Transfer? transfer;
  final ClipboardPort clipboard;
  final Capture? capture;
  final Suggester? suggester;
  final Opener? open;
  final Sharer? share;
  final Keeper? keep;

  /// Asks for a folder of this computer, for a project. Null when the person
  /// chose none.
  final Future<String?> Function()? folder;

  /// Opens an address in the person's web browser: the sign-in and usage pages
  /// of an AI, and a source under an answer when the person presses it.
  final Future<void> Function(Uri address)? browse;

  /// Removes the private copies among these [handles] that no saved draft or
  /// waiting request speaks of.
  final void Function(List<String> handles)? tidy;

  /// Removes the copies that were made to open the files of an answer, by the name
  /// of its folder.
  final void Function(String set)? forget;
}

sealed class BackupAnswer {
  const BackupAnswer();
}

/// What is in a backup, when it was made or read.
class BackupInfo extends BackupAnswer {
  const BackupInfo(this.messages, this.files, this.leftOut, [this.time]);

  /// [leftOut] files were damaged or gone when it was made.
  final int messages, files, leftOut;

  /// When it was made. Null for one made just now.
  final DateTime? time;
}

class BackupRestored extends BackupAnswer {
  const BackupRestored(
    this.info, {
    required this.kept,
    required this.keptLeftOut,
    this.keptGone = 0,
    this.setAside,
  });
  final BackupInfo info;

  /// The chat that was here before is in the file of that name.
  final bool kept;

  /// Files of it that were damaged, so they are not in that file.
  final int keptLeftOut;

  /// Files already absent from the computer.
  final int keptGone;

  /// The folder with what could not go into it.
  final String? setAside;
}

class BackupRefused extends BackupAnswer {
  const BackupRefused(this.why, {this.kept = false});

  /// A word of the program, such as `no_room`.
  final String why;

  /// See [BackupRestored.kept].
  final bool kept;
}

/// The whole chat and its files as one file.
abstract interface class Backups {
  /// Asks where to put a file of this [name]. Null when the person chose none.
  Future<String?> place(String name);

  /// Asks for a file.
  Future<String?> pick();

  Future<BackupAnswer> save(String path);

  /// Only reads it.
  Future<BackupAnswer> check(String path);

  /// Puts it in the place of what is here, which goes to [keepAs] first.
  Future<BackupAnswer> restore(String path, String keepAs);
}
