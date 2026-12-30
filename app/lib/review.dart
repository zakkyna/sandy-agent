/// The optional second opinion: its place in the connection sheet, the terms
/// shown before it is turned on, and one line under an answer that had it.
/// Everything shown comes from the program; the only thing kept here is whether
/// the terms are open.
library;

import 'package:material_ui/material_ui.dart';

import 'client.dart';
import 'l10n/app_localizations.dart';
import 'question.dart' show questionButtonStyle;
import 'result.dart' show Paper, TearLine;
import 'theme.dart';

/// What the person calls a service. A test stand-in has no name.
String? reviewName(BrainMaker maker) => switch (maker) {
  BrainMaker.chatgpt => 'ChatGPT',
  BrainMaker.openrouter => 'OpenRouter',
  BrainMaker.installed || BrainMaker.test => null,
};

/// The latest allowance left on one connected service, read only. Nothing
/// for a test stand-in or a service that is not connected.
class AllowanceLines extends StatelessWidget {
  const AllowanceLines({super.key, required this.brain});
  final Brain brain;

  @override
  Widget build(BuildContext context) {
    if (brain.test || brain.status != BrainStatus.ready) {
      return const SizedBox.shrink();
    }
    final t = AppLocalizations.of(context);
    final c = SandyColors.of(context);
    final style = Theme.of(context).textTheme.bodySmall;
    final left = brain.free ? brain.freeLeft : null;
    final limit = brain.freeLimit;
    final percent = brain.freePercent;
    return Column(
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Text(switch (left) {
          null => t.unknownAllowance,
          final n => t.usingFreeLeft(n),
        }, style: style),
        if (percent != null && left != null && limit != null) ...[
          const SizedBox(height: 6),
          Text(t.allowanceLeft(percent), style: style),
          const SizedBox(height: 4),
          ExcludeSemantics(
            child: LinearProgressIndicator(
              value: left / limit,
              color: c.accent,
              backgroundColor: c.line,
            ),
          ),
        ],
      ],
    );
  }
}

/// The second service is never the first.
BrainMaker? _other(BrainMaker primary) => switch (primary) {
  BrainMaker.chatgpt => BrainMaker.openrouter,
  BrainMaker.openrouter => BrainMaker.chatgpt,
  BrainMaker.installed || BrainMaker.test => null,
};

/// What one request will do, said before it is sent. Null when a name is
/// missing: nothing is claimed then.
String? reviewChoiceWords(
  AppLocalizations t,
  ReviewChoice choice, {
  required Review review,
  required BrainMaker primary,
}) {
  final first = reviewName(primary), second = reviewName(review.brain.maker);
  return switch (choice) {
    ReviewSingle() when first != null => t.reviewChoiceSingle(first),
    ReviewOnce() when second != null => t.reviewChoiceOnce(second),
    _ => null,
  };
}

/// What the second service did with the words of one answer. Null for a
/// service that has no name here.
String? reviewedWords(AppLocalizations t, Reviewed reviewed) {
  final name = reviewName(reviewed.by);
  if (name == null) return null;
  return switch (reviewed.status) {
    ReviewStatus.revised => t.reviewedRevised(name),
    ReviewStatus.unchanged => t.reviewedUnchanged(name),
    ReviewStatus.skipped => t.reviewedSkipped(name),
  };
}

/// One line under an answer. Without a second opinion there is none.
class ReviewedLine extends StatelessWidget {
  const ReviewedLine(this.reviewed, {super.key});
  final Reviewed reviewed;

  @override
  Widget build(BuildContext context) {
    final words = reviewedWords(AppLocalizations.of(context), reviewed);
    if (words == null) return const SizedBox.shrink();
    final c = SandyColors.of(context);
    final skipped = reviewed.status == ReviewStatus.skipped;
    return Padding(
      padding: const EdgeInsets.only(top: 8),
      child: Row(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Icon(
            switch (reviewed.status) {
              ReviewStatus.revised => Icons.edit_outlined,
              ReviewStatus.unchanged => Icons.check,
              ReviewStatus.skipped => Icons.info_outline,
            },
            size: 16,
            color: skipped ? c.attention : c.ink2,
          ),
          const SizedBox(width: 8),
          Expanded(
            child: Text(
              words,
              style: Theme.of(context).textTheme.bodySmall!
                  .copyWith(color: skipped ? c.attention : c.ink2),
            ),
          ),
        ],
      ),
    );
  }
}

/// The second service in the connection sheet. [review] and [primary] are what
/// the program says; a tap only asks [onControl], and the next [review] is the
/// answer. While [pending] nothing can be pressed.
class ReviewCard extends StatefulWidget {
  const ReviewCard({
    super.key,
    required this.review,
    required this.primary,
    required this.pending,
    required this.onControl,
  });
  final Review review;

  /// The service that does the work.
  final BrainMaker primary;
  final bool pending;

  /// [ReviewControl.signIn] names the service to sign in to.
  final void Function(ReviewControl control, [BrainMaker? maker]) onControl;

  @override
  State<ReviewCard> createState() => _ReviewCardState();
}

class _ReviewCardState extends State<ReviewCard> {
  Key? _terms;

  @override
  void didUpdateWidget(ReviewCard old) {
    super.didUpdateWidget(old);
    // Terms read for one account or one pair of readers are not for another.
    if (old.review.revision != widget.review.revision ||
        old.review.automatic != widget.review.automatic ||
        old.review.brain.maker != widget.review.brain.maker ||
        old.review.brain.status != widget.review.brain.status ||
        old.primary != widget.primary) {
      _terms = null;
    }
  }

  @override
  Widget build(BuildContext context) {
    final t = AppLocalizations.of(context);
    final c = SandyColors.of(context);
    final text = Theme.of(context).textTheme;
    final review = widget.review, brain = review.brain;
    final other = switch (brain.status) {
      BrainStatus.ready ||
      BrainStatus.unavailable ||
      BrainStatus.signedOut => brain.maker,
      _ => _other(widget.primary),
    };
    final name = other == null ? null : reviewName(other);
    final first = reviewName(widget.primary);
    if (other == null ||
        other == widget.primary ||
        name == null ||
        first == null) {
      return const SizedBox.shrink();
    }
    final on = review.automatic;
    final ready = brain.status == BrainStatus.ready;
    VoidCallback? press(VoidCallback go) => widget.pending ? null : go;

    final terms = _terms;
    if (terms != null && ready && !on) {
      return _Terms(
        // Dismiss a press already in progress without closing the terms
        // when their translation changes.
        key: ValueKey((terms, t.localeName, widget.pending)),
        name: name,
        primary: first,
        onConfirm: press(() {
          if (mounted &&
              !widget.pending &&
              terms == _terms &&
              t.localeName == AppLocalizations.of(context).localeName) {
            widget.onControl(ReviewControl.automatic);
          }
        }),
        onNotNow: () => setState(() => _terms = null),
      );
    }

    final (title, body) = switch (brain.status) {
      BrainStatus.missing => (t.reviewTitle, t.reviewIntro),
      BrainStatus.unavailable => (
        t.unavailableTitle(name),
        brain.availability == Availability.offline
            ? t.unavailableOffline(name)
            : brain.free
            ? t.unavailableBilling
            : t.unavailablePlanBilling,
      ),
      BrainStatus.signingIn => (t.reviewWaiting(name), t.reviewWaitingBody),
      BrainStatus.ready when on => (t.reviewOnTitle, t.reviewOnBody(name)),
      BrainStatus.ready => (t.reviewOffTitle(name), t.reviewOffBody(name)),
      BrainStatus.signedOut => (
        t.reviewSignedOutTitle(name),
        t.reviewSignedOutBody,
      ),
    };
    final problem = switch (brain.problem) {
      null => null,
      SignInProblem.declined => t.problemDeclined,
      SignInProblem.notAllowed => t.problemNotAllowed,
      SignInProblem.timedOut => t.problemTimedOut,
      SignInProblem.offline => t.problemOffline,
      SignInProblem.failed => t.problemFailed,
      SignInProblem.signOutUnconfirmed => t.problemSignOut,
      SignInProblem.keyRemains => t.problemKeyRemains,
      SignInProblem.charged => t.problemCharged,
    };
    Widget note(String words) => Padding(
      padding: const EdgeInsets.only(top: 8),
      child: Text(words, style: text.bodySmall!.copyWith(color: c.ink2)),
    );
    final signOut = TextButton(
      key: const Key('review-sign-out'),
      onPressed: press(() => widget.onControl(ReviewControl.signOut)),
      child: Text(t.signOut),
    );
    final buttons = switch (brain.status) {
      BrainStatus.unavailable => [signOut],
      BrainStatus.missing || BrainStatus.signedOut => [
        FilledButton(
          key: const Key('review-sign-in'),
          onPressed: press(() => widget.onControl(ReviewControl.signIn, other)),
          child: Text(
            brain.status == BrainStatus.missing
                ? t.reviewConnect(name)
                : t.reviewSignInAgain(name),
          ),
        ),
      ],
      BrainStatus.signingIn => [
        TextButton(
          key: const Key('review-cancel'),
          onPressed: press(() => widget.onControl(ReviewControl.cancel)),
          child: Text(t.cancel),
        ),
      ],
      BrainStatus.ready when on => [
        FilledButton(
          key: const Key('review-off'),
          onPressed: press(() => widget.onControl(ReviewControl.off)),
          child: Text(t.reviewTurnOff),
        ),
        signOut,
      ],
      BrainStatus.ready => [
        FilledButton(
          key: const Key('review-ask'),
          onPressed: press(() => setState(() => _terms = UniqueKey())),
          child: Text(t.reviewTurnOn),
        ),
        signOut,
      ],
    };
    return Container(
      key: const Key('review'),
      padding: const EdgeInsets.all(16),
      decoration: BoxDecoration(
        color: c.raised,
        borderRadius: BorderRadius.circular(14),
        border: Border.all(color: ready && on ? c.accent : c.line),
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Row(
            children: [
              if (ready && on) ...[
                Icon(Icons.check_circle, size: 20, color: c.accent),
                const SizedBox(width: 12),
              ],
              Expanded(
                child: Semantics(
                  header: true,
                  liveRegion: true,
                  child: Text(title, style: text.titleMedium),
                ),
              ),
            ],
          ),
          const SizedBox(height: 4),
          Text(body, style: text.bodyMedium!.copyWith(color: c.ink2)),
          if (ready)
            Padding(
              padding: const EdgeInsets.only(top: 8),
              child: AllowanceLines(brain: brain),
            ),
          if (problem != null)
            Padding(
              padding: const EdgeInsets.only(top: 8),
              child: Container(
                padding: const EdgeInsets.symmetric(
                  horizontal: 12,
                  vertical: 8,
                ),
                decoration: BoxDecoration(
                  color: c.attentionGround,
                  borderRadius: BorderRadius.circular(8),
                ),
                child: Text(
                  problem,
                  style: text.bodyMedium!.copyWith(color: c.attention),
                ),
              ),
            ),
          const SizedBox(height: 12),
          Wrap(spacing: 8, runSpacing: 4, children: buttons),
          if (brain.status == BrainStatus.missing) note(t.reviewSignInNote),
          if (ready && on) note(t.reviewOnNote),
        ],
      ),
    );
  }
}

/// What turning it on means, said before it is on, on paper to be torn off at
/// the line: who reads what, what they keep, what it may use up.
class _Terms extends StatelessWidget {
  const _Terms({
    super.key,
    required this.name,
    required this.primary,
    required this.onConfirm,
    required this.onNotNow,
  });
  final String name, primary;
  final VoidCallback? onConfirm;
  final VoidCallback onNotNow;

  @override
  Widget build(BuildContext context) {
    final t = AppLocalizations.of(context);
    final c = SandyColors.of(context);
    final text = Theme.of(context).textTheme;
    final style = questionButtonStyle(context);
    Widget line(String words) => Padding(
      padding: const EdgeInsets.only(top: 8),
      child: Text(words, style: text.bodyMedium),
    );
    final confirm = TextButton(
      key: const Key('review-confirm'),
      style: style,
      onPressed: onConfirm,
      child: Text(t.reviewConfirm, textAlign: TextAlign.center),
    );
    final notNow = TextButton(
      key: const Key('review-not-now'),
      style: style,
      onPressed: onNotNow,
      child: Text(t.reviewNotNow, textAlign: TextAlign.center),
    );
    return Paper([
      Material(
        key: const Key('review-terms'),
        color: c.raised,
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            Padding(
              padding: const EdgeInsets.fromLTRB(20, 16, 20, 16),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                children: [
                  Semantics(
                    header: true,
                    child: Text(
                      t.reviewAskTitle(name),
                      style: text.titleMedium,
                    ),
                  ),
                  const SizedBox(height: 4),
                  line(t.reviewReads(name, primary)),
                  line(t.reviewPrivate(name)),
                  line(t.reviewNothingElse),
                  line(t.reviewKept(name)),
                  line(t.reviewQuota),
                  line(t.reviewScope),
                ],
              ),
            ),
            CustomPaint(
              size: const Size.fromHeight(1),
              painter: TearLine(c.muted),
            ),
            Padding(
              padding: const EdgeInsets.fromLTRB(20, 16, 20, 16),
              // Stacked at any width and any text size: the card stands in a
              // menu, which asks for intrinsic sizes a LayoutBuilder cannot give.
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                children: [confirm, const SizedBox(height: 8), notNow],
              ),
            ),
          ],
        ),
      ),
    ]);
  }
}
