/// What Sandy does by the clock: the card that offers it and turns it on and
/// off, and the page with all of them.
library;

import 'package:intl/intl.dart';
import 'package:material_ui/material_ui.dart';

import 'client.dart';
import 'chat.dart';
import 'l10n/app_localizations.dart';
import 'plus.dart';
import 'ports.dart';
import 'question.dart';
import 'result.dart';
import 'theme.dart';

String clockTime(String locale, DateTime time) =>
    DateFormat.Hm(locale).format(time);

String whenWords(AppLocalizations t, String locale, String days, String at) {
  final parts = at.split(':');
  final time = clockTime(
    locale,
    DateTime(2000, 1, 1, int.parse(parts[0]), int.parse(parts[1])),
  );
  if (days == 'daily') return t.scheduleDaily(time);
  if (days == 'weekdays') return t.scheduleWeekdays(time);
  const names = [
    'monday',
    'tuesday',
    'wednesday',
    'thursday',
    'friday',
    'saturday',
    'sunday',
  ];
  final index = names.indexOf(days);
  if (index >= 0) {
    return t.scheduleWeekday(
      DateFormat.EEEE(locale).format(DateTime(2026, 12, 28 + index)),
      time,
    );
  }
  if (days.startsWith('monthly:')) {
    return t.scheduleMonthly(days.substring(8), time);
  }
  return t.scheduleDate(
    DateFormat('EEEE, d MMMM y', locale).format(DateTime.parse(days)),
    time,
  );
}

String clockDay(AppLocalizations t, DateTime date) {
  final now = DateTime.now();
  final day = DateTime(date.year, date.month, date.day);
  final today = DateTime(now.year, now.month, now.day);
  if (day == today) return t.scheduleToday;
  if (day == DateTime(now.year, now.month, now.day + 1)) {
    return t.scheduleTomorrow;
  }
  return DateFormat('EEEE, d MMMM', t.localeName).format(date);
}

/// Above a request that the clock sent.
String clockWords(AppLocalizations t, Clock clock) {
  final planned = clock.planned;
  final late = clock.late;
  final missed = clock.missed;
  if (late == null) {
    return missed == null
        ? t.scheduleSent(clockTime(t.localeName, planned))
        : t.scheduleEarlierMissed(missed);
  }
  final done = clockTime(t.localeName, late);
  if (late.year != planned.year ||
      late.month != planned.month ||
      late.day != planned.day) {
    final words = t.scheduleLateOther(
      clockDay(t, planned),
      clockTime(t.localeName, planned),
      clockDay(t, late),
      done,
    );
    return missed == null ? words : '$words ${t.scheduleEarlierMissed(missed)}';
  }
  final words = t.scheduleLate(
    clockDay(t, planned),
    clockTime(t.localeName, planned),
    done,
  );
  return missed == null ? words : '$words ${t.scheduleEarlierMissed(missed)}';
}

class ScheduleCard extends StatefulWidget {
  const ScheduleCard({
    super.key,
    required this.schedule,
    required this.onControl,
    this.free = false,
    this.page = false,
    this.resting = false,
    this.error,
    this.place = '',
  });
  final Schedule schedule;
  final ValueChanged<String> onControl;

  /// Every run uses the free steps of its day.
  final bool free;

  /// On the page of all schedules, and not under the answer that offered it.
  final bool page;

  /// A press is on its way.
  final bool resting;
  final String? error;

  /// Which cards stand together. When it changes, this one may have moved.
  final String place;
  @override
  State<ScheduleCard> createState() => _ScheduleCardState();
}

class _ScheduleCardState extends State<ScheduleCard> {
  final delay = PressDelay();
  @override
  void initState() {
    super.initState();
    delay.wait();
  }

  @override
  void didUpdateWidget(ScheduleCard old) {
    super.didUpdateWidget(old);
    if (old.schedule.id != widget.schedule.id ||
        old.page != widget.page ||
        old.place != widget.place) {
      delay.wait();
    }
  }

  @override
  void dispose() {
    delay.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final t = AppLocalizations.of(context), c = SandyColors.of(context);
    final text = Theme.of(context).textTheme, s = widget.schedule;
    Widget button(String label, String action) => TextButton(
      key: Key('schedule-$action-${s.id}'),
      style: questionButtonStyle(context),
      onPressed: widget.resting
          ? null
          : () {
              if (delay.ready) widget.onControl(action);
            },
      child: Text(label, textAlign: TextAlign.center),
    );
    final first = button(
      s.on ? t.scheduleTurnOff : t.scheduleTurnOn,
      s.on ? 'off' : 'on',
    );
    final second = button(
      s.on || widget.page ? t.scheduleDelete : t.scheduleNo,
      'delete',
    );
    return Paper([
      Material(
        color: c.raised,
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            Padding(
              padding: const EdgeInsets.fromLTRB(20, 16, 20, 16),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                children: [
                  Row(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: [
                      if (MediaQuery.textScalerOf(context).scale(10) < 15)
                        Padding(
                          padding: const EdgeInsetsDirectional.only(end: 12),
                          child: Icon(
                            Icons.schedule,
                            size: 24,
                            color: c.accent,
                          ),
                        ),
                      Expanded(
                        child: Semantics(
                          header: true,
                          child: Text(
                            whenWords(t, t.localeName, s.days, s.at),
                            style: text.titleMedium,
                          ),
                        ),
                      ),
                    ],
                  ),
                  const SizedBox(height: 12),
                  Container(
                    padding: const EdgeInsets.fromLTRB(12, 8, 12, 10),
                    decoration: BoxDecoration(
                      color: c.docket,
                      borderRadius: BorderRadius.circular(8),
                    ),
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.stretch,
                      children: [
                        Text(
                          t.scheduleWork,
                          style: text.bodySmall!.copyWith(color: c.ink2),
                        ),
                        const SizedBox(height: 2),
                        Text(s.text, style: text.titleMedium),
                      ],
                    ),
                  ),
                  const SizedBox(height: 12),
                  if (!s.on)
                    Text(
                      [
                        t.scheduleOffNote,
                        if (widget.free) t.scheduleFree,
                      ].join(' '),
                      style: text.bodyMedium!.copyWith(color: c.ink2),
                    ),
                  if (s.on && s.next != null)
                    Row(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: [
                        Icon(Icons.check, size: 20, color: c.accent),
                        const SizedBox(width: 8),
                        Expanded(
                          child: Text(
                            t.scheduleOn(
                              clockDay(t, s.next!),
                              clockTime(t.localeName, s.next!),
                            ),
                            style: text.bodyMedium!.copyWith(color: c.ink2),
                          ),
                        ),
                      ],
                    ),
                  if (s.leftOut != null)
                    Padding(
                      padding: const EdgeInsets.only(top: 8),
                      child: Text(
                        t.scheduleMissed(
                          clockDay(t, s.leftOut!),
                          clockTime(t.localeName, s.leftOut!),
                        ),
                        style: text.bodySmall!.copyWith(color: c.muted),
                      ),
                    ),
                ],
              ),
            ),
            CustomPaint(
              size: const Size.fromHeight(1),
              painter: TearLine(c.muted),
            ),
            Padding(
              padding: const EdgeInsets.fromLTRB(20, 16, 20, 16),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                children: [
                  LayoutBuilder(
                    builder: (context, box) =>
                        box.maxWidth <
                            MediaQuery.textScalerOf(context).scale(440)
                        ? Column(
                            crossAxisAlignment: CrossAxisAlignment.stretch,
                            children: [
                              first,
                              const SizedBox(height: 8),
                              second,
                            ],
                          )
                        : Row(
                            children: [
                              Expanded(child: first),
                              const SizedBox(width: 8),
                              Expanded(child: second),
                            ],
                          ),
                  ),
                  if (widget.error != null)
                    Padding(
                      padding: const EdgeInsets.only(top: 8),
                      child: Semantics(
                        liveRegion: true,
                        child: Text(
                          widget.error!,
                          style: text.bodyMedium!.copyWith(color: c.attention),
                        ),
                      ),
                    ),
                ],
              ),
            ),
          ],
        ),
      ),
    ]);
  }
}

String? scheduleError(AppLocalizations t, String? code) => switch (code) {
  'limit' => t.scheduleLimit,
  'expired' => t.scheduleExpired,
  'lost' => t.answerNotSaved,
  _ => null,
};

class SchedulesPage extends StatelessWidget {
  const SchedulesPage({
    super.key,
    required this.chat,
    required this.onControl,
    this.clock,
  });
  final Chat chat;
  final ClockPort? clock;
  final Future<void> Function(Schedule, String) onControl;
  @override
  Widget build(BuildContext context) {
    final wide = MediaQuery.sizeOf(context).width >= 600;
    return Dialog(
      insetPadding: wide ? const EdgeInsets.all(24) : EdgeInsets.zero,
      shape: wide ? null : const RoundedRectangleBorder(),
      clipBehavior: Clip.antiAlias,
      child: SizedBox(
        width: 640,
        height: wide ? 640 : double.infinity,
        child: SafeArea(
          child: AnimatedBuilder(
            animation: chat,
            builder: (context, _) {
              final t = AppLocalizations.of(context);
              final all = [
                ...chat.schedules.where((s) => s.on),
                ...chat.schedules.where((s) => !s.on),
              ];
              return Column(
                children: [
                  Row(
                    children: [
                      IconButton(
                        onPressed: () => Navigator.pop(context),
                        icon: const Icon(Icons.arrow_back),
                        tooltip: MaterialLocalizations.of(context)
                            .backButtonTooltip,
                      ),
                      Expanded(
                        child: Text(
                          t.scheduleTitle,
                          style: Theme.of(context).textTheme.titleLarge,
                        ),
                      ),
                    ],
                  ),
                  Expanded(
                    child: ListView(
                      padding: const EdgeInsets.fromLTRB(24, 8, 24, 24),
                      children: [
                        for (final (i, s) in all.indexed)
                          Padding(
                            padding: EdgeInsets.only(top: i == 0 ? 0 : 16),
                            child: ScheduleCard(
                              key: ValueKey(s.id),
                              schedule: s,
                              page: true,
                              place: all.map((s) => s.id).join(','),
                              free: chat.brain?.free ?? false,
                              resting: chat.scheduleBusy.contains(s.id),
                              error: scheduleError(
                                t,
                                chat.scheduleErrors[s.id],
                              ),
                              onControl: (control) async {
                                await onControl(s, control);
                                if (context.mounted && chat.schedules.isEmpty) {
                                  Navigator.pop(context);
                                }
                              },
                            ),
                          ),
                      ],
                    ),
                  ),
                  if (clock case final clock?) OpenAtStart(clock),
                ],
              );
            },
          ),
        ),
      ),
    );
  }
}

/// Whether Sandy opens when the computer starts: until it is open after that,
/// nothing goes by the clock.
class OpenAtStart extends StatefulWidget {
  const OpenAtStart(this.clock, {super.key});
  final ClockPort clock;
  @override
  State<OpenAtStart> createState() => _OpenAtStartState();
}

class _OpenAtStartState extends State<OpenAtStart> {
  bool? on;
  @override
  void initState() {
    super.initState();
    _show(widget.clock.opensAtStart());
  }

  Future<void> _show(Future<bool> state) async {
    final now = await state;
    if (mounted) setState(() => on = now);
  }

  @override
  Widget build(BuildContext context) {
    final t = AppLocalizations.of(context);
    final on = this.on;
    return on == null
        ? const SizedBox()
        : DecoratedBox(
            decoration: BoxDecoration(
              border: Border(
                top: BorderSide(color: SandyColors.of(context).line),
              ),
            ),
            child: Padding(
              padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 4),
              child: MenuRow(
                key: const Key('open-at-start'),
                icon: Icons.power_settings_new,
                label: t.openAtStart,
                detail: t.openAtStartNote,
                toggled: on,
                trailing: SwitchSign(on),
                onTap: () => _show(widget.clock.openAtStart(!on)),
              ),
            ),
          );
  }
}
