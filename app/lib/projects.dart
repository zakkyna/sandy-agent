/// What AI programs made together: the card where the person opens it and
/// decides, and the page that says which AI does what.
library;

import 'dart:async';

import 'package:material_ui/material_ui.dart';

import 'choice.dart' show assistantName;
import 'client.dart';
import 'l10n/app_localizations.dart';
import 'question.dart' show questionButtonStyle;
import 'result.dart' show Paper;
import 'theme.dart';

typedef ControlProjects = void Function(
  Project project,
  ProjectControl control,
);

String roleName(AppLocalizations t, Role role) => switch (role) {
  Role.write => t.roleWrite,
  Role.check => t.roleCheck,
  Role.test => t.roleTest,
  Role.pictures => t.rolePictures,
};

String _projectError(AppLocalizations t, ProjectProblem problem) =>
    switch (problem) {
      ProjectProblem.changed => t.projectChanged,
      ProjectProblem.folder => t.projectFolder,
      ProjectProblem.tooBig => t.projectTooBig,
      ProjectProblem.busy => t.projectBusy,
      ProjectProblem.lost => t.answerNotSaved,
    };

/// The words for a folder that could not be taken, for the bar at the bottom.
String projectError(AppLocalizations t, ProjectProblem problem) =>
    _projectError(t, problem);

class ProjectCard extends StatefulWidget {
  const ProjectCard({
    super.key,
    required this.project,
    this.onControl,
    this.resting = false,
    this.working = false,
    this.problem,
  });
  final Project project;

  /// Null away from the computer: it is only looked at there.
  final ControlProjects? onControl;

  /// A press is on its way.
  final bool resting;

  /// An AI is still at it. It can be looked at, and decided on afterwards.
  final bool working;
  final ProjectProblem? problem;

  @override
  State<ProjectCard> createState() => _ProjectCardState();
}

class _ProjectCardState extends State<ProjectCard> {
  bool _files = false;

  Future<void> _drop() async {
    final yes = await showDialog<bool>(
      context: context,
      builder: (context) {
        final t = AppLocalizations.of(context);
        return AlertDialog(
          title: Text(t.projectDropAsk(widget.project.name)),
          actions: [
            TextButton(
              onPressed: () => Navigator.of(context).pop(false),
              child: Text(t.projectDropNo),
            ),
            FilledButton(
              key: const Key('project-drop'),
              onPressed: () => Navigator.of(context).pop(true),
              child: Text(t.projectDrop),
            ),
          ],
        );
      },
    );
    if (yes ?? false) {
      widget.onControl?.call(widget.project, ProjectControl.cancel);
    }
  }

  @override
  Widget build(BuildContext context) {
    final t = AppLocalizations.of(context), c = SandyColors.of(context);
    final text = Theme.of(context).textTheme;
    final project = widget.project, control = widget.onControl;
    final small = text.bodyMedium!.copyWith(color: c.ink2);
    final ready = project.state == ProjectState.ready;
    final own = project.folder;
    VoidCallback? press(ProjectControl what) =>
        widget.resting ? null : () => control!(project, what);
    final by = [
      for (final role in Role.values)
        if ({
              for (final one in project.doneBy)
                if (one.role == role) assistantName(one.by),
            }
            case final names when names.isNotEmpty)
          switch (role) {
            Role.write => t.projectWrittenBy(names.join(', ')),
            Role.check => t.projectCheckedBy(names.join(', ')),
            Role.test => t.projectTestedBy(names.join(', ')),
            Role.pictures => t.projectPicturesBy(names.join(', ')),
          },
    ];
    final opening = project.door == ProjectDoor.opening;
    final buttons = [
      if (control != null && project.door != null)
        FilledButton.icon(
          key: Key('project-open-${project.projectId}'),
          onPressed: opening ? null : press(ProjectControl.open),
          icon: const Icon(Icons.play_arrow_rounded, size: 20),
          label: Text(opening ? t.projectOpening : t.projectOpen),
        ),
      if (control != null && ready && !widget.working) ...[
        TextButton(
          style: questionButtonStyle(context).copyWith(
            minimumSize: const WidgetStatePropertyAll(Size(64, 40)),
            padding: const WidgetStatePropertyAll(
              EdgeInsets.symmetric(horizontal: 16, vertical: 8),
            ),
          ),
          key: Key('project-accept-${project.projectId}'),
          onPressed: press(ProjectControl.accept),
          child: Text(own == null ? t.projectSave : t.projectAccept),
        ),
        TextButton(
          key: Key('project-cancel-${project.projectId}'),
          onPressed: widget.resting ? null : _drop,
          child: Text(t.projectCancel),
        ),
      ],
      if (control != null && project.door == ProjectDoor.open)
        TextButton(
          key: Key('project-close-${project.projectId}'),
          onPressed: press(ProjectControl.close),
          child: Text(t.projectClose),
        ),
    ];
    final wrong = widget.problem != null
        ? _projectError(t, widget.problem!)
        : project.door == ProjectDoor.failed
        ? t.projectNotOpened
        : null;
    return Paper([
      Material(
        color: c.raised,
        child: Padding(
          padding: const EdgeInsets.fromLTRB(20, 16, 20, 16),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              Semantics(
                header: true,
                child: Text(project.name, style: text.titleMedium),
              ),
              if (by.isNotEmpty) ...[
                const SizedBox(height: 4),
                Text(by.join(' · '), style: small),
              ],
              if (project.state == ProjectState.accepted && own != null)
                Padding(
                  padding: const EdgeInsets.only(top: 8),
                  child: Text(t.projectSaved(own), style: small),
                ),
              if (project.state == ProjectState.cancelled)
                Padding(
                  padding: const EdgeInsets.only(top: 8),
                  child: Text(t.projectCancelled, style: small),
                ),
              if (ready && project.changed > 0)
                Align(
                  alignment: AlignmentDirectional.centerStart,
                  child: TextButton.icon(
                    key: Key('project-files-${project.projectId}'),
                    style: TextButton.styleFrom(
                      foregroundColor: c.ink2,
                      padding: const EdgeInsetsDirectional.only(end: 8),
                    ),
                    onPressed: () => setState(() => _files = !_files),
                    iconAlignment: IconAlignment.end,
                    icon: Icon(
                      _files ? Icons.expand_less : Icons.expand_more,
                      size: 20,
                    ),
                    label: Text(
                      own == null
                          ? t.projectFiles(project.changed)
                          : t.projectChanges(project.changed),
                    ),
                  ),
                ),
              if (ready && _files) ...[
                for (final file in project.files)
                  Padding(
                    padding: const EdgeInsets.only(bottom: 4),
                    child: Text(
                      own == null
                          ? file.path
                          : '${switch (file.change) {
                              Change.added => '+',
                              Change.changed => '~',
                              Change.removed => '−',
                            }} ${file.path}',
                      semanticsLabel: own == null
                          ? null
                          : '${file.path}, ${switch (file.change) {
                              Change.added => t.projectAdded,
                              Change.changed => t.projectEdited,
                              Change.removed => t.projectRemoved,
                            }}',
                      style: text.bodySmall!.copyWith(
                        fontFamily: monoFamily,
                        color: file.change == Change.removed ? c.error : c.ink2,
                      ),
                    ),
                  ),
                if (project.changed > project.files.length)
                  Text(
                    t.projectMore(project.changed - project.files.length),
                    style: text.bodySmall!.copyWith(color: c.muted),
                  ),
              ],
              if (buttons.isNotEmpty) ...[
                const SizedBox(height: 12),
                Wrap(spacing: 8, runSpacing: 8, children: buttons),
              ],
              if (ready && own != null)
                Padding(
                  padding: const EdgeInsets.only(top: 8),
                  child: Text(
                    t.projectUntouched,
                    style: text.bodySmall!.copyWith(color: c.muted),
                  ),
                ),
              if (wrong != null)
                Padding(
                  padding: const EdgeInsets.only(top: 8),
                  child: Semantics(
                    liveRegion: true,
                    child: Text(
                      wrong,
                      style: text.bodyMedium!.copyWith(color: c.attention),
                    ),
                  ),
                ),
            ],
          ),
        ),
      ),
    ]);
  }
}

/// Which AI does what. The first of a row works, the next one steps in.
class RolesPage extends StatefulWidget {
  const RolesPage({
    super.key,
    required this.roles,
    required this.onSave,
    required this.onDone,
  });
  final List<RoleOrder> roles;

  /// Whether the program took it.
  final Future<bool> Function(List<RoleOrder> roles) onSave;
  final VoidCallback onDone;

  @override
  State<RolesPage> createState() => _RolesPageState();
}

class _RolesPageState extends State<RolesPage> {
  late final _roles = [
    for (final (:role, :order) in widget.roles) (role: role, order: [...order]),
  ];
  bool _failed = false;

  /// What is changed is kept at once.
  Future<void> _move(RoleOrder of, int from, int to) async {
    if (from == to) return;
    setState(() => of.order.insert(to, of.order.removeAt(from)));
    final kept = await widget.onSave(_roles);
    if (mounted) setState(() => _failed = !kept);
  }

  @override
  Widget build(BuildContext context) {
    final t = AppLocalizations.of(context), c = SandyColors.of(context);
    final text = Theme.of(context).textTheme;
    final high = MediaQuery.textScalerOf(context).scale(24) + 20;
    Widget one(RoleOrder of, int at) {
      final it = of.order[at];
      final first = at == 0;
      final name = assistantName(it);
      return Padding(
        key: ValueKey(it),
        padding: const EdgeInsetsDirectional.only(end: 8),
        child: ReorderableDragStartListener(
          index: at,
          child: MouseRegion(
            cursor: SystemMouseCursors.grab,
            child: Material(
              color: first ? c.accent : c.docket,
              borderRadius: BorderRadius.circular(8),
              child: InkWell(
                key: Key('role-${of.role.name}-${it.name}'),
                borderRadius: BorderRadius.circular(8),
                onTap: () => unawaited(_move(of, at, 0)),
                child: Padding(
                  padding: const EdgeInsets.symmetric(horizontal: 12),
                  child: Center(
                    child: Text(
                      '${at + 1}  $name',
                      style: text.labelLarge!.copyWith(
                        color: first ? c.onAccent : c.ink2,
                      ),
                    ),
                  ),
                ),
              ),
            ),
          ),
        ),
      );
    }

    return SingleChildScrollView(
      key: const Key('roles'),
      child: Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Semantics(
            header: true,
            child: Text(t.rolesTitle, style: text.headlineSmall),
          ),
          const SizedBox(height: 8),
          Text(t.rolesHelp, style: text.bodyLarge!.copyWith(color: c.ink2)),
          for (final of in _roles) ...[
            const SizedBox(height: 20),
            Text(roleName(t, of.role), style: text.titleSmall),
            const SizedBox(height: 8),
            SizedBox(
              height: high,
              child: ReorderableListView(
                scrollDirection: Axis.horizontal,
                buildDefaultDragHandles: false,
                proxyDecorator: (child, _, _) =>
                    Material(color: Colors.transparent, child: child),
                onReorderItem: (from, to) => unawaited(_move(of, from, to)),
                children: [
                  for (var at = 0; at < of.order.length; at++) one(of, at),
                ],
              ),
            ),
          ],
          if (_failed)
            Padding(
              padding: const EdgeInsets.only(top: 12),
              child: Text(
                t.aiFailed,
                style: text.bodySmall!.copyWith(color: c.error),
              ),
            ),
          const SizedBox(height: 24),
          FilledButton(
            key: const Key('roles-done'),
            onPressed: widget.onDone,
            child: Text(t.rolesDone),
          ),
        ],
      ),
    );
  }
}
