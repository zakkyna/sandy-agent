# Phone transport assessment (T10a)

**24 December 2026**

## Question

Which existing transport can let a person direct Sandy from a phone while the work runs on their own computer, what would it cost to run, and what stays unavailable until infrastructure is approved?

## Answer

**Revise.** Use [iroh](https://github.com/n0-computer/iroh) instead of the WebRTC pair the plan names first, and go on to local T10b integration with it. Do not offer remote use yet. No phone ran any of this, no relay is approved and nobody has reviewed the choice.

Why iroh:

- A device is its public key. A host key carried in a QR invitation is enough for the phone to refuse any other computer. The computer can refuse any phone key it has not confirmed.
- The computer and the phone can run the same Rust link code.
- It needs no separate signaling service of our own design. Its relay both introduces the peers and carries traffic when no direct path exists.

Why not WebRTC first: the Flutter plugin does not expose a way to set the connection certificate. Pinning a phone would then need an extra proof layered on the connection, which is security protocol design that the project rules out.

This is a preference based on the desk check and one loopback experiment. WebRTC was not built or measured.

## Proposal

| Item | Proposal |
|---|---|
| Client | The same Flutter app. A thin Rust library of our own, called from Dart, holds the iroh endpoint. |
| Transport | iroh 1.7.0, QUIC with TLS 1.3. One bounded control stream and one transfer stream per connection. Public name publishing, address lookup and router port mapping off. |
| Pairing | The QR invitation carries the host key, a relay address when one is approved and a single-use expiring secret. The computer shows the phone's identity and the person confirms it. Not built. |
| Trust boundary | Phone app and computer host. Any relay or network in between is untrusted for content and authority. |
| Operating cap now | US$0. Relay disabled. Loopback only. |
| Cap to put to the owner | At most US$25 a month for relay service, with a traffic alarm and a written shutdown step. This figure is a suggestion, not an approval. |

Tradeoffs to accept: a project that releases often (1.5.0 on 19 November, 1.6.0 on 2 December, 1.7.0 on 10 December) and publishes patch releases only for its latest minor version, so Sandy must upgrade often. We would also own the Dart bridge.

The phone's iroh key is a byte string that the app loads into memory. Keep it in Keychain or Keystore at rest. Whether hardware-backed storage can hold this key type on the target phones was not checked.

## Observed facts

Machine: Apple M1 Pro, macOS 27.3.1, Rust 1.100.1, Flutter 3.50.3. The spike is in [`spikes/t10a`](../spikes/t10a), its own Cargo project that `scripts/check` does not build.

Two processes ran on this Mac: `t10a-host` and the test process acting as the phone. `lsof` showed the host holding one socket, UDP on `127.0.0.1`.

```sh
cd spikes/t10a
cargo test --release -- --nocapture --test-threads=1   # 5 passed
cargo clippy --release --all-targets -- -D warnings    # clean
```

| Behavior | Result |
|---|---|
| Unpaired phone key | Refused. No command was recorded. |
| Host key differing from the pinned one | Connection failed. |
| 64 MiB transfer | 64 KiB chunks, at most 8 unacknowledged. Each offset is acknowledged after the chunk is synced to disk. 3.6 to 12.1 s over five runs. |
| Stop during the transfer | Five Stops per run. Each receipt arrived before the upload finished. Worst delay in each of the five runs: 5.5, 7.8, 16.1, 17.3 and 59.3 ms. |
| Connection closed halfway through a chunk | Resumed at byte 6,553,600, the last verified offset. |
| Host process killed halfway through a chunk, then restarted | Resumed at byte 19,660,800. The final file matched the source byte for byte. |
| Command committed, reply lost, host restarted | The same command ID returned the same receipt twice. The receipt log did not change. |
| Host stopped while writing a receipt, then restarted | The torn record was dropped and never returned. The retried command got a complete receipt and later records stayed intact. |

Three checks were also run with the protection removed: the unpaired-phone, lost-reply and torn-receipt tests each failed, as they should.

Flutter side:

```sh
cargo build --release --lib
cd app && flutter pub get --offline
dart run bin/probe.dart "$PWD/../target/release/libt10a_spike.dylib"   # sandy_link_probe -> 0
```

Dart called the Rust library, which made a pinned iroh connection over loopback. `flutter build macos --debug` also succeeded for a minimal app holding the same Dart code. That app did not bundle or run the library, and its generated macOS folder was removed afterwards. To repeat the build, run `flutter create --platforms=macos .` in `app`, then `flutter build macos --debug`.

Phone builds compile. Neither has run on a device or in an app:

```sh
rustup target add aarch64-linux-android aarch64-apple-ios --toolchain 1.100.1
cargo ndk -t arm64-v8a build --locked --profile phone --lib
cargo build --locked --profile phone --lib --target aarch64-apple-ios
```

| Library | Bytes | With `gzip -9` |
|---|---|---|
| Android arm64, NDK 29.0.14206865 | 6,946,416 | 3,123,198 |
| iOS arm64 | 4,575,048 | 2,387,994 |
| macOS arm64 | 4,693,888 | 2,480,631 |

Licenses: package metadata for the 254 packages resolved for macOS shows permissive license expressions, apart from one package with none, taken to be the unpublished spike itself. This was not audited.

## Candidates

"Vendor" marks what a project or platform says about itself. None of it was verified on a device.

| | webrtc-rs + flutter_webrtc | iroh | TLS over an overlay the owner runs |
|---|---|---|---|
| Maintenance | Both active. webrtc 0.21.5 (22 December), pre-1.0. flutter_webrtc 1.8.0 (14 December). | Active. 1.7.0 (10 December). Official bindings 2.0.0 include Swift and Kotlin. Flutter is community only. | Tailscale 1.106.7 (16 December). Headscale 0.29.9 (22 December). |
| License | MIT or Apache-2.0. Plugin MIT. | MIT or Apache-2.0 | Tailscale repository BSD-3-Clause, Headscale BSD-3-Clause |
| Phone size | Android library archive 49.3 MB for all processor types, Apple framework archive 687 MB for all Apple slices. These are download sizes, not app growth. | About 7 MB for Android arm64 and 4.6 MB for iOS arm64 before compression, measured above. | A second app. Not measured. |
| Permissions | Network. The plugin's media features ask for camera and microphone if used. | Network. iOS local network prompt for same-Wi-Fi peers. macOS sandbox network entitlements. | Android and iOS VPN consent. Vendor (Android): one active VPN service per user or profile. |
| Background | Both phone systems limit it, see below. No transport changes that. | Same | The overlay may stay up, but Sandy's app is still suspended. |
| Finding each other | A signaling service we must run. Vendor: WebRTC does not define it. | Addresses in the invitation, or relay address. Optional public lookup, which we turn off. | Overlay address, which the phone must be given. |
| Carrier NAT | STUN, then TURN relay | Hole punching, then relay. Vendor: roughly 9 of 10 connections go direct. | Direct, then the overlay's relay |
| Signaling and relay operator | Whoever we appoint for both | Number 0 (public, or paid) or ourselves (`iroh-relay`) | Tailscale, or the owner with Headscale |
| Device identity from a QR code | Poor fit. Certificate setting is unimplemented in the plugin's Android and C++ code. | Good fit. Shown in the spike for keys configured in advance. | Possible with our own TLS keys inside the tunnel, so it adds a layer. |

The overlay route also conflicts with the plan's rule that the phone needs no server address, and it adds a second install and account or control server. It remains a reasonable private option for someone who already runs one. Vendor (Tailscale): the free Personal plan is for non-commercial use.

The community package `iroh_flutter` 1.7.0 was read but not built or adopted. Its Swift Package Manager path downloads a prebuilt framework from GitHub and its Android build adds a Maven repository hosted on GitHub. It also shows that iroh needs the Android application context passed to native code, which our bridge would have to do.

## Background limits on phones

- Vendor (Apple): the app is suspended shortly after it enters the background. It can request limited extra time.
- Vendor (Android): Doze suspends network access. On Android 15 a `dataSync` foreground service may run 6 hours in 24.

So a transfer must be expected to pause and resume by offset. Sandy cannot promise that a phone in a pocket receives an update. Timely notifications would likely need Apple and Google push services, which need accounts, an operator and their own privacy review. None exists.

## What an operator could see

- **iroh relay (vendor):** source and destination IP addresses, connection times and the amount relayed, plus which device keys are connected and paired. Not the content.
- **Direct connection:** each peer learns the other's IP addresses. Networks on the path see addresses, timing and volume.
- **Public lookup, if it were enabled:** device keys and relay or IP addresses would be published. Keep it off.
- **TURN and signaling (WebRTC):** addresses, timing and volume, and whatever the signaling service is given.
- **Tailscale (vendor):** device name, operating system, host name, IP address, public key, access times and connection logs. Not the content.

## Cost

Vendor figures read on 24 December 2026:

- iroh public relays: free, rate limited, no uptime guarantee, meant for development and testing.
- iroh Pro: US$19 a month, 100 GB egress included, then US$0.09 per GB, 5 MB/s rate limit. Whether the service can enforce a hard spending limit was not checked.
- Self-hosted `iroh-relay`: a public server with a DNS name. Its price and the person who patches it are undecided.
- Tailscale: Personal US$0 for up to 6 users. Headscale needs its own server.

## Assumptions

- Loopback timing says nothing about a mobile network. The Stop result shows only that bulk data did not hold back the control stream on this Mac.
- The relay path behaves like the direct path for the protocol. Not tested.
- Without a certificate setting, the WebRTC plugin's phone certificate cannot be pinned across connections.
- One relay region near the owner is enough for a first trial.

## Missing

- A named operator, payer, approved spend cap, retention rule, geographic boundary, abuse controls and shutdown procedure.
- Any relay. No relayed connection was tested.
- A physical Android phone (none attached). The known iPhone was offline.
- The bridge running inside an Android or iOS app. Both only compile so far.
- A carrier network, network switching, screen lock and resume.
- Pairing, key storage, revocation during a transfer, grant checks on resume beyond the one fixed allowed key, cancellation, and limits on connection count and rate.
- An independent review of pairing and transport. **Reviewer verdict: none yet.**

## What stays unavailable

Remote control from a phone, the off-site journey in U16 and U24, phone notifications and any claim that a named phone or network works. Local desktop use is unaffected. The spike is a throwaway experiment, not product code.

## Sources

Read on 24 December 2026. Documentation pages are unversioned.

| Source | Version, date | Commit |
|---|---|---|
| [webrtc-rs/webrtc](https://github.com/webrtc-rs/webrtc/releases/tag/v0.21.5) | 0.21.5, 22 December. Its README recommends 0.22.0-alpha.1, which crates.io did not list. | `3c777add0f01` |
| [flutter-webrtc](https://github.com/flutter-webrtc/flutter-webrtc/blob/v1.8.0/CHANGELOG.md) | 1.8.0, 14 December. `certificates` marked FIXME in `MethodCallHandlerImpl.java` and `flutter_webrtc_base.cc` (read on `main`). | `5c2122561ceb` |
| [iroh](https://github.com/n0-computer/iroh/releases/tag/v1.7.0) | 1.7.0, 10 December | `21eba9a79aac` |
| [iroh-ffi](https://github.com/n0-computer/iroh-ffi/releases/tag/v2.0.0) | 2.0.0, 21 December | `ea9c213ac66d` |
| [iroh_dart](https://github.com/snowpinelabs/iroh_dart) | `iroh_flutter` 1.7.0, 17 December | `95515e83c7b9` (`main`) |
| [Tailscale](https://github.com/tailscale/tailscale/releases/tag/v1.106.7) | 1.106.7, 16 December | `d2641f8fb862` |
| [Headscale](https://github.com/juanfont/headscale/releases/tag/v0.29.9) | 0.29.9, 22 December | `22e4ee9a40b2` |
| iroh [relays](https://docs.iroh.computer/concepts/relays), [FAQ](https://docs.iroh.computer/about/faq), [privacy](https://docs.iroh.computer/concepts/security-privacy), [release policy](https://docs.iroh.computer/about/release-policy), [pricing](https://www.iroh.computer/pricing) | | |
| [WebRTC signaling](https://webrtc.org/getting-started/peer-connections) | | |
| Tailscale [pricing](https://tailscale.com/pricing), [privacy policy](https://tailscale.com/privacy-policy) | | |
| Apple [local network privacy](https://developer.apple.com/documentation/technotes/tn3179-understanding-local-network-privacy), [background time](https://developer.apple.com/documentation/uikit/extending-your-app-s-background-execution-time) | | |
| Android [Doze](https://developer.android.com/training/monitoring-device-state/doze-standby), [service timeouts](https://developer.android.com/develop/background-work/services/fgs/timeout), [VPN](https://developer.android.com/develop/connectivity/vpn) | | |

## T10b host trial, 27 December 2026

**Decision — keep remote use off.** A separate Rust test process can now act as a phone on the same computer as the real host. A normal build refuses both phone commands and has no iroh listener. The optional `phone-loopback` build binds only to 127.0.0.1. No relay, public address lookup, port mapping or paid service is configured.

The computer reads `GetPhones` and changes the list through `ControlPhones`. The [wire examples](../protocol/fixtures/phone-exchanges.json) show each press. An invitation lasts five minutes. The first attempt consumes it. Only the computer can confirm the particular waiting device after comparing the four digits. The second check expires in two minutes. A device that sends a command while waiting is disconnected.

The trial grants the owner's General chat only. The paired connection checks the current public key, grant ID and live connection on every request. It delegates chat, search of earlier requests, files, messages, work control, question answers and receipts to the same workspace transactions as the computer. It refuses account control, pairing, deletion, settings and other operations. An in-progress sign-in address stays on the computer.

Trial identity and grants live in an owner-only file in a private directory outside the chat backup. A host restart keeps confirmed phones. Restoring a chat requires pairing again. The same computer keeps its address so a phone that contacts it again can learn it was removed. With no invitation or active grant, the listener closes at the next idle check. An offline phone may therefore keep old copies, including until the next time the computer opens the listener.

On this Mac, the normal-build tests covered the example messages, malformed requests and refusal with the feature off. The opt-in tests used a synthetic workspace, separate host processes and a local iroh peer. One clock test and eight connection tests passed. The tests checked wrong or reused invitations, the matching number, refusal, a second phone using the first phone's ID, a lost reply across process death, a 1 MiB upload interrupted inside a chunk, Stop before that chunk finished, resume at the verified offset, access removal on a live connection and after restore. When the owner paired a removed phone again, only the new grant worked. Restoring an earlier chat then blocked both grants. With a prepared brain the phone opened both versions of a file it asked to revise and declined a search. These trials used no live model or outside service.

```sh
cargo test --locked -p sandy-host --test phone
cargo test --locked -p sandy-host --features phone-loopback --lib --test phone -- phones:: linked:: --test-threads=2
```

Still unverified are the phone app and its erasure of managed copies, protected platform key storage, camera and screen-reader use, physical devices, Wi-Fi and mobile data, relay operation and independent review. A private test file cannot establish that platform storage is suitable for release.

## T10b Flutter client trial, 27 December 2026

**Remote use stays off.** The [local views](../app/lib/phone_trial.dart) require a test to supply the connection. Neither is available from the normal app. The [phone client](../app/lib/phone.dart) uses Sandy’s General screen, drafts and outbox. The computer still owns the work. The grant and outstanding receipt checks live in memory for this trial only. No new key or work database is stored.

The owner sees the access scope and four digits before confirming the specific waiting phone. An expired or replaced request cannot inherit that press. A returning phone checks the computer and grant, then asks for General again. A disconnected phone keeps the draft and shows the last contact time. An offline approval never enters the outbox. After losing a reply the client checks the original command’s receipt. Stop stays unconfirmed until a matching receipt arrives. It can travel while a file chunk is outstanding.

When the simulated connection reports removal, the trial closes the entire chat, including open dialogs, blocks late writes and deletes only Sandy’s private trial directory. The same check runs on the next contact after offline removal. A changed workspace generation also clears the profile. A phone that cannot reach the computer may still hold copies. User exports are outside this directory.

The phone can read schedules and saved ways in General and in their lists. The controls stay on the computer. Both the Flutter client and the host refuse changes from a phone.

All 84 tests in the five suites below passed, including 23 [phone tests](../app/test/phone_test.dart). The runner used cached dependencies, temporary files, recorded examples and an in-memory peer. Formatting and static analysis passed for the ten changed Dart files. The pairing, confirmation, disconnected chat, schedules and saved ways views were inspected at 360 × 780 in Indonesian with the light theme and English with the dark theme and 130% text. The computer still showed the controls at 900 × 1050.

```sh
cd app
flutter gen-l10n
flutter test --no-pub --concurrency=1 test/phone_test.dart test/protocol_test.dart test/wire_test.dart test/outbox_test.dart test/language_test.dart
```

## T10b Flutter to Rust loopback, 27 December 2026

**One integration test passed across both implementations.** The [Flutter test](../app/test/phone_loopback.dart) controls the computer through its private Unix socket. A [test-only Rust peer](../crates/host/tests/phone.rs) forwards the phone’s frames from standard input to a real iroh connection on 127.0.0.1. It takes the destination from the disposable computer’s invitation and keeps the phone identity in memory. The test compares the digits and approves the named phone before any chat request.

The 360 × 780 General screen showed the computer’s first request. The test typed “Add a pear to the list” and pressed Send. It discarded the successful reply, restarted the host, then pressed Reconnect. The next two phone requests were `GetChat` and `GetReceipt`. Both clients saw the same two message IDs and the receipt identified the second. The phone read “Apple” from version 1 and “Apple, pear” from version 2. Prepared steps produced both files. The revision was submitted once.

Removing access through the computer closed the live connection with code 1. The phone cleared its trial directory and replaced General with the removal notice. The same Rust test binary passed its ten standalone tests. The standard Rust run skips the helper because it requires Flutter to drive its input.

From the repository root with cached dependencies and generated Flutter translations, run the two commands below. The first selects the exact Rust test executable from Cargo’s build output.

```sh
phone_test=$(
  CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=2 \
    cargo test --locked --offline -p sandy-host --features phone-loopback \
      --test phone --no-run --message-format=json-render-diagnostics |
  python3 -c 'import json, sys
[exe] = [r["executable"] for r in map(json.loads, sys.stdin)
         if r["reason"] == "compiler-artifact" and r["target"]["name"] == "phone" and r.get("executable")]
print(exe)'
)
(cd app && flutter test --no-pub --dart-define="SANDY_PHONE_TEST=$phone_test" test/phone_loopback.dart)
```

This bridge exists only in the test. Remote use stays off. The trial did not restart the phone, run a live model, exercise a native viewer or use a physical device. A mobile bridge, protected key storage, scanning, device cleanup, mobile data, relay operation and independent review remain open.
