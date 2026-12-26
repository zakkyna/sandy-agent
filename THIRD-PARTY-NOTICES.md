# Third-party notices

| Direct dependency | Version | License | Source |
|---|---|---|---|
| core-foundation-sys (macOS only) | 0.8.7 | MIT OR Apache-2.0 | https://github.com/servo/core-foundation-rs |
| getrandom | 0.4.4 | MIT OR Apache-2.0 | https://github.com/rust-random/getrandom |
| hayro | 0.10.0 | MIT OR Apache-2.0 | https://github.com/LaurenzV/hayro |
| hayro-interpret | 0.10.0 | MIT OR Apache-2.0 | https://github.com/LaurenzV/hayro |
| nix | 0.32.0 | MIT | https://github.com/nix-rust/nix |
| quick-xml | 0.43.0 | MIT | https://github.com/tafia/quick-xml |
| ring | 0.17.14 | Apache-2.0 AND ISC | https://github.com/briansmith/ring |
| rusqlite | 0.44.0 | MIT | https://github.com/rusqlite/rusqlite |
| rustls | 0.23 | Apache-2.0 OR ISC OR MIT | https://github.com/rustls/rustls |
| rustls-native-certs | 0.8 | Apache-2.0 OR ISC OR MIT | https://github.com/rustls/rustls-native-certs |
| serde | 1.0.230 | MIT OR Apache-2.0 | https://github.com/serde-rs/serde |
| serde_json | 1.0.157 | MIT OR Apache-2.0 | https://github.com/serde-rs/json |
| sha2 | 0.11.3 | MIT OR Apache-2.0 | https://github.com/RustCrypto/hashes |
| signal-hook | 0.4.6 | MIT OR Apache-2.0 | https://github.com/vorner/signal-hook |
| tempfile | 3.27.0 | MIT OR Apache-2.0 | https://github.com/Stebalien/tempfile |
| unicode-ident | 1.0.27 | (MIT OR Apache-2.0) AND Unicode-3.0 | https://github.com/dtolnay/unicode-ident |
| zip | 9.10.1 | MIT | https://github.com/zip-rs/zip2 |

**App.** Flutter 3.50.3 (BSD-3-Clause), `material_ui`, `path_provider`, `file_selector`, `crypto` and `intl` (BSD-3-Clause), all from the Flutter and Dart teams. `app/pubspec.lock` records the exact versions.

**App fonts.** [Atkinson Hyperlegible Next](https://github.com/googlefonts/atkinson-hyperlegible-next) at commit 7925f50f and [Atkinson Hyperlegible Mono](https://github.com/googlefonts/atkinson-hyperlegible-next-mono) at commit 154d5036, SIL Open Font License 1.1. The license texts are in `app/assets/fonts` and appear on the app's license page.

Release builds need the full list of transitive dependencies and their applicable notices.

## Code translated from other projects

**pi**, `repairJson` in `packages/ai/src/utils/json-parse.ts` at commit f925ebc1f8d8ed718a105937e4647ceff3642ac2 of https://github.com/badlogic/pi-mono, translated into Rust in `crates/host/src/brains/mend.rs`.

MIT License

Copyright (c) 2026 Earendil Inc.

Permission is hereby granted, free of charge, to any person obtaining a copy of this software and associated documentation files (the "Software"), to deal in the Software without restriction, including without limitation the rights to use, copy, modify, merge, publish, distribute, sublicense, and/or sell copies of the Software, and to permit persons to whom the Software is furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.

**opencode**, two recorded exchanges with OpenRouter, copied unchanged into `crates/host/tests/fixtures/openrouter-responses/` for tests only: `continues-a-tool-call.json` (commit 7d1900c27b1e838970d1c8360990ef7bde981236) and `streams-text.json` (commit dd35fbc2f4ca94dd4ff564a74ae2fb888bf64d8f) from `packages/ai/test/fixtures/recordings/openrouter-responses/` of https://github.com/sst/opencode.

MIT License

Copyright (c) 2025 opencode

Permission is hereby granted, free of charge, to any person obtaining a copy of this software and associated documentation files (the "Software"), to deal in the Software without restriction, including without limitation the rights to use, copy, modify, merge, publish, distribute, sublicense, and/or sell copies of the Software, and to permit persons to whom the Software is furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.
