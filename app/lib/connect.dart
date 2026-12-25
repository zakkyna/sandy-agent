/// The one step before Sandy can work: connecting the person's ChatGPT.
library;

import 'package:material_ui/material_ui.dart';

import 'client.dart';
import 'l10n/app_localizations.dart';
import 'theme.dart';

/// Where the person sees what their plan has left.
final usagePage = Uri.parse('https://chatgpt.com/settings/usage');

/// The only place a sign-in address may lead to.
const signInSite = 'https://auth.openai.com/';

class ConnectCard extends StatelessWidget {
  const ConnectCard({
    super.key,
    required this.brain,
    required this.onControl,
    this.onDismiss,
  });
  final Brain brain;
  final ValueChanged<BrainControl> onControl;

  /// Only for the word that it is now connected.
  final VoidCallback? onDismiss;

  @override
  Widget build(BuildContext context) {
    final t = AppLocalizations.of(context);
    final c = SandyColors.of(context);
    final text = Theme.of(context).textTheme;
    final ready = brain.status == BrainStatus.ready;
    final waiting = brain.status == BrainStatus.signingIn;
    final title = switch (brain.status) {
      BrainStatus.ready => t.connectedTitle,
      BrainStatus.signingIn => t.waitingBrowser,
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
    };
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
            if (waiting)
              Padding(
                padding: const EdgeInsets.only(top: 8),
                child: Text(t.finishInBrowser, style: text.bodyMedium),
              )
            else ...[
              fact(Icons.send_outlined, t.factSent),
              fact(Icons.lock_outline, t.factOriginals),
              fact(Icons.badge_outlined, t.factPlan),
            ],
            const SizedBox(height: 12),
            Wrap(
              spacing: 8,
              runSpacing: 4,
              children: [
                FilledButton(
                  key: const Key('sign-in'),
                  // A second one gives the address of the sign-in under way.
                  onPressed: () => onControl(BrainControl.signIn),
                  child: Text(waiting ? t.openPageAgain : t.connectButton),
                ),
                if (waiting)
                  TextButton(
                    key: const Key('cancel-sign-in'),
                    onPressed: () => onControl(BrainControl.cancel),
                    child: Text(t.cancel),
                  ),
              ],
            ),
          ],
        ],
      ),
    );
  }
}
