/// The services of the person that came with the plugins: the question to sign in
/// at one when a job needs it, and the list of all of them.
library;

import 'dart:async';

import 'package:material_ui/material_ui.dart';

import 'client.dart';
import 'l10n/app_localizations.dart';
import 'result.dart' show Paper, TearLine;
import 'theme.dart';

/// Tells which services there are, after it did what is asked.
typedef ServicesControl = Future<HostReply> Function([
  ServiceControl? control,
  String? address,
]);

/// Knows how the services stand, and looks again while a sign-in is under way.
mixin _Services<T extends StatefulWidget> on State<T> {
  ServicesControl get control;

  /// Null until the program has said.
  List<Service>? all;

  /// This is not the computer where the sign-in is.
  bool elsewhere = false;
  bool lost = false;
  Timer? _again;

  @override
  void initState() {
    super.initState();
    unawaited(ask());
  }

  @override
  void dispose() {
    _again?.cancel();
    super.dispose();
  }

  Future<void> ask([ServiceControl? what, String? address]) async {
    _again?.cancel();
    HostReply? reply;
    try {
      reply = await control(what, address);
    } on Exception {
      // Said below.
    }
    if (!mounted) return;
    setState(() {
      lost = what != null && reply is! ServicesReply;
      elsewhere = all == null && reply is RefusedReply;
      if (reply case ServicesReply(:final services)) all = services;
    });
    if (all?.any((one) => one.state == ServiceState.signingIn) ?? false) {
      _again?.cancel();
      _again = Timer(const Duration(seconds: 1), ask);
    }
  }
}

String _problem(AppLocalizations t, ServiceProblem problem) =>
    switch (problem) {
      ServiceProblem.notAdmitted => t.serviceNotYet,
      ServiceProblem.declined => t.problemDeclined,
      ServiceProblem.offline => t.problemOffline,
      ServiceProblem.timedOut => t.problemTimedOut,
      ServiceProblem.failed => t.problemFailed,
    };

/// Stands in the chat where a job cannot go on without the service.
class ServiceQuestion extends StatefulWidget {
  const ServiceQuestion({
    super.key,
    required this.question,
    required this.services,
    required this.onSkip,
    this.resting = false,
    this.lost = false,
  });
  final ConnectQuestion question;
  final ServicesControl services;
  final VoidCallback onSkip;

  /// The answer is on its way, or stored and not yet shown.
  final bool resting;

  /// The answer was not stored.
  final bool lost;

  @override
  State<ServiceQuestion> createState() => _ServiceQuestionState();
}

class _ServiceQuestionState extends State<ServiceQuestion> with _Services {
  @override
  ServicesControl get control => widget.services;

  @override
  Widget build(BuildContext context) {
    final t = AppLocalizations.of(context);
    final c = SandyColors.of(context), text = Theme.of(context).textTheme;
    final question = widget.question, id = question.questionId;
    final name = serviceName(question.service);
    Service? now;
    for (final one in all ?? const <Service>[]) {
      if (one.address == question.address) now = one;
    }
    final waiting = now?.state == ServiceState.signingIn;
    final on = now?.state == ServiceState.on;
    final problem = widget.lost || lost
        ? t.answerNotSaved
        : now?.problem == null
        ? null
        : _problem(t, now!.problem!);
    final small = text.bodyMedium!.copyWith(color: c.ink2);
    return Semantics(
      container: true,
      explicitChildNodes: true,
      child: Paper([
        Material(
          color: c.raised,
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              Padding(
                padding: const EdgeInsets.fromLTRB(20, 16, 20, 16),
                child: Row(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    if (MediaQuery.textScalerOf(context).scale(10) < 15)
                      Padding(
                        padding: const EdgeInsetsDirectional.only(end: 12),
                        child: Icon(
                          on ? Icons.check_circle : Icons.link,
                          size: 24,
                          color: c.accent,
                        ),
                      ),
                    Expanded(
                      child: Column(
                        crossAxisAlignment: CrossAxisAlignment.start,
                        children: [
                          Semantics(
                            header: true,
                            liveRegion: waiting || on,
                            child: Text(
                              waiting
                                  ? t.waitingBrowser
                                  : on
                                  ? t.serviceOn
                                  : t.serviceConnectTo(name),
                              style: text.titleMedium,
                            ),
                          ),
                          const SizedBox(height: 4),
                          Text(question.site, style: small),
                          if (elsewhere) ...[
                            const SizedBox(height: 8),
                            Text(t.serviceElsewhere, style: text.bodyMedium),
                          ] else if (!waiting && !on && problem == null) ...[
                            const SizedBox(height: 8),
                            Text(t.servicePrivate, style: text.bodyMedium),
                          ],
                          if (problem != null && !waiting) ...[
                            const SizedBox(height: 8),
                            Semantics(
                              liveRegion: true,
                              child: Text(
                                problem,
                                key: Key('problem-$id'),
                                style: text.bodyMedium!.copyWith(
                                  color: c.attention,
                                ),
                              ),
                            ),
                          ],
                        ],
                      ),
                    ),
                  ],
                ),
              ),
              if (!on) ...[
                CustomPaint(
                  size: const Size.fromHeight(1),
                  painter: TearLine(c.muted),
                ),
                Padding(
                  padding: const EdgeInsets.fromLTRB(20, 12, 20, 12),
                  child: Wrap(
                    spacing: 8,
                    runSpacing: 8,
                    children: [
                      if (waiting)
                        TextButton(
                          key: Key('cancel-$id'),
                          onPressed: () =>
                              ask(ServiceControl.cancel, question.address),
                          child: Text(t.cancel),
                        )
                      else ...[
                        if (!elsewhere)
                          FilledButton(
                            key: Key('connect-$id'),
                            onPressed: widget.resting
                                ? null
                                : () => ask(
                                    ServiceControl.connect,
                                    question.address,
                                  ),
                            child: Text(t.serviceConnect),
                          ),
                        TextButton(
                          key: Key('skip-$id'),
                          onPressed: widget.resting ? null : widget.onSkip,
                          child: Text(t.serviceSkip),
                        ),
                      ],
                    ],
                  ),
                ),
              ],
            ],
          ),
        ),
      ]),
    );
  }
}

/// All of them, to connect one before it is needed or to let one go.
class ServicesPage extends StatefulWidget {
  const ServicesPage({super.key, required this.services, required this.onDone});
  final ServicesControl services;
  final VoidCallback onDone;

  @override
  State<ServicesPage> createState() => _ServicesPageState();
}

class _ServicesPageState extends State<ServicesPage> with _Services {
  @override
  ServicesControl get control => widget.services;

  @override
  Widget build(BuildContext context) {
    final t = AppLocalizations.of(context);
    final c = SandyColors.of(context), text = Theme.of(context).textTheme;
    final all = this.all;
    return Column(
      key: const Key('services'),
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        // Already large, so it need not double as well.
        MediaQuery.withClampedTextScaling(
          maxScaleFactor: 1.4,
          child: Semantics(
            header: true,
            child: Text(
              t.serviceTitle,
              style: text.headlineSmall!.copyWith(height: 1.15),
            ),
          ),
        ),
        const SizedBox(height: 8),
        Text(
          elsewhere
              ? t.serviceElsewhere
              : all?.isEmpty ?? false
              ? t.serviceNone
              : t.serviceWhy,
          style: text.bodyLarge!.copyWith(color: c.ink2),
        ),
        const SizedBox(height: 16),
        if (all != null && all.isNotEmpty)
          Flexible(
            child: Material(
              color: c.surface,
              clipBehavior: Clip.antiAlias,
              shape: RoundedRectangleBorder(
                borderRadius: BorderRadius.circular(14),
                side: BorderSide(color: c.line),
              ),
              child: ListView.separated(
                shrinkWrap: true,
                itemCount: all.length,
                separatorBuilder: (_, _) => Divider(height: 1, color: c.line),
                itemBuilder: (_, at) => _row(t, c, text, all[at]),
              ),
            ),
          ),
        if (lost) ...[
          const SizedBox(height: 12),
          Text(
            t.answerNotSaved,
            style: text.bodyMedium!.copyWith(color: c.error),
          ),
        ],
        const SizedBox(height: 16),
        FilledButton(
          key: const Key('services-done'),
          onPressed: widget.onDone,
          child: Text(t.memoryClose),
        ),
      ],
    );
  }

  Widget _row(AppLocalizations t, SandyColors c, TextTheme text, Service one) {
    final (what, word) = switch (one.state) {
      ServiceState.off => (ServiceControl.connect, t.serviceConnect),
      ServiceState.signingIn => (ServiceControl.cancel, t.cancel),
      ServiceState.on => (ServiceControl.disconnect, t.serviceLeave),
    };
    final problem = one.problem;
    final words = Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Row(
          children: [
            Flexible(
              child: Text(
                serviceName(one.name),
                style: text.labelLarge!.copyWith(color: c.ink),
              ),
            ),
            if (one.state == ServiceState.on)
              Padding(
                padding: const EdgeInsetsDirectional.only(start: 8),
                child: Icon(
                  Icons.check_circle,
                  size: 16,
                  color: c.accent,
                  semanticLabel: t.serviceOn,
                ),
              ),
          ],
        ),
        Text(
          one.state == ServiceState.signingIn
              ? t.waitingBrowser
              : problem == null
              ? one.site
              : _problem(t, problem),
          style: text.bodySmall!.copyWith(
            color: problem == null ? c.muted : c.attention,
          ),
        ),
      ],
    );
    final button = problem == ServiceProblem.notAdmitted
        ? null
        : TextButton(
            key: Key('${what.name}-${one.name}'),
            onPressed: () => ask(what, one.address),
            child: Text(word),
          );
    return Padding(
      key: Key('service-${one.name}'),
      padding: const EdgeInsets.fromLTRB(16, 8, 8, 8),
      // Large letters leave no room for both on one line.
      child: MediaQuery.textScalerOf(context).scale(10) < 15
          ? Row(
              children: [
                Expanded(child: words),
                const SizedBox(width: 8),
                ?button,
              ],
            )
          : Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                words,
                if (button != null)
                  Align(
                    alignment: AlignmentDirectional.centerEnd,
                    child: button,
                  ),
              ],
            ),
    );
  }
}
