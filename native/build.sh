#!/bin/sh
# usage: native/build.sh <folder>   Puts sandy-reader and sandy-maker into that
# folder, where sandy-host looks for them: beside its own program.
set -eu
for name in reader maker; do
  env -i HOME="$HOME" PATH=/usr/bin:/bin xcrun swiftc -O -target "$(uname -m)-apple-macos12.0" \
    -o "$1/sandy-$name" "$(dirname "$0")/$name.swift"
done
