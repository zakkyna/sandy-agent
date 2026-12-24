import 'package:flutter/widgets.dart';

import 'probe.dart';

/// Compile check only: this app does not bundle the library.
void main() {
  const path = String.fromEnvironment('T10A_LIB');
  final text = path.isEmpty ? 'no library' : 'probe ${probeLink(path)}';
  runApp(Center(child: Text(text, textDirection: TextDirection.ltr)));
}
