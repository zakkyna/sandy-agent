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
    this.onPage,
    this.onDismiss,
  });
  final Brain brain;
  final void Function(BrainControl control, [BrainMaker maker]) onControl;

  /// Opens a page of rules or of keys, where the computer can.
  final ValueChanged<Uri>? onPage;

  /// Only for the word that it is now connected.
  final VoidCallback? onDismiss;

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
            ] else ...[
              fact(Icons.lock_outline, t.factOriginals),
              const Divider(height: 25),
              Text(t.freeHeading, style: text.titleMedium),
              fact(Icons.badge_outlined, t.factFreeCost),
              fact(Icons.send_outlined, t.factFreeSent),
              fact(Icons.history, t.factFreeKept),
              page(t.readOpenRouter, _openRouterRules),
              FilledButton(
                key: const Key('start-free'),
                onPressed: () =>
                    onControl(BrainControl.signIn, BrainMaker.openrouter),
                child: Text(t.connectFree),
              ),
              const Divider(height: 33),
              Text(t.planHeading, style: text.titleMedium),
              fact(Icons.badge_outlined, t.factPlan),
              fact(Icons.send_outlined, t.factSent),
              fact(Icons.history, t.factKept),
              page(t.readOpenAi, _openAiRules),
              OutlinedButton(
                key: const Key('sign-in'),
                style: OutlinedButton.styleFrom(
                  shape: RoundedRectangleBorder(
                    borderRadius: BorderRadius.circular(10),
                  ),
                ),
                onPressed: () =>
                    onControl(BrainControl.signIn, BrainMaker.chatgpt),
                child: Text(t.connectButton),
              ),
            ],
          ],
        ],
      ),
    );
  }
}
