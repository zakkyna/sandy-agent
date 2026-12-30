/// General: write a request at once, in either language.
library;

import 'dart:async';
import 'dart:convert';
import 'dart:math' as math;
import 'dart:ui';

import 'package:flutter/foundation.dart' show listEquals;
import 'package:flutter/rendering.dart';
import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';

import 'backups.dart';
import 'brand.dart';
import 'catalog.dart';
import 'chat.dart';
import 'choice.dart';
import 'client.dart';
import 'composer.dart';
import 'computer.dart' hide submit;
import 'connect.dart';
import 'dictation.dart';
import 'draft.dart';
import 'files.dart';
import 'find.dart';
import 'guest.dart';
import 'l10n/app_localizations.dart';
import 'memory.dart';
import 'skills.dart';
import 'outbox.dart';
import 'menus.dart';
import 'pace.dart';
import 'place.dart';
import 'paste.dart';
import 'picker.dart';
import 'plus.dart';
import 'ports.dart';
import 'progress.dart';
import 'projects.dart';
import 'review.dart';
import 'saved.dart';
import 'schedules.dart';
import 'services.dart';
import 'simulated_send.dart';
import 'ways.dart';
import 'sheets.dart';
import 'tasks.dart';
import 'theme.dart';
import 'transcript.dart';
import 'voice_note.dart';
import 'work.dart';

export 'outbox.dart' show SendHandler;

/// Longest wait between a keystroke and its save.
const saveDelay = Duration(milliseconds: 400);

enum _Notice { preserved, updateNeeded, refused }

/// A step that puts a problem right: its key, its word and what it does.
typedef _Fix = (String, String, VoidCallback);

/// What keeps a draft from being sent.
typedef _Problem = ({String words, List<_Fix> steps});

const _wideAt = 900.0;

/// How wide the talk is at most, and what the button to its end needs beside it.
const _talkWidth = 720.0, _buttonRoom = 52.0;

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
  late final _chatScroll = TalkScroll(_reach);

  /// Stands on the question that has waited longest, on the files made for the
  /// newest message, on what the talk has from [_first] on, where the newest
  /// message ends, and where the talk does.
  final _openQuestion = GlobalKey(), _madeFiles = GlobalKey();
  final _talk = GlobalKey(), _askedEnd = GlobalKey(), _talkEnd = GlobalKey();
  final _firstKeptEnd = GlobalKey();

  /// Stands on the connection card, for the header's AI Agents menu.
  final _cardKey = GlobalKey();

  /// Questions a screen reader was told of.
  final _clockNews = <String>{};
  var _stays = false;
  final _announced = <String>{};

  /// The command of each answer, so that the same answer is sent as the same
  /// command.
  final _answerIds = <(String, bool), String>{};
  final _removalIds = <(String, String), String>{};

  /// The open question cannot be seen where the chat stands.
  bool _questionAway = false;

  /// The answer whose files have been in view, and whether those of the newest
  /// one have not.
  String? _filesSeen;
  bool _filesAway = false;

  /// More than a line of the talk stands below the view.
  bool _endAway = false;

  /// From here on the talk grows downwards, and what stands above it upwards:
  /// the message the view was brought to, as a rule. Null brings the view to the
  /// newest one.
  GlobalKey? _first;

  /// The message that came last.
  GlobalKey? _newest;

  /// By message.
  final _keys = <String, GlobalKey>{};

  /// The box scrolls with the chat, in a window too short to hold it still. Its
  /// end is what the talk grows from while somebody writes in it, and stood here
  /// when that began.
  bool _boxScrolls = false;
  final _composerKey = GlobalKey(), _boxEnd = GlobalKey();
  double _boxPlace = 0;

  /// How much of the view was free below that. A higher view has no more.
  double _boxFree = 0;
  final _menu = MenuController();
  final _plus = MenuController();
  final _pace = MenuController();

  /// The next message asks for research.
  bool _research = false;
  final _format = MenuController();

  /// The open menu was asked for from the keyboard.
  bool _menuByKey = false;

  /// Permission to add a reader is temporary and specific to one draft.
  /// Excluding that reader is saved with the draft itself.
  final _once = <String, ReviewOnce>{};
  bool _reviewBusy = false;
  final _portal = OverlayPortalController();
  late final Previews _previews;

  /// Null where nothing can be dictated.
  Dictation? _dictation;

  /// How many files are held over the window.
  int _over = 0;

  /// How many of the things dropped last could not be taken.
  int _leftOut = 0;

  /// What the dictation did when it last said something.
  var _speaking = Speaking.off;

  /// When spoken words last came into the box.
  DateTime? _spokenAt;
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

  /// Why the program that does the work is not there. Null while it is.
  NoHelper? _noHelper;

  /// For the sheet of tasks, which is not built again with this screen.
  final _helperGone = ValueNotifier(false);

  /// The tasks are listed beside the chat.
  bool _tasksBeside = false;

  bool get _hasTasks => _noHelper == null && listedTasks(_chat).isNotEmpty;

  void _openTasks() {
    unawaited(
      showModalBottomSheet<void>(
        context: context,
        isScrollControlled: true,
        useSafeArea: true,
        showDragHandle: true,
        backgroundColor: SandyColors.of(context).raised,
        constraints: BoxConstraints(
          maxHeight: MediaQuery.sizeOf(context).height * .8,
        ),
        builder: (sheet) => ListenableBuilder(
          listenable: Listenable.merge([_chat, _helperGone]),
          builder: (_, _) => TaskList(
            _chat,
            inSheet: true,
            idle: _helperGone.value,
            onShow: (id) {
              Navigator.pop(sheet);
              _showMessage(id);
            },
            onStop: (work) => _control(work, WorkControl.stop),
          ),
        ),
      ),
    );
  }

  /// Nothing can reach that program until Sandy is opened anew.
  bool get _nothingArrives => _noHelper != null && _noHelper != NoHelper.failed;

  @override
  void initState() {
    super.initState();
    WidgetsBinding.instance.addObserver(this);
    final host = widget.host;
    _chat = Chat(host)..addListener(_redraw);
    outbox = Outbox(
      widget.store,
      transfer: widget.ports.transfer,
      generation: () => widget.settings.authorityGeneration,
      freeRoute: () => widget.settings.freeAi,
      freeOffer: () => _chat.brain?.guestOffer,
      onSend:
          widget.onSend ??
          (host == null ? null : (frozen) => submitPaced(host, frozen)),
      onReply: receive,
      onGone: _tidy,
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
        agreed: (company, language) =>
            widget.settings.voiceTo.contains(voiceKey(company, language)),
        onAgreed: (company, language) {
          widget.settings.voiceTo.add(voiceKey(company, language));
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
      ?ports.files?.over.listen(
        (count) => setState(() {
          _over = count;
          // Another drag, so the line about the last one has been read.
          if (count > 0) _leftOut = 0;
        }),
      ),
      // A file another app could not write is told of one by one.
      ?ports.files?.leftOut.listen(
        (count) => setState(() => _leftOut += count),
      ),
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

  void _open(DraftScope next, {ReviewChoice? original}) {
    scope = next;
    final loaded = widget.store.load(next);
    if (loaded.preserved != null) _notice = _Notice.preserved;
    final stored = loaded.draft;
    final sent = stored != null && widget.store.alreadySent(stored);
    _draft = stored == null || sent ? _newDraft() : stored;
    if (original != null && !sent && _draft.firstReaderOnly == null) {
      _picked = original;
    }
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
      return _open(editScope, original: _choiceOf(request));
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
            authorityGeneration: widget.settings.authorityGeneration,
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
    _research = false;
    _offer = null;
    _removedFile = null;
    _leftOut = 0;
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
    if (_focus.hasFocus) return;
    _holdEnter = false;
    if (picker.isOpen) _closePicker();
    // A touch left the caret in place. Close the menu if the keyboard
    // moves on, so it cannot operate controls covered by the menu.
    for (final menu in [_plus, _pace, _format, _menu]) {
      if (menu.isOpen) menu.close();
    }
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

  GlobalKey _key(String id) => _keys.putIfAbsent(id, GlobalKey.new);

  /// What the talk is seen through. Null before it was drawn.
  RenderBox? get _view => switch (_talk.currentContext?.findRenderObject()) {
    final talk? when talk.attached =>
      RenderAbstractViewport.of(talk) as RenderBox,
    _ => null,
  };

  static double _top(GlobalKey key, RenderBox within) =>
      (key.currentContext!.findRenderObject()! as RenderBox)
          .localToGlobal(Offset.zero, ancestor: within)
          .dy;

  /// Whether at least [least] of something in the talk can be seen, or all of it.
  /// A title and its first words are enough to know it by.
  bool _seen(GlobalKey? key, [double least = 96]) {
    final piece = key?.currentContext?.findRenderObject() as RenderBox?;
    final view = _view;
    if (piece == null || view == null) return false;
    final place = Offset(0, _top(key!, view)) & piece.size;
    return place.intersect(Offset.zero & view.size).height >=
        math.min(least, piece.size.height);
  }

  /// How much of the talk stands below the view.
  double get _below => _talkEnd.currentContext == null
      ? 0
      : _top(_talkEnd, _view!) - _view!.size.height;

  /// The person writes in a box that scrolls with the talk.
  bool get _writes =>
      _boxScrolls && _focus.hasFocus && composer.text.isNotEmpty;

  /// Where the newest message stands at the top of a view of this [height]. Of a
  /// long one only the last lines are seen, so that what follows is in view.
  double _newestTop(double height) {
    if (_newest == null) return 0;
    final talk = _talk.currentContext!.findRenderObject()! as RenderBox;
    final top = _top(_newest!, talk), asked = _top(_askedEnd, talk);
    // Where nothing can arrive nothing comes after it, so it needs no room
    // below: one that fits stands whole.
    if (_noHelper != null &&
        outbox.requests.isNotEmpty &&
        asked - top <= height) {
      return top;
    }
    return math.max(top, asked - height / 3);
  }

  /// Where a view of this [height] has the end of the talk at its foot, and the
  /// furthest it may go: the newest message may stand at its top though the talk
  /// ends above its foot.
  (double, double) _reach(double height) {
    if (_first == _boxEnd) {
      final end = -math.max(math.min(_boxPlace, height), height - _boxFree);
      return (end, end);
    }
    final talk = _talk.currentContext!.findRenderObject()! as RenderBox;
    final end = _top(_boxScrolls ? _boxEnd : _talkEnd, talk) - height;
    return (end, math.max(end, _newestTop(height)));
  }

  /// From now on the talk grows from [row], which stays where it is. Of a box
  /// that is written in the end is seen, where Send is.
  void _growFrom(GlobalKey row) {
    final view = _view!, top = _top(row, view);
    _boxPlace = top;
    _boxFree = math.max(0, view.size.height - top);
    final place = -(row == _boxEnd ? math.min(top, view.size.height) : top);
    _chatScroll.next = (_, _) => place;
    setState(() => _first = row);
  }

  /// While the talk grows below the view nothing that is read moves. A row
  /// further down would be measured from before what is above it was laid out.
  bool _belowThat(GlobalKey row) {
    if (_first?.currentContext == null) return false;
    final from = _top(_first!, _view!);
    return from >= _view!.size.height && _top(row, _view!) > from;
  }

  /// The oldest message that waits for a yes or no.
  ChatEntry? get _asking => _chat.turns
      .where((turn) => turn.work?.questions.isNotEmpty ?? false)
      .firstOrNull;

  /// A screen reader is told once that a question arrived. True when one did.
  bool _announce() {
    var arrived = false;
    for (final turn in _chat.turns) {
      for (final asked in turn.work?.questions ?? const <PendingQuestion>[]) {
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

  /// Keeps Sandy running while something is still to come by the clock, and
  /// tells who is not looking at it what came of a request the clock sent.
  /// [back]: what is there already is not news.
  void _goByClock(bool back) {
    final clock = widget.ports.clock;
    if (clock == null) return;
    final state = WidgetsBinding.instance.lifecycleState;
    final t = AppLocalizations.of(context);
    for (final turn in _chat.turns.where((turn) => turn.clock != null)) {
      final asked = turn.work?.questions.firstOrNull;
      final news = asked != null
          ? t.hasQuestion
          : turn.reply != null
          ? t.clockReady
          : turn.work?.state == 'needs_review' && turn.work?.goOnAt == null
          ? t.clockStuck
          : null;
      final kind =
          asked?.questionId ?? (turn.reply != null ? 'ready' : 'stuck');
      if (news == null ||
          !_clockNews.add('${turn.messageId}:$kind') ||
          back ||
          state == AppLifecycleState.resumed) {
        continue;
      }
      unawaited(
        clock.news(
          news,
          t.scheduleSent(clockTime(t.localeName, turn.clock!.planned)),
        ),
      );
      // Nobody sees the window, and who opens it now comes for this.
      if (state == AppLifecycleState.hidden) _showMessage(turn.messageId);
    }
    final stays =
        _byClock ||
        _chat.turns.any(
          (turn) =>
              turn.clock != null &&
              turn.work != null &&
              (turn.work!.state != 'finished' &&
                  turn.work!.state != 'stopped' &&
                  (turn.work!.state != 'needs_review' ||
                      turn.work!.goOnAt != null)),
        );
    if (stays != _stays) unawaited(clock.stay(_stays = stays));
  }

  void _showQuestion() => _reveal(_openQuestion.currentContext);

  /// Brings something of the talk into view, from its start when it is tall.
  static void _reveal(BuildContext? what) {
    for (final edge in const [
      ScrollPositionAlignmentPolicy.keepVisibleAtEnd,
      ScrollPositionAlignmentPolicy.keepVisibleAtStart,
    ]) {
      if (what != null) Scrollable.ensureVisible(what, alignmentPolicy: edge);
    }
  }

  /// What is out of sight. Measured after a frame, as only then it is known.
  void _lookAround() {
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (!mounted || _view == null) return;
      // What is looked at is not moved by what still changes: an earlier answer
      // that is being written, there or below it, or the box somebody writes in.
      final going = outbox.requests.where(_onItsWay).firstOrNull;
      // Of several answers that are written, the lowest one in view.
      bool stands(GlobalKey? row, {bool inView = false}) {
        final piece = row?.currentContext?.findRenderObject() as RenderBox?;
        if (piece == null) return false;
        final top = _top(row!, _view!);
        return top + piece.size.height > 0 &&
            (!inView || top < _view!.size.height);
      }

      final live = [
        for (final turn in _chat.turns)
          if (turn.work?.state == 'running') _keys[turn.messageId],
      ];
      final row =
          live.where((row) => stands(row, inView: true)).lastOrNull ??
          [
            ...live,
            _keys[_asking?.messageId],
            _keys[going?.key],
          ].where(stands).firstOrNull;
      final first = _writes && _seen(_composerKey, 1)
          ? _boxEnd
          : row ?? _newest;
      if (first != null &&
          first != _first &&
          first.currentContext != null &&
          !_belowThat(first) &&
          !_chatScroll.position.isScrollingNotifier.value) {
        _growFrom(first);
      }
      final question = _asking != null && !_seen(_openQuestion);
      // Its name stands under its page. A low window has less room than that.
      if (_seen(_madeFiles, math.min(240, _view!.size.height * .8))) {
        _filesSeen = _chat.turns.last.messageId;
      }
      final files =
          _madeFiles.currentContext != null &&
          _filesSeen != _chat.turns.last.messageId;
      final endAway = _below > _chatScroll.line;
      if (endAway != _endAway ||
          question != _questionAway ||
          files != _filesAway) {
        setState(() {
          _endAway = endAway;
          _questionAway = question;
          _filesAway = files;
        });
      }
    });
  }

  /// Sends a yes or no. The buttons rest until the chat no longer asks.
  void _answer(WorkItem work, PendingQuestion question, bool yes) {
    if (question is ToolQuestion &&
        (!_chat.toolsTrusted ||
            _noHelper != null ||
            yes && question.expired(DateTime.now()))) {
      return;
    }
    if (yes && question is SendQuestion && !_chat.mayApproveSend(question)) {
      return;
    }
    final id = work.answerKey(question);
    _respond(
      work,
      question,
      answerQuestion(
        commandId: _answerIds.putIfAbsent((id, yes), newId),
        authorityGeneration: widget.settings.authorityGeneration,
        questionId: question.questionId,
        expectedRevision: work.revision,
        yes: yes,
      ),
    );
  }

  void _revise(WorkItem work, SendQuestion question, String text) {
    if (_chat.sendHeld) return;
    _respond(
      work,
      question,
      reviseSend(
        commandId: newId(),
        authorityGeneration: widget.settings.authorityGeneration,
        questionId: question.questionId,
        expectedRevision: work.revision,
        text: text,
      ),
    );
  }

  /// The buttons rest until the host replaces the question or reports a loss.
  Future<void> _respond(
    WorkItem work,
    PendingQuestion question,
    Map<String, Object?> command,
  ) async {
    final id = work.answerKey(question);
    final host = widget.host;
    if (host == null ||
        !_chat.current(work, question) ||
        _chat.answering.contains(id)) {
      return;
    }
    final generation = widget.settings.authorityGeneration;
    _chat.answer(id);
    try {
      final reply = await host.exchange(command);
      if (!mounted || generation != widget.settings.authorityGeneration) return;
      if (reply is UpdateNeededReply) receive(reply);
      // Stored, or answered elsewhere, or no longer asked: the chat says which.
      final now = await host.exchange(getChat);
      if (!mounted || generation != widget.settings.authorityGeneration) return;
      receive(now);
      if (generation != widget.settings.authorityGeneration) return;
      final still = _chat.answering.contains(id);
      if (still && (reply is! ControlReply || question is ToolQuestion)) {
        _chat.answer(id, sent: false);
      }
    } on Exception {
      if (mounted &&
          generation == widget.settings.authorityGeneration &&
          _chat.answering.contains(id)) {
        _chat.answer(id, sent: false);
      }
    }
  }

  Future<void> _removeTool(ToolSetup setup) async {
    final host = widget.host;
    final id = setup.questionId;
    if (host == null ||
        _noHelper != null ||
        !_chat.toolsTrusted ||
        !_chat.toolSetups.contains(setup) ||
        !setup.canRemove ||
        _chat.toolBusy.contains(id)) {
      return;
    }
    final generation = widget.settings.authorityGeneration;
    _chat.removing(id);
    try {
      final reply = await host.exchange(
        removeTool(
          commandId: _removalIds.putIfAbsent((id, setup.digest), newId),
          authorityGeneration: generation,
          setup: setup,
        ),
      );
      if (!mounted || generation != widget.settings.authorityGeneration) return;
      if (reply is UpdateNeededReply) receive(reply);
      // A receipt acknowledges the command. Only the refreshed chat confirms
      // removal of that release and replaces its record.
      final now = await host.exchange(getChat);
      if (!mounted || generation != widget.settings.authorityGeneration) return;
      receive(now);
    } on Exception {
      // A lost reply may still have taken effect. Keep the same retry id.
    }
    if (mounted &&
        generation == widget.settings.authorityGeneration &&
        _chat.toolBusy.contains(id)) {
      _chat.removing(id, failed: true);
    }
  }

  /// Takes a host update. It never touches what is being written.
  void receive(HostReply reply) {
    if (reply is UnreachableReply ||
        reply is UpdateNeededReply ||
        reply is RefusedReply && reply.code == 'upgrade_required') {
      _chat.unconfirmedTools();
    }
    // The first news since the app opened or since there was no helper.
    final back = _noHelper != null || _chat.brain == null;
    if (reply is UnreachableReply || reply is ChatReply) {
      final why = reply is UnreachableReply ? reply.why : null;
      if (why != _noHelper && mounted) setState(() => _noHelper = why);
      _helperGone.value = why != null;
    }
    if (reply is ChatReply && mounted) {
      if (widget.settings.authorityGeneration != reply.authorityGeneration) {
        widget.settings.authorityGeneration = reply.authorityGeneration;
        widget.store.saveSettings(widget.settings);
        _answerIds.clear();
        _removalIds.clear();
        _chat.restored();
        _once.clear();
      }
      // A reader swap cannot transfer a one-time choice, even if the host
      // repeats the old settings revision.
      final primary = _chat.brain?.maker;
      if (primary != null &&
          (primary != reply.brain.maker ||
              _chat.review?.brain.maker != reply.review?.brain.maker)) {
        _once.clear();
      }
      // Only for who has the newest message in view.
      final sees = _view == null || !_writes && _seen(_newest, 1);
      _chat.take(reply, newer: outbox.requests.isNotEmpty);
      // A once made on words that have changed is shown as not chosen. A
      // single stays: it never widens.
      _once.removeWhere((_, choice) => _stands(choice) == null);
      _goByClock(back);
      if (_announce() && sees) {
        WidgetsBinding.instance.addPostFrameCallback((_) => _showQuestion());
      }
      // In the chat it is still the same message.
      for (final request in outbox.requests) {
        if (request.messageId case final id?) {
          _keys.putIfAbsent(id, () => _key(request.key));
        }
      }
      outbox
        ..shown(reply.turns.map((turn) => turn.messageId))
        ..reached();
      _tellConnected();
      // What was kept goes now, one after another: the view stands on the one
      // that goes, and those not sent yet stand below it.
      final kept = outbox.requests;
      if (back && sees && kept.length > 1 && _onItsWay(kept.first)) {
        _first = _key(kept.first.key);
        _chatScroll.next = (height, _) {
          final end = _firstKeptEnd.currentContext;
          if (end == null) return 0;
          final talk = _talk.currentContext!.findRenderObject()! as RenderBox;
          return math.max(0, _top(_firstKeptEnd, talk) - height / 3);
        };
      }
    }
    final notice = switch (reply) {
      UpdateNeededReply() ||
      RefusedReply(code: 'upgrade_required') => _Notice.updateNeeded,
      RefusedReply() => _Notice.refused,
      ChatReply() ||
      BrainReply() ||
      ControlReply() ||
      AppliedReply() ||
      PhonesReply() => null,
      InputReply() || ArtifactReply() || SentReply() => null,
      FoundReply() ||
      SkillsReply() ||
      ServicesReply() ||
      ProjectsReply() => null,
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

  String? get _finishedReply {
    final latest = _chat.turns.lastOrNull;
    return latest?.work?.state == 'finished' && latest?.reply != null
        ? latest?.messageId
        : null;
  }

  /// The message Sandy works on.
  ChatEntry? get _running =>
      _chat.turns.where((turn) => turn.work?.state == 'running').firstOrNull;

  /// No AI is connected and one plain message can be tried without one.
  bool get _guest => _chat.brain?.guestOffer != null;

  /// ChatGPT and the programs take no pace, so none is offered and none goes
  /// with a request.
  bool get _paced =>
      _chat.brain?.status != BrainStatus.ready ||
      !const {
        BrainMaker.chatgpt,
        BrainMaker.installed,
      }.contains(_chat.brain?.maker);

  /// The guest route takes one plain message.
  bool get _researchOffered =>
      !_guest &&
      _chat.search?.research == true &&
      _chat.search?.state != SearchState.off;

  String? get _paceName => !_paced
      ? null
      : widget.settings.careful
      ? 'careful'
      : 'quick';

  /// The second service, only where the local program offers it to a person at
  /// a desktop, beside a connected first service that is not the test one.
  Review? get _reviewOffered {
    final review = _chat.review, brain = _chat.brain;
    if (review == null ||
        widget.host == null ||
        brain == null ||
        brain.test ||
        brain.status != BrainStatus.ready ||
        !isDesktop(Theme.of(context).platform)) {
      return null;
    }
    return review;
  }

  /// The second service when it can read this request: connected, and not the
  /// first one again.
  Review? get _second {
    final review = _reviewOffered;
    return review != null &&
            review.ready &&
            review.brain.maker != _chat.brain!.maker &&
            !review.brain.test
        ? review
        : null;
  }

  ReviewChoice? get _picked => _draft.firstReaderOnly == true
      ? const ReviewSingle()
      : _once[_draft.draftId];

  set _picked(ReviewChoice? choice) {
    _draft.firstReaderOnly = choice is ReviewSingle;
    if (choice is ReviewOnce) {
      _once[_draft.draftId] = choice;
    } else {
      _once.remove(_draft.draftId);
    }
  }

  /// [choice] as far as it still stands. A single does: it names the first
  /// service alone, which no setting can widen. A once stands only on the
  /// revision it was made on, while the setting is off.
  ReviewChoice? _stands(ReviewChoice? choice) {
    if (choice is! ReviewOnce) return choice;
    final review = _second;
    return review != null && !review.automatic && review.revision == choice.seen
        ? choice
        : null;
  }

  /// An edit can keep a restriction across a restore, never a one-time grant.
  ReviewChoice? _choiceOf(SavedRequest request) =>
      switch (request.json['review']) {
        {'mode': 'single'} => const ReviewSingle(),
        {'mode': 'once', 'seen': final String seen}
            when request.json['authorityGeneration'] ==
                widget.settings.authorityGeneration =>
          ReviewOnce(seen),
        _ => null,
      };

  /// The choice for the next request, said in full before it is sent.
  Widget? _reviewRow(BuildContext context) {
    final picked = _picked;
    // A single stays on the screen as chosen, whatever else changes.
    final review = _second ?? (picked is ReviewSingle ? _reviewOffered : null);
    if (review == null) return null;
    final t = AppLocalizations.of(context);
    final c = SandyColors.of(context);
    final words = reviewChoiceWords(
      t,
      picked is ReviewSingle || review.automatic
          ? const ReviewSingle()
          : ReviewOnce(review.revision),
      review: review,
      primary: _chat.brain!.maker,
    );
    if (words == null) return null;
    final on = picked != null;
    final draft = _draft;
    final generation = widget.settings.authorityGeneration;
    final first = _chat.brain!.maker;
    return Semantics(
      // A held press cannot switch from excluding a reader to adding one.
      key: ValueKey((
        draft.draftId,
        generation,
        review.revision,
        first,
        review.brain.maker,
        review.ready,
        review.automatic,
        on,
        t.localeName,
      )),
      container: true,
      liveRegion: true,
      checked: on,
      child: InkWell(
        key: const Key('review-choice'),
        borderRadius: BorderRadius.circular(10),
        onTap: () {
          if (!mounted ||
              draft != _draft ||
              picked != _picked ||
              generation != widget.settings.authorityGeneration ||
              review != _chat.review ||
              first != _chat.brain?.maker ||
              t.localeName != AppLocalizations.of(context).localeName) {
            return;
          }
          setState(
            () => _picked = on
                ? null
                : review.automatic
                ? const ReviewSingle()
                : ReviewOnce(review.revision),
          );
          // A press may be the only change since the last keystroke.
          _touch();
          flush();
        },
        child: ConstrainedBox(
          constraints: const BoxConstraints(minHeight: 48),
          child: Row(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Padding(
                padding: const EdgeInsets.symmetric(vertical: 12),
                child: Icon(
                  on ? Icons.check_box : Icons.check_box_outline_blank,
                  size: 20,
                  color: on ? c.accent : c.ink2,
                ),
              ),
              const SizedBox(width: 12),
              Expanded(
                child: Padding(
                  padding: const EdgeInsets.symmetric(vertical: 12),
                  child: Text(
                    words,
                    style: Theme.of(context).textTheme.bodySmall!
                        .copyWith(color: on ? c.ink : c.ink2),
                  ),
                ),
              ),
            ],
          ),
        ),
      ),
    );
  }

  bool get _canSend =>
      !composer.content.isEmpty &&
      !_unavailable &&
      _stale == null &&
      _fits &&
      composer.content.unsentTranscripts.isEmpty;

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
    final staleWords = composer.content.unsentTranscripts.firstOrNull;
    if (staleWords != null) {
      return line(t.voiceNoteConflict(staleWords.label), [
        (
          'clear-words',
          t.voiceNoteRemove,
          () {
            if (identical(staleWords, _item(staleWords.id))) {
              composer.replaceFile(
                staleWords.id,
                staleWords.withoutTranscript(),
              );
            }
          },
        ),
      ]);
    }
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

  /// What was taken out of the box before its request was sent.
  final _takenOut = <String>{};

  /// A request the chat holds needs its private copies no more, nor those of
  /// what was taken out of it. A file that can still be brought back keeps its
  /// copy.
  void _tidy(List<Ref> sent) {
    final tidy = widget.ports.tidy;
    if (tidy == null) return;
    // The drafts on disk are asked, so they have to say what is on screen.
    flush();
    if (_dirty) return;
    final back = [
      ?_removedFile?.file,
      for (final request in [...outbox.requests, ?outbox.removed?.request])
        ...request.files,
    ];
    tidy([
      for (final handle in {for (final ref in sent) ?ref.handle, ..._takenOut})
        if (!composer.holds(handle) && !back.any((f) => f.handle == handle))
          handle,
    ]);
    _takenOut.clear();
  }

  /// The request leaves the composer at once. Its files follow it.
  void send() {
    // Send stands where "Use this text" was just pressed.
    if (samePress(_spokenAt)) return;
    if (!_canSend) return _stay();
    _closePicker();
    for (final menu in [_plus, _pace, _format, _menu]) {
      if (menu.isOpen) menu.close();
    }
    _focus.requestFocus();
    final choice = _stands(_picked);
    if (_picked != null && choice == null) {
      // What was chosen no longer stands. Nothing leaves on another choice.
      setState(() => _picked = null);
      return _stay();
    }
    final frozen = withReview(
      snapshot().freeze(
        commandId: newId(),
        authorityGeneration: widget.settings.authorityGeneration,
        clientMessageId: newId(),
        pace: _paceName,
        research: _research && _researchOffered,
      ),
      choice,
    );
    final offer = _chat.brain?.guestOffer;
    if (offer == null) return _queueFrozen(frozen);
    final text = guestText(frozen);
    if (text == null) return unawaited(explainGuest(context));
    if (widget.settings.freeAi != guestRoute(offer)) {
      unawaited(_askThenSend(offer));
      return;
    }
    _queueFrozen(guestSubmission(frozen, offer, text));
  }

  /// For who said "not now": the same page, and a yes sends what is written.
  Future<void> _askThenSend(String offer) async {
    if (_chat.brain?.assistants != null) {
      if (await _askChoice() && mounted) send();
      return;
    }
    final yes = await askGuest(context, browse: widget.ports.browse);
    if (!mounted) return;
    if (yes == false) _laterFree();
    if (yes == true && _agreeFree(offer)) send();
  }

  /// The one yes: kept for this route, and searching goes with it.
  bool _agreeFree(String offer) {
    if (!_keepFree(guestRoute(offer))) return false;
    unawaited(_controlSearch(true));
    return true;
  }

  void _laterFree() => _keepFree('');

  /// The programs were asked for, so that it happens once for this window.
  bool _looked = false;

  /// Only a computer that Sandy itself runs on answers this.
  Future<void> _lookForAi() => _controlBrain(BrainControl.look);

  /// The page that asks which AI is used: at the first start, and when none of
  /// the chosen ones can be used any more.
  bool get _choosing {
    final brain = _chat.brain;
    if (brain == null ||
        (brain.status != BrainStatus.missing &&
            brain.status != BrainStatus.signedOut) ||
        _way != null ||
        _options ||
        brain.attempt != null ||
        brain.problem != null) {
      return false;
    }
    final asked = widget.settings.freeAi;
    final offer = brain.guestOffer;
    if (offer != null && asked == guestRoute(offer)) return false;
    return asked != '' || brain.chosen.isNotEmpty;
  }

  /// Keeps the choice. The one yes also allows searching.
  Future<bool> _chooseAi(List<Assistant> chosen, {required bool free}) async {
    final brain = _chat.brain;
    if (brain == null) return false;
    if (chosen.isNotEmpty || brain.chosen.isNotEmpty) {
      await _controlBrain(BrainControl.choose, BrainMaker.installed, chosen);
      if (!mounted || !listEquals(_chat.brain?.chosen, chosen)) return false;
    }
    if (!_keepFree(free ? freeRoute : '')) return false;
    unawaited(_controlSearch(true));
    // The first one was chosen.
    if (chosen.isNotEmpty && brain.chosen.isEmpty) setState(_bring);
    return true;
  }

  /// The pages that bring what another AI knows and can come next in an empty
  /// chat, one after the other.
  _Bring? _bringing;

  void _bring() {
    if (_chat.memory?.isEmpty ?? false) {
      _bringing = _Bring.memory;
    } else {
      _bringSkills();
    }
  }

  /// Only when there are any on this computer that Sandy does not have yet.
  void _bringSkills() {
    _bringing = _chat.skills == 0 ? _Bring.skills : null;
    if (_bringing == null) return;
    _skills = null;
    unawaited(() async {
      final found = await _controlSkills();
      if (!mounted || _bringing != _Bring.skills) return;
      setState(() {
        _skills = found;
        if (found?.isEmpty ?? true) _bringing = null;
      });
    }());
  }

  /// Null while Sandy looks for them.
  List<Skill>? _skills;

  Future<List<Skill>?> _controlSkills([List<Skill>? keep]) async {
    try {
      final reply = await widget.host!.exchange(
        controlSkills(
          authorityGeneration: widget.settings.authorityGeneration,
          keep: keep,
        ),
      );
      return reply is SkillsReply ? reply.skills : null;
    } on Exception {
      return null;
    }
  }

  Widget _skillsPage({
    required List<Skill>? skills,
    required bool first,
    required VoidCallback onDone,
  }) => SkillsPage(
    skills: skills,
    first: first,
    logo: widget.settings.logo,
    onKeep: _controlSkills,
    onDone: onDone,
  );

  void _openSkills() {
    final looking = _controlSkills();
    unawaited(
      showDialog<void>(
        context: context,
        builder: (context) => Dialog(
          child: ConstrainedBox(
            constraints: const BoxConstraints(maxWidth: 560),
            child: Padding(
              padding: const EdgeInsets.all(24),
              child: FutureBuilder(
                future: looking,
                builder: (context, found) => _skillsPage(
                  skills: found.connectionState == ConnectionState.done
                      ? found.data ?? const []
                      : null,
                  first: false,
                  onDone: () => Navigator.of(context).pop(),
                ),
              ),
            ),
          ),
        ),
      ),
    );
  }

  Future<HostReply> _controlServices([
    ServiceControl? control,
    String? address,
  ]) async {
    final host = widget.host;
    if (host == null) throw const NotSent();
    return host.exchange(
      controlServices(
        authorityGeneration: widget.settings.authorityGeneration,
        control: control,
        address: address,
      ),
    );
  }

  /// AI programs work on this computer, and a folder of it can be named.
  bool get _projectsHere =>
      widget.ports.folder != null && _chat.brain?.assistants != null;

  /// Opens it, or puts what was made where the person wants it, or away. A new
  /// project needs a place first.
  Future<void> _controlProject(Project project, ProjectControl control) async {
    final id = project.projectId;
    if (_chat.projectBusy.contains(id)) return;
    String? folder;
    if (control == ProjectControl.accept && project.folder == null) {
      folder = await widget.ports.folder!();
      if (folder == null || !mounted) return;
    }
    _chat.projectBusy.add(id);
    _chat.projectProblems.remove(id);
    _chat.schedulesChanged();
    final problem = await _askProject(control, id: id, folder: folder);
    if (!mounted) return;
    _chat.projectBusy.remove(id);
    if (problem != null) _chat.projectProblems[id] = problem;
    _chat.schedulesChanged();
  }

  /// Why nothing came of it.
  Future<ProjectProblem?> _askProject(
    ProjectControl control, {
    String? id,
    String? folder,
  }) async {
    try {
      final reply = await widget.host!.exchange(
        controlProject(
          control,
          authorityGeneration: widget.settings.authorityGeneration,
          projectId: id,
          folder: folder,
        ),
      );
      if (reply is! ProjectsReply) return ProjectProblem.lost;
      final now = await widget.host!.exchange(getChat);
      if (mounted) receive(now);
      return reply.problem;
    } on Exception {
      return ProjectProblem.lost;
    }
  }

  /// A folder of the person's to work on. Its name goes into the box, so that
  /// they see and say what it is about.
  Future<void> _addFolder() async {
    final folder = await widget.ports.folder!();
    if (folder == null || !mounted) return;
    final t = AppLocalizations.of(context);
    final problem = await _askProject(ProjectControl.add, folder: folder);
    if (!mounted) return;
    if (problem != null) {
      ScaffoldMessenger.of(context)
          .showSnackBar(SnackBar(content: Text(projectError(t, problem))));
      return;
    }
    final added = _chat.projects.where((one) => one.folder == folder);
    final name = added.firstOrNull?.name ?? folder.split('/').last;
    composer.insertText('${t.projectIn(name)} ');
    _focus.requestFocus();
  }

  void _openRoles() => unawaited(
    showDialog<void>(
      context: context,
      builder: (context) => Dialog(
        child: ConstrainedBox(
          constraints: const BoxConstraints(maxWidth: 560),
          child: Padding(
            padding: const EdgeInsets.all(24),
            child: RolesPage(
              roles: _chat.brain?.roles ?? const [],
              onSave: _divide,
              onDone: () => Navigator.of(context).pop(),
            ),
          ),
        ),
      ),
    ),
  );

  Future<bool> _divide(List<RoleOrder> roles) async {
    try {
      final reply = await widget.host!.exchange(
        controlRoles(
          roles,
          authorityGeneration: widget.settings.authorityGeneration,
        ),
      );
      if (reply is! BrainReply) return false;
      if (mounted) _chat.takeBrain(reply.brain);
      return true;
    } on Exception {
      return false;
    }
  }

  void _openServices() => unawaited(
    showDialog<void>(
      context: context,
      builder: (context) => Dialog(
        child: ConstrainedBox(
          constraints: const BoxConstraints(maxWidth: 560),
          child: Padding(
            padding: const EdgeInsets.all(24),
            child: ServicesPage(
              services: _controlServices,
              onDone: () => Navigator.of(context).pop(),
            ),
          ),
        ),
      ),
    ),
  );

  Future<bool> _forgetNote(String id) =>
      _keepMemory(MemorySource.chat, '', id: id);

  Future<bool> _keepMemory(
    MemorySource source,
    String text, {
    String? id,
    String? ask,
  }) async {
    try {
      final reply = await widget.host!.exchange(
        controlMemory(
          authorityGeneration: widget.settings.authorityGeneration,
          source: source,
          text: text,
          id: id,
          ask: ask,
        ),
      );
      if (!mounted || reply is! ChatReply) return false;
      receive(reply);
      return true;
    } on Exception {
      return false;
    }
  }

  Widget _memoryPage({required bool first, required VoidCallback onDone}) =>
      MemoryPage(
        kept: _chat.memory ?? const [],
        first: first,
        // Only who sits at the computer can ask its programs.
        apps: [
          if (_chat.skills != null)
            for (final MapEntry(key: source, value: program)
                in MemorySource.apps.entries)
              for (final one in _chat.brain?.assistants ?? <AssistantView>[])
                if (one.assistant == program &&
                    one.state != AssistantState.missing &&
                    one.state != AssistantState.signedOut)
                  source,
        ],
        chosen: _chat.brain?.chosen ?? const [],
        recalls: _chat.recalls,
        logo: widget.settings.logo,
        onAsk: (source, ask) => _keepMemory(source, '', ask: ask),
        clipboard: widget.ports.clipboard,
        onKeep: _keepMemory,
        onForget: _forgetNote,
        onDone: onDone,
        browse: widget.ports.browse,
      );

  void _openMemory() => unawaited(
    showDialog<void>(
      context: context,
      // A press beside it would lose what was pasted.
      barrierDismissible: false,
      builder: (context) => Dialog(
        child: ConstrainedBox(
          constraints: const BoxConstraints(maxWidth: 560),
          child: Padding(
            padding: const EdgeInsets.all(24),
            child: ListenableBuilder(
              listenable: _chat,
              builder: (context, _) => _memoryPage(
                first: false,
                onDone: () => Navigator.of(context).pop(),
              ),
            ),
          ),
        ),
      ),
    ),
  );

  List<Widget> _bringItems(AppLocalizations t) => [
    if (_chat.brain?.roles.isNotEmpty ?? false)
      MenuItemButton(
        key: const Key('roles-open'),
        onPressed: _openRoles,
        child: Text(t.rolesTitle),
      ),
    if (_chat.memory != null)
      MenuItemButton(
        key: const Key('memory-open'),
        onPressed: _openMemory,
        child: Text(t.memoryTitle),
      ),
    if (_chat.skills != null)
      MenuItemButton(
        key: const Key('skills-open'),
        onPressed: _openSkills,
        child: Text(t.skillTitle),
      ),
    if (_chat.skills != null)
      MenuItemButton(
        key: const Key('services-open'),
        onPressed: _openServices,
        child: Text(t.serviceTitle),
      ),
  ];

  Widget _choice({
    required bool first,
    required bool whole,
    required bool pinned,
    required Future<bool> Function(List<Assistant>, {required bool free})
    onChoose,
    required VoidCallback onLater,
    required void Function(BrainMaker way) onSignIn,
  }) {
    final brain = _chat.brain!;
    final offer = brain.guestOffer;
    return AiChoice(
      brain: brain,
      free: offer != null || !first,
      freeOn: (widget.settings.freeAi ?? '').isNotEmpty,
      first: first,
      whole: whole,
      pinned: pinned,
      logo: widget.settings.logo,
      onChoose: onChoose,
      onLater: onLater,
      onLook: () => unawaited(_lookForAi()),
      onOpen: (one) =>
          _controlBrain(BrainControl.openSignIn, BrainMaker.installed, [one]),
      onInstall: (one) =>
          _controlBrain(BrainControl.install, BrainMaker.installed, [one]),
      onSignIn:
          brain.status != BrainStatus.ready && brain.offers(BrainMaker.chatgpt)
          ? () => onSignIn(BrainMaker.chatgpt)
          : null,
      browse: widget.ports.browse,
    );
  }

  /// The same page over the chat. Whether something was chosen.
  Future<bool> _askChoice() async {
    unawaited(_lookForAi());
    final first = widget.settings.freeAi == null;
    final yes = await showDialog<bool>(
      context: context,
      builder: (context) => Dialog(
        child: ConstrainedBox(
          constraints: const BoxConstraints(maxWidth: 560),
          child: Padding(
            padding: const EdgeInsets.all(24),
            // What is found comes in while the page is open.
            child: ListenableBuilder(
              listenable: _chat,
              builder: (context, _) => _choice(
                first: first,
                whole: false,
                pinned: _roomy(context, MediaQuery.sizeOf(context).height),
                onChoose: (chosen, {required free}) async {
                  final took = await _chooseAi(chosen, free: free);
                  if (took && context.mounted) Navigator.of(context).pop(true);
                  return took;
                },
                onLater: () => Navigator.of(context).pop(false),
                onSignIn: (way) {
                  Navigator.of(context).pop(false);
                  setState(() => _way = way);
                },
              ),
            ),
          ),
        ),
      ),
    );
    return yes ?? false;
  }

  /// Whether the button can stay in view with some of the list above it.
  bool _roomy(BuildContext context, double height) =>
      height >= MediaQuery.textScalerOf(context).scale(560);

  bool _keepFree(String route) {
    final before = widget.settings.freeAi;
    widget.settings.freeAi = route;
    final kept = widget.store.saveSettings(widget.settings);
    if (!kept) widget.settings.freeAi = before;
    setState(() => _saveFailed = !kept || _saveFailed);
    return kept;
  }

  /// Hands the frozen request to the outbox and clears the composer.
  void _queueFrozen(Map<String, Object?> frozen) {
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
    _takenOut.addAll([for (final ref in composer.held) ?ref.handle]);
    // The choice was for this request alone.
    _once.remove(_draft.draftId);
    if (editId != null) return _finishEdit();
    // The view goes to what was just sent.
    _first = null;
    _chat.forgetSteps();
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
    if (seen.isEmpty) return;
    _say(AppLocalizations.of(context).fileCount(seen.length));
  }

  /// Says what a screen reader would not notice by itself.
  void _say(String words) => SemanticsService.sendAnnouncement(
    View.of(context),
    words,
    Directionality.of(context),
  );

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

  Future<void> _reviewVoice(Ref file, Transcriber voice) async {
    final draft = _draft;
    final generation = widget.settings.authorityGeneration;
    bool current() =>
        mounted &&
        identical(_draft, draft) &&
        generation == widget.settings.authorityGeneration &&
        identical(_item(file.id), file);
    if (!current()) return;
    final result = await showModalBottomSheet<Ref>(
      context: context,
      isScrollControlled: true,
      useSafeArea: true,
      builder: (sheet) => SingleChildScrollView(
        padding: EdgeInsets.only(bottom: MediaQuery.viewInsetsOf(sheet).bottom),
        child: ListenableBuilder(
          listenable: composer,
          builder: (context, _) => !current()
              ? TextButton(
                  onPressed: () => Navigator.pop(sheet),
                  child: Text(AppLocalizations.of(sheet).voiceNoteClose),
                )
              : VoiceNoteReview(
                  ref: file,
                  voice: voice,
                  bytes: (ref) async {
                    if (!current()) return null;
                    final data = await readRecording(ref.handle!, ref.size!);
                    return current() ? data : null;
                  },
                  onUse: (note) =>
                      Navigator.pop(sheet, file.withTranscript(note)),
                  onRemove: () =>
                      Navigator.pop(sheet, file.withoutTranscript()),
                  onClose: () => Navigator.pop(sheet),
                ),
        ),
      ),
    );
    if (!current()) return;
    _spokenAt = workClock();
    if (result != null) composer.replaceFile(file.id, result);
    _focus.requestFocus();
  }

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
    composer.addFiles([removed.file]);
    // One that stood in the sentence comes back beside it.
    if (removed.index >= 0) composer.moveFile(removed.file.id, removed.index);
    // Back to the words: on the file, the next Backspace would take it again.
    _focus.requestFocus();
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
    final state = _dictation!.state, before = _speaking;
    _speaking = state;
    final speaking = state != Speaking.off;
    // Only as it opens: a person who went on to Stop or a file stays there.
    if (speaking && before == Speaking.off) _moveFocus('dictation');
    if (state == Speaking.listening && before != state) {
      _say(AppLocalizations.of(context).listening);
    }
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
    _spokenAt = workClock();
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
      firstReaderOnly: _choiceOf(request) is ReviewSingle ? true : null,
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
    // The change keeps what the request chose, and shows it.
    setState(() => _open(editScope, original: _stands(_choiceOf(request))));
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
    _once.remove(_draft.draftId);
    setState(() => _open(_usualScope(channel)));
    _holdEnter = true;
    _focus.requestFocus();
  }

  /// The words stand in the box to be checked and sent as a new message.
  void _putBack(String words) {
    final at = composer.text.length;
    if (!composer.text.endsWith(words)) {
      final gap = at == 0 || composer.text.endsWith('\n') ? '' : '\n';
      composer.replaceRange(at, at, Content('$gap$words'));
    }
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
    _helperGone.dispose();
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

    return CallbackShortcuts(
      bindings: {
        SingleActivator(
          LogicalKeyboardKey.keyF,
          meta: Theme.of(context).platform == TargetPlatform.macOS,
          control: Theme.of(context).platform != TargetPlatform.macOS,
        ): _openFind,
      },
      child: FocusTraversalGroup(
        // What Tab comes to is brought into view, from above as from below.
        policy: ReadingOrderTraversalPolicy(
          requestFocusCallback:
              (node, {alignment, alignmentPolicy, curve, duration}) {
                node.requestFocus();
                _reveal(node.context);
              },
        ),
        child: Scaffold(
          body: SafeArea(
            child: LayoutBuilder(
              builder: (context, constraints) {
                final wide = constraints.maxWidth >= _wideAt;
                // The chat keeps a width that can be read, at any text size.
                _tasksBeside =
                    wide &&
                    _hasTasks &&
                    constraints.maxWidth - taskListWidth >=
                        MediaQuery.textScalerOf(context).scale(560);
                final main =
                    outbox.requests.isEmpty &&
                        outbox.removed == null &&
                        _chat.turns.isEmpty &&
                        _chat.simulations.isEmpty &&
                        !_chat.sendHeld &&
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
                            constraints: const BoxConstraints(
                              maxWidth: _talkWidth + 2 * _buttonRoom,
                            ),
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
                      child: LayoutBuilder(builder: _header),
                    ),
                    // The language menu is attached to the header. Keep the
                    // answers it covers out of the screen reader's choices.
                    Expanded(
                      child: ExcludeSemantics(
                        excluding: _menu.isOpen,
                        // Always a row, so that the chat stays the same one
                        // when the list comes beside it.
                        child: Row(
                          crossAxisAlignment: CrossAxisAlignment.stretch,
                          children: [
                            Expanded(child: main),
                            if (_tasksBeside) _taskColumn(context),
                          ],
                        ),
                      ),
                    ),
                  ],
                );
              },
            ),
          ),
        ),
      ),
    );
  }

  Widget _taskColumn(BuildContext context) {
    final c = SandyColors.of(context);
    return FocusTraversalGroup(
      child: Container(
        width: taskListWidth,
        decoration: BoxDecoration(
          border: BorderDirectional(start: BorderSide(color: c.line)),
        ),
        child: Material(
          color: c.surface,
          child: Align(
            alignment: Alignment.topCenter,
            child: TaskList(
              _chat,
              onShow: _showMessage,
              onStop: (work) => _control(work, WorkControl.stop),
            ),
          ),
        ),
      ),
    );
  }

  bool get _canFind =>
      widget.host != null && _noHelper == null && _chat.turns.isNotEmpty;

  /// Whether something is still to come by the clock.
  bool get _byClock => _chat.schedules.any((one) => one.on);

  /// All kept ways, with the words of [edit] open.
  void _openWays([Way? edit]) {
    unawaited(
      showDialog<void>(
        context: context,
        builder: (_) =>
            WaysPage(chat: _chat, onControl: _controlWay, edit: edit?.id),
      ),
    );
  }

  void _openSchedules() {
    unawaited(
      showDialog<void>(
        context: context,
        builder: (_) => SchedulesPage(
          chat: _chat,
          onControl: _controlSchedule,
          clock: widget.ports.clock,
        ),
      ),
    );
  }

  void _openFind() {
    if (!_canFind) return;
    unawaited(
      showDialog<void>(
        context: context,
        builder: (_) => FindPage(
          host: widget.host!,
          onShow: _showFound,
          onOpen: _openFound,
          onUse: _useFound,
          chat: _chat,
          hasBackups: widget.ports.backups != null,
          onForget: _forget,
        ),
      ),
    );
  }

  /// Deletes a request for good. What still names one of its files cannot use it.
  Future<HostReply> _forget(FoundHit hit) async {
    final turn = _chat.turns
        .where((turn) => turn.messageId == hit.messageId)
        .firstOrNull;
    final reply = await widget.host!.exchange(
      forgetRequest(
        authorityGeneration: widget.settings.authorityGeneration,
        channelId: 'general',
        messageId: hit.messageId,
      ),
    );
    if (reply is! ChatReply || !mounted) return reply;
    for (final file in hit.files) {
      revoke(file.id, file.version);
    }
    if (turn != null) widget.ports.forget?.call(folderFor(turn));
    receive(reply);
    return reply;
  }

  void _showFound(FoundHit hit) => _showMessage(hit.messageId);

  /// Puts this message at the top of the view.
  void _showMessage(String id) {
    _chatScroll.next = (_, _) => 0;
    setState(() {
      _expanded = false;
      _first = _key(id);
    });
  }

  void _useFound(FoundFile file) {
    final ref = foundRef(file, widget.ports.transfer?.computer ?? '');
    final there = [...composer.files, ...composer.refs]
        .where(
          (one) =>
              one.kind == ref.kind &&
              one.id == ref.id &&
              one.version == ref.version,
        )
        .firstOrNull;
    // It may have gone with a request that was deleted, and be in this one as well.
    grant(ref.id, ref.version);
    if (there == null) composer.addFiles([ref]);
    if (there?.unavailable ?? false) composer.replaceFile(ref.id, ref);
    _focus.requestFocus();
  }

  void _openFound(FoundHit hit, FoundFile file) {
    final turn = _chat.turns
        .where((turn) => turn.messageId == hit.messageId)
        .firstOrNull;
    if (turn == null) return;
    unawaited(
      file.made == null
          ? _openGiven(turn, file.id, file.version, file.name)
          : _openFiles(turn, file: file.made),
    );
  }

  /// It lies apart: what was made from it may have the same name.
  Future<void> _openGiven(
    ChatEntry turn,
    String id,
    String version,
    String name,
  ) async {
    final open = widget.ports.open;
    if (open == null) return;
    final t = AppLocalizations.of(context);
    final messenger = ScaffoldMessenger.of(context);
    try {
      final bytes = await readWhole(widget.host!, id, version: version);
      if (bytes == null) throw const FormatException('not served');
      await open(
        folderFor(turn),
        [(folder: t.findGiven, name: name, bytes: bytes)],
        pick: 0,
        reveal: !mayOpenGiven(name),
      );
    } on Exception {
      messenger.showSnackBar(SnackBar(content: Text(t.openFailed)));
    }
  }

  Widget _header(BuildContext context, BoxConstraints box) {
    final t = AppLocalizations.of(context);
    final c = SandyColors.of(context);
    final text = Theme.of(context).textTheme;
    final kept = _chat.ways.any((way) => way.kept);
    final ready = _chat.brain?.status == BrainStatus.ready;
    final options = _chat.brain != null && !ready && _noHelper == null;
    final buttons = [
      if (_byClock) t.scheduleTitle,
      if (kept) t.wayTitle,
      if (_canFind) t.findTitle,
      if (ready) t.aiConnected,
      if (options) t.aiAgents,
      if (widget.ports.backups != null) t.backup,
      t.language,
    ];
    final scale = MediaQuery.textScalerOf(context);
    double width(String word, TextStyle? style) => TextPainter.computeWidth(
      text: TextSpan(text: word, style: style),
      textDirection: Directionality.of(context),
      textScaler: scale,
    );
    // Leave room for the icons and touch padding before adding labels.
    final labels = buttons.fold<double>(
      0,
      (w, word) => w + width(word, text.labelLarge) + 48,
    );
    final caption = width(t.tagline, text.bodySmall);
    final narrow = box.maxWidth <= 480 || labels + caption + 48 > box.maxWidth;
    final shortLanguage = narrow && (_canFind || buttons.length > 2);
    final room = narrow
        ? 48 * buttons.length +
              (ready ? scale.scale(32) : 0) +
              (shortLanguage ? 0 : width(t.language, text.labelLarge))
        : labels;
    final showCaption =
        room + caption + (narrow ? scale.scale(32) : 48) <= box.maxWidth;
    return Container(
      constraints: const BoxConstraints(minHeight: 60),
      padding: EdgeInsetsDirectional.fromSTEB(
        narrow ? 12 : 24,
        6,
        narrow ? 4 : 16,
        6,
      ),
      decoration: BoxDecoration(
        color: c.surface,
        border: Border(bottom: BorderSide(color: c.line)),
      ),
      child: SandyHeader(
        settings: widget.settings,
        store: widget.store,
        listening: _speaking == Speaking.listening,
        working: _noHelper == null ? _running?.messageId : null,
        finished: _finishedReply,
        children: [
          Semantics(
            header: true,
            label: '${t.appName}, ${t.tagline}',
            excludeSemantics: true,
            child: Column(
              mainAxisSize: MainAxisSize.min,
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Text(
                  t.appName,
                  style: text.titleLarge!.copyWith(fontSize: 20, height: 1.2),
                ),
                if (showCaption)
                  Text(
                    t.tagline,
                    style: text.bodySmall!.copyWith(color: c.muted),
                  ),
              ],
            ),
          ),
          const SizedBox(width: 4),
          Expanded(
            child: Wrap(
              alignment: WrapAlignment.end,
              crossAxisAlignment: WrapCrossAlignment.center,
              children: [
                if (_byClock)
                  TextFieldTapRegion(
                    child: _headerAction(
                      context,
                      key: const Key('schedules-open'),
                      icon: Icons.schedule,
                      label: t.scheduleTitle,
                      short: narrow,
                      onPressed: _openSchedules,
                    ),
                  ),
                if (kept)
                  TextFieldTapRegion(
                    child: _headerAction(
                      context,
                      key: const Key('ways-open'),
                      icon: Icons.bookmark_border,
                      label: t.wayTitle,
                      short: narrow,
                      onPressed: _openWays,
                    ),
                  ),
                if (_canFind)
                  // The keyboard comes back to the box when the page closes.
                  TextFieldTapRegion(
                    child: _headerAction(
                      context,
                      key: const Key('find-open'),
                      icon: Icons.search,
                      label: t.findTitle,
                      short: narrow,
                      onPressed: _openFind,
                    ),
                  ),
                // Keep the account and settings together when actions wrap.
                Wrap(
                  alignment: WrapAlignment.end,
                  crossAxisAlignment: WrapCrossAlignment.center,
                  children: [
                    if (options) _agentOptions(context, short: narrow),
                    if (ready) ...[
                      _brainMenu(
                        context,
                        compact: narrow && buttons.length > 2,
                      ),
                      if (!narrow) const SizedBox(width: 8),
                    ],
                    if (widget.ports.backups != null)
                      BackupMenu(
                        narrow: narrow,
                        ports: widget.ports,
                        hasChat: () =>
                            _chat.brain == null ||
                            _chat.turns.isNotEmpty ||
                            _noHelper != null,
                        style: _headerButton(context),
                      ),
                    Semantics(
                      container: true,
                      child: _languageMenu(context, short: shortLanguage),
                    ),
                  ],
                ),
              ],
            ),
          ),
        ],
      ),
    );
  }

  /// The menu selects the facts to read. Only the card can begin sign-in.
  Widget _agentOptions(BuildContext context, {required bool short}) {
    final t = AppLocalizations.of(context);
    final brain = _chat.brain!;
    bool choosing(Brain b) =>
        b.status == BrainStatus.missing || b.status == BrainStatus.signedOut;
    final ways = brain.ways.keys.where(brain.offers).toList();
    void show([BrainMaker? way]) {
      final now = _chat.brain;
      if (!mounted ||
          _noHelper != null ||
          now == null ||
          now.status == BrainStatus.ready) {
        return;
      }
      // A menu item can outlive the offer or status it described.
      final valid = way != null
          ? choosing(now) && now.offers(way)
          : now.status == brain.status &&
                now.maker == brain.maker &&
                !(choosing(now) && now.ways.keys.any(now.offers));
      if (!valid) return;
      setState(() {
        _expanded = false;
        if (way != null) _way = way;
      });
      WidgetsBinding.instance.addPostFrameCallback((_) {
        final card = _cardKey.currentContext;
        if (!mounted || card == null) return;
        // Cancel the menu's pending scroll to the caret before showing facts.
        final position = Scrollable.maybeOf(card)?.position;
        if (position != null && position.isScrollingNotifier.value) {
          position.jumpTo(position.pixels);
        }
        _reveal(card);
      });
    }

    Widget line(String words) => ConstrainedBox(
      constraints: const BoxConstraints(maxWidth: 280),
      child: Text(words),
    );
    return TextFieldTapRegion(
      child: MenuAnchor(
        menuChildren: [
          if (brain.assistants != null)
            MenuItemButton(
              key: const Key('ai-choose'),
              onPressed: () => unawaited(_askChoice()),
              child: line(t.aiChoose),
            ),
          ..._bringItems(t),
          if (choosing(brain) && ways.isNotEmpty)
            for (final way in ways)
              MenuItemButton(
                key: Key('agent-${way.name}'),
                onPressed: () => show(way),
                child: line(reviewName(way)!),
              )
          else
            MenuItemButton(
              key: const Key('agent-status'),
              onPressed: show,
              child: line(switch (brain.status) {
                BrainStatus.signingIn =>
                  brain.attempt == null ? t.problemFailed : t.waitingBrowser,
                BrainStatus.unavailable => t.unavailableTitle(
                  reviewName(brain.maker)!,
                ),
                _ => t.noConnections,
              }),
            ),
          if (brain.guestOffer case final offer?
              when widget.settings.freeAi == guestRoute(offer))
            MenuItemButton(
              key: const Key('free-off'),
              onPressed: _laterFree,
              trailingIcon: Text(t.guestOff),
              child: line(t.guestOn),
            ),
        ],
        builder: (context, menu, _) => _headerAction(
          context,
          key: const Key('agent-options'),
          icon: Icons.smart_toy_outlined,
          label: t.aiAgents,
          short: short,
          onPressed: () => menu.isOpen ? menu.close() : menu.open(),
        ),
      ),
    );
  }

  /// A button of the header. Where it is [short] its word is only its hint.
  Widget _headerAction(
    BuildContext context, {
    required Key key,
    required IconData icon,
    required String label,
    required bool short,
    required VoidCallback onPressed,
  }) {
    final style = _headerButton(context);
    final sign = Icon(icon, size: 20, semanticLabel: short ? label : null);
    return short
        ? Tooltip(
            message: label,
            excludeFromSemantics: true,
            child: TextButton(
              key: key,
              style: style,
              onPressed: onPressed,
              child: sign,
            ),
          )
        : TextButton.icon(
            key: key,
            style: style,
            onPressed: onPressed,
            icon: sign,
            label: Text(label),
          );
  }

  ButtonStyle _headerButton(BuildContext context) => TextButton.styleFrom(
    foregroundColor: SandyColors.of(context).ink2,
    padding: const EdgeInsets.symmetric(horizontal: 8),
    minimumSize: const Size(44, 48),
    tapTargetSize: MaterialTapTargetSize.shrinkWrap,
    textStyle: MediaQuery.sizeOf(context).width <= 480
        ? Theme.of(context).textTheme.labelLarge!.copyWith(fontSize: 13)
        : null,
  );

  Widget _conversation(BuildContext context, BoxConstraints constraints) {
    final notice = _noticeView(context);

    final scale = MediaQuery.textScalerOf(context);
    _chatScroll.line = scale.scale(24);
    final composerBox = _composerBox(context, constraints);
    final extras = _extras(context);
    Widget scrolling(List<Widget> children) => ListView(
      key: const Key('extras'),
      padding: EdgeInsets.zero,
      shrinkWrap: true,
      children: children,
    );
    // What the window has beside the talk.
    final beside = math.max(0.0, (constraints.maxWidth - _talkWidth) / 2);
    Widget inset(Widget child) => Padding(
      padding: EdgeInsets.symmetric(horizontal: beside),
      child: child,
    );
    if (_expanded) {
      return inset(
        Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            ?notice,
            const SizedBox(height: 12),
            if (extras.isNotEmpty)
              ConstrainedBox(
                constraints: BoxConstraints(
                  maxHeight: constraints.maxHeight * .3,
                ),
                child: scrolling(extras),
              ),
            Expanded(child: composerBox),
          ],
        ),
      );
    }

    final t = AppLocalizations.of(context);
    final turns = _chat.turns, requests = outbox.requests;
    // The way back to a question that is out of sight, or under an older
    // message, else to files that nobody has seen yet.
    final asking = _asking;
    final made = requests.isEmpty ? turns.lastOrNull?.reply?.files : null;
    final away = asking != null && (_questionAway || asking != turns.last);
    // Where the list has no room, one line stands for it, with the way to a
    // question in it.
    final line =
        !_tasksBeside && _hasTasks && !listedTasks(_chat).every(taskOver);
    final leadBack = away && line
        ? null
        : away
        ? WorkLine(
            t.hasQuestion,
            attention: true,
            quiet: true,
            steps: [('show-question', t.showQuestion, _showQuestion)],
          )
        : _filesAway && made != null && made.isNotEmpty
        ? ReadyLine(made, onShow: () => _reveal(_madeFiles.currentContext))
        : null;
    // Without a helper nothing is at work.
    // Several have their own, under their messages.
    final running = _noHelper == null && _chat.together.isEmpty
        ? _running
        : null;
    final above = [
      if (leadBack != null)
        Padding(padding: const EdgeInsets.only(bottom: 8), child: leadBack),
      if (running != null)
        WorkingLine(
          running.work!.began,
          key: ValueKey(running.messageId),
          onStop: () => _control(running.work!, WorkControl.stop),
        ),
      if (line)
        TasksLine(
          _chat,
          onOpen: _openTasks,
          onAnswer: away ? _showQuestion : null,
        ),
    ];
    // Too short to dock the box: everything scrolls.
    final short = constraints.maxHeight < scale.scale(320);
    // The keyboard has opened and took the room: the box is written in.
    if (short && !_boxScrolls && _focus.hasFocus) {
      _chatScroll.next = (_, max) => max;
    }
    _boxScrolls = short;
    final last = requests.lastOrNull?.key ?? turns.lastOrNull?.messageId;
    _newest = last == null ? null : _key(last);
    final rows = <(GlobalKey?, Widget)>[
      for (final turn in turns)
        (
          _key(turn.messageId),
          _turnView(
            turn,
            constraints.maxHeight,
            newest: turn.messageId == last,
          ),
        ),
      for (final receipt in _chat.simulations)
        if (receipt.messageId == null ||
            !turns.any((turn) => turn.messageId == receipt.messageId))
          (
            null,
            Padding(
              padding: const EdgeInsets.only(top: 12),
              child: SimulatedReceipt(receipt: receipt),
            ),
          ),
      if (_chat.sendHeld)
        (null, WorkLine(t.simulatedSendHeld, attention: true)),
      if (_connectCard() case final card?)
        (null, Padding(padding: const EdgeInsets.only(top: 16), child: card)),
      for (final (i, request) in requests.indexed) ...[
        (
          _key(request.key),
          _onItsWay(request)
              ? _workingView(request, newest: request.key == last)
              : _savedView(i),
        ),
        // One that waits is seen with what is said under it.
        if (request.key == last && !_onItsWay(request))
          (_askedEnd, const SizedBox()),
      ],
      if (outbox.removed != null) (null, _removedLine(context)),
      if (notice != null) (null, notice),
      (_talkEnd, const SizedBox()),
      if (short) ...[
        for (final child in [...extras, ...above, const SizedBox(height: 12)])
          (null, child),
        (_composerKey, composerBox),
        (_boxEnd, const SizedBox()),
      ],
    ];
    var from = _first == null ? -1 : rows.indexWhere((row) => row.$1 == _first);
    if (from < 0) {
      // To the message just sent, or, when one was taken away, to the end.
      _chatScroll.next = _first == null
          ? (height, _) => _newestTop(height)
          : (_, max) => max;
      _first = _newest;
      from = math.max(0, rows.indexWhere((row) => row.$1 == _newest));
    }
    _lookAround();
    // The box brings its key along wherever it stands.
    Widget row((GlobalKey?, Widget) row) => row.$2 == composerBox
        ? composerBox
        : RepaintBoundary(key: row.$1, child: row.$2);
    final dockEnd =
        beside < _buttonRoom &&
        (asking != null || _chat.toolSetups.any((setup) => setup.canRemove));
    final talk = Stack(
      fit: StackFit.expand,
      children: [
        inset(
          ClipRect(
            clipper: const _RoomBeside(),
            child: NotificationListener<ScrollNotification>(
              onNotification: (_) {
                _lookAround();
                return false;
              },
              // Tab goes through the chat as one, top to bottom. What is scrolled
              // out of sight does not mix with what stands outside.
              child: FocusTraversalGroup(
                child: CustomScrollView(
                  key: const Key('extras-chat'),
                  controller: _chatScroll,
                  center: const Key('first'),
                  clipBehavior: Clip.none,
                  // While a question is open every row is built, so that the
                  // keyboard finds its cards however far up they are.
                  scrollCacheExtent: asking == null
                      ? null
                      : const ScrollCacheExtent.pixels(1e7),
                  slivers: [
                    // Upwards from the first one below.
                    SliverList.list(
                      addRepaintBoundaries: false,
                      addSemanticIndexes: false,
                      children: rows
                          .take(from)
                          .map(row)
                          .toList()
                          .reversed
                          .toList(),
                    ),
                    SliverToBoxAdapter(
                      key: const Key('first'),
                      child: Column(
                        key: _talk,
                        crossAxisAlignment: CrossAxisAlignment.stretch,
                        children: rows.skip(from).map(row).toList(),
                      ),
                    ),
                  ],
                ),
              ),
            ),
          ),
        ),
        // In the margin, or where there is none in the middle: times and ends
        // of lines stand at the right.
        if (_endAway && !dockEnd)
          Positioned.directional(
            textDirection: Directionality.of(context),
            start: beside < _buttonRoom ? 0 : null,
            end: 0,
            bottom: 8,
            child: Center(heightFactor: 1, child: _toEnd(context)),
          ),
      ],
    );
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        // The talk ends short of what stands below it, so that words never run
        // into the frame of the box.
        Expanded(
          child: Padding(
            padding: EdgeInsets.only(bottom: short ? 0 : 12),
            child: talk,
          ),
        ),
        if (dockEnd && _endAway)
          Center(heightFactor: 1, child: _toEnd(context)),
        if (!short) ...[
          if (extras.isNotEmpty || _suggestion != null)
            ConstrainedBox(
              constraints: BoxConstraints(
                maxHeight: constraints.maxHeight * .4,
              ),
              child: inset(
                scrolling([
                  ...extras,
                  if (_suggestion case final suggestion?)
                    _suggestionView(context, suggestion),
                ]),
              ),
            ),
          ...above.map(inset),
          inset(composerBox),
        ],
      ],
    );
  }

  /// The way down to what stands out of sight. It goes there once.
  Widget _toEnd(BuildContext context) {
    final c = SandyColors.of(context);
    // The box keeps the keyboard.
    return TextFieldTapRegion(
      child: IconButton(
        key: const Key('to-end'),
        tooltip: AppLocalizations.of(context).toEnd,
        style: IconButton.styleFrom(
          backgroundColor: c.raised,
          shape: CircleBorder(side: BorderSide(color: c.line)),
          fixedSize: const Size.square(40),
        ),
        icon: const Icon(Icons.arrow_downward),
        onPressed: () => _chatScroll.jumpTo(_chatScroll.offset + _below),
      ),
    );
  }

  /// What stands beside the box: a long paste, a picture of the screen, where
  /// the files go and the one that was removed.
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
    final recordings = [
      if (widget.ports.voice != null)
        for (final file in [...composer.files, ...composer.refs])
          if (file.handle != null &&
              file.size != null &&
              (file.localRecording || file.uploaded && isVoiceNote(file.label)))
            file,
    ];
    return [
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
      if (widget.ports.voice case final voice?)
        for (final file in recordings)
          line(
            recordings.length == 1
                ? const SizedBox.shrink()
                : Text(
                    file.label,
                    style: text.bodyMedium,
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                  ),
            [
              action(
                'voice-${file.id}',
                file.reviewedWords == null
                    ? t.voiceNoteStart
                    : t.voiceNoteReview,
                () => _reviewVoice(file, voice),
              ),
            ],
            key: ValueKey(file),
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
      if (_attached.isNotEmpty && computerName(t, computer) != t.thisComputer)
        line(Text(t.filesGoTo(computer), style: muted), const []),
      if (removed != null)
        line(Text(t.removedFile(removed.file.label), style: muted), [
          action('undo-remove', t.undo, _restoreFile),
        ]),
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
        _suggestionView(context, suggestion),
    ];
    // A keyboard and large text leave no room for a heading and Send together.
    final scale = MediaQuery.textScalerOf(context);
    // Larger letters also give the heading a second line, and the bar a row.
    final cramped =
        constraints.maxHeight <
        (scale.scale(1) > 1 ? 320 + scale.scale(100) : 260);
    final tight = constraints.maxHeight < scale.scale(440);
    final offer = _chat.brain?.guestOffer;
    final asked = widget.settings.freeAi;
    if (_choosing && _chat.brain?.assistants != null) {
      if (!_looked) {
        _looked = true;
        unawaited(Future.microtask(_lookForAi));
      }
      final wide = math.max(24.0, (constraints.maxWidth - 560) / 2);
      return Padding(
        padding: EdgeInsets.fromLTRB(wide, 24, wide, 12),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            ?notice,
            Flexible(
              child: _choice(
                first: true,
                whole: true,
                pinned: _roomy(context, constraints.maxHeight),
                onChoose: _chooseAi,
                onLater: () {
                  _laterFree();
                  // Without one, the page would only come back.
                  if (_chat.brain?.chosen.isNotEmpty ?? false) {
                    unawaited(
                      _controlBrain(BrainControl.choose, BrainMaker.installed),
                    );
                  }
                },
                onSignIn: (way) => setState(() => _way = way),
              ),
            ),
          ],
        ),
      );
    }
    final skills = _bringing == _Bring.skills;
    if (skills || (_bringing == _Bring.memory && _chat.memory != null)) {
      final wide = math.max(24.0, (constraints.maxWidth - 560) / 2);
      return Padding(
        padding: EdgeInsets.fromLTRB(wide, 24, wide, 12),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            ?notice,
            Flexible(
              child: skills
                  ? _skillsPage(
                      skills: _skills,
                      first: true,
                      onDone: () => setState(() => _bringing = null),
                    )
                  : _memoryPage(
                      first: true,
                      onDone: () => setState(_bringSkills),
                    ),
            ),
          ],
        ),
      );
    }
    if (_freeOnly && asked != '' && asked != guestRoute(offer!)) {
      return SingleChildScrollView(
        padding: EdgeInsets.symmetric(
          horizontal: math.max(24, (constraints.maxWidth - 480) / 2),
          vertical: 24,
        ),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            ?notice,
            GuestOnboarding(
              onAgree: () => _agreeFree(offer),
              onLater: _laterFree,
              browse: widget.ports.browse,
            ),
          ],
        ),
      );
    }
    // Leave room for the explanation and the way out below the heading.
    final stalled = _chat.brain?.status == BrainStatus.unavailable;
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
                  : ((constraints.maxHeight + 60) * (stalled ? .08 : .15))
                        .clamp(40, 140),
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
                      _guest
                          ? t.guestHelp
                          : _dictation == null
                          ? t.emptyHelpNoVoice
                          : t.emptyHelp,
                      style: text.bodyLarge!.copyWith(color: c.ink2),
                    ),
                  ],
                ],
                ?notice,
                // The sheets bring room of their own above them.
                SizedBox(
                  height: cramped
                      ? 0
                      // While files are held over the window, the card for
                      // them stands there without sheets.
                      : composer.files.isEmpty || _over > 0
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
                        stalled ? t.unavailableKept : t.connectKept,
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
        SliverPadding(
          padding: EdgeInsets.symmetric(horizontal: inset),
          sliver: SliverList.list(children: beside),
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
    return KeyedSubtree(
      key: _composerKey,
      child: Column(
        mainAxisSize: _expanded ? MainAxisSize.max : MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          if (_chat.brain case Brain(:final freeLeft?) when freeLeft <= 10)
            Padding(
              padding: const EdgeInsets.only(bottom: 8),
              child: Text(
                freeLeft == 0
                    ? t.freeStepsEmpty(_fullAgain(t))
                    : t.freeSteps(freeLeft, _fullAgain(t)),
                style: Theme.of(context).textTheme.bodySmall!
                    .copyWith(color: c.muted),
              ),
            ),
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
      ),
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
    final choice = _reviewRow(context);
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
      header:
          scope.replyId == null &&
              scope.editId == null &&
              problem == null &&
              _leftOut == 0 &&
              choice == null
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
                  if (_leftOut > 0)
                    Semantics(
                      liveRegion: true,
                      child: Text(t.notAdded(_leftOut), style: quiet),
                    ),
                  ?choice,
                ],
              ),
            ),
      tools: [
        _plusButton(context, desktop),
        // The guest route takes no pace.
        // Research takes its own time.
        if (_paced && !_guest && !(_research && _researchOffered))
          _paceButton(),
        // Filled, as nothing else beside it is: it is on for this message.
        if (_research && _researchOffered)
          InputChip(
            key: const Key('research-on'),
            avatar: Icon(Icons.travel_explore, size: 18, color: c.onAccent),
            label: Text(t.research),
            labelStyle: Theme.of(context).textTheme.labelLarge!
                .copyWith(color: c.onAccent),
            backgroundColor: c.accent,
            side: BorderSide.none,
            deleteIcon: const Icon(
              Icons.close,
              size: 18,
              applyTextScaling: true,
            ),
            deleteIconColor: c.onAccent,
            deleteButtonTooltipMessage: t.researchStop,
            onDeleted: () => setState(() => _research = false),
          ),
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

  /// Before anything is asked there is room under the box.
  bool get _menusDown => _chat.turns.isEmpty;

  /// The keyboard goes back to the text with every menu of the box.
  void _menuMoved(MenuController menu) {
    if (!mounted) return;
    setState(() {});
    if (!menu.isOpen) _focus.requestFocus();
  }

  Widget _plusButton(BuildContext context, bool desktop) {
    final t = AppLocalizations.of(context);
    Widget button(BuildContext context, VoidCallback onPressed) => IconButton(
      key: const Key('add'),
      tooltip: t.attach,
      style: markedButton(context, _plus.isOpen),
      icon: const Icon(Icons.add),
      onPressed: onPressed,
    );
    if (widget.ports.catalog != null) {
      return desktop
          ? BoxMenu(
              controller: _plus,
              down: _menusDown,
              onMoved: () => _menuMoved(_plus),
              onPressed: () => _toggleMenu(_plus),
              button: button,
              content: (_) => _choiceMenu(_plus.close),
            )
          : button(context, _openSheet);
    }
    VoidCallback run(VoidCallback go) => () {
      _plus.close();
      go();
    };
    final files = widget.ports.files;
    return BoxMenu(
      controller: _plus,
      down: _menusDown,
      // With the line about searching, its longest.
      needs: 300,
      onMoved: () => _menuMoved(_plus),
      onPressed: () => _toggleMenu(_plus),
      button: button,
      content: (_) => PlusMenu(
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
        research: _research,
        onFolder: _projectsHere ? run(_addFolder) : null,
        onResearch: !_researchOffered
            ? null
            : () {
                setState(() => _research = !_research);
                // The box shows that it is on.
                _plus.close();
                _focus.requestFocus();
              },
        search: _chat.search,
        onSearch: _controlSearch,
      ),
    );
  }

  Widget _paceButton() => PaceButton(
    controller: _pace,
    down: _menusDown,
    onMoved: () => _menuMoved(_pace),
    onPressed: () => _toggleMenu(_pace),
    takesFocus: _menuByKey,
    careful: widget.settings.careful,
    onPace: (careful) {
      setState(() => widget.settings.careful = careful);
      widget.store.saveSettings(widget.settings);
      _pace.close();
    },
  );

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
      overlayBuilder: (context, info) => MenuPanel(
        info,
        down: _menusDown,
        needs: 400,
        child: SingleChildScrollView(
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

  Widget _languageMenu(BuildContext context, {required bool short}) {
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
      onOpen: () => setState(() {}),
      onClose: () => setState(() {}),
      overlayBuilder: (context, info) => MenuPanel(
        info,
        child: SingleChildScrollView(
          padding: const EdgeInsets.symmetric(vertical: 4),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: menu,
          ),
        ),
      ),
      child: TextFieldTapRegion(
        child: _headerAction(
          context,
          key: const Key('language'),
          icon: Icons.language,
          label: t.language,
          short: short,
          onPressed: toggle,
        ),
      ),
    );
  }

  Widget? _noticeView(BuildContext context) {
    final notice = _notice;
    final gone = _noHelper;
    if (notice == null && gone == null) return null;
    final t = AppLocalizations.of(context);
    final c = SandyColors.of(context);
    final message = switch (gone) {
      NoHelper.failed => t.helperDown,
      NoHelper.newerChats => t.newerChats,
      NoHelper.moved => t.helperMoved,
      null => switch (notice!) {
        _Notice.preserved => t.preservedDraft,
        _Notice.updateNeeded => t.updateNeeded,
        _Notice.refused => t.refused,
      },
    };
    return Semantics(
      liveRegion: true,
      container: true,
      child: Container(
        margin: const EdgeInsets.only(top: 8),
        padding: EdgeInsetsDirectional.fromSTEB(
          12,
          4,
          _nothingArrives ? 12 : 4,
          4,
        ),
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
            if (gone == NoHelper.failed)
              TextButton(
                style: TextButton.styleFrom(foregroundColor: c.attention),
                onPressed: _tryHelperAgain,
                child: Text(t.retry),
              )
            else if (gone == null)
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
        spacing: 8,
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
      _noHelper == null &&
      const {
        RequestStatus.copying,
        RequestStatus.sending,
        // Held by the program, and about to stand in the chat.
        RequestStatus.sent,
      }.contains(outbox.statusOf(request));

  /// A request on its way, in the form it keeps once it is in the chat, so
  /// nothing jumps when it gets there.
  Widget _workingView(SavedRequest request, {required bool newest}) {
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
      padding: const EdgeInsets.only(top: 24),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          RequestBubble(
            requestContent(request),
            names: _chat.names,
            all: _chat.unfolded.contains(('said', request.key)),
            onAll: () => _chat.toggle(('said', request.key)),
          ),
          SizedBox(
            key: newest
                ? _askedEnd
                : _first == _key(request.key)
                ? _firstKeptEnd
                : null,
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
  Widget _turnView(
    ChatEntry turn,
    double room, {
    required bool newest,
  }) => ChatTurn(
    turn: turn,
    chat: _chat,
    idle: _noHelper != null,
    room: room,
    onOpen: (file) => _openFiles(turn, file: file),
    onGiven: (ref) => _openGiven(turn, ref.id, ref.version, ref.label),
    onReveal: (file) => _openFiles(turn, file: file, reveal: true),
    onSave: widget.ports.keep == null ? null : (file) => _keep(turn, file),
    onShow: _showSaved,
    onControl: _control,
    onAgain: _putBack,
    onUnfold: (what) {
      // What is pressed stays under the hand. A long list has its button below
      // it, so when it is folded what follows it stays.
      if (_chat.unfolded.contains(what) &&
          (what is String || what is (String, String) && what.$1 == 'said')) {
        final after = _chatScroll.position.extentAfter;
        _chatScroll.next = (_, max) => max - after;
      } else {
        _growFrom(_key(turn.messageId));
      }
      _chat.toggle(what);
    },
    onAll: () => _openFiles(turn),
    askedEnd: newest ? _askedEnd : null,
    filesKey: newest ? _madeFiles : null,
    onAnswer: _answer,
    onRevise: _revise,
    computer: widget.ports.transfer?.computer ?? thisComputer,
    onRemoveTool: _removeTool,
    onSchedule: _controlSchedule,
    onWay: _controlWay,
    onProject: _projectsHere
        ? (project, control) => unawaited(_controlProject(project, control))
        : null,
    services: _controlServices,
    onForgetNote: _forgetNote,
    onEditWay: _openWays,
    onSource: widget.ports.browse,
    share: widget.ports.share,
    onShareFile: widget.ports.share == null
        ? null
        : (file, at) => _openFiles(turn, file: file, share: at),
    questionKey: turn.messageId == _asking?.messageId ? _openQuestion : null,
    free: _chat.brain?.free ?? false,
    onUsage: widget.ports.browse == null
        ? null
        : () => widget.ports.browse!(
            _chat.brain?.free ?? false ? freeUsagePage : usagePage,
          ),
  );

  /// The word that the sign-in worked is said once, until it is closed.
  bool _signingIn = false, _connected = false;

  /// The way to connect whose facts are on the screen.
  BrainMaker? _way;

  /// Connected but not ready: the other ways are being looked at.
  bool _options = false;

  void _tellConnected() {
    final brain = _chat.brain;
    final status = brain?.status;
    if (status == BrainStatus.signingIn) _signingIn = true;
    if (status == BrainStatus.ready && _signingIn) {
      _signingIn = false;
      _connected = true;
      _bring();
    }
    if (status == BrainStatus.ready ||
        (_way != null && !(brain?.offers(_way!) ?? false))) {
      _way = null;
    }
    if (status != BrainStatus.unavailable) _options = false;
    if (status != BrainStatus.ready) _connected = false;
  }

  /// The free route is what there is, and no way to connect is being read.
  bool get _freeOnly {
    final brain = _chat.brain;
    return brain?.guestOffer != null &&
        _way == null &&
        !_options &&
        brain!.attempt == null &&
        brain.problem == null;
  }

  Widget? _connectCard() {
    final brain = _chat.brain;
    if (brain == null) return null;
    if (brain.status == BrainStatus.ready && !_connected) return null;
    if (_freeOnly) return null;
    return ConnectCard(
      key: _cardKey,
      brain: brain,
      way: _way,
      onWay: (way) => setState(() => _way = way),
      options: _options,
      onOptions: (on) => setState(() {
        _options = on;
        _way = null;
      }),
      onControl: _controlBrain,
      onPage: widget.ports.browse,
      onDismiss: () => setState(() => _connected = false),
    );
  }

  /// Whether the program did it.
  Future<bool> _controlBrain(
    BrainControl control, [
    BrainMaker maker = BrainMaker.chatgpt,
    List<Assistant> assistants = const [],
  ]) async {
    // A host update or Back can withdraw a choice before the next frame or
    // while a sign-in is in flight. A late page must not undo that decision.
    bool stillChosen() {
      final brain = _chat.brain;
      return brain != null &&
          brain.status != BrainStatus.ready &&
          brain.offers(maker) &&
          (_way ?? brain.attempt) == maker;
    }

    if (control == BrainControl.signIn && !stillChosen()) return false;
    final HostReply reply;
    try {
      reply = await widget.host!.exchange(
        controlBrain(
          control,
          authorityGeneration: widget.settings.authorityGeneration,
          with_: maker,
          assistants: assistants,
        ),
      );
    } on Exception {
      // The card stays and can be pressed again.
      return false;
    }
    if (!mounted || reply is! BrainReply) return false;
    if (control == BrainControl.signIn && !stillChosen()) return false;
    // Changing one's mind goes back to the choice.
    if (control != BrainControl.signIn &&
        control != BrainControl.look &&
        !control.opens) {
      _way = null;
    }
    _chat.takeBrain(reply.brain);
    _tellConnected();
    // Only the answer to a press opens anything, and only the maker's own page.
    final address = reply.brain.address;
    if (control == BrainControl.signIn &&
        address != null &&
        reply.brain.attempt == maker) {
      await widget.ports.browse?.call(Uri.parse(address));
    }
    return true;
  }

  /// Changes the second service, on the words that were seen. The reply is the
  /// chat; a refusal fetches it again, so that the card shows what is true now.
  Future<void> _controlReview(
    Review shown,
    ReviewControl control, [
    BrainMaker? maker,
  ]) async {
    if (!mounted || _chat.review != shown || _reviewBusy) return;
    if (control == ReviewControl.signIn && maker == null) return;
    final generation = widget.settings.authorityGeneration;
    setState(() => _reviewBusy = true);
    try {
      var reply = await widget.host!.exchange(
        controlReview(
          control,
          authorityGeneration: generation,
          seen: shown.revision,
          with_: control == ReviewControl.signIn ? maker : null,
        ),
      );
      final answered = reply is ChatReply;
      if (reply is RefusedReply) {
        reply = await widget.host!.exchange(getChat);
      }
      if (!mounted || widget.settings.authorityGeneration != generation) return;
      if (reply is ChatReply) {
        receive(reply);
        // Only the answer to a press opens anything, and only the maker's own
        // page.
        final address = reply.review?.brain.address;
        if (answered &&
            control == ReviewControl.signIn &&
            address != null &&
            maker != null &&
            reply.review?.brain.signingInAt(maker) == true) {
          await widget.ports.browse?.call(Uri.parse(address));
        }
      }
    } on Exception {
      // The card stays and can be pressed again.
    } finally {
      if (mounted) setState(() => _reviewBusy = false);
    }
  }

  /// The reply is the chat. Why nothing came of it stands on the card.
  Future<bool> _controlWay(Way way, String control, {String? how}) async {
    if (!_chat.wayBusy.add(way.id)) return false;
    _chat.wayErrors.remove(way.id);
    _chat.schedulesChanged();
    try {
      final reply = await widget.host!.exchange(
        controlWay(
          authorityGeneration: widget.settings.authorityGeneration,
          wayId: way.id,
          control: control,
          how: how,
          seen: way.revision,
        ),
      );
      if (reply is ChatReply) {
        receive(reply);
        return true;
      } else {
        final full = _chat.ways.where((one) => one.kept).length >= 10;
        _chat.wayErrors[way.id] = switch (reply) {
          RefusedReply(code: 'conflict') =>
            control == 'keep' && full && !way.kept && way.replaces == null
                ? 'limit'
                : 'changed',
          _ => 'lost',
        };
      }
    } on Exception {
      _chat.wayErrors[way.id] = 'lost';
    } finally {
      _chat.wayBusy.remove(way.id);
      if (mounted) _chat.schedulesChanged();
    }
    return false;
  }

  /// The reply is the chat. Why nothing came of it stands on the card.
  Future<void> _controlSchedule(Schedule schedule, String control) async {
    if (!_chat.scheduleBusy.add(schedule.id)) return;
    _chat.scheduleErrors.remove(schedule.id);
    _chat.schedulesChanged();
    try {
      final reply = await widget.host!.exchange(
        controlSchedule(
          authorityGeneration: widget.settings.authorityGeneration,
          scheduleId: schedule.id,
          control: control,
        ),
      );
      if (reply is ChatReply) {
        receive(reply);
        if (control == 'on') unawaited(widget.ports.clock?.askNews());
      } else if (reply is RefusedReply &&
          reply.code == 'conflict' &&
          control == 'on') {
        _chat.scheduleErrors[schedule.id] =
            _chat.schedules.where((s) => s.on).length >= 10
            ? 'limit'
            : 'expired';
      } else {
        _chat.scheduleErrors[schedule.id] = 'lost';
      }
    } on Exception {
      _chat.scheduleErrors[schedule.id] = 'lost';
    } finally {
      _chat.scheduleBusy.remove(schedule.id);
      if (mounted) _chat.schedulesChanged();
    }
  }

  /// The reply is the chat. A lost one changes nothing here, and the switch
  /// can be pressed again.
  Future<void> _controlSearch(bool allow) async {
    try {
      final reply = await widget.host!.exchange(
        controlSearch(
          authorityGeneration: widget.settings.authorityGeneration,
          allow: allow,
        ),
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
    final authority = widget.settings.authorityGeneration;
    try {
      final now = await host.exchange(getChat);
      if (now is! ChatReply || now.authorityGeneration != authority) return;
      final fresh = now.turns
          .map((turn) => turn.work)
          .nonNulls
          .where((w) => w.workId == work.workId)
          .firstOrNull;
      if (fresh == null) return;
      await host.exchange(
        controlWork(
          commandId: newId(),
          authorityGeneration: authority,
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
    Rect? share,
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
        share: share,
      );
    } on Exception {
      messenger.showSnackBar(SnackBar(content: Text(t.openFailed)));
    }
  }

  /// When the free steps are full again: midnight in UTC, on this clock.
  String _fullAgain(AppLocalizations t) {
    final now = DateTime.now().toUtc();
    final next = DateTime.utc(now.year, now.month, now.day + 1);
    return clockTime(t.localeName, next.toLocal());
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
  Widget _brainMenu(BuildContext context, {required bool compact}) {
    final t = AppLocalizations.of(context);
    final c = SandyColors.of(context);
    final brain = _chat.brain!;
    final installed = brain.maker == BrainMaker.installed;
    final style = Theme.of(context).textTheme.bodySmall;
    return MenuAnchor(
      menuChildren: [
        Padding(
          padding: const EdgeInsets.fromLTRB(12, 8, 12, 4),
          child: ConstrainedBox(
            constraints: const BoxConstraints(maxWidth: 360),
            child: Column(
              mainAxisSize: MainAxisSize.min,
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                if (reviewName(brain.maker) case final name?)
                  Text(name, style: style?.copyWith(color: c.ink)),
                if (installed)
                  Text(
                    brain.chosen.map(assistantName).join(', '),
                    style: style?.copyWith(color: c.ink),
                  ),
                Text(t.aiConnected, style: style),
                if (brain.test) Text(t.usingTest, style: style),
                if (brain.maker == BrainMaker.chatgpt)
                  Text(t.usingPlan, style: style),
                AllowanceLines(brain: brain),
              ],
            ),
          ),
        ),
        if (brain.assistants != null || installed)
          MenuItemButton(
            key: const Key('ai-choose'),
            onPressed: () => unawaited(_askChoice()),
            child: Text(t.aiChoose),
          ),
        ..._bringItems(t),
        if (!brain.test && !installed && widget.ports.browse != null)
          MenuItemButton(
            key: const Key('usage'),
            onPressed: () =>
                widget.ports.browse!(brain.free ? freeUsagePage : usagePage),
            child: Text(t.seeUsage),
          ),
        if (!brain.test && !installed)
          MenuItemButton(
            key: const Key('sign-out'),
            onPressed: () => _controlBrain(BrainControl.signOut),
            child: Text(t.signOut),
          ),
        if (_reviewOffered case final review?)
          Padding(
            padding: const EdgeInsets.fromLTRB(8, 8, 8, 8),
            child: ConstrainedBox(
              constraints: const BoxConstraints(maxWidth: 360),
              child: ReviewCard(
                key: ValueKey(widget.settings.authorityGeneration),
                review: review,
                primary: brain.maker,
                pending: _reviewBusy,
                onControl: (control, [maker]) =>
                    _controlReview(review, control, maker),
              ),
            ),
          ),
      ],
      builder: (context, menu, _) {
        void toggle() => menu.isOpen ? menu.close() : menu.open();
        // Large letters leave no room for all of it on a phone.
        final short =
            compact ||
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
                  : t.aiAgents,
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
      noHelper: _noHelper != null,
      index: index,
      selected: (_selected[request.key] ?? '').isNotEmpty,
      onSelected: (text) {
        final had = (_selected[request.key] ?? '').isNotEmpty;
        _selected[request.key] = text.trim();
        // It decides whether Quote stands under the request.
        if (had != text.isNotEmpty) setState(() {});
      },
      onEdit: () => _editRequest(request),
      // The words are in the box, and saved, before the row goes.
      onPutBack: () {
        _putBack(request.content!.text);
        _removeRequest(request);
        _focus.requestFocus();
      },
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

/// What of another AI is being brought.
enum _Bring { memory, skills }
