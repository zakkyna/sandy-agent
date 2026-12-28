/// Free use without an account: one yes at the start, then each plain text
/// message goes with a grant for exactly its words.
library;

import 'dart:convert';

import 'package:crypto/crypto.dart';
import 'package:material_ui/material_ui.dart';

import 'l10n/app_localizations.dart';
import 'theme.dart';

/// Where the person reads the terms of the free route.
final guestTermsPage = Uri.parse('https://kilo.ai/terms');

/// The free route this app can explain.
const freeRoute = 'kilo-free-text-v1';

/// What a yes is for: the service and its terms, not one run of the program.
String guestRoute(String offer) => offer.split(':').first;

const _maxBytes = 12000;

/// The only fields a guest request may carry before the grant is added.
const _allowed = <String>{
  'protocol',
  'operation',
  'commandId',
  'authorityGeneration',
  'channelId',
  'clientMessageId',
  'draft',
  'pace',
  'parts',
};

/// The exact text that would leave, or null when this request cannot be a guest
/// send: not the main chat, not one unmarked text part, too long, or carrying a
/// reply, review, intent, output language or an earlier grant.
String? guestText(Map<String, Object?> frozen) {
  if (frozen['operation'] != 'SubmitMessage' ||
      frozen['channelId'] != 'general') {
    return null;
  }
  if (!frozen.keys.every(_allowed.contains)) return null;
  final parts = frozen['parts'];
  if (parts is! List<Object?> || parts.length != 1) return null;
  final part = parts.single;
  if (part is! Map) return null;
  if (!part.keys.every((k) => k == 'kind' || k == 'text' || k == 'marks')) {
    return null;
  }
  final marks = part['marks'];
  if (part['kind'] != 'text' ||
      (marks != null && (marks is! List || marks.isNotEmpty))) {
    return null;
  }
  final text = part['text'];
  if (text is! String ||
      text.trim().isEmpty ||
      utf8.encode(text).length > _maxBytes) {
    return null;
  }
  return text;
}

/// A copy of the request that carries the grant for exactly this text.
Map<String, Object?> guestSubmission(
  Map<String, Object?> frozen,
  String offer,
  String text,
) => {
  ...frozen,
  'guest': {
    'offer': offer,
    'digest': 'sha256:${sha256.convert(utf8.encode(text))}',
  },
};

/// The one page that asks, and says what a yes means.
class GuestOnboarding extends StatelessWidget {
  const GuestOnboarding({
    super.key,
    required this.onAgree,
    required this.onLater,
    this.browse,
  });
  final VoidCallback onAgree, onLater;
  final Future<void> Function(Uri address)? browse;

  @override
  Widget build(BuildContext context) {
    final t = AppLocalizations.of(context);
    final c = SandyColors.of(context);
    final text = Theme.of(context).textTheme;
    Widget fact(IconData icon, String words) => Padding(
      padding: const EdgeInsets.only(top: 16),
      child: Row(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Icon(icon, size: 20, color: c.accent),
          const SizedBox(width: 12),
          Expanded(child: Text(words, style: text.bodyMedium)),
        ],
      ),
    );
    return Column(
      key: const Key('guest-onboarding'),
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        // Already large, so it need not double as well.
        MediaQuery.withClampedTextScaling(
          maxScaleFactor: 1.4,
          child: Semantics(
            header: true,
            child: Text(
              t.guestTitle,
              style: text.headlineSmall!.copyWith(height: 1.15),
            ),
          ),
        ),
        const SizedBox(height: 8),
        Text(t.guestWhat, style: text.bodyLarge!.copyWith(color: c.ink2)),
        const SizedBox(height: 8),
        fact(Icons.send_outlined, t.guestLeaves),
        fact(Icons.front_hand_outlined, t.guestAsks),
        const SizedBox(height: 24),
        Text(t.guestAdult, style: text.bodySmall!.copyWith(color: c.muted)),
        Align(
          alignment: AlignmentDirectional.centerStart,
          child: TextButton(
            key: const Key('guest-services'),
            onPressed: () => showDialog<void>(
              context: context,
              builder: (_) => GuestServices(browse),
            ),
            child: Text(t.guestServices),
          ),
        ),
        const SizedBox(height: 8),
        FilledButton(
          key: const Key('guest-agree'),
          onPressed: onAgree,
          child: Text(t.guestAgree, textAlign: TextAlign.center),
        ),
        const SizedBox(height: 4),
        TextButton(
          key: const Key('guest-later'),
          onPressed: onLater,
          child: Text(t.guestLater),
        ),
      ],
    );
  }
}

/// The only place that names the companies.
class GuestServices extends StatelessWidget {
  const GuestServices(this.browse, {super.key});
  final Future<void> Function(Uri address)? browse;

  @override
  Widget build(BuildContext context) {
    final t = AppLocalizations.of(context);
    final open = browse;
    return AlertDialog(
      scrollable: true,
      title: Text(t.guestServices),
      content: Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Text(t.guestWho),
          const SizedBox(height: 8),
          TextButton(
            key: const Key('guest-terms'),
            onPressed: open == null ? null : () => open(guestTermsPage),
            child: Text(t.guestTermsLink),
          ),
        ],
      ),
      actions: [_close(context)],
    );
  }
}

Widget _close(BuildContext context) => TextButton(
  key: const Key('guest-close'),
  onPressed: () => Navigator.of(context).pop(),
  child: Text(MaterialLocalizations.of(context).closeButtonLabel),
);

/// The same page over the chat, for who said "not now" and then presses Send.
Future<bool?> askGuest(
  BuildContext context, {
  Future<void> Function(Uri address)? browse,
}) => showDialog<bool>(
  context: context,
  builder: (context) => Dialog(
    child: ConstrainedBox(
      constraints: const BoxConstraints(maxWidth: 480),
      child: SingleChildScrollView(
        padding: const EdgeInsets.all(24),
        child: GuestOnboarding(
          onAgree: () => Navigator.of(context).pop(true),
          onLater: () => Navigator.of(context).pop(false),
          browse: browse,
        ),
      ),
    ),
  ),
);

/// Why this message cannot go without an account.
Future<void> explainGuest(BuildContext context) => showDialog<void>(
  context: context,
  builder: (context) {
    final t = AppLocalizations.of(context);
    return AlertDialog(
      scrollable: true,
      title: Text(t.guestUnavailableTitle),
      content: Text(t.guestUnavailable),
      actions: [_close(context)],
    );
  },
);
