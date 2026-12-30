# Pilot readiness

**27 December 2026 · Hold both pilots.** No one outside development has tried Sandy. All observations below are development checks using synthetic inputs. On one test Mac, a draft and a stopped request survived a restart. We could not demonstrate an unaided, useful first answer without an account. No live AI quality, phone, server or installed-agent combination qualifies for a pilot. No release or deployment is authorized by this assessment.

[Acceptance criteria](../docs/superpowers/plans/2026-12-23-sandy-agent-m5.md) · [Unseen exam](../SANDY-AGENT.md#9-the-exam) · [Agent implementation and acceptance](../docs/superpowers/plans/2026-12-27-sandy-agent-orchestration.md)

## T21a · Draft-only assessment, 27 December 2026

**Hold the first-use claim.** This is an assessment of drafting only, on one Apple silicon Mac with macOS 27.3.1. The frozen trial build also includes code outside that scope. The user interface was checked in Indonesian and English. There was no connected model, account or paid route.

| Check | Result | Reproduction and observed evidence |
|---|---|---|
| Package | Pass on this Mac | Owner. At `c626670`, run `./scripts/package --trial`, verify the disk image and compare its mounted contents with the app. See the build record below. |
| Draft while disconnected | Pass on this Mac | Fault. Start in Indonesian. Type a fictional meeting change from 09.00 to 10.30 with Rp75.000. Switch to English, submit while disconnected, then stop and reopen. The text, price, time, choice of language and stopped state survived. |
| Useful answer with no setup | Fail on this configuration | Use U19. Run the [two synthetic messages](../scripts/exam_cases.json) against the packaged host, three times each. All six reached `needs_review` with `needs_brain`. No first answer or file. The user needs an eligible connection. |
| Quality and ease of use | Unverified | Owner. No independent unseen exam, unaided first-time participants, return visits, or paired comparison against their easiest alternative. A pass on an interface check cannot answer these questions. |

## T21b · Expanded assessment, 27 December 2026

**Hold the expanded pilot.** The interactive build was `add1daa` on the same Mac. Language, account and cost conditions are the same. Repeating the two synthetic prompts yielded the same six blocked outcomes. Each run used a new workspace. The recovery build `8f3184b` also blocked all six requests in the packaged host. None received an exam grade.

| Check | Result | Reproduction and limits |
|---|---|---|
| Revision and continuity | Pass for the observed upgrade | Fault. In the first app leave an unsent draft with Indonesian and English text, an accent, emoji, Rp75.000 and 10.30 WIB. Quit. Open the expanded app against the same isolated profile. Check the draft and stopped job before and after switching languages. Both survived the intermediate build `0482ddb` and `add1daa`. |
| AI Agents before connection | Fail in the intermediate build, pass for service inspection at `add1daa` | Owner. Open the menu with no connected account. It was absent at `0482ddb`. At `add1daa`, OpenRouter alone was offered. Selecting it revealed the recipient and connection facts. A separate button would start browser sign-in. Return without sending the draft. Automated checks cover a withdrawn option and an unknown allowance. |
| Long conversations | Pass for bounded input only | Owner and Fault. Run `cargo test --locked -p sandy-host --test agent`. The history sent for a step is bounded and an oversized request can be retried with less history. There is no evidence here of unlimited recall or successful continuity across installed agents. |
| Review and spending | Pass for scripted cases only | Use U08 and Owner U13. Run the `brain_openrouter`, `brain_adapter` and `review` host tests. The fixtures cover limits and a second reader. [Review evidence](review-quality.md) leaves real subscriptions, balances and quality improvement open. |
| Tool setup | Pass for restricted fixtures only | Owner U37, U40 and Misuse. Run `cargo test --locked -p sandy-host --test approved_tool`, `cargo test --locked -p sandy-host --lib approved_tool_harness` and Flutter `test/tool_setup_test.dart`. The [controlled setup study](m3-private-tools.md) does not qualify arbitrary downloaded packages, recurring purchases or unattended installation. |
| Delivery and recovery | Pass for simulation only | Fault U04. Run the `simulated_send`, `restart` and `restore` host tests. [Recovery evidence](m4-recovery.md) distinguishes a lost receipt from success. External delivery remains unverified. |

Owner. A separate test on `add1daa` repeated `yes_covers_only_the_new_preview` with a workspace reopen before approval and another after processing. The edited text and attachment survived. An old approval failed. Two simultaneous approvals of the edited text and a replay produced one simulated receipt for the new preview. Nothing was sent externally.

Both unseen sets are **unscored**. Do not record zero out of 14. Each decision requires its own unopened set of 14 requests, seven per language, including three from the owner. An independent writer prepares the inputs and expected results. A different grader from the builder opens each output. At least 11 requests must pass on two of three runs, with no zero-tolerance failure in any run. Repeated developer examples do not qualify. Independently measure setup, manual actions, cost, time to a usable revision and correctness against an alternative the participant already uses.

## T18 · English and Indonesian

L1 to L7 are the numbers of the [release checks](../docs/localization.md#release-checks). The origin of each check follows [real cases](../docs/real-cases.md).

| Check | Origin | Evidence on the expanded build | Status |
|---|---|---|---|
| L1 · Locale | Use U16 and U31, Fault for the stop | Launch, change language, stop, restart and retain the draft. `test/language_test.dart` also exercises aliases and fallback. | Partial |
| L2 · Messages | Use U16 | Generate both catalogs. Compare keys, actual argument names and available declared types. Render counts 0, 1, 2 and 27 in both languages. | Passed for these checks |
| L3 · Two devices | Owner U25, Fault U04 for the reconnection | A test client and host exchanged a revision and reconnected. No independent pair of phones with different locales. | Unverified |
| L4 · Formatting | Use U16 | Amount and time survived the observed switches. Full time-zone, currency and ambiguous-input coverage is outstanding. | Partial |
| L5 · Accessibility | Use U17 | Inspect `test/unavailable_test.dart` and render the pre-connection menu at width 320 and text scale 2. No overflow in the observed widget. The desktop accessibility inspection exposed limited controls. Screen-reader use and full keyboard coverage remain unverified. | Partial |
| L6 · Failure | Fault, a provider that goes away | In `test/unavailable_test.dart`, withdraw a provider while its menu is open. The stale selection cannot initiate sign-in. Check refused and unknown states in `test/protocol_test.dart`. | Partial |
| L7 · Human review | Owner | No fluent independent reviewer, six-flow observation or timed comparison between languages. | Unverified |

Use U36. There is also no observed comparison by a regular user of the [reference chat applications](composer-readiness.md#reference-app-inventory). The interface checks measure neither translation quality of AI responses nor speech recognition on a real phone.

## T19 · Phones and server

**Unverified on iPhone and Android.** Owner U25 and Misuse U11. At `61c05c4` and again at `6970ce6` the [Flutter to Rust loopback](m2-phone.md#t10b-flutter-to-rust-loopback-27-december-2026) revised a real file, reconnected and lost access after removal. It uses a feature reserved for tests. Repeat from mobile data on both physical platforms. Ask for and open a file, answer a question, stop work, disconnect, reconnect and remove access. Confirm both devices show the same revision and outcome.

**Hold server support separately.** Owner U26 and U29. No 24-hour observation with the laptop off, followed by a restore, was available. Follow the [server criteria](../docs/self-hosting.md#evidence-for-a-supported-configuration) before promising unattended use.

## T20 · Packaging, upgrade and contributions

Owner. All three listed trial images passed `hdiutil verify`. A read-only inventory found 39 files, 35 directories and nine symbolic links per app, with no unexpected items in the comparison. A local ad hoc signature is sufficient for the test. Distribution signing, notarization, other Macs and future release compatibility remain unverified.

| Scope | Frozen source | SHA-256 of the tested disk image |
|---|---|---|
| Draft assessment | `c62667074c2bf46e2c12119a7d0538d1ccc60237` | `f80c2c7694de923754ba4813c215f35c1a3277ff87a7ccceea2139924a4fbc0e` |
| Expanded assessment | `add1daa68979d62ce953c5c569574bd37e996bb3` | `cef1194e6867189635bb61e50cb4adb5b4ceeddf79c0c5d8cbab5b352279531c` |
| Recovery check, packaged host only | `8f3184b1c6ec0cd209b0d8b5b3963c1dc85293b5` | `1b5884e5f05febafa2a7ac437c9caf4c1dc13b8aa729773da4ef53deb4a749e1` |

Use a disposable macOS profile. Run the [synthetic runner](../scripts/exam.md) with `--app` pointing at the unmodified trial and a fresh output directory. The interactive check used separate copies with an isolated application identity and local signature. Their host binaries matched the packaged hosts byte for byte. Do not open a personal workspace to reproduce this trial.

Fault U04. The [upgrade rehearsal](../scripts/rehearse-upgrade) passed each adjacent upgrade from schema 12 through 16 with interrupted startup, resuming a job, journal, receipts, versions and permission checks. The older host refused a newer workspace. Safe refusal prevented a write, but older-client read access remains unverified. Each new regular host reopened both files and receipts without an AI connected.

Fault U04. The direct schema 12 to 16 rehearsal also passed. Use the schema 12 host, the `upgrade-fixture` example from `30fe45d` and the regular host from the recovery build. The old host refused to open the newer workspace. The packaged host read both files and their receipts after restart.

Fault. A separate restore test reproduced a blocked chat when a backup replaced a matching schema 13 workspace before the first upgrade. The fix checks the pre-upgrade history before allowing work to resume. Repeat with `cargo test --locked -p sandy-host --test simulated_send restoring_over_a_live_pre_simulation_workspace_is_not_held`. The recovery build includes this fix. The interactive checks above used the earlier builds.

Owner. A clean checkout of `30fe45d` passed `./scripts/check`, with 767 Rust and 822 Flutter tests passing and seven Rust tests ignored. The native Mac checks and the host smoke test also passed. Only test comments differed between that checkout and the recovery build.

**Fault.** Choosing an AI service from the full-screen editor left its connection facts hidden. At `50a6eb7`, run `flutter test test/unavailable_test.dart` from `app`. Both a service selection and a status selection leave the full editor, preserve the multiline draft and reveal the card without opening a browser. The two tests failed before the fix. Render checks covered English and Indonesian at widths of 360, 390 and 1280 logical pixels, including 200% text at 360. The terminal checks and widget renders did not exercise a new disk image.

Fault. A scripted [adapter check](../crates/host/tests/brain_adapter.rs) changes the responder after a limit without repeating a search. No new contributor independently added an adapter, so the contributor criterion remains open.

## Installed agents in T21b

**Hold all six integrations.** The AI Agents menu in `add1daa` describes service connections. The product does not demonstrate control over an installed worker. No ordered pair was tested in Sandy. In particular, a change of service after a quota error and a read-only second opinion cannot establish a handoff between agents.

Owner. The standalone checks below ask only whether each interface answers.

| Agent | Standalone interface observation on the test Mac | Discovery, execution and control from Sandy |
|---|---|---|
| Codex 0.174.0 | Initialized. Local text and interruption observations below. | Unverified |
| Claude Code 2.1.318 | Help described structured output. No session or eligible account was tested. | Unverified |
| Antigravity CLI 1.6.4 | ACP v1 initialization succeeded. No work was sent. | Unverified |
| OpenCode 2.4.2 | Exited before reporting readiness in the empty-profile trial. Cause undetermined. | Unverified |
| DeepSeek Harness | No verified trial | Unverified |
| Kimi Code | No verified trial | Unverified |

No hosted account, model, remaining allowance or incremental spend was measured for any of these six through Sandy. For each connection and each ordered pair use the [acceptance matrix](../docs/superpowers/plans/2026-12-27-sandy-agent-orchestration.md#m5-acceptance). Require one inspected result, denial and stop, a forced limit, a locked-choice refusal, no duplicate effect and the correct final revision. Test parallel work and measurable benefit separately. A missing permission, an unbounded cost or a missing receipt must keep the affected action on hold.

### A controlled comparison outside Sandy

**Owner request.** Does a completed worker turn mean a correction is ready to use? We ran Codex through its [local app server](https://learn.chatgpt.com/docs/app-server), using the [Responses interface of llama.cpp](https://github.com/ggml-org/llama.cpp/blob/master/tools/server/README.md) on loopback. The same local model was also asked directly. This experiment involved only synthetic text, no repository, personal history, external provider, sign-in or charge. It exercised no Sandy client or host.

| Input | Origin | Codex with local Qwen3 | Same model directly |
|---|---|---|---|
| Change a meeting from 14:00–15:00 to 15:30–16:30 in English | Use U41 | Three completed turns. Three accepted. Median 28.28 s. | Three accepted. Median 0.58 s. |
| Change a meeting from 09.00–10.00 to 10.30–11.30 in Indonesian | Use U41 | Three completed turns. None accepted. Median 18.70 s. In two inspected repeats the old and new times both appeared. | Three completed requests. None accepted. Median 1.12 s. |
| Interrupt after the first text update | Use U34 | Three interrupted turns with acknowledgment and no completed answer. One separate stalled fixture observed the connection close. | Not tested |

The English and Indonesian requests have different times and wording. This is too small for a language ranking. The direct requests were made in one warm session after the last worker trial, and repeated inputs could benefit from caching. The worker included its own startup and instructions. Timings describe these runs only. An interruption receipt does not prove when inference stopped or whether a remote provider would charge for it.

To repeat, use an empty temporary environment and project per worker, a read-only sandbox, no external network, a local model provider, ephemeral threads and no automatic retries. Use llama.cpp b13368, [Qwen3 1.7B Q8_0](https://huggingface.co/Qwen/Qwen3-1.7B-GGUF/tree/90862c4b9d2787eaed51d12237eafdfe7c5f6077), CPU only, two threads, context 8192, one slot, 120 output tokens, temperature 0, seed 7 and thinking off. Require a single revised sentence in the input language, preserving the subject and only the new time. Reject all tool calls, unexpected requests or changed files. Start a separate long answer, interrupt on its first text delta, match the turn ID and wait for the terminal status. An earlier attempt with [Qwen3.5 2B Q4_K_M](https://huggingface.co/unsloth/Qwen3.5-2B-GGUF/tree/f6d5376be1edb4d416d56da11e5397a961aca8ae) failed before generation. The server returned HTTP 500 for the worker's multiple instruction messages. A simple direct control succeeded.

### Can Sandy stop a worker and reject an incorrect answer?

Owner. A separate local rehearsal connected the real [host loop](../crates/host/src/agent.rs) at `add1daa` to Codex through a temporary test adapter. The adapter verified the exact input and passed a case label over a local socket. An isolated controller sent the corresponding synthetic sentence to the worker. It did not forward a user's chat or files. The test supplied its own exact-answer check. It did not exercise the Flutter app, normal connection setup, tool dispatch or a general-purpose verifier.

| Case | Origin | Observed outcome after reopening the workspace |
|---|---|---|
| English change, then a separate change with a random five-letter meeting name | Use U41 | Both answers retained the expected text, including the new name where supplied. |
| Indonesian change | Use U41 | The worker marked the turn complete but retained both times. The test rejected the answer. The host recorded no reply and did not mark the task finished. |
| Stop after the first text update | Use U34 | The host reported stopped without an answer. The worker acknowledged interruption. The host test took 19 ms from requesting stop to joining the worker thread in this run. |
| Simulated disconnection | Fault U04 | No finished reply. |

Each of the four live cases called the adapter once. No tool ran. A scripted control with an intentionally stale answer also passed the rejection and restart checks. The test adapter and controller are outside the product. This is feasibility evidence only. The six integration decisions above remain on hold.

**Engineering decision.** Verify the requested change against the current instruction even after a worker reports completion. Prefer a direct, checked operation when it meets the need. Add another agent only when the extra work has measured value. See [decision models](decision-models.md) for how to shortlist capabilities without granting authority.
