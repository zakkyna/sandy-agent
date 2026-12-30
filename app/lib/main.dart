import 'dart:io';

import 'package:file_selector/file_selector.dart' show getDirectoryPath;
import 'package:flutter/foundation.dart' show kDebugMode;
import 'package:material_ui/material_ui.dart';
import 'package:path_provider/path_provider.dart';

import 'backup.dart';
import 'client.dart';
import 'computer.dart';
import 'draft.dart';
import 'general.dart';
import 'host.dart';
import 'l10n/app_localizations.dart';
import 'launcher.dart';
import 'locale.dart';
import 'mac.dart';
import 'ports.dart';
import 'theme.dart';

Future<void> main() async {
  WidgetsFlutterBinding.ensureInitialized();
  final support = await getApplicationSupportDirectory();
  final host = SocketHost(
    () => launchHost(
      Directory('${support.path}/chat-workspace'),
      // The temporary directory of this user, short enough for a socket path.
      Directory('${Directory.systemTemp.path}/dev.sandyagent.sandy'),
    ),
  );
  final drafts = Directory('${support.path}/drafts');
  final store = DraftStore(drafts);
  final settings = store.settings();
  final mac = Platform.isMacOS;
  final inbox = Directory('${support.path}/inbox');
  final opened = Directory('${support.path}/opened');
  if (mac) await openInbox(inbox, drafts);
  runApp(
    SandyApp(
      store: store,
      settings: settings,
      host: host,
      ports: Ports(
        backups: HostBackups(Directory('${support.path}/chat-workspace'), host),
        files: mac ? MacFiles() : const LocalFiles(),
        previews: mac ? const MacPreviewer() : null,
        clipboard: mac ? const MacClipboard() : const SystemClipboard(),
        capture: mac ? MacCapture() : null,
        voice: mac ? const MacTranscriber() : null,
        transfer: HostTransfer(
          host,
          authority: () => settings.authorityGeneration,
        ),
        share: mac ? shareOnMac : null,
        clock: mac ? const MacClock() : null,
        open: opensIn(opened, sharer: mac ? shareOnMac : null),
        forget: (set) => removeCopies(opened, set),
        keep: const LocalKeeper(),
        folder: getDirectoryPath,
        browse: (address) => Process.run('/usr/bin/open', ['$address']),
        tidy: mac ? (handles) => tidyInbox(inbox, drafts, handles) : null,
      ),
    ),
  );
}

/// Runs the app over one private directory and, when given, the program that
/// does the work. No network code exists.
void runSandy(
  Directory drafts, [
  HostClient? host,
  Ports ports = const Ports(),
]) => runApp(SandyApp(store: DraftStore(drafts), host: host, ports: ports));

class SandyApp extends StatefulWidget {
  const SandyApp({
    super.key,
    required this.store,
    this.settings,
    this.host,
    this.onSend,
    this.deviceLanguages,
    this.themeMode = ThemeMode.system,
    this.ports = const Ports(),
    this.trialBuilder,
  });

  /// Allows a local trial to remove the entire navigator, including popups.
  final TransitionBuilder? trialBuilder;
  final Ports ports;
  final DraftStore store;
  final Settings? settings;
  final HostClient? host;
  final SendHandler? onSend;

  /// Replaces the device's preference list in tests.
  final List<String>? deviceLanguages;
  final ThemeMode themeMode;

  @override
  State<SandyApp> createState() => _SandyAppState();
}

class _SandyAppState extends State<SandyApp> with WidgetsBindingObserver {
  late final Settings _settings;

  @override
  void initState() {
    super.initState();
    WidgetsBinding.instance.addObserver(this);
    _settings = widget.settings ?? widget.store.settings();
    // Keeps the device id stable from the first launch.
    widget.store.saveSettings(_settings);
  }

  @override
  void didChangeLocales(List<Locale>? locales) => setState(() {});

  @override
  void dispose() {
    WidgetsBinding.instance.removeObserver(this);
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final device =
        widget.deviceLanguages ??
        [
          for (final locale
              in WidgetsBinding.instance.platformDispatcher.locales)
            locale.toLanguageTag(),
        ];
    return MaterialApp(
      title: 'Sandy',
      builder: (context, navigator) {
        final trial = kDebugMode ? widget.trialBuilder : null;
        return MediaQuery.withClampedTextScaling(
          maxScaleFactor: largestText,
          child: IconTheme.merge(
            // A sign grows with the words beside it.
            data: const IconThemeData(applyTextScaling: true),
            child: trial?.call(context, navigator) ?? navigator!,
          ),
        );
      },
      debugShowCheckedModeBanner: false,
      locale: Locale(
        resolveLocale(_settings.language, device, supportedLanguages),
      ),
      supportedLocales: [for (final l in supportedLanguages) Locale(l)],
      localizationsDelegates: const [
        AppLocalizations.delegate,
        ...GlobalMaterialLocalizations.delegates,
      ],
      theme: sandyTheme(Brightness.light),
      darkTheme: sandyTheme(Brightness.dark),
      themeMode: widget.themeMode,
      home: GeneralScreen(
        store: widget.store,
        settings: _settings,
        host: widget.host,
        onSend: widget.onSend,
        ports: widget.ports,
        onLanguage: (language) {
          setState(() => _settings.language = language);
          widget.store.saveSettings(_settings);
        },
      ),
    );
  }
}
