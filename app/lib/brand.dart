import 'package:material_ui/material_ui.dart';

import 'draft.dart';
import 'l10n/app_localizations.dart';
import 'sandy_logo.dart';
import 'theme.dart';

/// The portrait doubles as a shortcut to its local settings.
class SandyHeader extends StatefulWidget {
  const SandyHeader({
    super.key,
    required this.settings,
    required this.store,
    required this.listening,
    required this.working,
    required this.finished,
    required this.children,
  });

  final Settings settings;
  final DraftStore store;
  final bool listening;
  final String? working, finished;

  /// The app name followed by the available header actions.
  final List<Widget> children;

  @override
  State<SandyHeader> createState() => _SandyHeaderState();
}

class _SandyHeaderState extends State<SandyHeader> {
  void _customize() {
    showDialog<void>(
      context: context,
      builder: (context) => _DisplayDialog(
        original: widget.settings.logo,
        save: (choice) {
          final before = widget.settings.logo;
          widget.settings.logo = choice;
          if (!widget.store.saveSettings(widget.settings)) {
            widget.settings.logo = before;
            return false;
          }
          setState(() {});
          return true;
        },
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    final [label, ...actions] = [
      for (final child in widget.children)
        if (child is Expanded) child.child else child,
    ];
    final t = AppLocalizations.of(context);
    final portrait = TextFieldTapRegion(
      child: IconButton(
        key: const Key('sandy-logo'),
        tooltip: t.logoCustomize,
        onPressed: _customize,
        padding: const EdgeInsets.all(2),
        constraints: const BoxConstraints.tightFor(width: 48, height: 48),
        icon: SandyLogo(
          size: 44,
          settings: widget.settings.logo,
          listening: widget.listening,
          working: widget.working,
          finished: widget.finished,
        ),
      ),
    );
    // Keep the name intact. Let the caption shorten before another row
    // of buttons takes space from the composer.
    final nameWidth = TextPainter.computeWidth(
      text: TextSpan(
        text: t.appName,
        style: Theme.of(context).textTheme.titleLarge!.copyWith(fontSize: 20),
      ),
      textDirection: Directionality.of(context),
      textScaler: MediaQuery.textScalerOf(context),
    ).ceilToDouble();
    final buttons = Wrap(
      alignment: WrapAlignment.end,
      crossAxisAlignment: WrapCrossAlignment.center,
      children: actions,
    );
    return Row(
      children: [
        portrait,
        const SizedBox(width: 8),
        Expanded(
          child: LayoutBuilder(
            builder: (context, box) {
              final room = box.maxWidth - nameWidth;
              // Below two touch targets, give the buttons their own line.
              if (room < 96) return Wrap(children: [label, buttons]);
              return Row(
                children: [
                  Expanded(child: label),
                  ConstrainedBox(
                    constraints: BoxConstraints(maxWidth: room),
                    child: buttons,
                  ),
                ],
              );
            },
          ),
        ),
      ],
    );
  }
}

class _DisplayDialog extends StatefulWidget {
  const _DisplayDialog({required this.original, required this.save});

  final LogoSettings original;
  final bool Function(LogoSettings) save;

  @override
  State<_DisplayDialog> createState() => _DisplayDialogState();
}

class _DisplayDialogState extends State<_DisplayDialog> {
  late bool _motion = widget.original.motion;
  late double _speed = widget.original.speed;
  late String _message = widget.original.message;
  bool _failed = false;

  LogoSettings get _choice =>
      LogoSettings(motion: _motion, speed: _speed, message: _message.trim());

  void _save() {
    if (widget.save(_choice)) {
      Navigator.pop(context);
    } else {
      setState(() => _failed = true);
    }
  }

  @override
  Widget build(BuildContext context) {
    final t = AppLocalizations.of(context);
    final text = Theme.of(context).textTheme;
    final c = SandyColors.of(context);
    final reduced = MediaQuery.disableAnimationsOf(context);
    final animate = _motion && !reduced;
    return Dialog(
      insetPadding: const EdgeInsets.all(16),
      child: ConstrainedBox(
        constraints: const BoxConstraints(maxWidth: 360),
        child: SingleChildScrollView(
          padding: const EdgeInsets.all(24),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            mainAxisSize: MainAxisSize.min,
            children: [
              Semantics(
                header: true,
                child: Text(t.logoTitle, style: text.titleLarge),
              ),
              const SizedBox(height: 20),
              Center(child: SandyLogo(size: 144, settings: _choice)),
              const SizedBox(height: 12),
              SwitchListTile(
                contentPadding: EdgeInsets.zero,
                title: Text(t.logoMotion),
                subtitle: reduced ? Text(t.logoReduced) : null,
                value: animate,
                onChanged: reduced
                    ? null
                    : (value) => setState(() => _motion = value),
              ),
              const SizedBox(height: 8),
              Row(
                children: [
                  Expanded(child: Text(t.logoSpeed)),
                  Text(
                    '${(_speed * 100).round()}%',
                    style: text.bodyMedium!.copyWith(color: c.ink2),
                  ),
                ],
              ),
              Semantics(
                label: t.logoSpeed,
                child: Slider(
                  min: .5,
                  max: 1.5,
                  divisions: 4,
                  value: _speed,
                  padding: const EdgeInsets.symmetric(
                    horizontal: 10,
                    vertical: 14,
                  ),
                  semanticFormatterCallback: (value) =>
                      '${(value * 100).round()}%',
                  onChanged: animate
                      ? (value) => setState(() => _speed = value)
                      : null,
                ),
              ),
              const SizedBox(height: 16),
              TextFormField(
                key: const Key('sandy-message'),
                initialValue: widget.original.message,
                enabled: animate,
                maxLength: LogoSettings.maxLetters,
                decoration: InputDecoration(
                  border: const OutlineInputBorder(),
                  labelText: t.logoMessage,
                  helperText: t.logoHint,
                  helperMaxLines: 3,
                ),
                onChanged: (value) => setState(() => _message = value),
              ),
              if (_failed)
                Semantics(
                  liveRegion: true,
                  child: Text(t.saveFailed, style: TextStyle(color: c.error)),
                ),
              const SizedBox(height: 16),
              Wrap(
                alignment: WrapAlignment.end,
                spacing: 8,
                runSpacing: 4,
                children: [
                  TextButton(
                    onPressed: () => Navigator.pop(context),
                    child: Text(t.cancel),
                  ),
                  FilledButton(onPressed: _save, child: Text(t.logoSave)),
                ],
              ),
            ],
          ),
        ),
      ),
    );
  }
}
