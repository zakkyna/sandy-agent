#!/bin/sh
# usage: native/build.sh <folder>   Puts sandy-reader into that folder, where
# sandy-host looks for it: beside its own program.
set -eu
env -i HOME="$HOME" PATH=/usr/bin:/bin xcrun swiftc -O -target "$(uname -m)-apple-macos12.0" \
  -o "$1/sandy-reader" "$(dirname "$0")/reader.swift"
