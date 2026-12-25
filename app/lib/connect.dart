/// The one step before Sandy can work: connecting free models through
/// OpenRouter, or the person's ChatGPT. Before anything is sent, each way says
/// who gets it and whether it may be kept.
library;

import 'package:material_ui/material_ui.dart';

import 'client.dart';
import 'l10n/app_localizations.dart';
import 'theme.dart';

/// Where the person sees what their plan has left.
final usagePage = Uri.parse('https://chatgpt.com/settings/usage');

/// Where the person sees what the free models were used for, and their keys.
final freeUsagePage = Uri.parse('https://openrouter.ai/activity');
final freeKeysPage = Uri.parse('https://openrouter.ai/settings/keys');

final _openRouterRules = Uri.parse('https://openrouter.ai/privacy');
final _openAiRules = Uri.parse('https://openai.com/policies/privacy-policy/');

/// The only places a sign-in address may lead to.
const signInSites = {
  BrainMaker.chatgpt: 'https://auth.openai.com/',
  BrainMaker.openrouter: 'https://openrouter.ai/auth?',
};

class ConnectCard extends StatelessWidget {
  const ConnectCard({
    super.key,
    required this.brain,
    required this.onControl,
    required this.onWay,
    this.way,
    this.onPage,
    this.onDismiss,
  });
  final Brain brain;

  /// The way whose facts are being read. Null while the two are offered.
  final BrainMaker? way;
  final ValueChanged<BrainMaker?> onWay;
  final void Function(BrainControl control, [BrainMaker maker]) onControl;

  /// Opens a page of rules or of keys, where the computer can.
  final ValueChanged<Uri>? onPage;

  /// Only for the word that it is now connected.
  final VoidCallback? onDismiss;

  /// Who reads it, what they cannot see, whether it stays with them, what it
  /// costs, what happens to the person's files and what they need.
  List<(IconData, String)> _facts(AppLocalizations t, BrainMaker way) {
    final free = way == BrainMaker.openrouter;
    final facts = brain.ways[way] ?? const WayFacts();
    final names = facts.readers;
    // The free way goes through OpenRouter, to one of the companies named.
    final sent = !free
        ? t.factSent(names.isEmpty ? 'OpenAI' : names.join(', '))
        : names.isEmpty
        ? t.factFreeSentUnnamed
        : t.factFreeSent(
            names.length == 1
                ? names.single
                : t.listOr(
                    names.sublist(0, names.length - 1).join(', '),
                    names.last,
                  ),
          );
    return [
      (Icons.send_outlined, sent),
      if (facts.seesNoPictures)
        (Icons.visibility_off_outlined, t.factNoPictures),
      (
        Icons.history,
        switch ((facts.notKept, facts.notLearned, facts.keptDays)) {
          (true, true, _) => t.factNotKeptNorLearned,
          (true, false, _) => t.factNotKept,
          (false, true, null) => t.factNotLearned,
          (false, true, final days?) => t.factNotLearnedKeptDays(days),
          (false, false, null) => t.factKeptUnknown,
          (false, false, final days?) => t.factKeptDays(days),
        },
      ),
      (Icons.payments_outlined, free ? t.factFreeCost : t.factPlanCost),
      (Icons.lock_outline, t.factOriginals),
      (
        Icons.badge_outlined,
        !free
            ? t.factPlan
            : switch (facts.jobsADay) {
                null => t.factFreeAccount,
                final jobs => '${t.factFreeAccount}. ${t.factJobsADay(jobs)}',
              },
      ),
    ];
  }

  @override
  Widget build(BuildContext context) {
    final t = AppLocalizations.of(context);
    final c = SandyColors.of(context);
    final text = Theme.of(context).textTheme;
    final ready = brain.status == BrainStatus.ready;
    final waiting = brain.status == BrainStatus.signingIn;
    // The host gives the address of the attempt under way, whichever it is.
    final attempt =
        brain.address?.startsWith(signInSites[BrainMaker.openrouter]!) ?? false
        ? BrainMaker.openrouter
        : BrainMaker.chatgpt;
    final title = switch (brain.status) {
      BrainStatus.missing || BrainStatus.signedOut when way != null =>
        way == BrainMaker.openrouter ? t.connectFree : t.planButton,
      BrainStatus.ready when brain.free => t.connectedFreeTitle,
      BrainStatus.ready => t.connectedTitle,
      BrainStatus.signingIn => t.waitingBrowser,
      BrainStatus.signedOut when brain.free => t.signedOutFreeTitle,
      BrainStatus.signedOut => t.signedOutTitle,
      BrainStatus.missing => t.connectTitle,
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
    Widget page(String words, Uri address, {Key? key}) => Align(
      alignment: AlignmentDirectional.centerStart,
      child: TextButton(
        key: key,
        onPressed: onPage == null ? null : () => onPage!(address),
        style: TextButton.styleFrom(
          padding: const EdgeInsets.symmetric(horizontal: 4),
        ),
        child: Text(words),
      ),
    );
    Widget fact(IconData icon, String words) => Padding(
      padding: const EdgeInsets.only(top: 8),
      child: Row(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Icon(icon, size: 20, color: c.accent),
          const SizedBox(width: 12),
          Expanded(child: Text(words, style: text.bodyMedium)),
        ],
      ),
    );
    return Container(
      key: const Key('connect'),
      padding: const EdgeInsets.all(16),
      decoration: BoxDecoration(
        color: c.raised,
        borderRadius: BorderRadius.circular(14),
        border: Border.all(color: ready ? c.accent : c.line),
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Row(
            children: [
              if (ready) ...[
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
              if (ready)
                IconButton(
                  tooltip: t.dismiss,
                  onPressed: onDismiss,
                  icon: const Icon(Icons.close),
                ),
            ],
          ),
          if (ready)
            Text(
              t.connectedBody,
              style: text.bodyMedium!.copyWith(color: c.ink2),
            )
          else ...[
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
            if (brain.problem == SignInProblem.keyRemains)
              page(t.openKeys, freeKeysPage, key: const Key('keys')),
            if (waiting) ...[
              Padding(
                padding: const EdgeInsets.only(top: 8),
                child: Text(t.finishInBrowser, style: text.bodyMedium),
              ),
              const SizedBox(height: 12),
              Wrap(
                spacing: 8,
                runSpacing: 4,
                children: [
                  FilledButton(
                    key: const Key('sign-in'),
                    // A second one gives the address of the sign-in under way.
                    onPressed: () => onControl(BrainControl.signIn, attempt),
                    child: Text(t.openPageAgain),
                  ),
                  TextButton(
                    key: const Key('cancel-sign-in'),
                    onPressed: () => onControl(BrainControl.cancel),
                    child: Text(t.cancel),
                  ),
                ],
              ),
            ] else if (way case final way?) ...[
              for (final (icon, words) in _facts(t, way)) fact(icon, words),
              const SizedBox(height: 4),
              page(
                way == BrainMaker.openrouter ? t.readOpenRouter : t.readOpenAi,
                way == BrainMaker.openrouter ? _openRouterRules : _openAiRules,
                key: const Key('rules'),
              ),
              const SizedBox(height: 4),
              Wrap(
                spacing: 8,
                runSpacing: 4,
                children: [
                  FilledButton(
                    key: const Key('open-browser'),
                    onPressed: () => onControl(BrainControl.signIn, way),
                    child: Text(
                      way == BrainMaker.openrouter
                          ? t.openOpenRouter
                          : t.openChatGpt,
                    ),
                  ),
                  TextButton(
                    key: const Key('back'),
                    onPressed: () => onWay(null),
                    child: Text(t.back),
                  ),
                ],
              ),
            ] else ...[
              const SizedBox(height: 12),
              _Ways(onWay: onWay),
            ],
          ],
        ],
      ),
    );
  }
}

/// The two ways, each a short button with one line under it.
class _Ways extends StatelessWidget {
  const _Ways({required this.onWay});
  final ValueChanged<BrainMaker?> onWay;

  @override
  Widget build(BuildContext context) {
    final t = AppLocalizations.of(context);
    final c = SandyColors.of(context);
    final text = Theme.of(context).textTheme;
    Widget line(String words) => Padding(
      padding: const EdgeInsets.only(top: 4),
      child: Text(words, style: text.bodySmall!.copyWith(color: c.ink2)),
    );
    final free = [
      FilledButton(
        key: const Key('start-free'),
        onPressed: () => onWay(BrainMaker.openrouter),
        child: Text(t.connectFree),
      ),
      line(t.freeLine),
    ];
    final plan = [
      OutlinedButton(
        key: const Key('sign-in'),
        style: OutlinedButton.styleFrom(
          shape: RoundedRectangleBorder(
            borderRadius: BorderRadius.circular(10),
          ),
          // The theme's hairline would make it read as a field to write in.
          side: BorderSide(color: c.accent),
        ),
        onPressed: () => onWay(BrainMaker.chatgpt),
        child: Text(t.planButton),
      ),
      line(t.planLine),
    ];
    Widget column(List<Widget> children) => Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: children,
    );
    return LayoutBuilder(
      builder: (context, constraints) =>
          constraints.maxWidth < MediaQuery.textScalerOf(context).scale(440)
          ? column([...free, const SizedBox(height: 12), ...plan])
          : Row(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Expanded(child: column(free)),
                const SizedBox(width: 16),
                Expanded(child: column(plan)),
              ],
            ),
    );
  }
}
