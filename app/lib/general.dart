/// General: write a request at once, in either language.
library;

import 'dart:async';
import 'dart:convert';
import 'dart:math' as math;
import 'dart:ui';

import 'package:flutter/rendering.dart';
import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';

import 'catalog.dart';
import 'chat.dart';
import 'client.dart';
import 'composer.dart';
import 'computer.dart' hide submit;
import 'connect.dart';
import 'dictation.dart';
import 'draft.dart';
import 'files.dart';
import 'l10n/app_localizations.dart';
import 'outbox.dart';
import 'pace.dart';
import 'place.dart';
import 'paste.dart';
import 'picker.dart';
import 'plus.dart';
import 'ports.dart';
import 'progress.dart';
import 'saved.dart';
import 'sheets.dart';
import 'theme.dart';
import 'work.dart';

export 'outbox.dart' show SendHandler;

/// Longest wait between a keystroke and its save.
const saveDelay = Duration(milliseconds: 400);

enum _Notice { preserved, updateNeeded, refused }

/// A step that puts a problem right: its key, its word and what it does.
typedef _Fix = (String, String, VoidCallback);

/// What keeps a draft from being sent.
typedef _Problem = ({String words, List<_Fix> steps});

/// How the chat stood before a change that no frame has drawn yet.
class _Place {
  _Place({required this.rows, required this.answer, required this.height});

  /// The messages below what is read, each with its height.
  final Map<RenderMeasured, double> rows;

  /// The answer that is read: how much of its message stands below its start,
  /// and how far that is from the top of the chat.
  final ({String id, RenderMeasured row, double below, double top})? answer;

  /// Of what is seen of the chat.
  final double height;
  bool follow = false;

  /// How far the chat was moved for this already.
  double moved = 0;
}

const _wideAt = 900.0;

/// Where the composer's text starts inside its box: the border and padding.
const _textInset = 17.5;

class GeneralScreen extends StatefulWidget {
  const GeneralScreen({
    super.key,
    required this.store,
    required this.settings,
    required this.onLanguage,
    this.host,
    this.onSend,
    this.ports = const Ports(),
  });
  final Ports ports;
  final DraftStore store;
  final Settings settings;

  /// Null returns to the device language.
  final ValueChanged<String?> onLanguage;
  final HostClient? host;
  final SendHandler? onSend;

  @override
  State<GeneralScreen> createState() => GeneralScreenState();
}

class GeneralScreenState extends State<GeneralScreen>
    with WidgetsBindingObserver {
  final composer = ComposerController();
  final _focus = FocusNode(debugLabel: 'composer');
  final _scroll = ScrollController();
  final _chatScroll = ScrollController();

  /// Stands where the newest answer starts, which is under [_answered].
  final _newestAnswer = GlobalKey();
  String? _answered;

  /// Stands on the question that has waited longest, and on the chat's list.
  final _openQuestion = GlobalKey(), _chatArea = GlobalKey();

  /// Questions a screen reader was told of.
  final _announced = <String>{};

  /// The command of each answer, so that the same answer is sent as the same
  /// command.
  final _answerIds = <(String, bool), String>{};

  /// The open question cannot be seen where the chat stands.
  bool _questionAway = false;

  /// What stood where before what no frame has drawn yet.
  _Place? _undrawn;

  /// Stands where the words start that Sandy is writing.
  final _writing = GlobalKey();

  /// The message that has the whole height of the chat to itself, so that what
  /// Sandy writes under it moves nothing.
  String? _roomy;

  /// By message, to measure how much one grows.
  final _turnKeys = <String, GlobalKey>{};

  /// The box scrolls with the chat, in a window too short to hold it still.
  bool _boxScrolls = false;
  final _composerKey = GlobalKey();
  final _menu = MenuController();
  final _plus = MenuController();
  final _pace = MenuController();
  final _format = MenuController();

  /// The open menu was asked for from the keyboard.
  bool _menuByKey = false;
  final _portal = OverlayPortalController();
  late final Previews _previews;

  /// Null where nothing can be dictated.
  Dictation? _dictation;

  /// How many files are held over the window.
  int _over = 0;
  final _subscriptions = <StreamSubscription<Object?>>[];

  /// Nodes of the controls the keyboard is moved to, by name.
  final _nodes = <String, FocusNode>{};
  bool _fileMenuFromEditor = false;

  /// The editor got the keyboard from a control that left, or another draft was
  /// put under the cursor, so the next Enter is not a Send.
  bool _holdEnter = false;

  /// The last control that held the keyboard. A scope is not one.
  FocusNode? _held;
  Timer? _timer;

  final picker = Picker();
  CatalogSnapshot? _catalog;

  /// What the draft of this version would be to the host.
  ({int version, int parts, int text, int line})? _measured;

  /// The caret's place on screen, for the suggestion list.
  Rect? _anchor;

  /// A long paste that could be folded, valid for one draft version.
  ({int start, int end, int version})? _offer;
  ({Ref file, int index})? _removedFile;
  final _selected = <String, String>{};

  /// A picture of the screen that is being taken, or was not allowed.
  CaptureState? _screen;
  bool _suggestionDismissed = false;

  bool _expanded = false;

  late DraftScope scope;
  late ComposerDraft _draft;

  /// Requests that left the composer and wait here.
  late final Outbox outbox;

  /// What the program holds of General, shown as the chat.
  late final Chat _chat;
  int _seenVersion = 0;
  bool _opening = false;
  TextSelection _seenSelection = const TextSelection.collapsed(offset: -1);
  bool _dirty = false;
  bool _saveFailed = false;
  _Notice? _notice;

  /// The program that does the work could not be started.
  bool _helperDown = false;

  @override
  void initState() {
    super.initState();
    WidgetsBinding.instance.addObserver(this);
    final host = widget.host;
    _chat = Chat(host)..addListener(_redraw);
    outbox = Outbox(
      widget.store,
      transfer: widget.ports.transfer,
      onSend:
          widget.onSend ??
          (host == null ? null : (frozen) => submitPaced(host, frozen)),
      onReply: receive,
    )..addListener(_redraw);
    final editing = widget.settings.editing['general'] as String?;
    editing == null ? _open(_usualScope('general')) : _resumeEdit(editing);
    composer
      ..clipboard = widget.ports.clipboard
      ..onPastedFiles = ingest
      ..onPasted = _offerFold
      ..addListener(_changed);
    _scroll.addListener(_scrolled);
    _focus.addListener(_focused);
    FocusManager.instance.addListener(_focusMoved);
    final ports = widget.ports;
    _previews = Previews(ports.previews)..addListener(_redraw);
    if (ports.capture case final capture?
        when capture.kinds.contains(CaptureKind.dictation)) {
      _dictation = Dictation(
        capture,
        agreed: widget.settings.voiceTo.contains,
        onAgreed: (company) {
          widget.settings.voiceTo.add(company);
          widget.store.saveSettings(widget.settings);
        },
        onWords: _takeWords,
      )..addListener(_spoke);
    }
    _subscriptions.addAll([
      ?widget.host?.updates.listen(receive),
      ?ports.catalog?.watch().listen((snapshot) {
        setState(() => _catalog = snapshot);
        _syncPicker();
        _rename();
      }),
      ?ports.files?.drops.listen((files) {
        setState(() => _over = 0);
        ingest(files);
      }),
      ?ports.files?.over.listen((count) => setState(() => _over = count)),
      ?ports.capture?.states.listen(_captured),
    ]);
  }

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    _rename();
  }

  /// Gives chosen items the names they are listed under now. A name the list
  /// has in another language stays. It waits for the screen to know its
  /// language.
  void _rename() {
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (!mounted) return;
      final entries = <CatalogEntry>[];
      for (final ref in composer.refs) {
        final (:current, :listed) = standing(ref, _catalog);
        if (!current ||
            listed == null ||
            listed.names.values.contains(ref.label)) {
          continue;
        }
        entries.add(
          CatalogEntry(
            ref.kind,
            ref.id,
            ref.version,
            listed.name(_language),
            target: ref.target,
          ),
        );
      }
      composer.applyCatalog(entries);
    });
    WidgetsBinding.instance.scheduleFrame();
  }

  void _redraw() {
    if (mounted) setState(() {});
  }

  void _open(DraftScope next) {
    scope = next;
    final loaded = widget.store.load(next);
    if (loaded.preserved != null) _notice = _Notice.preserved;
    final stored = loaded.draft;
    final sent = stored != null && widget.store.alreadySent(stored);
    _draft = stored == null || sent ? _newDraft() : stored;
    // Replaces the file a stopped process left behind.
    if (sent) _touch();
    _load(
      _draft.content,
      base: _draft.selectionBase,
      extent: _draft.selectionExtent,
    );
    if (_draft.scrollOffset > 0) _restoreScroll(_draft.scrollOffset);
  }

  /// Focusing the field scrolls to the caret a few frames after it opens, so
  /// the stored position is applied after that and cancels it.
  void _restoreScroll(double offset, [int frames = 2]) {
    final binding = WidgetsBinding.instance;
    binding.addPostFrameCallback((_) {
      if (!mounted) return;
      if (frames > 0) return _restoreScroll(offset, frames - 1);
      if (_scroll.hasClients) {
        _scroll.jumpTo(offset.clamp(0, _scroll.position.maxScrollExtent));
      }
    });
    binding.scheduleFrame();
  }

  /// The draft of the channel itself, or of the reply being written in it.
  DraftScope _usualScope(String channel) => DraftScope(
    channel: channel,
    replyId: (widget.settings.replies[channel] as Map?)?['id'] as String?,
  );

  /// A change that was open when the app closed. Nothing is copied or sent.
  void _resumeEdit(String id) {
    final editScope = DraftScope(editId: id);
    final loaded = widget.store.load(editScope);
    final draft = loaded.draft;
    final request = outbox.requests.where((r) => r.id == id).firstOrNull;
    if (draft != null && request != null && outbox.beginEdit(request.key)) {
      return _open(editScope);
    }
    // A file that could not be read stays where it was put aside.
    if (loaded.preserved != null) {
      _notice = _Notice.preserved;
    } else if (draft != null &&
        request == null &&
        !draft.content.isEmpty &&
        !widget.store.alreadySent(draft) &&
        // The words are nowhere else, so they go back to the list.
        !outbox.add(
          draft.freeze(
            commandId: newId(),
            authorityGeneration: localAuthority,
            clientMessageId: newId(),
            pace: _paceName,
          ),
          draft.content,
          send: false,
        )) {
      // Both stay for the next start.
      return _open(_usualScope(editScope.channel));
    } else {
      widget.store.delete(editScope);
    }
    widget.settings.editing.remove(editScope.channel);
    widget.store.saveSettings(widget.settings);
    _open(_usualScope(editScope.channel));
  }

  /// Shows a stored or empty draft, which is not an edit.
  void _load(Content content, {int? base, int? extent}) {
    _opening = true;
    composer.load(content, base: base, extent: extent);
    _opening = false;
    _seenVersion = composer.version;
    _seenSelection = composer.selection;
    // What belonged to the previous draft goes with it.
    _offer = null;
    _removedFile = null;
    _suggestionDismissed = false;
    picker.close();
    _rename();
  }

  ComposerDraft _newDraft() => ComposerDraft(
    draftId: newId(),
    device: widget.settings.deviceId,
    workspace: scope.workspace,
    channelId: scope.channel,
    replyTo: scope.replyId == null
        ? null
        : {'kind': 'reply', 'id': scope.replyId},
  );

  /// The draft as it is on screen.
  ComposerDraft snapshot() {
    _draft
      ..content = composer.content
      ..selectionBase = composer.selection.baseOffset
      ..selectionExtent = composer.selection.extentOffset
      ..saveStatus = _saveFailed ? 'notSaved' : 'saved';
    if (_scroll.hasClients) _draft.scrollOffset = _scroll.offset;
    return _draft;
  }

  void _changed() {
    if (_opening) return;
    // The list of choices may not know yet that one was taken back.
    for (final ref in [...composer.refs, ...composer.files]) {
      if (!ref.unavailable && widget.store.revoked(ref.id, ref.version)) {
        return composer.revoke(ref.id, ref.version);
      }
    }
    final edited = composer.version != _seenVersion;
    if (!edited && composer.selection == _seenSelection) return;
    _seenSelection = composer.selection;
    if (edited) {
      _seenVersion = composer.version;
      _holdEnter = false;
      _draft.revision = '${int.parse(_draft.revision) + 1}';
      if (_offer?.version != composer.version) _offer = null;
      // It is back, by undo or because the same file was added again.
      final gone = _removedFile?.file;
      bool back(Ref f) =>
          f.id == gone?.id || (f.handle != null && f.handle == gone?.handle);
      if ([...composer.files, ...composer.refs].any(back)) _removedFile = null;
      if (composer.text.isNotEmpty) _suggestionDismissed = true;
    }
    // A selection alone decides whether Format shows.
    setState(() {});
    _syncPicker();
    _touch();
  }

  void _scrolled() {
    if (picker.isOpen) _placePicker();
    _touch();
  }

  /// A button that is used up or goes on news hands the keyboard back to the
  /// editor, where an Enter meant for it would send.
  void _focusMoved() {
    final now = FocusManager.instance.primaryFocus;
    if (now == null || now is FocusScopeNode || now == _held) return;
    final from = _held;
    _held = now;
    if (now != _focus || from == null) return;
    // Asked once the screen shows the change, when the button is gone.
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (from.context?.mounted != true) _holdEnter = true;
    });
    WidgetsBinding.instance.scheduleFrame();
  }

  void _focused() {
    if (!_focus.hasFocus) _holdEnter = false;
    if (!_focus.hasFocus && picker.isOpen) _closePicker();
  }

  void _touch() {
    _dirty = true;
    // Not restarted by later keys, so steady typing still saves.
    _timer ??= Timer(saveDelay, flush);
  }

  /// Writes the draft now if it changed.
  void flush() {
    widget.store.retry();
    final saved = _save();
    if (saved != null && saved == _saveFailed && mounted) {
      setState(() => _saveFailed = !saved);
    }
  }

  /// Null when there was nothing to write.
  bool? _save() {
    _timer?.cancel();
    _timer = null;
    if (!_dirty) return null;
    final draft = snapshot()..saveStatus = 'saved';
    final saved = widget.store.save(scope, draft);
    _dirty = !saved;
    return saved;
  }

  /// Switches to the draft that answers [id], or back to the channel's own.
  /// Stays here when the current draft cannot be saved: the screen would hold
  /// its only copy.
  void setReplyTarget(String? id, [String excerpt = '']) {
    if (outbox.editing != null) return;
    flush();
    if (_dirty) return;
    final replies = widget.settings.replies;
    if (id == null) {
      replies.remove(scope.channel);
    } else {
      replies[scope.channel] = {'id': id, 'excerpt': excerpt};
    }
    widget.store.saveSettings(widget.settings);
    setState(() => _open(DraftScope(replyId: id)));
    _holdEnter = true;
  }

  /// The item may no longer be used. Its name leaves the screen and the disk.
  void revoke(String id, String version) {
    // What was selected to quote may name it.
    _selected.clear();
    composer.revoke(id, version);
    if (!outbox.revoke(id, version)) setState(() => _saveFailed = true);
    final removed = _removedFile?.file;
    if (removed?.id == id && removed?.version == version) {
      setState(() => _removedFile = null);
    }
  }

  /// The item may be used again, once it is chosen anew.
  void grant(String id, String version) {
    if (!widget.store.grant(id, version)) setState(() => _saveFailed = true);
  }

  // Keyboard focus. A control that leaves the screen would hand it to an
  // earlier one, often Send.

  FocusNode _node(String name) => _nodes[name] ??= FocusNode(debugLabel: name);

  /// Whether the person acted while writing, so focus stays where it is.
  bool get _typing => _focus.hasPrimaryFocus || _fileMenuFromEditor;

  void _fileMenu(bool open) =>
      _fileMenuFromEditor = open && _focus.hasPrimaryFocus;

  /// Moves focus to [name] once the change is on screen, else to the editor.
  void _moveFocus(String name) {
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (!mounted) return;
      final node = _nodes[name];
      (node?.context?.mounted ?? false ? node! : _focus).requestFocus();
    });
    WidgetsBinding.instance.scheduleFrame();
  }

  /// The person looks at the end of the chat, and is not writing in a box
  /// that would leave with it.
  bool get _atEnd =>
      _chatScroll.hasClients &&
      _chatScroll.position.pixels <= 24 &&
      !(_boxScrolls && _focus.hasFocus);

  RenderMeasured? _rowOf(String messageId) =>
      _turnKeys[messageId]?.currentContext?.findRenderObject()
          as RenderMeasured?;

  double? _topOf(GlobalKey key, [RenderObject? within]) =>
      (key.currentContext?.findRenderObject() as RenderBox?)
          ?.localToGlobal(Offset.zero, ancestor: within)
          .dy;

  /// How much of the message [id] in [row] stands below the start of its
  /// answer. Null when that is not there now.
  double? _belowWords(String id, RenderMeasured row) {
    if (!row.attached) return null;
    final turn = _chat.turns.where((turn) => turn.messageId == id).firstOrNull;
    final start = turn?.work?.writing != null
        ? _writing
        : turn?.reply != null && id == _answered
        ? _newestAnswer
        : null;
    final top = start == null ? null : _topOf(start, row);
    return top == null ? null : row.height - top;
  }

  /// Where the chat stands in the window.
  Rect get _shown => switch (_chatArea.currentContext?.findRenderObject()) {
    final RenderBox area => area.localToGlobal(Offset.zero) & area.size,
    _ => Rect.zero,
  };

  /// How the chat stands now, with the messages in [growing] below what is
  /// read. With [words] that is the answer of [writer], which starts there.
  _Place? _standing(Iterable<String> growing, {String? writer, double? words}) {
    if (!_chatScroll.hasClients) return null;
    final row = writer == null ? null : _rowOf(writer);
    final below = row == null ? null : _belowWords(writer!, row);
    return _Place(
      rows: {for (final id in growing) ?_rowOf(id): ?_rowOf(id)?.height},
      answer: below == null
          ? null
          : (id: writer!, row: row!, below: below, top: words! - _shown.top),
      height: _chatScroll.position.viewportDimension,
    );
  }

  /// What is read stays where it stood in [before]. With [follow] the end stays
  /// in view as long as the start of the answer does. Several updates may come
  /// before a frame, so what stood before the first one counts.
  void _keepPlace(_Place? before, {bool follow = false}) {
    if (_undrawn != null || before == null) return;
    _undrawn = before..follow = follow;
    WidgetsBinding.instance.addPostFrameCallback((_) => _undrawn = null);
  }

  /// Asked while the chat is laid out, maybe more than once for a frame.
  double _shift(ScrollMetrics now) {
    final place = _undrawn;
    if (place == null) return 0;
    final answer = place.answer;
    // The line above the box comes and goes with the work.
    var grown = place.height - now.viewportDimension;
    for (final MapEntry(key: row, value: height) in place.rows.entries) {
      grown += row.height - height;
    }
    if (answer != null) {
      grown +=
          (_belowWords(answer.id, answer.row) ?? answer.below) - answer.below;
    }
    if (place.follow) {
      grown = answer == null ? 0 : math.max(0, grown - (answer.top - 12));
    }
    final by = grown - place.moved;
    place.moved = grown;
    return by;
  }

  /// A long answer is read from its start, not from where it ends.
  void _showAnswer() {
    final answer = _newestAnswer.currentContext;
    if (mounted && answer != null) {
      Scrollable.ensureVisible(answer, alignment: 1);
    }
  }

  /// The oldest message that waits for a yes or no.
  ChatEntry? get _asking => _chat.turns
      .where((turn) => turn.work?.questions.isNotEmpty ?? false)
      .firstOrNull;

  /// A screen reader is told once that a question arrived. True when one did.
  bool _announce() {
    var arrived = false;
    for (final turn in _chat.turns) {
      for (final asked in turn.work?.questions ?? const <Question>[]) {
        arrived = _announced.add(asked.questionId) || arrived;
      }
    }
    if (arrived) {
      SemanticsService.sendAnnouncement(
        View.of(context),
        AppLocalizations.of(context).hasQuestion,
        Directionality.of(context),
      );
    }
    return arrived;
  }

  /// Brings the start of the open question into view. What is far from view is
  /// not built yet, so the chat moves up until it is.
  Future<void> _showQuestion() async {
    while (mounted && _chatScroll.hasClients) {
      final question = _openQuestion.currentContext;
      if (question != null && question.mounted) {
        await Scrollable.ensureVisible(question, alignment: 1);
        return;
      }
      final position = _chatScroll.position;
      if (position.pixels >= position.maxScrollExtent) return;
      position.jumpTo(
        math.min(
          position.pixels + position.viewportDimension,
          position.maxScrollExtent,
        ),
      );
      await WidgetsBinding.instance.endOfFrame;
    }
  }

  /// Measured against the chat's list after a frame, as only then it is known.
  void _lookForQuestion() {
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (!mounted) return;
      final question =
          _openQuestion.currentContext?.findRenderObject() as RenderBox?;
      final area = _chatArea.currentContext?.findRenderObject() as RenderBox?;
      var away = false;
      if (_asking != null && area != null) {
        away = true;
        if (question != null && question.attached) {
          final seen = (area.localToGlobal(Offset.zero) & area.size).intersect(
            question.localToGlobal(Offset.zero) & question.size,
          );
          // Its title and first words at the least.
          away = seen.height < math.min(96, question.size.height);
        }
      }
      if (away != _questionAway) setState(() => _questionAway = away);
    });
  }

  /// Sends a yes or no. The buttons rest until the chat no longer asks.
  Future<void> _answer(WorkItem work, Question question, bool yes) async {
    final host = widget.host!;
    final id = question.questionId;
    _chat.answer(id);
    try {
      final reply = await host.exchange(
        answerQuestion(
          commandId: _answerIds.putIfAbsent((id, yes), newId),
          authorityGeneration: localAuthority,
          questionId: id,
          expectedRevision: work.revision,
          yes: yes,
        ),
      );
      if (reply is UpdateNeededReply) receive(reply);
      // Stored, or answered elsewhere, or no longer asked: the chat says which.
      final now = await host.exchange(getChat);
      if (!mounted) return;
      receive(now);
      final still = _chat.turns.any(
        (turn) => turn.work?.questions.any((q) => q.questionId == id) ?? false,
      );
      if (reply is! ControlReply && still) _chat.answer(id, sent: false);
    } on Exception {
      _chat.answer(id, sent: false);
    }
  }

  /// Takes a host update. It never touches what is being written.
  void receive(HostReply reply) {
    if (reply is UnreachableReply || reply is ChatReply) {
      final down = reply is UnreachableReply;
      if (down != _helperDown && mounted) setState(() => _helperDown = down);
    }
    if (reply is ChatReply && mounted) {
      final opening = _chat.turns.isEmpty;
      final watching = _atEnd;
      // The words Sandy writes are the place of a person who follows them, or
      // who reads in their midst. Someone further up reads something else.
      final shown = _shown;
      final words = switch (_topOf(_writing)) {
        final top? when top < (watching ? shown.bottom : shown.top) => top,
        _ => null,
      };
      final answered = {
        for (final turn in _chat.turns)
          if (turn.reply != null) turn.messageId,
      };
      final writer = words == null ? null : _running?.messageId;
      final before = _standing(
        [
          // What an answer can still grow. What stands above the words that are
          // read does not count.
          for (final turn
              in writer == null
                  ? _chat.turns
                  : _chat.turns.skipWhile((t) => t.messageId != writer).skip(1))
            if (turn.reply == null) turn.messageId,
        ],
        writer: writer,
        words: words,
      );
      _chat.take(reply);
      final busy = _running;
      if (opening && busy != null && busy == _chat.turns.last) {
        _roomy = busy.messageId;
      }
      final asks = _announce();
      final arrived = reply.turns
          .where((t) => t.reply != null && !answered.contains(t.messageId))
          .lastOrNull;
      _answered = arrived?.messageId ?? _answered;
      if (_asking != null && (opening || (watching && asks))) {
        // Before the newest answer: it waits for the person.
        WidgetsBinding.instance.addPostFrameCallback((_) => _showQuestion());
      } else if (opening
          // What Sandy works on stands at the end.
          ? busy == null
          : watching && arrived != null && words == null && !_hasRoom) {
        WidgetsBinding.instance.addPostFrameCallback((_) => _showAnswer());
      } else {
        _keepPlace(before, follow: watching && arrived == null && !_hasRoom);
      }
      outbox
        ..shown(reply.turns.map((turn) => turn.messageId))
        ..reached();
      _tellConnected();
    }
    final notice = switch (reply) {
      UpdateNeededReply() ||
      RefusedReply(code: 'upgrade_required') => _Notice.updateNeeded,
      RefusedReply() => _Notice.refused,
      ChatReply() || BrainReply() || ControlReply() => null,
      InputReply() || ArtifactReply() || SentReply() => null,
      UnreachableReply() => null,
    };
    if (notice != null && mounted) setState(() => _notice = notice);
  }

  Future<void> _tryHelperAgain() async {
    try {
      receive(await widget.host!.exchange(getChat));
    } catch (_) {
      // The sentence stays.
    }
  }

  /// The message Sandy works on.
  ChatEntry? get _running =>
      _chat.turns.where((turn) => turn.work?.state == 'running').firstOrNull;

  /// Nothing follows the message that has the height of the chat to itself.
  bool get _hasRoom =>
      _roomy != null &&
      !_boxScrolls &&
      (outbox.requests.isEmpty
          ? _chat.turns.lastOrNull?.messageId == _roomy
          : outbox.requests.last.id == _roomy);

  String get _paceName => widget.settings.careful ? 'careful' : 'quick';

  bool get _canSend =>
      !composer.content.isEmpty && !_unavailable && _stale == null && _fits;

  /// The files listed beside the text.
  List<Ref> get _attached => [
    for (final f in composer.files)
      if (f.target != 'result') f,
  ];

  @visibleForTesting
  bool get canSend => _canSend;

  bool get _unavailable =>
      [...composer.refs, ...composer.files].any((ref) => ref.unavailable);

  /// The first chosen item in the sentence that changed or is gone.
  Ref? get _stale => composer.refs
      .where((ref) => !standing(ref, _catalog).current)
      .firstOrNull;

  ({int version, int parts, int text, int line}) get _size {
    final known = _measured;
    if (known != null && known.version == composer.version) return known;
    final (:parts, :text, :line) = composer.content.measure();
    return _measured = (
      version: composer.version,
      parts: parts,
      text: text,
      line: line,
    );
  }

  bool get _fits =>
      _size.parts <= maxParts &&
      _size.text <= maxTextBytes &&
      _size.line <= maxPartsBytes;

  /// Shows the biggest folded paste as text, in the full editor. Nothing is
  /// removed.
  void _shorten() {
    final folded = composer.refs.where((r) => r.fold != null).toList()
      ..sort((a, b) => (b.size ?? 0) - (a.size ?? 0));
    if (folded.isNotEmpty) composer.unfold(folded.first.id);
    setState(() => _expanded = true);
    _focus.requestFocus();
  }

  /// The one thing that keeps this draft from being sent, with what to do.
  _Problem? _problem() {
    final t = AppLocalizations.of(context);
    _Problem line(String words, [List<_Fix> steps = const []]) =>
        (words: words, steps: steps);
    if (_unavailable) return line(t.removeUnavailable);
    if (!_fits) {
      // Rounded up, so a little too long never reads as exactly the limit.
      String over(int bytes) =>
          formatSize(((bytes / 102.4).ceil() * 102.4).ceil(), _language);
      final size = _size;
      return line(
        size.text > maxTextBytes
            ? t.tooLong(over(size.text), formatSize(maxTextBytes, _language))
            : size.parts > maxParts
            ? t.tooManyParts(size.parts, maxParts)
            : t.tooLong(over(size.line), formatSize(maxPartsBytes, _language)),
        [('shorten', t.shorten, _shorten)],
      );
    }
    final ref = _stale;
    if (ref == null) return null;
    void then(VoidCallback change) {
      change();
      _focus.requestFocus();
    }

    final listed = standing(ref, _catalog).listed;
    final remove = (
      'remove-item',
      t.remove,
      () => then(() => composer.removeReference(ref)),
    );
    if (listed == null) return line(t.itemGone(ref.label), [remove]);
    return line(t.itemChanged(ref.label), [
      (
        'use-new',
        t.useNew,
        () => then(
          () => composer.swapReference(
            ref,
            Ref.reference(
              listed.target,
              listed.id,
              listed.version,
              listed.name(_language),
            ),
          ),
        ),
      ),
      remove,
    ]);
  }

  Widget _problemLine(BuildContext context, _Problem problem) {
    final c = SandyColors.of(context);
    return Semantics(
      liveRegion: true,
      child: Wrap(
        crossAxisAlignment: WrapCrossAlignment.center,
        spacing: 8,
        children: [
          Text(
            problem.words,
            style: Theme.of(context).textTheme.bodySmall!
                .copyWith(color: c.attention),
          ),
          for (final (key, label, run) in problem.steps)
            TextButton(key: Key(key), onPressed: run, child: Text(label)),
        ],
      ),
    );
  }

  /// The request leaves the composer at once. Its files follow it.
  void send() {
    if (!_canSend) return _stay();
    _closePicker();
    _focus.requestFocus();
    final messageId = newId();
    final frozen = snapshot().freeze(
      commandId: newId(),
      authorityGeneration: localAuthority,
      clientMessageId: messageId,
      pace: _paceName,
    );
    // On disk first, so a stopped process cannot lose the words.
    _touch();
    flush();
    final editId = scope.editId;
    final kept = editId == null
        ? outbox.add(frozen, composer.content)
        : outbox.replace(editId, frozen, composer.content);
    if (!kept) {
      // The draft is the only copy, so it stays.
      setState(() => _saveFailed = true);
      return;
    }
    if (editId != null) return _finishEdit();
    // What was just sent stands above the box, also after reading further up.
    if (_chatScroll.hasClients) _chatScroll.jumpTo(0);
    // Not while an answer is read that Sandy still writes, and not when none
    // will come now.
    if (_running == null && widget.host != null && !_helperDown) {
      _roomy = messageId;
    }
    setState(() {
      _draft = _newDraft();
      _load(const Content());
      _touch();
    });
    flush();
  }

  /// Nothing leaves. The cursor goes to the box, with the keyboard on a phone,
  /// and the line that says why is read again.
  void _stay() {
    final editable = _focus.context
        ?.findAncestorStateOfType<EditableTextState>();
    editable == null ? _focus.requestFocus() : editable.requestKeyboard();
    final problem = _problem();
    if (problem == null) return;
    SemanticsService.sendAnnouncement(
      View.of(context),
      problem.words,
      Directionality.of(context),
    );
  }

  // Pickers.

  String get _language => Localizations.localeOf(context).languageCode;

  void _syncPicker() {
    final typed = composer.typedTrigger;
    composer.typedTrigger = null;
    if (typed != null &&
        composer.selection.isCollapsed &&
        composer.selection.end == typed + 1 &&
        opensPicker(composer.content, typed)) {
      picker.open(typed, composer.text[typed]);
    }
    if (!picker.isOpen) {
      if (_portal.isShowing) _closePicker();
      return;
    }
    final query = picker.query(composer.text, composer.selection);
    // Without an index or a file there is nothing to suggest.
    if (query == null || (widget.ports.catalog == null && _attached.isEmpty)) {
      return _closePicker();
    }
    picker.show(
      picker.results(
        query,
        _catalog ?? const CatalogSnapshot(),
        _attached,
        _language,
      ),
    );
    if (picker.items.isEmpty && query.contains(' ') && _catalog != null) {
      return _closePicker();
    }
    setState(() {});
    WidgetsBinding.instance.addPostFrameCallback((_) => _placePicker());
    WidgetsBinding.instance.scheduleFrame();
  }

  void _closePicker() {
    picker.close();
    if (_portal.isShowing) _portal.hide();
    _anchor = null;
  }

  static RenderEditable? _editableIn(RenderObject? from) {
    if (from is RenderEditable) return from;
    RenderEditable? found;
    from?.visitChildren((child) => found ??= _editableIn(child));
    return found;
  }

  void _placePicker() {
    if (!mounted || !picker.isOpen) return;
    final editable = _editableIn(
      _composerKey.currentContext?.findRenderObject(),
    );
    if (editable == null || picker.start! > composer.text.length) return;
    final caret = editable.getLocalRectForCaret(
      TextPosition(offset: picker.start!),
    );
    final anchor = editable.localToGlobal(caret.topLeft) & caret.size;
    if (!_portal.isShowing) _portal.show();
    if (anchor != _anchor) setState(() => _anchor = anchor);
  }

  KeyEventResult _pickerKey(KeyEvent event) {
    if (_holdEnter && event is KeyDownEvent) {
      _holdEnter = false;
      if (event.logicalKey == LogicalKeyboardKey.enter ||
          event.logicalKey == LogicalKeyboardKey.numpadEnter) {
        return KeyEventResult.handled;
      }
    }
    // A menu opened from the toolbar leaves focus here, so Escape arrives here.
    if (event.logicalKey == LogicalKeyboardKey.escape) {
      for (final menu in [_plus, _pace, _format, _menu]) {
        if (!menu.isOpen) continue;
        if (event is KeyDownEvent) menu.close();
        return KeyEventResult.handled;
      }
      if (_expanded && !picker.isOpen) {
        if (event is KeyDownEvent) _toggleExpanded();
        return KeyEventResult.handled;
      }
    }
    if (!picker.isOpen || event is KeyUpEvent) return KeyEventResult.ignored;
    final key = event.logicalKey;
    if (key == LogicalKeyboardKey.arrowDown ||
        key == LogicalKeyboardKey.arrowUp) {
      setState(() => picker.move(key == LogicalKeyboardKey.arrowDown ? 1 : -1));
    } else if (key == LogicalKeyboardKey.escape) {
      setState(_closePicker);
    } else if (key == LogicalKeyboardKey.tab) {
      setState(_closePicker);
      return KeyEventResult.ignored;
    } else if ((key == LogicalKeyboardKey.enter ||
            key == LogicalKeyboardKey.numpadEnter) &&
        picker.highlighted != null) {
      // Accepting never sends, and a held key does nothing more.
      if (event is KeyDownEvent) _choose(picker.highlighted!);
    } else {
      return KeyEventResult.ignored;
    }
    return KeyEventResult.handled;
  }

  void _choose(CatalogItem item) {
    final start = picker.start!;
    final end = composer.selection.end;
    if (item.command == 'skills' || item.children.isNotEmpty) {
      picker.within = item.command == 'skills' ? 'skill' : item.id;
      if (end > start + 1) {
        composer.replaceRange(start + 1, end, const Content());
      }
      _syncPicker();
      return;
    }
    setState(_closePicker);
    _insert(item, start, end);
    _focus.requestFocus();
  }

  /// The one way a choice enters the request, typed or touched.
  void _insert(CatalogItem item, int start, int end) {
    if (item.target == 'file') {
      composer.placeFile(item.id, start, end);
      return;
    }
    var label = item.name(_language);
    for (final action in actions) {
      if (action.children.any((c) => c.key == item.key)) {
        label = '${action.name(_language)} $label';
      }
    }
    composer.replaceRange(
      start,
      end,
      Content(placeholder, const [], [
        Ref.reference(item.target, item.id, item.version, label),
      ]),
    );
  }

  List<MenuAction> _menuCommands(VoidCallback close) {
    final t = AppLocalizations.of(context);
    MenuAction command(
      String id,
      IconData icon,
      String label,
      VoidCallback? run, [
      String? detail,
    ]) => MenuAction(
      id,
      icon,
      label,
      run == null
          ? null
          : () {
              close();
              run();
            },
      detail: detail,
    );

    final files = widget.ports.files;
    return [
      command(
        'files',
        Icons.attach_file,
        t.plusFile,
        files == null ? null : browse,
        files == null ? t.attachUnavailable : null,
      ),
      if (_takesScreen)
        command(
          'screen',
          Icons.screenshot_monitor_outlined,
          t.screenCapture,
          _takeScreen,
        ),
    ];
  }

  Widget _choiceMenu(VoidCallback close) => ChoiceMenu(
    snapshot: _catalog ?? const CatalogSnapshot(),
    files: _attached,
    language: _language,
    connects: widget.ports.catalog != null,
    commands: _menuCommands(close),
    onChoose: (item) {
      close();
      final at = composer.selection.isValid
          ? composer.selection
          : TextSelection.collapsed(offset: composer.text.length);
      _insert(item, at.start, at.end);
      _focus.requestFocus();
    },
  );

  Future<void> _openSheet() async {
    final c = SandyColors.of(context);
    await showModalBottomSheet<void>(
      context: context,
      isScrollControlled: true,
      useSafeArea: true,
      constraints: BoxConstraints(
        maxHeight: MediaQuery.sizeOf(context).height * .8,
      ),
      backgroundColor: c.raised,
      showDragHandle: true,
      sheetAnimationStyle: MediaQuery.disableAnimationsOf(context)
          ? AnimationStyle.noAnimation
          : null,
      builder: (sheet) => Padding(
        padding: EdgeInsets.only(bottom: MediaQuery.viewInsetsOf(sheet).bottom),
        child: _choiceMenu(() => Navigator.of(sheet).pop()),
      ),
    );
    // The caret was never moved, so typing continues where it was.
    if (mounted) _focus.requestFocus();
  }

  // Files.

  Ref _ref(IncomingFile file) => Ref(
    kind: 'attachment',
    id: newId(),
    version: '1',
    label: file.name,
    size: file.size,
    handle: file.handle,
  );

  /// The one way files arrive, from a picker, a drop, a paste or a capture.
  void ingest(List<IncomingFile> files) {
    final seen = <String>{};
    composer.addFiles([
      for (final file in files)
        if (seen.add(file.handle)) _ref(file),
    ]);
  }

  Future<void> browse({bool pictures = false}) async {
    final files = await widget.ports.files?.browse(pictures: pictures);
    if (files != null && mounted) ingest(files);
    if (mounted) _focus.requestFocus();
  }

  /// The attached file [id], beside the text or in it.
  Ref? _item(String? id) => [
    ...composer.files,
    ...composer.refs,
  ].where((ref) => ref.id == id).firstOrNull;

  void _removeFile(String id) {
    final file = _item(id);
    if (file == null) return;
    final typing = _typing;
    final index = composer.files.indexWhere((f) => f.id == id);
    composer.removeFile(id);
    setState(() => _removedFile = (file: file, index: index));
    if (typing) return;
    // The row that takes its place, else the one before it.
    final left = composer.files;
    if (index < 0 || left.isEmpty) return _moveFocus('composer');
    _moveFocus('file ${left[math.min(index, left.length - 1)].id}');
  }

  void _restoreFile() {
    final removed = _removedFile;
    if (removed == null) return;
    final typing = _typing;
    composer.addFiles([removed.file]);
    // One that stood in the sentence comes back beside it.
    if (removed.index >= 0) composer.moveFile(removed.file.id, removed.index);
    if (!typing) _moveFocus('file ${removed.file.id}');
  }

  Future<void> _replaceFile(String id) async {
    final typing = _typing;
    final picked = await widget.ports.files?.browse();
    if (picked == null || picked.isEmpty || !mounted) return;
    // The request it belonged to may have been sent meanwhile.
    if (_item(id) == null) return ingest(picked);
    final next = _ref(picked.first);
    composer.replaceFile(id, next);
    if (!typing) _moveFocus('file ${next.id}');
  }

  Future<void> _replaceSavedFile(SavedRequest request, String id) async {
    final typing = _typing;
    final picked = await widget.ports.files?.browse();
    if (picked == null || picked.isEmpty || !mounted) return;
    final next = _ref(picked.first);
    final done = _change(
      request,
      () => outbox.replaceFile(request.key, id, next),
    );
    if (done && !typing) _moveFocus(savedRow(request, next.id));
  }

  void _moveFile(String id, int to) {
    final typing = _typing;
    composer.moveFile(id, to);
    // Focus follows the sheet it was on.
    if (!typing) _moveFocus('file $id');
  }

  // Paste, capture, suggestion.

  void _offerFold(int start, int end) {
    final pasted = composer.text.substring(start, end);
    if (!isLongPaste(pasted) || pasted.contains(placeholder)) return;
    setState(
      () => _offer = (start: start, end: end, version: composer.version),
    );
  }

  bool get _takesScreen =>
      widget.ports.capture?.kinds.contains(CaptureKind.screen) ?? false;

  void _takeScreen() => widget.ports.capture!.start(CaptureKind.screen);

  void _captured(CaptureState state) {
    if (state.kind != CaptureKind.screen) return;
    if (state.files.isNotEmpty) ingest(state.files);
    setState(() {
      _screen = switch (state.phase) {
        CapturePhase.recording || CapturePhase.denied => state,
        _ => null,
      };
    });
  }

  /// The dictation went on: it takes the keyboard while it is there, and gives
  /// it back.
  void _spoke() {
    final speaking = _dictation!.state != Speaking.off;
    if (speaking && !_node('dictation').hasFocus) _moveFocus('dictation');
    if (!speaking && _node('dictation').hasFocus) {
      // The words were taken with a press of their own, so the next Enter is
      // meant for them.
      _held = null;
      _moveFocus('composer');
    }
    setState(() {});
  }

  /// Puts spoken words where the caret was. Nothing is sent.
  void _takeWords(String words) {
    final (before, after) = _besideCaret();
    final [start, end] = joined(before, words, after);
    composer.insertText(
      '${start.substring(before.length)}$words'
      '${end.substring(0, end.length - after.length)}',
    );
  }

  /// What is written before and after the caret, with the names of items.
  (String, String) _besideCaret() {
    final text = composer.text;
    final at = composer.selection.isValid
        ? composer.selection
        : TextSelection.collapsed(offset: text.length);
    var item = 0;
    final words = [
      for (final letter in text.split(''))
        letter == placeholder ? composer.refs[item++].label : letter,
    ];
    return (words.sublist(0, at.start).join(), words.sublist(at.end).join());
  }

  String? get _suggestion =>
      widget.settings.suggestions &&
          !_suggestionDismissed &&
          composer.text.isEmpty &&
          composer.files.isEmpty
      ? widget.ports.suggester?.suggest(_language)
      : null;

  void _takeSuggestion() {
    final suggestion = _suggestion;
    if (suggestion == null) return;
    composer.insertText(suggestion);
    _focus.requestFocus();
  }

  // Formatting.

  Future<void> _editLink() async {
    final at = composer.selection.isValid
        ? composer.selection
        : TextSelection.collapsed(offset: composer.text.length);
    final url = await showDialog<String>(
      context: context,
      builder: (context) => const _LinkDialog(),
    );
    if (!mounted) return;
    if (url != null) {
      // The text may have changed while the dialog was open.
      final length = composer.text.length;
      composer.setLink(at.start.clamp(0, length), at.end.clamp(0, length), url);
    }
    _focus.requestFocus();
  }

  void _toggleExpanded() {
    setState(() => _expanded = !_expanded);
    _focus.requestFocus();
  }

  // Requests saved here.

  /// Runs a change to a saved request and says when it could not be written.
  /// A request that is being handed over is left alone.
  bool _change(SavedRequest request, bool Function() change) {
    // A save of the draft still waiting would wipe the warning.
    flush();
    final refused = !request.sending && !change();
    if (refused) setState(() => _saveFailed = true);
    return !refused;
  }

  void _removeRequest(SavedRequest request) {
    // A draft that was just sent must not come back once its request is gone.
    flush();
    if (_dirty) return setState(() => _saveFailed = true);
    final typing = _typing;
    _change(request, () => outbox.remove(request.key));
    if (!typing && !outbox.requests.contains(request)) {
      _moveFocus('undo-request');
    }
  }

  void _restoreRequest() {
    final typing = _typing;
    final key = outbox.removed?.request.key;
    if (!outbox.undoRemove()) return setState(() => _saveFailed = true);
    if (!typing) _moveFocus('edit $key');
  }

  void _removeSavedFile(SavedRequest request, String id) {
    final typing = _typing;
    final index = request.files.indexWhere((f) => f.id == id);
    _change(request, () => outbox.removeFile(request.key, id));
    if (typing) return;
    if (!outbox.requests.contains(request)) return _moveFocus('undo-request');
    final left = request.files;
    if (left.any((f) => f.id == id)) return;
    _moveFocus(
      left.isEmpty
          ? 'edit ${request.key}'
          : savedRow(
              request,
              left[math.min(math.max(index, 0), left.length - 1)].id,
            ),
    );
  }

  /// Opens a saved request in a draft of its own. The open draft stays in its
  /// file until the change is sent or cancelled.
  void _editRequest(SavedRequest request) {
    final content = request.content;
    final id = request.id;
    if (outbox.editing != null ||
        request.sending ||
        content == null ||
        id == null) {
      return;
    }
    flush();
    if (_dirty) return setState(() => _saveFailed = true);
    final editScope = DraftScope(channel: request.channel, editId: id);
    final draft = ComposerDraft(
      draftId: newId(),
      device: widget.settings.deviceId,
      workspace: editScope.workspace,
      channelId: request.channel,
      replyTo: request.replyTo == null
          ? null
          : {'kind': 'reply', 'id': request.replyTo},
      content: content,
      outputLanguage: request.json['outputLanguage'] as String?,
      selectionBase: content.text.length,
      selectionExtent: content.text.length,
    );
    if (!widget.store.save(editScope, draft)) {
      return setState(() => _saveFailed = true);
    }
    widget.settings.editing[request.channel] = id;
    if (!widget.store.saveSettings(widget.settings)) {
      widget.settings.editing.remove(request.channel);
      widget.store.delete(editScope);
      return setState(() => _saveFailed = true);
    }
    outbox.beginEdit(request.key);
    setState(() => _open(editScope));
    _focus.requestFocus();
  }

  /// Ends a change, sent or cancelled, and brings the other draft back.
  void _finishEdit() {
    // Nothing may write the file of the change again.
    _timer?.cancel();
    _timer = null;
    _dirty = false;
    final channel = scope.channel;
    widget.store.delete(scope);
    widget.settings.editing.remove(channel);
    widget.store.saveSettings(widget.settings);
    outbox.endEdit();
    setState(() => _open(_usualScope(channel)));
    _holdEnter = true;
    _focus.requestFocus();
  }

  void _quote(SavedRequest request) {
    final quoted = _selected[request.key] ?? '';
    if (quoted.isEmpty) return;
    final gap = composer.text.isEmpty || composer.text.endsWith('\n')
        ? ''
        : '\n';
    final at = composer.text.length;
    composer.replaceRange(
      at,
      at,
      Content('$gap$quoted\n', [
        Mark('quote', gap.length, gap.length + quoted.length),
      ]),
    );
    _focus.requestFocus();
  }

  @override
  void didChangeAppLifecycleState(AppLifecycleState state) {
    if (state != AppLifecycleState.resumed) flush();
  }

  @override
  Future<AppExitResponse> didRequestAppExit() async {
    flush();
    return AppExitResponse.exit;
  }

  @override
  void deactivate() {
    // Leaving the tree: nothing may be rebuilt from here.
    _save();
    super.deactivate();
  }

  @override
  void dispose() {
    WidgetsBinding.instance.removeObserver(this);
    FocusManager.instance.removeListener(_focusMoved);
    _timer?.cancel();
    for (final subscription in _subscriptions) {
      subscription.cancel();
    }
    for (final node in _nodes.values) {
      node.dispose();
    }
    _dictation?.dispose();
    _previews.dispose();
    outbox.dispose();
    _chat.dispose();
    composer.dispose();
    _focus.dispose();
    _scroll.dispose();
    _chatScroll.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final t = AppLocalizations.of(context);
    composer
      ..unavailableLabel = t.unavailableItem
      ..refBuilder = (ref, selected) {
        final (:current, :listed) = standing(ref, _catalog);
        return RefChip(
          ref,
          attention: !current,
          label: ref.unavailable
              ? t.unavailableItem
              : current
              ? ref.label
              : listed == null
              ? t.labelGone(ref.label)
              : t.labelChanged(ref.label),
          icon: ref.kind == 'paste'
              ? Icons.notes
              : ref.kind == 'reference'
              ? targetIcon(ref.target)
              : Icons.description_outlined,
          selected: selected,
        );
      };

    return Scaffold(
      body: SafeArea(
        child: LayoutBuilder(
          builder: (context, constraints) {
            final wide = constraints.maxWidth >= _wideAt;
            final main =
                outbox.requests.isEmpty &&
                    outbox.removed == null &&
                    _chat.turns.isEmpty &&
                    !_expanded
                ? LayoutBuilder(builder: _welcome)
                : Padding(
                    padding: EdgeInsets.fromLTRB(
                      wide ? 32 : 16,
                      0,
                      wide ? 32 : 16,
                      wide ? 24 : 16,
                    ),
                    child: Align(
                      alignment: Alignment.topCenter,
                      child: ConstrainedBox(
                        constraints: const BoxConstraints(maxWidth: 720),
                        child: LayoutBuilder(builder: _conversation),
                      ),
                    ),
                  );
            // One chat needs no list of places beside it.
            return Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                // Capped so large text cannot push the editor off screen.
                MediaQuery.withClampedTextScaling(
                  maxScaleFactor: 1.4,
                  child: _header(context),
                ),
                Expanded(child: main),
              ],
            );
          },
        ),
      ),
    );
  }

  Widget _header(BuildContext context) {
    final t = AppLocalizations.of(context);
    final c = SandyColors.of(context);
    final text = Theme.of(context).textTheme;
    final narrow = MediaQuery.sizeOf(context).width <= 480;
    return Container(
      constraints: const BoxConstraints(minHeight: 60),
      // The buttons bring 8 of their own.
      padding: EdgeInsetsDirectional.fromSTEB(
        narrow ? 16 : 24,
        6,
        narrow ? 8 : 16,
        6,
      ),
      decoration: BoxDecoration(
        color: c.surface,
        border: Border(bottom: BorderSide(color: c.line)),
      ),
      child: Row(
        children: [
          Expanded(
            // A saved request says itself that it waits.
            child: MergeSemantics(
              child: Column(
                mainAxisSize: MainAxisSize.min,
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Semantics(
                    header: true,
                    child: Text(
                      t.appName,
                      style: text.titleLarge!.copyWith(
                        fontSize: 20,
                        height: 1.2,
                      ),
                    ),
                  ),
                  Text(
                    t.tagline,
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                    style: text.bodySmall!.copyWith(color: c.muted),
                  ),
                ],
              ),
            ),
          ),
          if (_chat.brain?.status == BrainStatus.ready) ...[
            _brainMenu(context),
            SizedBox(width: narrow ? 0 : 8),
          ],
          _languageMenu(context),
        ],
      ),
    );
  }

  ButtonStyle _headerButton(BuildContext context) => TextButton.styleFrom(
    foregroundColor: SandyColors.of(context).ink2,
    padding: const EdgeInsets.symmetric(horizontal: 8),
    textStyle: MediaQuery.sizeOf(context).width <= 480
        ? Theme.of(context).textTheme.labelLarge!.copyWith(fontSize: 13)
        : null,
  );

  Widget _conversation(BuildContext context, BoxConstraints constraints) {
    final notice = _noticeView(context);

    final scale = MediaQuery.textScalerOf(context);
    final composerBox = _composerBox(context, constraints);
    final extras = _extras(context);
    Widget scrolling(List<Widget> slivers, {bool shrink = false}) =>
        CustomScrollView(
          key: const Key('extras'),
          shrinkWrap: shrink,
          slivers: slivers,
        );
    Widget box(Widget child) => SliverToBoxAdapter(child: child);
    _boxScrolls = false;

    if (_expanded) {
      return Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          ?notice,
          const SizedBox(height: 12),
          if (extras.isNotEmpty)
            ConstrainedBox(
              constraints: BoxConstraints(
                maxHeight: constraints.maxHeight * .3,
              ),
              child: scrolling(extras, shrink: true),
            ),
          Expanded(child: composerBox),
        ],
      );
    }

    final history = [
      ?notice,
      if (outbox.removed != null) _removedLine(context),
    ];
    // Newest first, as both lists below are built from the composer upwards.
    final waiting = [
      for (var i = outbox.requests.length - 1; i >= 0; i--)
        if (_onItsWay(outbox.requests[i]))
          _workingView(outbox.requests[i])
        else
          _savedView(i),
    ];
    final chat = [
      // Nearest the box, where the person looks.
      if (_connectCard() case final card?)
        Padding(padding: const EdgeInsets.only(top: 16), child: card),
      for (final turn in _chat.turns.reversed)
        _turnView(turn, constraints.maxHeight),
    ];
    _lookForQuestion();
    // The way back to a question that is out of sight, or under an older
    // message.
    final asking = _asking;
    final leadBack =
        asking != null && (_questionAway || asking != _chat.turns.last)
        ? Padding(
            padding: const EdgeInsets.only(bottom: 8),
            child: WorkLine(
              AppLocalizations.of(context).hasQuestion,
              attention: true,
              quiet: true,
              steps: [
                (
                  'show-question',
                  AppLocalizations.of(context).showQuestion,
                  _showQuestion,
                ),
              ],
            ),
          )
        : null;
    final running = _running;
    final working = running == null
        ? null
        : WorkingLine(
            running.work!.began,
            key: ValueKey(running.messageId),
            onStop: () => _control(running.work!, WorkControl.stop),
          );
    if (constraints.maxHeight < scale.scale(320)) {
      // Too short to dock: everything scrolls, starting at the editor.
      _boxScrolls = true;
      return CustomScrollView(
        controller: _chatScroll,
        physics: KeepsPlace(_shift),
        reverse: true,
        slivers: [
          box(composerBox),
          const SliverToBoxAdapter(child: SizedBox(height: 12)),
          if (working != null) box(working),
          if (leadBack != null) box(leadBack),
          ...extras.reversed,
          for (final line in [...history, ...waiting, ...chat]) box(line),
        ],
      );
    }

    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Expanded(
          child: ClipRect(
            clipper: const _RoomBeside(),
            child: NotificationListener<ScrollEndNotification>(
              onNotification: (_) {
                _lookForQuestion();
                return false;
              },
              child: KeyedSubtree(
                key: _chatArea,
                // Tab goes through the chat as one, top to bottom. What is
                // scrolled out of sight does not mix with what stands outside.
                child: FocusTraversalGroup(
                  child: LayoutBuilder(
                    // A short talk begins at the top and grows down, so that
                    // nothing in it moves.
                    builder: (context, area) => Align(
                      alignment: Alignment.topCenter,
                      child: ListView(
                        key: const Key('extras-chat'),
                        controller: _chatScroll,
                        physics: KeepsPlace(_shift),
                        // Reversed: the first child sits nearest the composer.
                        reverse: true,
                        shrinkWrap: true,
                        clipBehavior: Clip.none,
                        padding: const EdgeInsets.symmetric(vertical: 12),
                        // While a question is open every row is built, so that
                        // the keyboard finds its cards however far up they are.
                        scrollCacheExtent: asking == null
                            ? null
                            : const ScrollCacheExtent.pixels(1e7),
                        children: [
                          ...history,
                          for (final (i, row) in [...waiting, ...chat].indexed)
                            i == 0 && _hasRoom
                                ? ConstrainedBox(
                                    constraints: BoxConstraints(
                                      minHeight: math.max(
                                        0,
                                        area.maxHeight - 24,
                                      ),
                                    ),
                                    child: row,
                                  )
                                : row,
                        ],
                      ),
                    ),
                  ),
                ),
              ),
            ),
          ),
        ),
        if (extras.isNotEmpty || _suggestion != null)
          ConstrainedBox(
            constraints: BoxConstraints(maxHeight: constraints.maxHeight * .4),
            child: scrolling([
              ...extras,
              if (_suggestion case final suggestion?)
                box(_suggestionView(context, suggestion)),
            ], shrink: true),
          ),
        ?leadBack,
        ?working,
        composerBox,
      ],
    );
  }

  /// What stands beside the box: a long paste, a picture of the screen, where
  /// the files go and the one that was removed. Each is a sliver.
  List<Widget> _extras(BuildContext context) {
    final t = AppLocalizations.of(context);
    final c = SandyColors.of(context);
    final text = Theme.of(context).textTheme;
    final computer = widget.ports.transfer?.computer ?? thisComputer;
    final muted = text.bodySmall!.copyWith(color: c.muted);

    Widget line(Widget label, List<Widget> actions, {Key? key}) => Padding(
      key: key,
      padding: const EdgeInsetsDirectional.fromSTEB(_textInset, 4, 4, 4),
      child: Wrap(
        alignment: WrapAlignment.spaceBetween,
        crossAxisAlignment: WrapCrossAlignment.center,
        spacing: 8,
        children: [
          label,
          Wrap(children: actions),
        ],
      ),
    );
    Widget action(String key, String label, VoidCallback run) =>
        TextButton(key: Key(key), onPressed: run, child: Text(label));

    final offer = _offer;
    final removed = _removedFile;
    final folded = [
      for (final ref in composer.refs)
        if (ref.fold != null) ref,
    ];
    final widgets = <Widget>[
      if (offer != null)
        line(
          Text(
            t.longPaste(
              formatSize(
                utf8
                    .encode(composer.text.substring(offer.start, offer.end))
                    .length,
                _language,
              ),
              _firstLine(composer.text.substring(offer.start, offer.end)),
            ),
            style: text.bodyMedium,
          ),
          [
            action('fold', t.attachAsText, () {
              composer.fold(offer.start, offer.end);
              _focus.requestFocus();
            }),
            action('keep-text', t.keepAsText, () {
              setState(() => _offer = null);
              _focus.requestFocus();
            }),
          ],
          key: const Key('long-paste'),
        ),
      for (final ref in folded)
        line(
          Text(
            '${ref.label}, ${formatSize(ref.size ?? 0, _language)}',
            maxLines: 1,
            overflow: TextOverflow.ellipsis,
            style: text.bodyMedium,
          ),
          [
            action('unfold-${ref.id}', t.showAsText, () {
              composer.unfold(ref.id);
              _focus.requestFocus();
            }),
          ],
        ),
      if (_screen case final screen?)
        line(
          key: const Key('screen'),
          Semantics(
            liveRegion: true,
            child: Text(
              screen.phase == CapturePhase.denied
                  ? t.screenDenied
                  : t.takingScreen,
              style: text.bodyMedium,
            ),
          ),
          [
            if (screen.phase == CapturePhase.denied)
              action('screen-dismiss', t.dismiss, () {
                setState(() => _screen = null);
                _focus.requestFocus();
              })
            else
              action('screen-cancel', t.cancel, () {
                widget.ports.capture!.cancel();
                _focus.requestFocus();
              }),
          ],
        ),
      // On this computer they go nowhere.
      if (_attached.isNotEmpty && computer != thisComputer)
        line(Text(t.filesGoTo(computer), style: muted), const []),
    ];

    return [
      for (final widget in widgets) SliverToBoxAdapter(child: widget),
      if (removed != null)
        SliverToBoxAdapter(
          child: line(Text(t.removedFile(removed.file.label), style: muted), [
            action('undo-remove', t.undo, _restoreFile),
          ]),
        ),
    ];
  }

  static String _firstLine(String text) => text
      .split('\n')
      .map((l) => l.replaceAll(placeholder, '').trim())
      .firstWhere((l) => l.isNotEmpty, orElse: () => '')
      .characters
      .take(60)
      .toString();

  Widget _suggestionView(BuildContext context, String suggestion) {
    final t = AppLocalizations.of(context);
    final c = SandyColors.of(context);
    final text = Theme.of(context).textTheme;
    final platform = Theme.of(context).platform;
    return Padding(
      key: const Key('suggestion'),
      padding: const EdgeInsetsDirectional.fromSTEB(0, 4, 0, 4),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Padding(
            padding: const EdgeInsetsDirectional.only(start: _textInset),
            child: Text(
              [
                t.suggestion,
                if (isDesktop(platform))
                  t.suggestionKey(
                    platform == TargetPlatform.macOS ? 'Cmd+J' : 'Ctrl+J',
                  ),
              ].join('. '),
              style: text.bodySmall!.copyWith(color: c.muted),
            ),
          ),
          TextButton(
            key: const Key('take-suggestion'),
            onPressed: _takeSuggestion,
            style: TextButton.styleFrom(
              foregroundColor: c.ink2,
              alignment: AlignmentDirectional.centerStart,
              padding: const EdgeInsetsDirectional.fromSTEB(
                _textInset,
                8,
                8,
                8,
              ),
              visualDensity: VisualDensity.standard,
            ),
            child: Text(suggestion),
          ),
        ],
      ),
    );
  }

  Widget _suggestionList(BuildContext context) {
    final anchor = _anchor;
    final overlay = Overlay.of(context).context.findRenderObject();
    if (anchor == null || overlay is! RenderBox || !picker.isOpen) {
      return const SizedBox.shrink();
    }
    final media = MediaQuery.of(context);
    final caret = overlay.globalToLocal(anchor.topLeft) & anchor.size;
    final bottom = overlay.size.height - media.viewInsets.bottom;
    final below = bottom - caret.bottom - 12;
    final above = caret.top - media.padding.top - 12;
    final down = below >= 240 || below >= above;
    final width = math.min(340.0, overlay.size.width - 16);
    return Positioned(
      left: math.max(
        8,
        math.min(caret.left - 16, overlay.size.width - width - 8),
      ),
      top: down ? caret.bottom + 4 : null,
      bottom: down ? null : overlay.size.height - caret.top + 4,
      width: width,
      child: TextFieldTapRegion(
        child: ConstrainedBox(
          constraints: BoxConstraints(
            maxHeight: math.max(96, math.min(320, down ? below : above)),
          ),
          child: SuggestionPanel(
            picker: picker,
            loading: _catalog == null && widget.ports.catalog != null,
            language: _language,
            onChoose: _choose,
          ),
        ),
      ),
    );
  }

  /// Nothing asked yet. The question and the editor come first, and everything
  /// scrolls together when large text or a keyboard leaves little room.
  Widget _welcome(BuildContext context, BoxConstraints constraints) {
    final t = AppLocalizations.of(context);
    final c = SandyColors.of(context);
    final text = Theme.of(context).textTheme;
    final width = math.min(720.0, constraints.maxWidth - 32);
    final inset = (constraints.maxWidth - width) / 2;
    final notice = _noticeView(context);
    final beside = [
      ..._extras(context),
      if (_suggestion case final suggestion?)
        SliverToBoxAdapter(child: _suggestionView(context, suggestion)),
    ];
    // A keyboard and large text leave no room for a heading and Send together.
    final scale = MediaQuery.textScalerOf(context);
    final cramped = constraints.maxHeight < scale.scale(260);
    final tight = constraints.maxHeight < scale.scale(440);
    return CustomScrollView(
      slivers: [
        SliverToBoxAdapter(
          child: Padding(
            padding: EdgeInsets.fromLTRB(
              inset,
              // The facts of a way are long: they start higher, so that the
              // button under them stays in view.
              cramped
                  ? 8
                  : tight || _way != null
                  ? 16
                  : ((constraints.maxHeight + 60) * .15).clamp(40, 140),
              inset,
              0,
            ),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                if (!cramped) ...[
                  // Already large, so it need not double as well.
                  MediaQuery.withClampedTextScaling(
                    maxScaleFactor: 1.4,
                    child: Semantics(
                      header: true,
                      child: Text(
                        t.emptyPrompt,
                        style: constraints.maxWidth <= 480
                            ? text.headlineSmall!.copyWith(height: 1.15)
                            : text.headlineMedium,
                      ),
                    ),
                  ),
                  if (!tight) ...[
                    const SizedBox(height: 8),
                    Text(
                      _dictation == null ? t.emptyHelpNoVoice : t.emptyHelp,
                      style: text.bodyLarge!.copyWith(color: c.ink2),
                    ),
                  ],
                ],
                ?notice,
                // The sheets bring room of their own above them.
                SizedBox(
                  height: cramped
                      ? 0
                      : composer.files.isEmpty
                      ? 28
                      : 28 - SheetSize.over,
                ),
                if (_connectCard() case final card?) ...[
                  card,
                  const SizedBox(height: 12),
                  if (_chat.brain?.status != BrainStatus.ready)
                    Padding(
                      padding: const EdgeInsets.only(bottom: 8),
                      child: Text(
                        t.connectKept,
                        style: text.bodySmall!.copyWith(color: c.ink2),
                      ),
                    ),
                ],
                _composerBox(
                  context,
                  constraints,
                  margin: 24,
                  // What follows a long text stays in view.
                  share: beside.isEmpty || composer.files.isNotEmpty ? .6 : .45,
                ),
              ],
            ),
          ),
        ),
        for (final sliver in beside)
          SliverPadding(
            padding: EdgeInsets.symmetric(horizontal: inset),
            sliver: sliver,
          ),
        // Said on the first screen, also while something is being written.
        SliverFillRemaining(
          hasScrollBody: false,
          child: Align(
            alignment: Alignment.bottomCenter,
            child: Padding(
              padding: EdgeInsets.fromLTRB(inset, 24, inset, 16),
              // A menu that covers half of it would leave half a sentence.
              child: Visibility.maintain(
                visible: !_plus.isOpen && !_pace.isOpen,
                child: Text(
                  t.earlyNote,
                  textAlign: TextAlign.center,
                  style: text.bodySmall!.copyWith(color: c.muted),
                ),
              ),
            ),
          ),
        ),
      ],
    );
  }

  /// The editor with its save warning. It keeps its place in the tree while its
  /// surroundings change.
  Widget _composerBox(
    BuildContext context,
    BoxConstraints constraints, {
    double share = .7,
    double margin = 8,
  }) {
    final t = AppLocalizations.of(context);
    final c = SandyColors.of(context);
    final scale = MediaQuery.textScalerOf(context);
    // Its own buttons must still fit when large text meets a keyboard.
    final height = _expanded
        ? double.infinity
        : math.min(
            math.max(constraints.maxHeight * share, scale.scale(220)),
            math.max(0.0, constraints.maxHeight - margin),
          );
    return Column(
      key: _composerKey,
      mainAxisSize: _expanded ? MainAxisSize.max : MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        // One tree in every mode, so growing keeps an active composition.
        Flexible(
          fit: _expanded ? FlexFit.tight : FlexFit.loose,
          child: ConstrainedBox(
            constraints: BoxConstraints(maxHeight: height),
            child: OverlayPortal(
              controller: _portal,
              overlayChildBuilder: _suggestionList,
              child: Stack(
                fit: StackFit.passthrough,
                children: [
                  Offstage(
                    offstage: _over > 0,
                    child: _composerView(context, height),
                  ),
                  if (_over > 0) DropHere(_over),
                ],
              ),
            ),
          ),
        ),
        if (_saveFailed)
          Container(
            margin: const EdgeInsets.only(top: 4),
            padding: const EdgeInsets.symmetric(horizontal: 16, vertical: 8),
            decoration: BoxDecoration(
              color: c.attentionGround,
              borderRadius: BorderRadius.circular(10),
            ),
            child: Semantics(
              liveRegion: true,
              child: Text(
                t.notSaved,
                style: Theme.of(context).textTheme.bodySmall!
                    .copyWith(color: c.attention),
              ),
            ),
          ),
      ],
    );
  }

  /// A composer control: with its word on a wide layout, named for reading and
  /// on long press on a phone.
  Widget _tool(
    BuildContext context,
    String key,
    IconData icon,
    String word,
    VoidCallback onPressed, {
    String? tooltip,
    bool alwaysNamed = false,
  }) {
    if (MediaQuery.sizeOf(context).width < _wideAt && !alwaysNamed) {
      return IconButton(
        key: Key(key),
        tooltip: tooltip ?? word,
        icon: Icon(icon),
        onPressed: onPressed,
      );
    }
    return TextButton.icon(
      key: Key(key),
      style: TextButton.styleFrom(
        foregroundColor: SandyColors.of(context).ink2,
        minimumSize: Size(40, isDesktop(Theme.of(context).platform) ? 40 : 48),
        padding: const EdgeInsets.symmetric(horizontal: 8),
        visualDensity: VisualDensity.standard,
        tapTargetSize: MaterialTapTargetSize.shrinkWrap,
      ),
      icon: Icon(icon, size: 20),
      label: Text(word),
      onPressed: onPressed,
    );
  }

  Widget _composerView(BuildContext context, double height) {
    final t = AppLocalizations.of(context);
    final c = SandyColors.of(context);
    final text = Theme.of(context).textTheme;
    final reply = widget.settings.replies[scope.channel] as Map?;
    final problem = _problem();
    final quiet = text.bodySmall!.copyWith(color: c.ink2);
    final desktop = isDesktop(Theme.of(context).platform);
    final dictation = _dictation;
    final files = composer.files;
    // Two lines of text and the buttons come before whole pages.
    final scale = MediaQuery.textScalerOf(context);
    final twoRows = Composer.twoRows(
      context,
      MediaQuery.sizeOf(context).width - 48,
    );
    final size = SheetSize.of(
      context,
      height - scale.scale(42) - (twoRows ? 150 : 86),
    );
    final long =
        composer.text.contains('\n') || composer.text.length > 160 || _expanded;
    // It comes when there is something to format.
    final formats =
        composer.text.isNotEmpty &&
        (!composer.selection.isCollapsed || composer.marks.isNotEmpty);

    return Composer(
      controller: composer,
      focusNode: _focus,
      scrollController: _scroll,
      label: t.composerLabel,
      hint: _asking != null
          ? t.composerHintAnswer
          : _chat.turns.isEmpty
          ? t.composerHint
          : t.composerHintNext,
      sendLabel: t.send,
      onSend: send,
      enterAddsLine: widget.settings.enterAddsLine,
      expanded: _expanded,
      intercept: _pickerKey,
      onLink: _editLink,
      onExpand: _toggleExpanded,
      onAttach: widget.ports.files == null ? null : browse,
      onSuggestion: _takeSuggestion,
      sheets: files.isEmpty
          ? null
          : Sheets(
              sheets: [for (final file in files) _sheet(context, file)],
              size: size,
              node: (id) => _node('file $id'),
              onMenu: _fileMenu,
              onMove: _moveFile,
              onRemove: _removeFile,
              onReplace: widget.ports.files == null ? null : _replaceFile,
            ),
      rise: files.isEmpty ? 0 : size.rise,
      cover: dictation == null || dictation.state == Speaking.off
          ? null
          : DictationView(
              dictation,
              node: _node('dictation'),
              before: _besideCaret().$1,
              after: _besideCaret().$2,
            ),
      header: scope.replyId == null && scope.editId == null && problem == null
          ? null
          : Padding(
              padding: const EdgeInsets.fromLTRB(16, 8, 8, 0),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  if (scope.editId != null)
                    Row(
                      children: [
                        Expanded(child: Text(t.changingRequest, style: quiet)),
                        _tool(
                          context,
                          'cancel-edit',
                          Icons.close,
                          t.cancel,
                          _finishEdit,
                          alwaysNamed: true,
                        ),
                      ],
                    ),
                  if (scope.replyId != null)
                    Row(
                      children: [
                        Expanded(
                          child: Text(
                            t.replyingTo('${reply?['excerpt'] ?? ''}'),
                            style: quiet,
                            maxLines: 1,
                            overflow: TextOverflow.ellipsis,
                          ),
                        ),
                        _tool(
                          context,
                          'cancel-reply',
                          Icons.close,
                          t.cancel,
                          () {
                            setReplyTarget(null);
                            _focus.requestFocus();
                          },
                          alwaysNamed: true,
                        ),
                      ],
                    ),
                  if (problem != null) _problemLine(context, problem),
                ],
              ),
            ),
      tools: [
        _plusButton(context, desktop),
        _paceButton(context),
        if (formats) _formatButton(context),
        if (long)
          _tool(
            context,
            'expand',
            _expanded ? Icons.close_fullscreen : Icons.open_in_full,
            _expanded ? t.smallEditor : t.fullEditor,
            _toggleExpanded,
          ),
      ],
      end: [
        if (dictation != null)
          IconButton(
            key: const Key('mic'),
            tooltip: t.dictate,
            icon: const Icon(Icons.mic_none),
            onPressed: () => dictation.start(_language),
          ),
      ],
    );
  }

  /// An attached file, or one Sandy made, as its sheet shows it.
  Sheet _sheet(BuildContext context, Ref file) {
    final t = AppLocalizations.of(context);
    if (file.unavailable) return Sheet(file, '');
    final computer = widget.ports.transfer?.computer ?? '';
    if (file.target == 'result') {
      final made = _made.where((made) => made.fileId == file.id).firstOrNull;
      return Sheet(
        file,
        fileFact(
          t,
          file.label,
          _language,
          size: made?.size,
          pages: made?.pages,
        ),
        picture: _chat.pictures[file.id],
      );
    }
    final preview = _previews.of(file);
    return Sheet(
      file,
      // One that lies on the computer already says how much can be read of it.
      file.digest != null && !file.elsewhere(computer)
          ? itemState(t, file, computer)
          : fileFact(
              t,
              file.label,
              _language,
              size: file.size,
              pages: preview?.pages,
            ),
      picture: preview == null ? null : MemoryImage(preview.picture),
    );
  }

  /// The files Sandy made in this chat, newest first.
  Iterable<MadeFile> get _made =>
      _chat.turns.reversed.expand((turn) => turn.reply?.files ?? const []);

  /// Opens or closes a menu of the box. One asked for from the keyboard takes
  /// it, as the caret is not in the text.
  void _toggleMenu(MenuController menu) {
    if (menu.isOpen) return menu.close();
    setState(() => _menuByKey = !_focus.hasPrimaryFocus);
    menu.open();
  }

  /// A menu of the box below or above its button, which stays marked while it
  /// is open.
  Widget _boxMenu(
    MenuController menu,
    Widget Function(BuildContext context, VoidCallback onPressed) button,
    Widget Function() content,
  ) => RawMenuAnchor(
    controller: menu,
    onOpen: () => setState(() {}),
    onClose: () {
      if (!mounted) return;
      setState(() {});
      _focus.requestFocus();
    },
    overlayBuilder: (context, info) => _menuPanel(
      context,
      info,
      CallbackShortcuts(
        bindings: {
          const SingleActivator(LogicalKeyboardKey.escape): menu.close,
        },
        child: content(),
      ),
      width: MediaQuery.textScalerOf(context).scale(336),
      // The bar and the border of the box lie between.
      gap: 13.5,
    ),
    child: TextFieldTapRegion(
      child: Builder(
        builder: (context) => button(context, () => _toggleMenu(menu)),
      ),
    ),
  );

  ButtonStyle _marked(BuildContext context, MenuController menu) {
    final c = SandyColors.of(context);
    return ButtonStyle(
      backgroundColor: menu.isOpen ? WidgetStatePropertyAll(c.docket) : null,
      foregroundColor: WidgetStatePropertyAll(menu.isOpen ? c.ink : c.ink2),
    );
  }

  Widget _plusButton(BuildContext context, bool desktop) {
    final t = AppLocalizations.of(context);
    Widget button(BuildContext context, VoidCallback onPressed) => IconButton(
      key: const Key('add'),
      tooltip: t.attach,
      style: _marked(context, _plus),
      icon: const Icon(Icons.add),
      onPressed: onPressed,
    );
    if (widget.ports.catalog != null) {
      return desktop
          ? _boxMenu(_plus, button, () => _choiceMenu(_plus.close))
          : button(context, _openSheet);
    }
    VoidCallback run(VoidCallback go) => () {
      _plus.close();
      go();
    };
    final files = widget.ports.files;
    return _boxMenu(
      _plus,
      button,
      () => PlusMenu(
        takesFocus: _menuByKey,
        onFiles: files == null ? null : run(browse),
        onPhotos: files == null ? null : run(() => browse(pictures: true)),
        onScreen: _takesScreen ? run(_takeScreen) : null,
        results: [
          for (final file in _made)
            (
              file: file,
              picture: _chat.pictures[file.fileId],
              added: composer.files.any((f) => f.id == file.fileId),
            ),
        ],
        onResult: (file) {
          _plus.close();
          composer.addFiles([
            Ref.reference('result', file.fileId, '${file.version}', file.name),
          ]);
        },
        search: _chat.search,
        onSearch: _controlSearch,
      ),
    );
  }

  Widget _paceButton(BuildContext context) {
    final t = AppLocalizations.of(context);
    final settings = widget.settings;
    final word = settings.careful ? t.paceCareful : t.paceQuick;
    final narrow = MediaQuery.sizeOf(context).width <= 480;
    return _boxMenu(
      _pace,
      (context, onPressed) => Tooltip(
        message: t.paceNow(word),
        child: TextButton(
          key: const Key('pace'),
          style: TextButton.styleFrom(
            minimumSize: Size(
              40,
              isDesktop(Theme.of(context).platform) ? 40 : 48,
            ),
            padding: EdgeInsets.symmetric(horizontal: narrow ? 8 : 12),
            visualDensity: VisualDensity.standard,
            tapTargetSize: MaterialTapTargetSize.shrinkWrap,
          ).merge(_marked(context, _pace)),
          onPressed: onPressed,
          child: Row(
            mainAxisSize: MainAxisSize.min,
            spacing: narrow ? 6 : 8,
            children: [
              Icon(paceIcon(settings.careful), size: 20),
              Text(word),
              const Icon(Icons.keyboard_arrow_down, size: 20),
            ],
          ),
        ),
      ),
      () => PaceMenu(
        takesFocus: _menuByKey,
        careful: settings.careful,
        onPace: (careful) {
          setState(() => settings.careful = careful);
          widget.store.saveSettings(settings);
          _pace.close();
        },
      ),
    );
  }

  Widget _formatButton(BuildContext context) {
    final t = AppLocalizations.of(context);
    final c = SandyColors.of(context);
    final platform = Theme.of(context).platform;
    final command = platform == TargetPlatform.macOS ? 'Cmd' : 'Ctrl';
    Widget item(
      String key,
      IconData icon,
      String label,
      String shortcut,
      VoidCallback run, [
      bool on = false,
    ]) => MenuItemButton(
      key: Key('format-$key'),
      requestFocusOnHover: false,
      leadingIcon: Icon(icon, size: 20),
      trailingIcon: Icon(
        Icons.check,
        size: 20,
        color: on ? null : Colors.transparent,
      ),
      onPressed: () {
        _format.close();
        run();
      },
      child: SizedBox(
        width: 160,
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Text(label),
            if (isDesktop(platform))
              Text(
                shortcut,
                style: Theme.of(context).textTheme.bodySmall!
                    .copyWith(color: c.muted),
              ),
          ],
        ),
      ),
    );
    Widget mark(String name, IconData icon, String label, String shortcut) =>
        item(
          name,
          icon,
          label,
          shortcut,
          () => composer.toggleMark(name),
          composer.hasMark(name),
        );

    return RawMenuAnchor(
      controller: _format,
      overlayBuilder: (context, info) => _menuPanel(
        context,
        info,
        SingleChildScrollView(
          padding: const EdgeInsets.symmetric(vertical: 4),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              mark('bold', Icons.format_bold, t.bold, '$command+B'),
              mark('italic', Icons.format_italic, t.italic, '$command+I'),
              mark('code', Icons.code, t.code, '$command+E'),
              mark(
                'code_block',
                Icons.data_object,
                t.codeBlock,
                '$command+Shift+C',
              ),
              mark('quote', Icons.format_quote, t.quote, '$command+Shift+9'),
              mark('heading', Icons.title, t.heading, '$command+Shift+H'),
              mark(
                'bullet',
                Icons.format_list_bulleted,
                t.list,
                '$command+Shift+8',
              ),
              item('link', Icons.link, t.link, '$command+K', _editLink),
            ],
          ),
        ),
        needs: 400,
      ),
      child: TextFieldTapRegion(
        child: _tool(
          context,
          'format',
          Icons.text_format,
          t.format,
          () => _format.isOpen ? _format.close() : _format.open(),
        ),
      ),
    );
  }

  Widget _languageMenu(BuildContext context) {
    final t = AppLocalizations.of(context);
    final platform = Theme.of(context).platform;
    final chosen = widget.settings.language;

    // Menu buttons do not wrap their label by themselves.
    final labelWidth =
        math.min(300.0, MediaQuery.sizeOf(context).width - 16) - 80;
    Widget wrapping(Widget label) => SizedBox(width: labelWidth, child: label);

    Widget item(String key, String? code, String label) => MenuItemButton(
      key: Key(key),
      // Hovering must not pull focus out of an active composition.
      requestFocusOnHover: false,
      trailingIcon: Icon(
        Icons.check,
        size: 20,
        color: chosen == code ? null : Colors.transparent,
      ),
      onPressed: () {
        _menu.close();
        widget.onLanguage(code);
      },
      child: wrapping(Text(label)),
    );

    final menu = [
      item('lang-device', null, t.useDeviceLanguage),
      // Each language is named in itself.
      item('lang-en', 'en', 'English'),
      item('lang-id', 'id', 'Bahasa Indonesia'),
      if (widget.ports.suggester != null)
        CheckboxMenuButton(
          key: const Key('lang-suggestions'),
          value: widget.settings.suggestions,
          onChanged: (value) {
            _menu.close();
            setState(() => widget.settings.suggestions = value!);
            widget.store.saveSettings(widget.settings);
          },
          child: wrapping(Text(t.suggestions)),
        ),
      if (isDesktop(platform)) ...[
        const Divider(),
        CheckboxMenuButton(
          key: const Key('lang-enter'),
          value: widget.settings.enterAddsLine,
          onChanged: (value) {
            _menu.close();
            setState(() => widget.settings.enterAddsLine = value!);
            widget.store.saveSettings(widget.settings);
          },
          child: wrapping(
            Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Text(t.enterAddsLine),
                Text(
                  t.enterAddsLineHint(
                    platform == TargetPlatform.macOS
                        ? 'Cmd+Enter'
                        : 'Ctrl+Enter',
                  ),
                  style: Theme.of(context).textTheme.bodySmall,
                ),
              ],
            ),
          ),
        ),
      ],
    ];

    void toggle() => _menu.isOpen ? _menu.close() : _menu.open();

    // Not MenuAnchor: it moves focus into the menu as it opens, which would
    // end an active composition just to change the language of the controls.
    return RawMenuAnchor(
      controller: _menu,
      overlayBuilder: (context, info) => _menuPanel(
        context,
        info,
        SingleChildScrollView(
          padding: const EdgeInsets.symmetric(vertical: 4),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: menu,
          ),
        ),
      ),
      child: TextFieldTapRegion(
        child: TextButton.icon(
          key: const Key('language'),
          style: _headerButton(context),
          icon: const Icon(Icons.language, size: 20),
          label: Text(t.language),
          onPressed: toggle,
        ),
      ),
    );
  }

  /// Opens towards the middle of the screen and stays on it. Before anything is
  /// asked there is room under the box, so its menus open downward.
  Widget _menuPanel(
    BuildContext context,
    RawMenuOverlayInfo info,
    Widget content, {
    double width = 300,
    double gap = 4,
    double needs = 250,
  }) {
    final c = SandyColors.of(context);
    final anchor = info.anchorRect, all = info.overlaySize;
    final edge = all.width <= 480 ? 16.0 : 8.0;
    final wide = math.min(width, all.width - 2 * edge);
    final under = all.height - anchor.bottom - gap;
    // Under the box of an empty chat, unless what it [needs] fits only above.
    final below =
        anchor.center.dy < all.height / 2 ||
        (_chat.turns.isEmpty &&
            (under > anchor.top ||
                under >= MediaQuery.textScalerOf(context).scale(needs)));
    final room = below ? under : anchor.top - 4;
    return Positioned(
      left: math.max(edge, math.min(anchor.left, all.width - wide - edge)),
      top: below ? anchor.bottom + gap : null,
      bottom: below ? null : all.height - anchor.top + 4,
      width: wide,
      child: TapRegion(
        groupId: info.tapRegionGroupId,
        child: TextFieldTapRegion(
          child: Container(
            constraints: BoxConstraints(
              maxHeight: math.max(48, math.min(520, room - 8)),
            ),
            clipBehavior: Clip.antiAlias,
            decoration: BoxDecoration(
              color: c.raised,
              borderRadius: BorderRadius.circular(14),
              border: Border.all(color: c.line),
              boxShadow: const [
                BoxShadow(
                  color: Color.fromRGBO(20, 36, 31, .18),
                  blurRadius: 32,
                  offset: Offset(0, 12),
                ),
              ],
            ),
            child: Material(type: MaterialType.transparency, child: content),
          ),
        ),
      ),
    );
  }

  Widget? _noticeView(BuildContext context) {
    final notice = _notice;
    if (notice == null && !_helperDown) return null;
    final t = AppLocalizations.of(context);
    final c = SandyColors.of(context);
    final message = _helperDown
        ? t.helperDown
        : switch (notice!) {
            _Notice.preserved => t.preservedDraft,
            _Notice.updateNeeded => t.updateNeeded,
            _Notice.refused => t.refused,
          };
    return Semantics(
      liveRegion: true,
      container: true,
      child: Container(
        margin: const EdgeInsets.only(top: 8),
        padding: const EdgeInsetsDirectional.fromSTEB(12, 4, 4, 4),
        decoration: BoxDecoration(
          color: c.attentionGround,
          borderRadius: BorderRadius.circular(10),
        ),
        child: Row(
          children: [
            Expanded(
              child: Padding(
                padding: const EdgeInsets.symmetric(vertical: 8),
                child: Text(
                  message,
                  style: Theme.of(context).textTheme.bodyMedium!
                      .copyWith(color: c.attention),
                ),
              ),
            ),
            if (_helperDown)
              TextButton(
                style: TextButton.styleFrom(foregroundColor: c.attention),
                onPressed: _tryHelperAgain,
                child: Text(t.retry),
              )
            else
              IconButton(
                tooltip: t.dismiss,
                color: c.attention,
                icon: const Icon(Icons.close),
                onPressed: () => setState(() => _notice = null),
              ),
          ],
        ),
      ),
    );
  }

  Widget _removedLine(BuildContext context) {
    final t = AppLocalizations.of(context);
    final c = SandyColors.of(context);
    return Padding(
      padding: const EdgeInsets.only(top: 4),
      child: Wrap(
        alignment: WrapAlignment.end,
        crossAxisAlignment: WrapCrossAlignment.center,
        children: [
          Text(
            t.removedRequest,
            style: Theme.of(context).textTheme.bodySmall!
                .copyWith(color: c.muted),
          ),
          TextButton(
            key: const Key('undo-request'),
            focusNode: _node('undo-request'),
            onPressed: _restoreRequest,
            child: Text(t.undo),
          ),
        ],
      ),
    );
  }

  /// Sandy is at work on it as far as the person can tell.
  bool _onItsWay(SavedRequest request) =>
      widget.host != null &&
      !_helperDown &&
      const {
        RequestStatus.copying,
        RequestStatus.sending,
        // Held by the program, and about to stand in the chat.
        RequestStatus.sent,
      }.contains(outbox.statusOf(request));

  /// A request on its way, in the form it keeps once it is in the chat, so
  /// nothing jumps when it gets there.
  Widget _workingView(SavedRequest request) {
    final t = AppLocalizations.of(context);
    final c = SandyColors.of(context);
    final copying = {
      for (final ref in request.files)
        if (outbox.copyOf(request, ref) case final copy
            when copy.state == CopyState.copying)
          ref.id: copy.progress,
    };
    return Padding(
      key: ValueKey(request.key),
      padding: const EdgeInsets.only(top: 16),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          RequestBubble(
            requestContent(request),
            names: _chat.names,
            all: _chat.unfolded.contains(('said', request.key)),
            onAll: () => _chat.toggle(('said', request.key)),
          ),
          if (copying.isNotEmpty)
            _Late(
              child: Padding(
                padding: const EdgeInsets.only(top: 4),
                child: Text(
                  t.stateCopying(
                    computerName(t, outbox.transfer?.computer ?? ''),
                    '${(copying.values.reduce((a, b) => a + b) / copying.length * 100).round()}',
                  ),
                  textAlign: TextAlign.end,
                  style: Theme.of(context).textTheme.bodySmall!
                      .copyWith(color: c.ink2),
                ),
              ),
            ),
          Padding(
            padding: const EdgeInsets.only(top: 12),
            child: WorkLine(
              t.workSending,
              live: true,
              // Only the copying can still be stopped here.
              steps: [
                if (copying.isNotEmpty)
                  (
                    'stop',
                    t.stopWork,
                    () {
                      for (final id in copying.keys) {
                        _change(request, () => outbox.stop(request.key, id));
                      }
                    },
                  ),
              ],
            ),
          ),
        ],
      ),
    );
  }

  /// [room] is the height the chat and the box share. It does not move while the
  /// person writes, so neither do the cards.
  Widget _turnView(ChatEntry turn, double room) => Measured(
    key: _turnKeys.putIfAbsent(turn.messageId, GlobalKey.new),
    child: ChatTurn(
      turn: turn,
      chat: _chat,
      room: room,
      onOpen: (file) => _openFiles(turn, file: file),
      onReveal: (file) => _openFiles(turn, file: file, reveal: true),
      onSave: widget.ports.keep == null ? null : (file) => _keep(turn, file),
      onShow: _showSaved,
      onControl: _control,
      onUnfold: (what) {
        // What comes in goes below what was pressed, which stays put. A long
        // list has its button below it, so folding one already leaves it there.
        final buttonBelow =
            what is String || (what is (String, String) && what.$1 == 'said');
        if (!(buttonBelow && _chat.unfolded.contains(what))) {
          _keepPlace(_standing([turn.messageId]));
        }
        _chat.toggle(what);
      },
      onAll: () => _openFiles(turn),
      answerKey: turn.reply == null
          ? (turn == _running ? _writing : null)
          : turn.messageId == _answered
          ? _newestAnswer
          : null,
      onAnswer: _answer,
      onSource: widget.ports.browse,
      questionKey: turn.messageId == _asking?.messageId ? _openQuestion : null,
      free: _chat.brain?.free ?? false,
      onUsage: widget.ports.browse == null
          ? null
          : () => widget.ports.browse!(
              _chat.brain?.free ?? false ? freeUsagePage : usagePage,
            ),
    ),
  );

  /// The word that the sign-in worked is said once, until it is closed.
  bool _signingIn = false, _connected = false;

  /// The way to connect whose facts are on the screen.
  BrainMaker? _way;

  void _tellConnected() {
    final status = _chat.brain?.status;
    if (status == BrainStatus.signingIn) _signingIn = true;
    if (status == BrainStatus.ready && _signingIn) {
      _signingIn = false;
      _connected = true;
    }
    if (status == BrainStatus.ready) _way = null;
    if (status != BrainStatus.ready) _connected = false;
  }

  Widget? _connectCard() {
    final brain = _chat.brain;
    if (brain == null) return null;
    if (brain.status == BrainStatus.ready && !_connected) return null;
    return ConnectCard(
      brain: brain,
      way: _way,
      onWay: (way) => setState(() => _way = way),
      onControl: _controlBrain,
      onPage: widget.ports.browse,
      onDismiss: () => setState(() => _connected = false),
    );
  }

  Future<void> _controlBrain(
    BrainControl control, [
    BrainMaker maker = BrainMaker.chatgpt,
  ]) async {
    final HostReply reply;
    try {
      reply = await widget.host!.exchange(
        controlBrain(
          control,
          authorityGeneration: localAuthority,
          with_: maker,
        ),
      );
    } on Exception {
      // The card stays and can be pressed again.
      return;
    }
    if (!mounted || reply is! BrainReply) return;
    // Changing one's mind goes back to the choice.
    if (control != BrainControl.signIn) _way = null;
    _chat.takeBrain(reply.brain);
    _tellConnected();
    // Only the answer to a press opens anything, and only the maker's own page.
    final address = reply.brain.address;
    if (control == BrainControl.signIn &&
        address != null &&
        address.startsWith(signInSites[maker]!)) {
      await widget.ports.browse?.call(Uri.parse(address));
    }
  }

  /// The reply is the chat. A lost one changes nothing here, and the switch
  /// can be pressed again.
  Future<void> _controlSearch(bool allow) async {
    try {
      final reply = await widget.host!.exchange(
        controlSearch(authorityGeneration: localAuthority, allow: allow),
      );
      // A refusal is not about a request that is kept here.
      if (mounted && reply is! RefusedReply) receive(reply);
    } on Exception {
      // The menu shows what the program last said.
    }
  }

  /// Stop, or go on. The revision is asked for now, so the press is never late.
  Future<void> _control(WorkItem work, WorkControl control) async {
    final host = widget.host!;
    try {
      final now = await host.exchange(getChat);
      if (now is! ChatReply) return;
      final fresh = now.turns
          .map((turn) => turn.work)
          .nonNulls
          .where((w) => w.workId == work.workId)
          .firstOrNull;
      if (fresh == null) return;
      await host.exchange(
        controlWork(
          commandId: newId(),
          authorityGeneration: localAuthority,
          workId: fresh.workId,
          expectedRevision: fresh.revision,
          control: control,
        ),
      );
    } on Exception {
      // The line stays as it is and the button can be pressed again.
    }
  }

  /// Copies of the bytes the program holds, in their folders: one file that is
  /// opened, or all files of its answer, so that showing one in its folder shows
  /// it among the others. Without [file] the folder with all of them is shown.
  Future<void> _openFiles(
    ChatEntry turn, {
    MadeFile? file,
    bool reveal = false,
  }) async {
    final open = widget.ports.open;
    if (open == null) return;
    final t = AppLocalizations.of(context);
    final messenger = ScaffoldMessenger.of(context);
    final show = file != null && (reveal || !mayOpen(file));
    final wanted = file == null || show ? turn.reply!.files : [file];
    try {
      final copies = await _copies(wanted);
      await open(
        folderFor(turn),
        copies,
        pick: file == null
            ? null
            : wanted.indexWhere((made) => made.fileId == file.fileId),
        reveal: show,
      );
    } on Exception {
      messenger.showSnackBar(SnackBar(content: Text(t.openFailed)));
    }
  }

  /// The bytes of made files as the program holds them.
  Future<List<MadeCopy>> _copies(List<MadeFile> files) async {
    final copies = <MadeCopy>[];
    for (final made in files) {
      final bytes = await readWhole(widget.host!, made.fileId);
      if (bytes == null) throw const FormatException('not served');
      copies.add((folder: made.folder, name: made.name, bytes: bytes));
    }
    return copies;
  }

  /// Puts copies where the person says, to keep: one file, or without [file]
  /// all of the answer. The card then says where they are, or why not. A press
  /// while that goes on does nothing.
  Future<void> _keep(ChatEntry turn, MadeFile? file) async {
    final key = file?.fileId ?? turn.messageId;
    if (!_chat.startSaving(key)) return;
    final files = file == null ? turn.reply!.files : [file];
    try {
      // The place is asked for first, so that the Mac's window comes at once.
      final place = await widget.ports.keep!.save([
        for (final made in files) made.name,
      ], () => _copies(files));
      if (place != null) _chat.keep(key, (place: place, trouble: null));
    } on Exception catch (trouble) {
      _chat.keep(key, (place: null, trouble: trouble));
    } finally {
      _chat.endSaving(key);
    }
  }

  Future<void> _showSaved(String place) async {
    final keeper = widget.ports.keep;
    if (keeper == null) return;
    final t = AppLocalizations.of(context);
    final messenger = ScaffoldMessenger.of(context);
    if (!await keeper.show(place)) {
      messenger.showSnackBar(SnackBar(content: Text(t.savedGone)));
    }
  }

  /// Which brain is connected, and the way out.
  Widget _brainMenu(BuildContext context) {
    final t = AppLocalizations.of(context);
    final c = SandyColors.of(context);
    final brain = _chat.brain!;
    return MenuAnchor(
      menuChildren: [
        Padding(
          padding: const EdgeInsets.fromLTRB(12, 8, 12, 4),
          child: Text(
            brain.test
                ? t.usingTest
                : !brain.free
                ? t.usingPlan
                : switch (brain.freeLeft) {
                    null => t.connectedFreeTitle,
                    final left => t.usingFreeLeft(left),
                  },
            style: Theme.of(context).textTheme.bodySmall,
          ),
        ),
        if (!brain.test && widget.ports.browse != null)
          MenuItemButton(
            key: const Key('usage'),
            onPressed: () =>
                widget.ports.browse!(brain.free ? freeUsagePage : usagePage),
            child: Text(t.seeUsage),
          ),
        if (!brain.test)
          MenuItemButton(
            key: const Key('sign-out'),
            onPressed: () => _controlBrain(BrainControl.signOut),
            child: Text(t.signOut),
          ),
      ],
      builder: (context, menu, _) {
        void toggle() => menu.isOpen ? menu.close() : menu.open();
        // Large letters leave no room for all of it on a phone.
        final short =
            MediaQuery.sizeOf(context).width <
            MediaQuery.textScalerOf(context).scale(340);
        return Tooltip(
          message: t.aiConnected,
          child: TextButton.icon(
            key: const Key('brain'),
            style: _headerButton(context),
            icon: Icon(Icons.check, size: 20, color: c.ink2),
            // A tick alone does not say what it is about.
            label: Text(
              brain.test
                  ? t.testBrain
                  : short
                  ? t.aiShort
                  : t.aiConnected,
            ),
            onPressed: toggle,
          ),
        );
      },
    );
  }

  Widget _savedView(int index) {
    final request = outbox.requests[index];
    return SavedRequestView(
      key: ValueKey(request.key),
      outbox: outbox,
      request: request,
      index: index,
      selected: (_selected[request.key] ?? '').isNotEmpty,
      onSelected: (text) {
        final had = (_selected[request.key] ?? '').isNotEmpty;
        _selected[request.key] = text.trim();
        // It decides whether Quote stands under the request.
        if (had != text.isNotEmpty) setState(() {});
      },
      onEdit: () => _editRequest(request),
      onRemove: () => _removeRequest(request),
      node: _node,
      onMenu: _fileMenu,
      onQuote: () => _quote(request),
      onContinue: () => _change(request, () => outbox.resume(request.key)),
      onStop: (id) => _change(request, () => outbox.stop(request.key, id)),
      onRetry: (id) => _change(request, () => outbox.retry(request.key, id)),
      onReplace: widget.ports.files == null
          ? null
          : (id) => _replaceSavedFile(request, id),
      onRemoveFile: (id) => _removeSavedFile(request, id),
    );
  }
}

/// Shows [child] only after a second, so what is quick says nothing.
class _Late extends StatefulWidget {
  const _Late({required this.child});
  final Widget child;

  @override
  State<_Late> createState() => _LateState();
}

class _LateState extends State<_Late> {
  late final Timer _timer;
  bool _due = false;

  @override
  void initState() {
    super.initState();
    _timer = Timer(const Duration(seconds: 1), () {
      setState(() => _due = true);
    });
  }

  @override
  void dispose() {
    _timer.cancel();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) =>
      _due ? widget.child : const SizedBox.shrink();
}

/// Asks for the address of a link.
class _LinkDialog extends StatefulWidget {
  const _LinkDialog();

  @override
  State<_LinkDialog> createState() => _LinkDialogState();
}

class _LinkDialogState extends State<_LinkDialog> {
  final _url = TextEditingController();
  bool _bad = false;

  @override
  void dispose() {
    _url.dispose();
    super.dispose();
  }

  void _submit() {
    if (safeUrl(_url.text) == null) {
      setState(() => _bad = true);
    } else {
      Navigator.of(context).pop(_url.text);
    }
  }

  @override
  Widget build(BuildContext context) {
    final t = AppLocalizations.of(context);
    return AlertDialog(
      content: TextField(
        key: const Key('link-url'),
        controller: _url,
        autofocus: true,
        keyboardType: TextInputType.url,
        onSubmitted: (_) => _submit(),
        decoration: InputDecoration(
          labelText: t.linkAddress,
          errorText: _bad ? t.badLink : null,
        ),
      ),
      actions: [
        TextButton(
          onPressed: () => Navigator.of(context).pop(),
          child: Text(t.cancel),
        ),
        TextButton(
          key: const Key('link-add'),
          onPressed: _submit,
          child: Text(t.addLink),
        ),
      ],
    );
  }
}

/// Cuts the chat above and below only, so the shadow of a card, which stands at
/// the very edge, is drawn whole beside it.
class _RoomBeside extends CustomClipper<Rect> {
  const _RoomBeside();
  @override
  Rect getClip(Size size) =>
      Rect.fromLTRB(-24, 0, size.width + 24, size.height);
  @override
  bool shouldReclip(_RoomBeside old) => false;
}
