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
