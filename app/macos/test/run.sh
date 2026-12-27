#!/usr/bin/env bash
# Tries SandyMac.swift on this Mac: no app, no window, no permission asked.
# Flutter has to have built for macOS once, for its framework.
set -euo pipefail
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# A direct swiftc build alone misses broken target and resource references.
xcodebuild -list -project "$here/../Runner.xcodeproj" -disableAutomaticPackageResolution >/dev/null
sdk="$(dirname "$(dirname "$(command -v flutter)")")"
frameworks="$sdk/bin/cache/artifacts/engine/darwin-x64/FlutterMacOS.xcframework/macos-arm64_x86_64"
out="$(mktemp -d)"
trap 'rm -rf "$out"' EXIT
swiftc -o "$out/mac_test" -F "$frameworks" -framework FlutterMacOS \
  -Xlinker -rpath -Xlinker "$frameworks" \
  "$here/../Runner/SandyMac.swift" "$here/../Runner/VoiceNote.swift" "$here/main.swift"
"$out/mac_test" "$@"
