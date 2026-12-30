part of 'client.dart';

/// A kind of work that Sandy hands to an AI program.
enum Role { write, check, test, pictures }

/// Who does it: the first one is asked first, the next stands in.
typedef RoleOrder = ({Role role, List<Assistant> order});

enum ProjectState { idle, working, ready, accepted, cancelled }

/// Whether it is started and can be looked at. Null when there is nothing to
/// open.
enum ProjectDoor { closed, opening, open, failed }

enum Change { added, changed, removed }

/// Why the person's folder was left as it was. [lost]: nobody answered.
enum ProjectProblem { changed, folder, tooBig, busy, lost }

/// Something bigger that AI programs work on, in a copy.
class Project {
  const Project(
    this.projectId,
    this.name,
    this.state, {
    this.workId,
    this.folder,
    this.files = const [],
    this.changed = 0,
    this.doneBy = const [],
    this.door,
  });
  final String projectId, name;

  /// The request that worked on it last. Null for a folder that was only added.
  final String? workId;
  final ProjectState state;

  /// The person's own folder. Null for a new project that was never saved.
  final String? folder;

  /// What saving it would change, of a long list the first ones.
  final List<({String path, Change change})> files;
  final int changed;
  final List<({Role role, Assistant by})> doneBy;
  final ProjectDoor? door;
}

enum ProjectControl { add, accept, cancel, open, close }

Map<String, Object?> controlProject(
  ProjectControl control, {
  required String authorityGeneration,

  /// Named with everything but [ProjectControl.add].
  String? projectId,

  /// The one to work on, or where a new project is saved.
  String? folder,
}) => {
  'protocol': {'major': 1, 'minor': 0},
  'operation': 'ControlProject',
  'authorityGeneration': authorityGeneration,
  'control': control.name,
  'projectId': ?projectId,
  'folder': ?folder,
};

/// Divides the work as the person says.
Map<String, Object?> controlRoles(
  List<RoleOrder> roles, {
  required String authorityGeneration,
}) => {
  'protocol': {'major': 1, 'minor': 0},
  'operation': 'ControlBrain',
  'authorityGeneration': authorityGeneration,
  'control': 'roles',
  'roles': [
    for (final (:role, :order) in roles)
      {
        'role': role.name,
        'order': [for (final one in order) one.name],
      },
  ],
};

class ProjectsReply extends HostReply {
  const ProjectsReply(this.projects, [this.problem]);
  final List<Project> projects;
  final ProjectProblem? problem;
  @override
  bool get operationEnabled => true;
}

/// A role or an AI that this app does not know is left out.
List<RoleOrder> _roles(Object? roles) => [
  for (final one in _as<List<Object?>?>(roles) ?? const [])
    if (_as<Map<Object?, Object?>>(one) case final one)
      if (Role.values.asNameMap()[one['role']] case final role?)
        (
          role: role,
          order: [
            for (final name in _as<List<Object?>>(one['order']))
              ?Assistant.values.asNameMap()[name],
          ],
        ),
];

List<Project> _projects(Object? projects) => [
  for (final one in _as<List<Object?>?>(projects) ?? const [])
    ?_project(_as<Map<Object?, Object?>>(one)),
];

Project? _project(Map<Object?, Object?> json) {
  final state = ProjectState.values.asNameMap()[json['state']];
  if (state == null) return null;
  return Project(
    _as<String>(json['projectId']),
    _as<String>(json['name']),
    state,
    workId: _as<String?>(json['workId']),
    folder: _as<String?>(json['folder']),
    files: [
      for (final file in _as<List<Object?>?>(json['files']) ?? const [])
        if (_as<Map<Object?, Object?>>(file) case final file)
          if (Change.values.asNameMap()[file['change']] case final change?)
            (path: _as<String>(file['path']), change: change),
    ],
    changed: _as<int>(json['changed']),
    doneBy: [
      for (final one in _as<List<Object?>?>(json['doneBy']) ?? const [])
        if (_as<Map<Object?, Object?>>(one) case final one)
          if ((
                Role.values.asNameMap()[one['role']],
                Assistant.values.asNameMap()[one['by']],
              )
              case (final role?, final by?))
            (role: role, by: by),
    ],
    door: ProjectDoor.values.asNameMap()[json['door']],
  );
}

ProjectProblem? _projectProblem(Object? problem) => switch (problem) {
  null => null,
  'changed' => ProjectProblem.changed,
  'too_big' => ProjectProblem.tooBig,
  'busy' => ProjectProblem.busy,
  _ => ProjectProblem.folder,
};
