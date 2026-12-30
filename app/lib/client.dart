import 'dart:async';
import 'dart:convert';
import 'dart:typed_data';

part 'tool_protocol.dart';
part 'phones.dart';
part 'project_protocol.dart';

/// The protocol major this client can read.
const protocolMajor = 1;

const workStates = {
  'pending',
  'pending_inputs',
  'running',
  'needs_permission',
  'interrupted',
  'paused',
  'needs_review',
  'finished',
  'stopped',
};

enum WorkControl { pause, resume, stop }

Map<String, Object?> controlWork({
  required String commandId,
  required String authorityGeneration,
  required String workId,
  required String expectedRevision,
  required WorkControl control,
}) => {
  'protocol': {'major': 1, 'minor': 0},
  'operation': 'ControlWork',
  'commandId': commandId,
  'authorityGeneration': authorityGeneration,
  'workId': workId,
  'expectedRevision': expectedRevision,
  'control': control.name,
};

class ControlReply extends HostReply {
  const ControlReply(this.commandId, this.workId, this.state);
  final String commandId, workId, state;
  @override
  bool get operationEnabled => true;
}

/// The person's yes or no to one question of Sandy. [expectedRevision] is the
/// revision of the work the question was shown with.
Map<String, Object?> answerQuestion({
  required String commandId,
  required String authorityGeneration,
  required String questionId,
  required String expectedRevision,
  required bool yes,
}) => {
  'protocol': {'major': 1, 'minor': 0},
  'operation': 'AnswerQuestion',
  'commandId': commandId,
  'authorityGeneration': authorityGeneration,
  'questionId': questionId,
  'expectedRevision': expectedRevision,
  'answer': yes ? 'yes' : 'no',
};

/// New words for a simulated send that waits for a yes. The host voids the old
/// question and shows a new one, so a yes is always to the words shown. Blank
/// words are not a message.
Map<String, Object?> reviseSend({
  required String commandId,
  required String authorityGeneration,
  required String questionId,
  required String expectedRevision,
  required String text,
}) {
  final problem = sendTextProblem(text);
  if (problem != null) {
    throw ArgumentError.value(text, 'text', problem.name);
  }
  return {
    'protocol': {'major': 1, 'minor': 0},
    'operation': 'ReviseSend',
    'commandId': commandId,
    'authorityGeneration': authorityGeneration,
    'questionId': questionId,
    'expectedRevision': expectedRevision,
    'text': text,
  };
}

/// Turns search on or off. The reply is the chat.
Map<String, Object?> controlSearch({
  required String authorityGeneration,
  required bool allow,
}) => {
  'protocol': {'major': 1, 'minor': 0},
  'operation': 'ControlSearch',
  'authorityGeneration': authorityGeneration,
  'allow': allow,
};

Map<String, Object?> controlSchedule({
  required String authorityGeneration,
  required String scheduleId,
  required String control,
}) => {
  'protocol': {'major': 1, 'minor': 0},
  'operation': 'ControlSchedule',
  'authorityGeneration': authorityGeneration,
  'scheduleId': scheduleId,
  'control': control,
};

Map<String, Object?> controlWay({
  required String authorityGeneration,
  required String wayId,
  required String control,
  required String seen,
  String? how,
}) => {
  'protocol': {'major': 1, 'minor': 0},
  'operation': 'ControlWay',
  'authorityGeneration': authorityGeneration,
  'wayId': wayId,
  'control': control,
  'how': ?how,
  'seen': seen,
};

/// The assistant that something Sandy remembers came from, or [chat] for what
/// Sandy noted from a request by itself.
enum MemorySource {
  chatgpt,
  claude,
  gemini,
  other,

  /// What the program of the same maker on this computer kept.
  chatgptApp('chatgpt_app'),
  claudeApp('claude_app'),
  geminiApp('gemini_app'),
  chat;

  const MemorySource([this._wire]);
  final String? _wire;
  String get wire => _wire ?? name;

  /// Those that a person can bring something from by hand.
  static const brought = [chatgpt, claude, gemini, other];

  /// Those that Sandy asks itself, each with its program.
  static const apps = {
    chatgptApp: Assistant.chatgpt,
    claudeApp: Assistant.claude,
    geminiApp: Assistant.gemini,
  };
}

enum RecallState { working, nothing, signedOut, limit, failed }

/// A program that is telling what it kept of the person, or could not.
typedef Recall = ({MemorySource source, RecallState state});

/// What the person brought from one assistant, or one note of Sandy. A note has an
/// [id] and, while its request is there, a [messageId].
typedef Memory = ({
  MemorySource source,
  String text,
  String? id,
  String? messageId,
});

/// Empty [text] forgets what came from [source], or the note [id]. With [ask] the
/// program of [source] is asked this, and its answer is kept.
Map<String, Object?> controlMemory({
  required String authorityGeneration,
  required MemorySource source,
  required String text,
  String? id,
  String? ask,
}) => {
  'protocol': {'major': 1, 'minor': 0},
  'operation': 'ControlMemory',
  'authorityGeneration': authorityGeneration,
  'source': source.wire,
  'ask': ?ask,
  'id': ?id,
  'text': text,
};

/// Which skills and plugins there are on this computer. With [keep] Sandy first
/// takes those along and lets go of the others.
Map<String, Object?> controlSkills({
  required String authorityGeneration,
  List<Skill>? keep,
}) => {
  'protocol': {'major': 1, 'minor': 0},
  'operation': 'ControlSkills',
  'authorityGeneration': authorityGeneration,
  if (keep != null) ...{
    'keep': [
      for (final one in keep)
        if (!one.isPlugin) one.name,
    ],
    'keepPlugins': [
      for (final one in keep)
        if (one.isPlugin) one.name,
    ],
  },
};

enum ServiceControl { connect, cancel, disconnect }

/// The services that came with the plugins. With [control] Sandy first signs in at
/// the one with this [address], in the browser of the computer, or leaves it.
Map<String, Object?> controlServices({
  required String authorityGeneration,
  ServiceControl? control,
  String? address,
}) => {
  'protocol': {'major': 1, 'minor': 0},
  'operation': 'ControlServices',
  'authorityGeneration': authorityGeneration,
  'control': ?control?.name,
  'address': ?address,
};

enum ServiceState { off, signingIn, on }

/// Why a sign-in at a service came to nothing.
enum ServiceProblem { notAdmitted, declined, failed, offline, timedOut }

typedef Service = ({
  String name,
  String site,
  String address,
  ServiceState state,
  ServiceProblem? problem,
});

/// A plugin writes the name for programs: notion, amplitude-eu.
String serviceName(String name) {
  final words = name.replaceAll(RegExp('[-_]+'), ' ').trim();
  return words.isEmpty ? name : words[0].toUpperCase() + words.substring(1);
}

/// A skill or a plugin of an AI program on this computer, or one that Sandy has.
typedef Skill = ({
  String name,
  String about,
  bool kept,
  bool tooBig,

  /// How many skills there are in a plugin. Null for a skill.
  int? holds,

  /// The plugin also has a connection to a service, which stays behind.
  bool connects,

  /// The services whose connection comes along.
  List<String> services,
});

extension SkillKind on Skill {
  bool get isPlugin => holds != null;
  bool get canCome => !tooBig && (holds != 0 || services.isNotEmpty);

  /// A skill and a plugin can have the same name.
  String get id => isPlugin ? 'plugin-$name' : 'skill-$name';
}

List<Memory>? _memory(Object? value) => value is! List
    ? null
    : [
        for (final one in value)
          if (one case {'source': final String name, 'text': final String text})
            for (final source in MemorySource.values)
              if (source.wire == name)
                (
                  source: source,
                  text: text,
                  id: one['id'] as String?,
                  messageId: one['messageId'] as String?,
                ),
      ];

List<Recall> _recalls(Object? value) => [
  for (final one in value is List ? value : const <Object?>[])
    if (one case {'source': final String name, 'state': final String state})
      for (final source in MemorySource.apps.keys)
        if (source.wire == name)
          (
            source: source,
            state: switch (state) {
              'working' => RecallState.working,
              'nothing' => RecallState.nothing,
              'signed_out' => RecallState.signedOut,
              'limit' => RecallState.limit,
              _ => RecallState.failed,
            },
          ),
];

/// How the person wants a kind of work done: kept, or proposed under the answer
/// of [messageId].
class Way {
  const Way(
    this.id,
    this.messageId,
    this.name,
    this.cases,
    this.how, {
    required this.kept,
    required this.revision,
    this.replaces,
  });
  final String id, messageId, name, how;

  /// Names what is shown of it. A press counts only for what the person saw.
  final String revision;

  /// The rules of a kept one of the same name, which go when this one is kept.
  final String? replaces;

  /// The requests it is for.
  final String cases;
  final bool kept;
}

Way? _keptWay(Object? value) => switch (value) {
  {
    'wayId': final String id,
    'messageId': final String message,
    'name': final String name,
    'when': final String cases,
    'how': final String how,
    'kept': final bool kept,
    'revision': final String revision,
  } =>
    Way(
      id,
      message,
      name,
      cases,
      how,
      kept: kept,
      revision: revision,
      replaces: switch (value) {
        {'replaces': final String old} => old,
        _ => null,
      },
    ),
  _ => null,
};

/// Removes one request. The reply is the chat.
Map<String, Object?> forgetRequest({
  required String authorityGeneration,
  required String channelId,
  required String messageId,
}) => {
  'protocol': {'major': 1, 'minor': 0},
  'operation': 'ForgetRequest',
  'authorityGeneration': authorityGeneration,
  'channelId': channelId,
  'messageId': messageId,
};

class Schedule {
  const Schedule(
    this.id,
    this.messageId,
    this.text,
    this.at,
    this.days,
    this.on,
    this.next,
    this.leftOut,
  );
  final String id, messageId, text, at, days;
  final bool on;
  final DateTime? next, leftOut;
}

class Clock {
  const Clock(this.planned, this.late, [this.missed, this.origin]);
  final DateTime planned;

  /// The message id of the request that began this run. Older programs send none.
  final String? origin;
  final DateTime? late;
  final int? missed;
}

DateTime? _clockDate(Object? value) =>
    value is String ? DateTime.tryParse(value) : null;
Schedule? _schedule(Object? value) {
  if (value is! Map) return null;
  final id = value['scheduleId'],
      message = value['messageId'],
      text = value['text'],
      at = value['at'],
      days = value['days'],
      on = value['on'];
  if (id is! String ||
      message is! String ||
      text is! String ||
      at is! String ||
      days is! String ||
      on is! bool) {
    return null;
  }
  final time = RegExp(r'^(\d\d):(\d\d)$').firstMatch(at);
  if (time == null || int.parse(time[1]!) > 23 || int.parse(time[2]!) > 59) {
    return null;
  }
  final weekdays = [
    'monday',
    'tuesday',
    'wednesday',
    'thursday',
    'friday',
    'saturday',
    'sunday',
  ];
  final monthly = RegExp(r'^monthly:([1-9]|[12][0-9]|3[01])$').hasMatch(days);
  final date = RegExp(r'^\d{4}-\d\d-\d\d$').hasMatch(days)
      ? DateTime.tryParse(days)
      : null;
  if (days != 'daily' &&
      days != 'weekdays' &&
      !weekdays.contains(days) &&
      !monthly &&
      (date == null || date.toIso8601String().substring(0, 10) != days)) {
    return null;
  }
  return Schedule(
    id,
    message,
    text,
    at,
    days,
    on,
    _clockDate(value['next']),
    _clockDate(value['leftOut']),
  );
}

Clock? _clock(Object? value) {
  if (value is! Map) return null;
  final planned = _clockDate(value['planned']);
  return planned == null
      ? null
      : Clock(
          planned,
          _clockDate(value['late']),
          value['missed'] is int ? value['missed'] as int : null,
          value['origin'] is String ? value['origin'] as String : null,
        );
}

Map<String, Object?> putInput({
  required String authorityGeneration,
  required String itemId,
  required String version,
  required String name,
  required int size,
  required String digest,
  required int offset,
  required String data,
}) => {
  'protocol': {'major': 1, 'minor': 0},
  'operation': 'PutInput',
  'authorityGeneration': authorityGeneration,
  'itemId': itemId,
  'version': version,
  'name': name,
  'size': size,
  'digest': digest,
  'offset': offset,
  'data': data,
};

/// How much of an attached file the host holds.
class InputReply extends HostReply {
  const InputReply(this.itemId, this.version, this.received, this.available);
  final String itemId, version;
  final int received;
  final bool available;
  @override
  bool get operationEnabled => true;
}

const _refusals = {
  'invalid_request',
  'unsupported_operation',
  'upgrade_required',
  'unavailable',
  'conflict',
  'expired',
  'storage_unavailable',
};

/// A decoded host reply. Anything this client cannot read with certainty is
/// [UpdateNeededReply], never success.
sealed class HostReply {
  const HostReply();
  bool get operationEnabled => false;
}

/// Earlier requests with any of [words] in them or their files, the newest first.
/// Without words those that have files. [before] is the last one already there.
Map<String, Object?> findRequests(String words, [String? before]) => {
  'protocol': {'major': 1, 'minor': 0},
  'operation': 'Find',
  'channelId': 'general',
  'words': words,
  'before': ?before,
};

/// A file of a found request. [made] is null for one that the person gave.
class FoundFile {
  FoundFile.made(MadeFile this.made)
    : id = made.fileId,
      name = made.name,
      version = '${made.version}',
      size = made.size,
      digest = null;
  const FoundFile.given(
    this.id,
    this.name,
    this.version,
    String this.digest,
    this.size,
  ) : made = null;
  final String id, name, version;
  final String? digest;
  final int size;
  final MadeFile? made;
}

/// Whose words were found: the person's, Sandy's, or those of a file.
enum FoundBy { you, sandy, file }

class FoundHit {
  const FoundHit(
    this.messageId,
    this.at,
    this.by,
    this.name,
    this.snippet,
    this.files,
  );
  final String messageId, snippet;

  /// When it was asked, in milliseconds since 1970.
  final int at;
  final FoundBy by;

  /// The file whose name was found.
  final String? name;

  /// What Sandy made, then what the person gave.
  final List<FoundFile> files;
}

class FoundReply extends HostReply {
  const FoundReply(this.hits, this.more, this.all);
  final List<FoundHit> hits;

  /// [more]: there are older ones. [all]: every word was found.
  final bool more, all;
  @override
  bool get operationEnabled => true;
}

/// The program holds the request under [messageId].
class SentReply extends HostReply {
  const SentReply(this.commandId, this.messageId);
  final String commandId, messageId;
  @override
  bool get operationEnabled => true;
}

/// Asks what became of a command whose reply was lost.
Map<String, Object?> getReceipt(String commandId) => {
  'protocol': {'major': 1, 'minor': 0},
  'operation': 'GetReceipt',
  'commandId': commandId,
};

/// A request as the program holds it.
class SentMessage {
  const SentMessage(this.messageId, this.parts);
  final String messageId;
  final List<Object?> parts;
}

/// A part of a file or of the picture of its first page.
class ArtifactReply extends HostReply {
  const ArtifactReply(this.bytes);
  final Uint8List bytes;
  @override
  bool get operationEnabled => true;
}

/// Asks for part of a file Sandy made, or with [page] for part of that page's
/// picture. With [version] it is a file the person gave.
Map<String, Object?> readFile({
  required String fileId,
  required int offset,
  required int length,
  int? page,
  String? version,
}) => {
  'protocol': {'major': 1, 'minor': 0},
  'operation': 'ReadFile',
  'fileId': fileId,
  'page': ?page,
  'version': ?version,
  'offset': offset,
  'length': length,
};

/// The connection to the brain.
enum BrainStatus { missing, signingIn, ready, unavailable, signedOut }

/// Why a connected brain is not ready: the maker did not rule out extra
/// charges, or did not answer.
enum Availability { billingUnknown, offline }

/// Why the last sign-in came to nothing.
enum SignInProblem {
  declined,
  notAllowed,
  timedOut,
  offline,
  failed,
  signOutUnconfirmed,
  keyRemains,
  charged,
}

/// Whose brain it is. `installed` are the AI programs of the person's own on
/// this computer. `test` is a program on this computer that stands in.
enum BrainMaker { chatgpt, openrouter, installed, test }

/// The AI programs the host knows.
enum Assistant {
  chatgpt,
  claude,
  gemini,
  copilot,
  grok,
  meta,
  deepseek,
  kimi,
  qwen,
  cursor,
  mistral,
  goose,
  kiro,
}

enum AssistantState { missing, checking, signedOut, ready, unclear }

/// What the program itself says of how it is paid for.
enum AssistantCost { plan, perUse, unstated }

typedef AssistantView = ({
  Assistant assistant,
  AssistantState state,
  AssistantCost cost,
});

/// What the program says of one way to connect, before anything is sent. What
/// it does not say is not promised.
class WayFacts {
  const WayFacts({
    this.readers = const [],
    this.notKept = false,
    this.notLearned = false,
    this.jobsADay,
    this.keptDays,
    this.seesNoPictures = false,
  });

  /// The companies that read what is sent.
  final List<String> readers;
  final bool notKept, notLearned;

  /// About how many small jobs fit in a day.
  final int? jobsADay;

  /// The most days what is sent is kept, when that is known.
  final int? keptDays;

  /// None of them sees pictures themselves.
  final bool seesNoPictures;
}

class Brain {
  const Brain(
    this.status, {
    this.address,
    this.maker = BrainMaker.chatgpt,
    this.freeLeft,
    this.freeLimit,
    this.problem,
    this.availability,
    this.ways = const {},
    this.guestOffer,
    this.assistants,
    this.chosen = const [],
    this.roles = const [],
  });
  final Map<BrainMaker, WayFacts> ways;

  /// What is known of the AI programs on this computer. Empty until the host
  /// looked. Null where they cannot be chosen, as on a phone.
  final List<AssistantView>? assistants;

  /// Those the person chose, the first one is asked first.
  final List<Assistant> chosen;

  /// Who does which kind of work. Empty when there is nothing to divide.
  final List<RoleOrder> roles;

  /// The pinned guest offer for this workspace open, only while no AI is
  /// connected. Null withholds the guest route.
  final String? guestOffer;
  final BrainStatus status;

  /// Where the person signs in, while they do.
  final String? address;

  /// Connected, or to be signed in again.
  final BrainMaker maker;

  /// The free requests left today, when the maker counts them.
  final int? freeLeft;

  /// Confirmed daily total, never inferred from local requests.
  final int? freeLimit;

  String? get freePercent {
    final left = freeLeft;
    final total = freeLimit;
    if (!free ||
        status != BrainStatus.ready ||
        left == null ||
        total == null ||
        total <= 0 ||
        left < 0 ||
        left > total) {
      return null;
    }
    final percent = BigInt.from(left) * BigInt.from(100) ~/ BigInt.from(total);
    return left > 0 && percent == BigInt.zero ? '<1' : percent.toString();
  }

  final SignInProblem? problem;

  /// Only with [BrainStatus.unavailable]: still connected, not ready.
  final Availability? availability;

  bool get test => maker == BrainMaker.test;
  bool get free => maker == BrainMaker.openrouter;

  /// An explicit retry can use a ready connection or repeat the cost check
  /// for a connected service the host still offers.
  bool get canRecheckCost =>
      status == BrainStatus.ready ||
      (status == BrainStatus.unavailable && ways.containsKey(maker));
}

enum BrainControl {
  signIn,
  cancel,
  signOut,
  look,
  choose,
  openSignIn,
  install;

  /// Opens a window for the one AI program that is named.
  bool get opens => this == openSignIn || this == install;
}

Map<String, Object?> controlBrain(
  BrainControl control, {
  required String authorityGeneration,

  /// Which way to sign in. Named with [BrainControl.signIn] and nothing else.
  BrainMaker with_ = BrainMaker.chatgpt,

  /// Named with [BrainControl.choose], and one with what [BrainControl.opens].
  List<Assistant> assistants = const [],
}) => {
  'protocol': {'major': 1, 'minor': 0},
  'operation': 'ControlBrain',
  if (control == BrainControl.signIn) 'with': with_.name,
  if (control == BrainControl.choose || control.opens)
    'assistants': [for (final one in assistants) one.name],
  'authorityGeneration': authorityGeneration,
  'control': switch (control) {
    BrainControl.signIn => 'sign_in',
    BrainControl.cancel => 'cancel',
    BrainControl.signOut => 'sign_out',
    BrainControl.look => 'look',
    BrainControl.choose => 'choose',
    BrainControl.openSignIn => 'open_sign_in',
    BrainControl.install => 'install',
  },
};

/// What a second service does for the person. [automatic] and [off] turn the
/// setting; the others connect or end the second sign-in.
enum ReviewControl { signIn, cancel, signOut, automatic, off }

/// Changes the second service. [seen] is the [Review.revision] the person saw;
/// an older one is refused as `conflict`. [with_] is named with
/// [ReviewControl.signIn] and with nothing else, and is never the test maker.
/// The reply is the chat.
Map<String, Object?> controlReview(
  ReviewControl control, {
  required String authorityGeneration,
  required String seen,
  BrainMaker? with_,
}) {
  final signIn = control == ReviewControl.signIn;
  assert(
    signIn
        ? with_ == BrainMaker.chatgpt || with_ == BrainMaker.openrouter
        : with_ == null,
    'with_ goes with signIn alone',
  );
  return {
    'protocol': {'major': 1, 'minor': 0},
    'operation': 'ControlReview',
    'authorityGeneration': authorityGeneration,
    'seen': seen,
    'control': switch (control) {
      ReviewControl.signIn => 'sign_in',
      ReviewControl.cancel => 'cancel',
      ReviewControl.signOut => 'sign_out',
      ReviewControl.automatic => 'automatic',
      ReviewControl.off => 'off',
    },
    if (signIn) 'with': with_?.name,
  };
}

/// How one request uses the second service. A request that carries no choice
/// follows [Review.automatic].
sealed class ReviewChoice {
  const ReviewChoice();
  Map<String, Object?> toJson();
}

/// This request goes to the first service alone, whatever the setting.
class ReviewSingle extends ReviewChoice {
  const ReviewSingle();
  @override
  Map<String, Object?> toJson() => {'mode': 'single'};
}

/// This request alone is also read by the second service. [seen] is the
/// [Review.revision] the person saw.
class ReviewOnce extends ReviewChoice {
  const ReviewOnce(this.seen);
  final String seen;
  @override
  Map<String, Object?> toJson() => {'mode': 'once', 'seen': seen};
}

/// A frozen `SubmitMessage` with the person's [choice] added. Without one the
/// request is returned as it is: the host follows the setting.
Map<String, Object?> withReview(
  Map<String, Object?> request,
  ReviewChoice? choice,
) => {...request, 'review': ?choice?.toJson()};

/// The second service as the program shows it. Null from a program that has none.
class Review {
  const Review(this.revision, this.automatic, this.brain);

  /// Names what is shown. Send it back as `seen`.
  final String revision;

  /// Every new request is also read, unless it says otherwise.
  final bool automatic;

  /// The connection of the second service, apart from [ChatReply.brain].
  final Brain brain;

  bool get ready => brain.status == BrainStatus.ready;
}

enum ReviewStatus { skipped, unchanged, revised }

/// What the second service did with the words of one answer. Files and
/// actions are never reviewed.
class Reviewed {
  const Reviewed(this.by, this.status);
  final BrainMaker by;
  final ReviewStatus status;
}

class SkillsReply extends HostReply {
  const SkillsReply(this.skills);
  final List<Skill> skills;
  @override
  bool get operationEnabled => true;
}

class ServicesReply extends HostReply {
  const ServicesReply(this.services);
  final List<Service> services;
  @override
  bool get operationEnabled => true;
}

class BrainReply extends HostReply {
  const BrainReply(this.brain);
  final Brain brain;
  @override
  bool get operationEnabled => true;
}

/// What Sandy does now, or did. The kinds that have a tool. What Sandy did on
/// the internet is told by [WebUse], never as a [Did].
enum ToolKind { read, write, run, internet }

class Doing {
  const Doing(
    this.kind, [
    this.file,
    this.count,
    this.words,
    this.site,
    this.research = false,
    this.by,
    this.service,
    this.role,
  ]);
  final ToolKind kind;
  final String? file;

  /// The words that are searched for, or the site whose page is read.
  final String? words, site;

  /// How many files it is about, or questions looked into at once, when more
  /// than one.
  final int? count;

  /// The words are a question that is looked into.
  final bool research;

  /// The service of the person that it is done at.
  final String? service;

  /// The AI that looks into it with a research of its own, or that works on a
  /// project.
  final String? by;

  /// What [by] does on the project.
  final Role? role;
}

/// One finished step of a job at work.
class DoneStep {
  const DoneStep(this.what, this.took, {this.failed = false});

  /// Null for the writing of the answer, which only the app counts as a step.
  final Doing? what;

  /// Null when nobody said when it began.
  final Duration? took;
  final bool failed;
}

/// Why a job stands still.
enum Trouble {
  needsBrain,
  signedOut,
  limit,
  minuteLimit,
  busy,
  noModel,
  noCredit,
  billingUnknown,
  blocked,
  charged,
  offline,
  tooLong,
  broken,
}

/// Why Sandy asks before it goes to the internet.
enum Why { first, private, composed, file }

/// Something that waits for the person's yes or no.
sealed class PendingQuestion {
  const PendingQuestion(this.questionId);
  final String questionId;
}

/// What may go to the internet, and why Sandy asks.
sealed class Question extends PendingQuestion {
  const Question(super.questionId, this.why);
  final Why? why;
}

/// May these words be searched for?
class SearchQuestion extends Question {
  const SearchQuestion(super.questionId, super.why, this.words, this.readers);
  final String words;

  /// The companies that would get them, in the order they are asked.
  final List<String> readers;
}

/// May Sandy do this one thing at a service of the person?
class ChangeQuestion extends Question {
  const ChangeQuestion(
    String questionId, {
    required this.service,
    required this.site,
    required this.act,
    required this.sends,
  }) : super(questionId, null);

  /// [act] is what the service calls it.
  final String service, site, act;

  /// All that is sent with it, each piece under the name the service has for it.
  final List<({String name, String value})> sends;
}

/// The person has to sign in at a service before a job can go on.
class ConnectQuestion extends PendingQuestion {
  const ConnectQuestion(
    super.questionId, {
    required this.service,
    required this.site,
    required this.address,
  });
  final String service, site, address;
}

/// May this one page be opened?
class AddressQuestion extends Question {
  const AddressQuestion(
    super.questionId,
    super.why, {
    required this.site,
    required this.address,
    this.carries = const [],
    this.files = false,
    this.unreadable = false,
    this.file,
  });
  final String site, address;

  /// What the site gets to read, in pieces.
  final List<String> carries;

  /// The chat has a file, so something of one can be in the address, also where
  /// nobody sees it.
  final bool files;

  /// A piece of it cannot be read by people.
  final bool unreadable;

  /// The file the address stands in, when it does.
  final String? file;
}

/// A file that goes with a simulated send.
class SendAttachment {
  const SendAttachment(this.name, this.size, this.digest);
  final String name, digest;
  final int size;
}

/// All that a yes to a simulated send covers. Only invented addresses and no
/// charge can be decoded into it; anything else is unreadable, so it is never
/// something to approve.
class SendDetails {
  const SendDetails({
    required this.account,
    required this.recipients,
    required this.text,
    required this.attachments,
    required this.expiresAt,
    required this.mayHaveSent,
  });
  final String account, text;
  final List<String> recipients;
  final List<SendAttachment> attachments;

  /// The yes holds until then.
  final DateTime expiresAt;

  /// An earlier try of the same send may have gone out already.
  final bool mayHaveSent;

  /// The cost is always nothing: a charge cannot be decoded.
  num get cost => 0;

  bool expired(DateTime now) => !now.isBefore(expiresAt);
}

/// May this message be sent, to these people, with these files? Not a
/// [Question]: the screens that word those do not know it, so none shows it as
/// one of theirs.
class SendQuestion extends PendingQuestion {
  const SendQuestion(super.questionId, this.send);
  final SendDetails send;
}

enum SendStatus { accepted, declined, canceled, uncertain }

/// What became of a send at the fake service. Only [SendStatus.accepted] with
/// its message and words says the service took it.
class SimulatedSend {
  const SimulatedSend(
    this.questionId,
    this.at,
    this.status, {
    this.messageId,
    this.preview,
  });
  final String questionId;
  final DateTime at;
  final SendStatus status;

  /// Missing after an older backup returned.
  final String? messageId;

  /// The words that were asked about. Missing after an older backup returned.
  final SendDetails? preview;
}

/// Whether Sandy may search. [ask] means it asks before the first search.
enum SearchState { ask, on, off }

class Search {
  const Search(this.state, this.readers, {this.research = false});
  final SearchState state;
  final List<String> readers;

  /// A message may ask this program for research.
  final bool research;
}

/// One search and the companies that were sent its words, none when they had
/// just failed.
class Searched {
  const Searched(this.words, this.companies, {this.failed = false});
  final String words;
  final List<String> companies;
  final bool failed;
}

class Source {
  const Source(this.address, this.site, this.title, {required this.opened});
  final String address, site, title;

  /// The page itself was read, not only what the search said of it.
  final bool opened;
}

/// What an answer took from the internet, from the program's journal.
class WebUse {
  const WebUse(
    this.searches,
    this.sources,
    this.declined, {
    this.searchDeclined = false,
    this.unread = const [],
    this.passed = const [],
    this.declinedWords = const [],
    this.services = const [],
  });
  final List<Searched> searches;
  final List<Source> sources;

  /// The sites the person said no to.
  final List<String> declined;

  /// The person said no to searching at all.
  final bool searchDeclined;

  /// The search words the person said no to, one search each.
  final List<String> declinedWords;

  /// The services of the person that something was asked of or done at.
  final List<String> services;

  /// Other sites something was sent to on the way to a page.
  final List<String> passed;

  /// The sites that were asked for a page and gave none.
  final List<String> unread;
}

class WorkItem {
  const WorkItem(
    this.workId,
    this.state,
    this.revision, {
    this.doing,
    this.since,
    this.began,
    this.steps = const [],
    this.writing,
    this.trouble,
    this.until,
    this.goOnAt,
    this.waitsFor,
    this.questions = const [],
    this.guest = false,
  });
  final String workId, state, revision;

  /// Whether this work went out by the one-message guest route.
  final bool guest;

  /// When the job started, and what it has finished since.
  final DateTime? began;
  final List<DoneStep> steps;

  /// The words of the answer so far. Not the answer yet.
  final String? writing;

  /// What waits for a yes or no. Answered ones are not among them.
  final List<PendingQuestion> questions;

  /// Local only. A decision or retry about a private tool belongs to this
  /// exact work revision. Its three opaque identifiers cannot contain spaces.
  String answerKey(PendingQuestion question) => question is ToolQuestion
      ? '$workId $revision ${question.questionId}'
      : question.questionId;
  final Doing? doing;

  /// Since when that has lasted, while the job is worked on.
  final DateTime? since;
  final Trouble? trouble;

  /// When a limit ends, if the maker says.
  final DateTime? until;
  final DateTime? goOnAt;

  /// The work whose result this one waits for. Older programs never say.
  final String? waitsFor;
}

/// A file Sandy made. Every version has its own id.
class MadeFile {
  const MadeFile(
    this.fileId,
    this.name,
    this.mediaType, {
    this.version = 1,
    this.size = 0,
    this.pages,
    this.folder = '',
    this.changed,
  });
  final String fileId, name, mediaType;

  /// The folder the brain sorted it into, with "/" between levels. Empty when
  /// it lies in none.
  final String folder;
  final int version, size;

  /// There only when the program can picture the first page.
  final int? pages;

  /// What the program found changed against the file it was made from. Null
  /// when nothing was compared or nothing differs.
  final Changed? changed;
}

/// Counts are of all lines. [lines] holds the first of them: a line that is
/// only new has no line before, one that is only gone no line after.
class Changed {
  const Changed(
    this.against,
    this.changed,
    this.added,
    this.gone,
    this.lines, {
    this.given = false,
  });

  /// [against] is a file the person gave, not one Sandy made before.
  final bool given;

  /// The name the person knows the other file by.
  final String against;
  final int changed, added, gone;
  final List<(String?, String?)> lines;
}

/// How often a kind of tool ran and the files it read or made.
class Did {
  const Did(
    this.kind,
    this.times,
    this.files, {
    this.unread = const [],
    this.others = false,
  });
  final ToolKind kind;
  final int times;
  final List<String> files;

  /// Of the files it was to read, those it could not open.
  final List<String> unread;

  /// AI programs did it on a project, and what they did is not told here.
  final bool others;
}

class Answer {
  const Answer(
    this.text,
    this.files,
    this.did, {
    this.skills = const [],
    this.leftOut = const [],
    this.wordsMissing = false,
    this.web,
    this.review,
  });
  final WebUse? web;

  /// Null when only one service read the words.
  final Reviewed? review;
  final String text;
  final List<MadeFile> files;
  final List<Did> did;

  /// The skills it was made with.
  final List<String> skills;

  /// The made files that could not be handed over.
  final List<String> leftOut;

  /// The files are here and the closing words never came.
  final bool wordsMissing;
}

/// One message and what came of it.
class ChatEntry {
  const ChatEntry(
    this.messageId,
    this.parts, {
    this.work,
    this.reply,
    this.clock,
  });
  final String messageId;
  final List<Object?> parts;
  final WorkItem? work;
  final Clock? clock;

  final Answer? reply;
}

/// The chat as the program holds it, oldest message first.
class ChatReply extends HostReply {
  const ChatReply(
    this.revision, {
    this.authorityGeneration = '1',
    this.brain = const Brain(BrainStatus.ready),
    this.turns = const [],
    this.search,
    this.schedules = const [],
    this.ways = const [],
    this.memory,
    this.recalls = const [],
    this.skills,
    this.toolSetups = const [],
    this.simulatedSends = const [],
    this.sendHeld = false,
    this.review,
    this.projects = const [],
  });
  final List<Project> projects;
  final Review? review;
  final List<SimulatedSend> simulatedSends;

  /// The program holds every send until its history is made whole.
  final bool sendHeld;

  /// A send may be said yes to only when nothing holds sends and its yes has
  /// not run out.
  bool mayApproveSend(SendQuestion question, DateTime now) =>
      !sendHeld && !question.send.expired(now);
  final List<ToolSetup> toolSetups;
  final List<Schedule> schedules;
  final List<Way> ways;

  /// Null from a program that cannot remember.
  final List<Memory>? memory;
  final List<Recall> recalls;

  /// How many Sandy has. Null where they cannot be brought.
  final int? skills;
  final String revision;

  /// What a new request has to name. A restore changes it, so that nothing from
  /// before it is taken.
  final String authorityGeneration;
  final Brain brain;

  /// Null from a program that cannot search.
  final Search? search;
  final List<ChatEntry> turns;
  @override
  bool get operationEnabled => true;
}

class RefusedReply extends HostReply {
  const RefusedReply(this.code);
  final String code;
}

class UpdateNeededReply extends HostReply {
  const UpdateNeededReply();
}

/// Why no program that does the work is there. The last two are thrown in place
/// of a start, and nothing can reach the program until Sandy is opened anew.
enum NoHelper implements Exception {
  /// It could not be started or reached.
  failed,

  /// A newer Sandy wrote the chats.
  newerChats,

  /// The program is no longer where the app was opened from.
  moved,
}

/// Thrown in place of a reply when it is certain that not one byte of the
/// request left: there was no program or no connection to write it to.
class NotSent implements Exception {
  const NotSent();
}

/// The program that does the work could not be started or reached.
class UnreachableReply extends HostReply {
  const UnreachableReply([this.why = NoHelper.failed]);
  final NoHelper why;
}

/// Decodes a protocol 1.0 reply. Unknown informational fields are ignored.
HostReply decodeReply(Object? json) {
  const update = UpdateNeededReply();
  if (json case {'protocol': {'major': protocolMajor}}) {
    if (json case {'status': 'ok', 'phones': final Map phones}) {
      return _readable(() => _phones(phones));
    }
    if (json case {
      'status': 'ok',
      'receipt': {
        'commandId': final String commandId,
        'message': {'messageId': final String messageId},
      },
    }) {
      return SentReply(commandId, messageId);
    }
    if (json case {
      'status': 'ok',
      'receipt': {
        'commandId': final String commandId,
        'work': final List<Object?> work,
      },
    }) {
      if (work.length == 1) {
        if (work.single case {
          'workId': final String workId,
          'state': final String state,
        }) {
          if (!workStates.contains(state)) return update;
          return ControlReply(commandId, workId, state);
        }
      }
      if (json
          case {
            'receipt': {
              'change': final String change,
              'interpretation': 'applied',
              'applied': [final String workId],
              'held': [],
            },
          }
          when work.isEmpty) {
        return _readable(() {
          _toolIdField(change);
          return AppliedReply(_toolIdField(commandId), _toolIdField(workId));
        });
      }
    }
    if (json
        case {
          'status': 'ok',
          'input': {
            'itemId': final String itemId,
            'version': final String version,
            'received': final int received,
            'state': final String state,
          },
        }
        when received >= 0 && (state == 'pending' || state == 'available')) {
      return InputReply(itemId, version, received, state == 'available');
    }
    if (json case {
      'status': 'ok',
      'found': final Map<Object?, Object?> found,
    }) {
      return _readable(
        () => FoundReply(
          [
            for (final value in _as<List<Object?>>(found['hits']))
              _foundHit(value),
          ],
          _as<bool>(found['more']),
          _as<bool>(found['all']),
        ),
      );
    }
    if (json case {'status': 'ok', 'data': final String data}) {
      return _readable(() => ArtifactReply(base64.decode(data)));
    }
    if (json case {'status': 'ok', 'skills': final List<Object?> skills}) {
      return _readable(
        () => SkillsReply([
          for (final one in _as<List<Object?>?>(json['plugins']) ?? const [])
            if (one case {
              'name': final String name,
              'about': final String about,
              'kept': final bool kept,
              'skills': final int holds,
            })
              (
                name: name,
                about: about,
                kept: kept,
                tooBig: one['tooBig'] == true,
                holds: holds,
                connects: one['connects'] == true,
                services: _strings(one['services'] ?? const <Object?>[]),
              ),
          for (final one in skills)
            if (one case {
              'name': final String name,
              'about': final String about,
              'kept': final bool kept,
            })
              (
                name: name,
                about: about,
                kept: kept,
                tooBig: one['tooBig'] == true,
                holds: null,
                connects: false,
                services: const [],
              ),
        ]),
      );
    }
    if (json case {'status': 'ok', 'projects': final List<Object?> projects}) {
      return _readable(
        () => ProjectsReply(
          _projects(projects),
          _projectProblem(json['problem']),
        ),
      );
    }
    if (json case {'status': 'ok', 'services': final List<Object?> services}) {
      return _readable(
        () => ServicesReply([for (final one in services) _service(one)]),
      );
    }
    if (json case {'status': 'ok', 'brain': final Object? brain}) {
      return _readable(() => BrainReply(_brain(brain)));
    }
    if (json case {
      'status': 'ok',
      'chat': {
        'revision': final String revision,
        'brain': final Object? brain,
        'turns': final List<Object?> turns,
      },
    }) {
      final chat = json['chat'] as Map;
      final search = chat['search'];
      return _readable(() {
        final entries = [for (final turn in turns) _entry(turn)];
        return ChatReply(
          revision,
          authorityGeneration:
              _as<String?>((json['chat'] as Map)['authorityGeneration']) ?? '1',
          brain: _brain(brain),
          turns: entries,
          toolSetups: _toolSetups(chat, entries),
          search: search == null ? null : _search(search),
          review: _review((json['chat'] as Map)['review']),
          schedules: [
            for (final item
                in ((json['chat'] as Map)['schedules'] as List? ?? const []))
              ?_schedule(item),
          ],
          ways: [
            for (final item
                in ((json['chat'] as Map)['ways'] as List? ?? const []))
              ?_keptWay(item),
          ],
          memory: _memory((json['chat'] as Map)['memory']),
          recalls: _recalls((json['chat'] as Map)['recalls']),
          skills: _as<int?>((json['chat'] as Map)['skills']),
          simulatedSends: [
            for (final item
                in _as<List<Object?>?>(
                      (json['chat'] as Map)['simulatedSends'],
                    ) ??
                    const [])
              _simulatedSend(item),
          ],
          sendHeld: _as<bool?>((json['chat'] as Map)['sendHeld']) ?? false,
          projects: _projects(chat['projects']),
        );
      });
    }
    if (json case {'status': 'refused', 'code': final String code}
        when _refusals.contains(code)) {
      return RefusedReply(code);
    }
  }
  return update;
}

FoundHit _foundHit(Object? value) {
  final hit = _as<Map<Object?, Object?>>(value);
  return FoundHit(
    _as<String>(hit['messageId']),
    _as<int>(hit['at']),
    _as<FoundBy>(FoundBy.values.asNameMap()[hit['by']]),
    _as<String?>(hit['name']),
    _as<String>(hit['snippet']),
    [
      for (final file in _as<List<Object?>>(hit['files']))
        FoundFile.made(_file(_as<Map<Object?, Object?>>(file))),
      for (final file in _as<List<Object?>>(hit['given']))
        if (_as<Map<Object?, Object?>>(file) case final given)
          FoundFile.given(
            _as<String>(given['itemId']),
            _as<String>(given['name']),
            _as<String>(given['version']),
            _as<String>(given['digest']),
            _as<int>(given['size']),
          ),
    ],
  );
}

HostReply _readable(HostReply Function() decode) {
  try {
    return decode();
  } on FormatException {
    return const UpdateNeededReply();
  }
}

T _as<T>(Object? value) =>
    value is T ? value : throw const FormatException('unreadable field');

const _trouble = {
  'needs_brain': Trouble.needsBrain,
  'signed_out': Trouble.signedOut,
  'limit': Trouble.limit,
  'minute_limit': Trouble.minuteLimit,
  'busy': Trouble.busy,
  'no_model': Trouble.noModel,
  'no_credit': Trouble.noCredit,
  'billing_unknown': Trouble.billingUnknown,
  'blocked': Trouble.blocked,
  'charged': Trouble.charged,
  'offline': Trouble.offline,
  'too_long': Trouble.tooLong,
  'broken': Trouble.broken,
};

const _problems = {
  'declined': SignInProblem.declined,
  'not_allowed': SignInProblem.notAllowed,
  'timed_out': SignInProblem.timedOut,
  'offline': SignInProblem.offline,
  'failed': SignInProblem.failed,
  'sign_out_unconfirmed': SignInProblem.signOutUnconfirmed,
  'key_remains': SignInProblem.keyRemains,
  'charged': SignInProblem.charged,
};

final _guestOffer = RegExp(r'^kilo-free-text-v1:[0-9a-f]{32}$');

Brain _brain(Object? json) {
  final brain = _as<Map<Object?, Object?>>(json);
  final status = switch (brain['state']) {
    'missing' => BrainStatus.missing,
    'signing_in' => BrainStatus.signingIn,
    'ready' => BrainStatus.ready,
    'unavailable' => BrainStatus.unavailable,
    'signed_out' => BrainStatus.signedOut,
    _ => throw const FormatException('unknown state'),
  };
  final free = _as<Map<Object?, Object?>?>(brain['free']);
  // An unknown version or a malformed value withholds the guest route.
  final offer = _as<String?>(brain['guestOffer']);
  final guestOffer =
      (status == BrainStatus.missing || status == BrainStatus.signedOut) &&
          offer != null &&
          _guestOffer.hasMatch(offer)
      ? offer
      : null;
  final left = free == null ? null : _as<int>(free['left']);
  final used = free?['used'];
  final limit = free?['limit'];
  final ways = {
    for (final MapEntry(:key, :value)
        in (_as<Map<Object?, Object?>?>(brain['ways']) ?? const {}).entries)
      ?BrainMaker.values.asNameMap()[key]: _way(
        _as<Map<Object?, Object?>>(value),
      ),
  };
  // One this app does not know is left out: it cannot be shown or chosen.
  final assistants = _as<List<Object?>?>(brain['assistants'])
      ?.map((one) => _assistant(_as<Map<Object?, Object?>>(one)))
      .nonNulls
      .toList();
  final chosen = [
    for (final name in _as<List<Object?>?>(brain['chosen']) ?? const [])
      ?Assistant.values.asNameMap()[name],
  ];
  if (status == BrainStatus.unavailable) {
    // Both fields, each one of the two known values. Nothing is guessed.
    final maker = switch (brain['with']) {
      'chatgpt' => BrainMaker.chatgpt,
      'openrouter' => BrainMaker.openrouter,
      _ => throw const FormatException('unreadable maker'),
    };
    final why = switch (brain['problem']) {
      'billing_unknown' => Availability.billingUnknown,
      'offline' => Availability.offline,
      _ => throw const FormatException('unreadable problem'),
    };
    return Brain(
      status,
      maker: maker,
      availability: why,
      ways: ways,
      assistants: assistants,
      chosen: chosen,
      roles: _roles(brain['roles']),
    );
  }
  return Brain(
    status,
    address: status == BrainStatus.signingIn
        ? _as<String>(brain['address'])
        : null,
    // A maker this app does not know is worded as ChatGPT was before.
    maker: BrainMaker.values.asNameMap()[brain['with']] ?? BrainMaker.chatgpt,
    freeLeft: left,
    freeLimit:
        limit is int &&
            limit > 0 &&
            used is int &&
            used >= 0 &&
            left != null &&
            left >= 0 &&
            limit - used == left
        ? limit
        : null,
    // A reason this app does not know is still a sign-in that failed.
    problem: brain['problem'] == null
        ? null
        : _problems[brain['problem']] ?? SignInProblem.failed,
    ways: ways,
    guestOffer: guestOffer,
    assistants: assistants,
    chosen: chosen,
    roles: _roles(brain['roles']),
  );
}

AssistantView? _assistant(Map<Object?, Object?> json) {
  final assistant = Assistant.values.asNameMap()[json['assistant']];
  if (assistant == null) return null;
  return (
    assistant: assistant,
    state: switch (json['state']) {
      'missing' => AssistantState.missing,
      'checking' => AssistantState.checking,
      'signed_out' => AssistantState.signedOut,
      'ready' => AssistantState.ready,
      _ => AssistantState.unclear,
    },
    cost: switch (json['cost']) {
      'plan' => AssistantCost.plan,
      'per_use' => AssistantCost.perUse,
      _ => AssistantCost.unstated,
    },
  );
}

/// The two services are never taken for one another: a maker this app does not
/// know is unreadable here, not ChatGPT.
BrainMaker _maker(Object? name) =>
    _as<BrainMaker>(BrainMaker.values.asNameMap()[name]);

Review? _review(Object? json) {
  if (json == null) return null;
  final review = _as<Map<Object?, Object?>>(json);
  final brain = _as<Map<Object?, Object?>>(review['brain']);
  if (brain['state'] == 'ready' || brain['state'] == 'signed_out') {
    _maker(brain['with']);
  }
  return Review(
    _as<String>(review['revision']),
    _as<bool>(review['automatic']),
    _brain(brain),
  );
}

Reviewed? _reviewed(Object? json) {
  if (json == null) return null;
  final done = _as<Map<Object?, Object?>>(json);
  return Reviewed(
    _maker(done['with']),
    _as<ReviewStatus>(ReviewStatus.values.asNameMap()[done['status']]),
  );
}

WayFacts _way(Map<Object?, Object?> way) => WayFacts(
  readers: [
    for (final name in _as<List<Object?>?>(way['readers']) ?? const [])
      _as<String>(name),
  ],
  // Only a plain no is a promise.
  notKept: way['kept'] == 'no',
  notLearned: way['learned'] == 'no',
  jobsADay: _as<int?>(way['jobsADay']),
  keptDays: _as<int?>(way['keptDays']),
  // Said only where the program says it.
  seesNoPictures: way['seesPictures'] == false,
);

ToolKind _kind(Object? name) =>
    _as<ToolKind>(ToolKind.values.asNameMap()[name]);

List<String> _strings(Object? json) => [
  for (final item in _as<List<Object?>>(json)) _as<String>(item),
];

Search _search(Object? json) {
  final search = _as<Map<Object?, Object?>>(json);
  return Search(
    _as<SearchState>(SearchState.values.asNameMap()[search['state']]),
    _strings(search['readers']),
    research: search['research'] == true,
  );
}

/// A question this app cannot word in full is not shown in part: a yes to it
/// would not be informed.
PendingQuestion _question(Object? json) {
  final asked = _as<Map<Object?, Object?>>(json);
  final id = _as<String>(asked['questionId']);
  if (asked['kind'] == 'connect') {
    return ConnectQuestion(
      id,
      service: _as<String>(asked['service']),
      site: _as<String>(asked['site']),
      address: _as<String>(asked['address']),
    );
  }
  if (asked['kind'] == 'change') {
    return ChangeQuestion(
      id,
      service: _as<String>(asked['service']),
      site: _as<String>(asked['site']),
      act: _as<String>(asked['act']),
      sends: [
        for (final one in _as<List<Object?>>(asked['sends']))
          if (_as<Map<Object?, Object?>>(one) case final part)
            (
              name: _as<String>(part['name']),
              value: _as<String>(part['value']),
            ),
      ],
    );
  }
  final why = _as<Why>(Why.values.asNameMap()[asked['why']]);
  return switch ((asked['kind'], why)) {
    ('search', Why.first || Why.private) => SearchQuestion(
      id,
      why,
      _as<String>(asked['words']),
      _strings(asked['readers']),
    ),
    ('address', Why.composed || Why.file) => AddressQuestion(
      id,
      why,
      site: _as<String>(asked['site']),
      address: _as<String>(asked['address']),
      carries: _strings(asked['carries'] ?? const <Object?>[]),
      files: _as<bool?>(asked['files']) ?? false,
      unreadable: _as<bool?>(asked['unreadable']) ?? false,
      file: _as<String?>(asked['file']),
    ),
    _ => throw const FormatException('unknown question'),
  };
}

Service _service(Object? json) {
  final one = _as<Map<Object?, Object?>>(json);
  return (
    name: _as<String>(one['name']),
    site: _as<String>(one['site']),
    address: _as<String>(one['address']),
    state: switch (one['state']) {
      'on' => ServiceState.on,
      'signing_in' => ServiceState.signingIn,
      'off' => ServiceState.off,
      _ => throw const FormatException('unknown state'),
    },
    problem: switch (one['problem']) {
      null => null,
      'not_admitted' => ServiceProblem.notAdmitted,
      'declined' => ServiceProblem.declined,
      'offline' => ServiceProblem.offline,
      'timed_out' => ServiceProblem.timedOut,
      _ => ServiceProblem.failed,
    },
  );
}

WebUse _web(Map<Object?, Object?> web) => WebUse(
  [
    for (final entry in _as<List<Object?>>(web['searches']))
      if (_as<Map<Object?, Object?>>(entry) case final search)
        Searched(
          _as<String>(search['words']),
          _strings(search['with']),
          failed: _as<bool?>(search['failed']) ?? false,
        ),
  ],
  [
    for (final entry in _as<List<Object?>>(web['sources']))
      if (_as<Map<Object?, Object?>>(entry) case final source)
        Source(
          _as<String>(source['address']),
          _as<String>(source['site']),
          _as<String>(source['title']),
          opened: _as<bool>(source['opened']),
        ),
  ],
  _strings(web['declined']),
  searchDeclined: _as<bool?>(web['searchDeclined']) ?? false,
  unread: _strings(web['unread'] ?? const <Object?>[]),
  passed: _strings(web['passed'] ?? const <Object?>[]),
  declinedWords: _strings(web['declinedWords'] ?? const <Object?>[]),
  services: _strings(web['services'] ?? const <Object?>[]),
);

ChatEntry _entry(Object? json) {
  final turn = _as<Map<Object?, Object?>>(json);
  final work = _as<Map<Object?, Object?>?>(turn['work']);
  final reply = _as<Map<Object?, Object?>?>(turn['reply']);
  return ChatEntry(
    _as<String>(turn['messageId']),
    _as<List<Object?>>(turn['parts']),
    clock: _clock(turn['clock']),
    work: work == null ? null : _workItem(work),
    reply: reply == null ? null : _answer(reply),
  );
}

WorkItem _workItem(Map<Object?, Object?> item) {
  final state = _as<String>(item['state']);
  if (!workStates.contains(state)) {
    throw const FormatException('unknown state');
  }
  final doing = _as<Map<Object?, Object?>?>(item['doing']);
  final trouble = _as<Map<Object?, Object?>?>(item['trouble']);
  final until = _as<int?>(trouble?['until']);
  final goOnAt = _as<int?>(item['goOnAt']);
  final since = _as<int?>(item['since']);
  final began = _as<int?>(item['began']);
  final asking = _as<List<Object?>?>(item['questions']) ?? const [];
  final questions = <PendingQuestion>[
    for (final asked in asking)
      if (asked is Map && asked['kind'] == 'send')
        _sendQuestion(asked)
      else if (asked is Map && asked['kind'] == 'install')
        _toolQuestion(asked)
      else
        _question(asked),
  ];
  // Nothing to say yes or no to would stand still for good.
  if (state == 'needs_permission' && questions.isEmpty) {
    throw const FormatException('no question');
  }
  return WorkItem(
    _as<String>(item['workId']),
    state,
    _as<String>(item['revision']),
    doing: doing == null ? null : _doing(doing),
    since: since == null ? null : DateTime.fromMillisecondsSinceEpoch(since),
    began: began == null ? null : DateTime.fromMillisecondsSinceEpoch(began),
    steps: [
      for (final step in _as<List<Object?>?>(item['steps']) ?? const [])
        _step(_as<Map<Object?, Object?>>(step)),
    ],
    writing: _as<String?>(item['writing']),
    trouble: trouble == null ? null : _as<Trouble>(_trouble[trouble['code']]),
    until: until == null ? null : DateTime.fromMillisecondsSinceEpoch(until),
    goOnAt: goOnAt == null ? null : DateTime.fromMillisecondsSinceEpoch(goOnAt),
    waitsFor: _as<String?>(item['waitsFor']),
    questions: questions,
    guest: _as<bool?>(item['guest']) ?? false,
  );
}

/// The longest message, in characters as the host counts them (code points).
const maxSendText = 8000;
const _mostRecipients = 20;
const _mostFiles = 10;
const _dummyAccount = 'sandy@example.invalid';

/// What keeps words from being a simulated message. One source for the editor,
/// [reviseSend] and the decoder, in step with `readable` in the core.
enum SendTextProblem { blank, hidden, tooLong }

/// Characters nobody sees, or that change how the others read: the same ranges
/// as `invisible` in the core, controls included.
bool _invisible(int c) =>
    c < 0x20 ||
    (c >= 0x7f && c <= 0x9f) ||
    c == 0xad ||
    c == 0x34f ||
    c == 0x61c ||
    c == 0x115f ||
    c == 0x1160 ||
    c == 0x17b4 ||
    c == 0x17b5 ||
    (c >= 0x180b && c <= 0x180f) ||
    (c >= 0x200b && c <= 0x200f) ||
    (c >= 0x2028 && c <= 0x202e) ||
    (c >= 0x2060 && c <= 0x206f) ||
    c == 0x2800 ||
    c == 0x3164 ||
    (c >= 0xfe00 && c <= 0xfe0f) ||
    c == 0xfeff ||
    c == 0xffa0 ||
    (c >= 0xfff0 && c <= 0xfffb) ||
    (c >= 0x1bca0 && c <= 0x1bca3) ||
    (c >= 0x1d173 && c <= 0x1d17a) ||
    (c >= 0xe0000 && c <= 0xe0fff);

/// A half of a surrogate pair standing alone cannot be written as UTF-8.
bool _lone(int c) => c >= 0xd800 && c <= 0xdfff;

/// How many characters in [text] the host would refuse: a new line and a tab
/// are text, every other invisible or control character is not.
int hiddenIn(String text) => text.runes
    .where((c) => c != 0x0a && c != 0x09 && (_invisible(c) || _lone(c)))
    .length;

/// Null when [text] may be the words of a simulated message. Nothing is cut or
/// cleaned: what is refused is said, and the person decides.
SendTextProblem? sendTextProblem(String text) {
  if (text.trim().isEmpty) return SendTextProblem.blank;
  if (hiddenIn(text) > 0) return SendTextProblem.hidden;
  if (text.runes.length > maxSendText) return SendTextProblem.tooLong;
  return null;
}

final _inventedAddress = RegExp(
  r'^[A-Za-z0-9][A-Za-z0-9._+-]{0,63}@[eE][xX][aA][mM][pP][lL][eE]\.[iI][nN][vV][aA][lL][iI][dD]$',
);
final _digest = RegExp(r'^sha256:[0-9a-f]{64}$');

/// Only an invented address is readable. A real one is never approvable.
String _invented(Object? value) =>
    value is String && _inventedAddress.hasMatch(value)
    ? value
    : throw const FormatException('not an invented address');

SendDetails _sendDetails(Map<Object?, Object?> send) {
  final text = _as<String>(send['text']);
  if (sendTextProblem(text) != null) {
    throw const FormatException('text');
  }
  final recipients = [
    for (final to in _as<List<Object?>>(send['recipients'])) _invented(to),
  ];
  if (recipients.isEmpty ||
      recipients.length > _mostRecipients ||
      recipients.map((to) => to.toLowerCase()).toSet().length !=
          recipients.length) {
    throw const FormatException('recipients');
  }
  // The only account there is. Any other is not what a yes would cover.
  if (_invented(send['account']) != _dummyAccount) {
    throw const FormatException('account');
  }
  // Any charge, or one that is not a number, is not a send to approve.
  final cost = send['cost'];
  if (cost is! num || cost != 0) throw const FormatException('charge');
  final expiresAt = _as<int>(send['expiresAt']);
  if (expiresAt <= 0) throw const FormatException('expiry');
  final attachments = [
    for (final file in _as<List<Object?>>(send['attachments']))
      _sendAttachment(_as<Map<Object?, Object?>>(file)),
  ];
  if (attachments.length > _mostFiles ||
      attachments.map((file) => file.name).toSet().length !=
          attachments.length) {
    throw const FormatException('attachments');
  }
  return SendDetails(
    account: _dummyAccount,
    recipients: recipients,
    text: text,
    attachments: attachments,
    expiresAt: DateTime.fromMillisecondsSinceEpoch(expiresAt),
    mayHaveSent: _as<bool>(send['mayHaveSent']),
  );
}

SendAttachment _sendAttachment(Map<Object?, Object?> file) {
  final name = _as<String>(file['name']);
  final size = _as<int>(file['size']);
  final digest = _as<String>(file['digest']);
  if (name.trim().isEmpty ||
      name.contains('/') ||
      name.contains('\\') ||
      name.runes.any((c) => _invisible(c) || _lone(c)) ||
      size < 0 ||
      !_digest.hasMatch(digest)) {
    throw const FormatException('attachment');
  }
  return SendAttachment(name, size, digest);
}

SendQuestion _sendQuestion(Object? json) {
  final asked = _as<Map<Object?, Object?>>(json);
  return SendQuestion(_as<String>(asked['questionId']), _sendDetails(asked));
}

SimulatedSend _simulatedSend(Object? json) {
  final item = _as<Map<Object?, Object?>>(json);
  final status = _as<SendStatus>(SendStatus.values.asNameMap()[item['status']]);
  final messageId = _as<String?>(item['messageId']);
  final preview = _as<Map<Object?, Object?>?>(item['preview']);
  // Taken by the service is said only with what was taken and under which
  // message.
  if (status == SendStatus.accepted && (messageId == null || preview == null)) {
    throw const FormatException('accepted without its record');
  }
  return SimulatedSend(
    _as<String>(item['questionId']),
    DateTime.fromMillisecondsSinceEpoch(_as<int>(item['at'])),
    status,
    messageId: messageId,
    preview: preview == null ? null : _sendDetails(preview),
  );
}

Doing _doing(Map<Object?, Object?> doing) => Doing(
  _kind(doing['kind']),
  _as<String?>(doing['file']),
  _as<int?>(doing['count']),
  _as<String?>(doing['words']),
  _as<String?>(doing['site']),
  doing['research'] == true,
  _as<String?>(doing['by']),
  _as<String?>(doing['service']),
  Role.values.asNameMap()[doing['role']],
);

DoneStep _step(Map<Object?, Object?> step) => DoneStep(
  _doing(step),
  Duration(milliseconds: _as<int>(step['millis'])),
  failed: _as<bool?>(step['failed']) ?? false,
);

Answer _answer(Map<Object?, Object?> reply) => Answer(
  _as<String>(reply['text']),
  [
    for (final file in _as<List<Object?>>(reply['files']))
      _file(_as<Map<Object?, Object?>>(file)),
  ],
  [
    for (final entry in _as<List<Object?>>(reply['did']))
      _did(_as<Map<Object?, Object?>>(entry)),
  ],
  skills: [
    for (final name in _as<List<Object?>?>(reply['skills']) ?? const [])
      _as<String>(name),
  ],
  leftOut: [
    for (final name in _as<List<Object?>?>(reply['leftOut']) ?? const [])
      _as<String>(name),
  ],
  wordsMissing: _as<bool?>(reply['wordsMissing']) ?? false,
  review: _reviewed(reply['review']),
  web: switch (_as<Map<Object?, Object?>?>(reply['web'])) {
    null => null,
    final web => _web(web),
  },
);

MadeFile _file(Map<Object?, Object?> file) => MadeFile(
  _as<String>(file['fileId']),
  _as<String>(file['name']),
  _as<String>(file['mediaType']),
  version: _as<int>(file['version']),
  size: _as<int>(file['size']),
  pages: _as<int?>(file['pages']),
  folder: _as<String?>(file['folder']) ?? '',
  changed: _changed(_as<Map<Object?, Object?>?>(file['changed'])),
);

Changed? _changed(Map<Object?, Object?>? changed) => changed == null
    ? null
    : Changed(
        _as<String>(changed['against']),
        _as<int>(changed['changed']),
        _as<int>(changed['added']),
        _as<int>(changed['gone']),
        [
          for (final line in _as<List<Object?>>(changed['lines']))
            (
              _as<String?>(_as<Map<Object?, Object?>>(line)['before']),
              _as<String?>(_as<Map<Object?, Object?>>(line)['after']),
            ),
        ],
        given: _as<bool?>(changed['given']) ?? false,
      );

Did _did(Map<Object?, Object?> did) => Did(
  switch (_kind(did['kind'])) {
    ToolKind.internet => throw const FormatException('not told this way'),
    final kind => kind,
  },
  _as<int>(did['times']),
  [for (final name in _as<List<Object?>>(did['files'])) _as<String>(name)],
  unread: [
    for (final name in _as<List<Object?>?>(did['unread']) ?? const [])
      _as<String>(name),
  ],
  others: _as<bool?>(did['others']) ?? false,
);

/// Asks for the whole chat of General.
const getChat = {
  'protocol': {'major': 1, 'minor': 0},
  'operation': 'GetChat',
  'channelId': 'general',
};

/// The host as the client sees it.
abstract interface class HostClient {
  Future<HostReply> exchange(Map<String, Object?> request);
  Stream<HostReply> get updates;
}

/// Answers from recorded exchanges, for tests.
class FixtureHostClient implements HostClient {
  FixtureHostClient(this.exchanges);
  final List<Object?> exchanges;
  final _updates = StreamController<HostReply>.broadcast();

  @override
  Stream<HostReply> get updates => _updates.stream;

  void push(Object? reply) => _updates.add(decodeReply(reply));

  @override
  Future<HostReply> exchange(Map<String, Object?> request) async {
    for (final exchange in exchanges) {
      if (exchange
          case {'request': final Object? recorded, 'reply': final Object? reply}
          when _same(recorded, request)) {
        return decodeReply(reply);
      }
    }
    throw StateError('No recorded exchange for this request');
  }

  static bool _same(Object? a, Object? b) => switch ((a, b)) {
    (final Map<Object?, Object?> a, final Map<Object?, Object?> b) =>
      a.length == b.length &&
          a.keys.every((k) => b.containsKey(k) && _same(a[k], b[k])),
    (final List<Object?> a, final List<Object?> b) =>
      a.length == b.length &&
          List.generate(a.length, (i) => _same(a[i], b[i])).every((x) => x),
    _ => a == b,
  };
}
