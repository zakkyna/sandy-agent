import 'dart:io';

import 'package:t10a_app/probe.dart';

void main(List<String> args) {
  final result = probeLink(args.single);
  stdout.writeln('sandy_link_probe -> $result');
  exitCode = result;
}
