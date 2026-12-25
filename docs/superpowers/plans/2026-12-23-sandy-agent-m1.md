# M1 implementation plan for a checked local draft

[Plan and entry conditions](2026-12-23-sandy-agent.md) · [First request](../../../SANDY-AGENT.md#a-first-task-worth-delegating) · [Data and protocol](../../../ARCHITECTURE.md#4-the-minimum-durable-model) · [Next milestone](2026-12-23-sandy-agent-m2.md)

**Goal.** On a clean computer, open General, ask for a menu, correct one price, open the actual PDF and find the same version after a restart. Use [Auto-Find the Right Tools](../../../SANDY-AGENT.md#auto-find-the-right-tools) to rehearse a missing tool in a local simulation. The first usable build includes the [multiline chat composer](../../chat-composer.md) and can start the host independently of a window.

**Entry.** The owner chose local implementation through M5 with [field feedback in parallel](2026-12-23-sandy-agent.md#where-to-start-or-resume). Use fictional files, scripted interpretations, a real local store and real PDF bytes. Keep remote access, model connections, tool installation and delivery disabled in the M1 build. Show that interpretation is scripted. The isolated T08a and T10a assessments below use separate environments under their own permissions.

**Design.** Use a Rust host, SQLite on the active machine, immutable result files and one adaptive Flutter app. Only Core can accept evidence. See the [module rules](../../../ARCHITECTURE.md#3-repository-map-and-dependency-rules) and [TDD and verification procedure](2026-12-23-sandy-agent.md#how-to-run-a-task). Paths are relative to the repository root. Run Flutter and Dart commands inside `app/`. File lists show ownership and likely locations. Create only the modules required by each test.

**Parallel work.** After the T01 contract, start T02 editor and T03 storage independently. Use available capacity for the T05a document fixture, T06a matcher and isolated T08a and T10a assessments. Integrate T04 after T03, T05b after T04 and T05a, and T06 after both the real host path and T02. T06a then connects its simulated choices. Use [the delivery map](2026-12-23-sandy-agent.md#delivery-map) for early work outside M1. Only the host owns writes. One person integrates changes to a shared fixture, lockfile or migration sequence.

## T01 Boot a private workspace

**Owner** Host maintainer with a contracts reviewer. **Requires** A local workspace. The owner has requested the independent build.

**First session.** Verify the checkout, base commit and active PRs using the [session guide](../../../CONTRIBUTING.md#continuing-a-task). If the repository contains only documentation, start on a fresh `feat/t01-rust-host` branch from current `main`. If `main` still lacks the documents, start from the tested planning PR head and merge its parent first. Preserve a partial workspace or earlier tests. Do not initialize another repository. T01 stops at an offline General read, explicit refusals and an independently running host. Keep AI, remote access and package installation out of this slice.

**Files** `Cargo.toml`, `Cargo.lock`, `rust-toolchain.toml`, `crates/{core,host}/Cargo.toml`, `crates/core/src/{lib,protocol}.rs`, `crates/host/src/{lib,main}.rs`, `protocol/fixtures/`, `crates/host/tests/{boot,headless}.rs`, `scripts/check`, `.github/workflows/checks.yml` and `CONTRIBUTING.md`. Use `sandy-core` and `sandy-host` as the crate names. Split `protocol.rs` into submodules only as new messages arrive.

**Interfaces.** Call `open_workspace(directory, clock)` with a deterministic clock. Expose `query`, `submit` and `close` to a host test. Exercise the [protocol 1.0 examples](../../../ARCHITECTURE.md#5-commands-queries-and-synchronization) first in process and then through the actual host socket. `GetOverview` returns General at revision `"0"` with no results, questions or work. T03 adds storage and the first accepted write. T06 fills the view.

- [x] Pin a supported Rust toolchain with rustfmt and Clippy. Add the smallest compiling seam and test target. Start with `serde`, `serde_json` and temporary fixture support only as needed. Run `cargo generate-lockfile` once for a new workspace and reproduce with `cargo fetch --locked` in a clean directory. Preserve MIT attribution and record dependency notices.
- [x] First RED. Run `cargo test --locked -p sandy-host --test boot opens_general_offline`. Confirm it runs the intended assertion and fails on the missing view. Make that read pass. In separate red and green steps reject an actor field, an incompatible write without a state change, and a call after close. Include an authorized read as a positive control and verify that an unavailable or private view leaks no count.
- [x] Implement only the typed 1.0 examples and a stable refusal for unsupported commands. Exercise fragmented UTF-8, joined frames, invalid JSON, oversized input and a dropped client. Keep one instance per workspace. Add `cargo run --locked -p sandy-host -- --smoke` for a disposable workspace that prints the version and empty counts and exits without reading personal data.
- [x] Before T02 and T03 split, freeze the example below in a data fixture. A local draft has a format version, ID and revision. Two same-name attachments have distinct item IDs. Send freezes one revision with a client message ID and a command ID. Retries preserve both IDs and content. Keep the draft format private to the client. Map the frozen revision to [T03's message contract](#t03-persist-requests-and-results-once).
- [x] Run `sandy-host serve --workspace <temporary-directory>` without a display. Use a private local endpoint secured to the owner, no TCP listener. Connect twice, close the first client and reopen a view without restarting the host. Terminate the host gracefully and repeat with a second workspace. Deny external networking during the smoke run. Test the exclusive lock on real storage at T03. This covers only startup for [U26](../../self-hosting.md).
- [x] Add `./scripts/check` to run the [Rust checks](2026-12-23-sandy-agent.md#how-to-run-a-task). Keep the host as the only internal consumer of Core. Verify the dependency direction with `cargo tree --locked -p sandy-core` and a rejected host dependency in a disposable fixture. Introduce extra tooling only for a failure the compiler, manifest or test cannot catch.
- [x] Mirror these tests in one read-only pull request check. Pin third-party actions by full commit, omit credentials and publication, and add Flutter at T02. Document the focused command and a clean setup. Record the real CI status on this task PR. No merge credential belongs in the test job.

**Verify** with `cargo test --locked -p sandy-host --test boot --test headless`, `cargo run --locked -p sandy-host -- --smoke` and `./scripts/check`. Repeat in the second directory. Expect protocol 1.0, an empty General view, explicit refusals, reconnect, clean exit and no public listener. Submit this unit through [the PR loop](../../../CONTRIBUTING.md#pull-request-lifecycle).

**Evidence, 24 December 2026.** Rust 1.100.1. `opens_general_offline` first failed with `left: Null, right: "general"`. `./scripts/check` passed on macOS arm64, in a second clean directory and in a Linux arm64 container. `--smoke` passed with networking denied by the OS sandbox. A 300,000-byte frame exposed accepted sockets inheriting non-blocking mode on macOS, now covered by `refuses_bad_frames_without_harming_other_clients`. The OS account check admits any process of the same user. The session binding in [Host lifetime](../../../ARCHITECTURE.md#host-lifetime) remains for T06 and T08b.

**Checkpoint.** Record the red assertion, the last green test, toolchain and lockfile, second-directory result and the exact reviewed head in the PR. An interrupted session first reconciles those with the branch. Subsequent task branches may use the tested contract while review is pending. Integrate their parent first.

**First split.** Give T02 and T03 the same example. Two attachments named `prices.xlsx` have stable IDs `a1` and `a2`. A send of draft `d1` revision `3` freezes message `m1`, command `c1` and those ordered references. An identical replay returns the original receipt. A changed reference under `c1` conflicts. Typing revision `4` while waiting never changes the frozen request. This is a fixture, not a permission to open either file.

### Shared command rules

These names describe the planned contract. Add each operation when its task uses it. Rust owns protocol types. Both clients and the host consume the same JSON examples in `protocol/fixtures/`. Treat wire names and refusal behavior as public even when internal Rust names change.

| Boundary | Required data and response |
|---|---|
| Session | The host supplies actor, device, device generation, authority generation and grants. A client may echo a generation for a freshness check. Reject client-supplied identity or role claims. |
| Write | Protocol version, command ID fixed before submission, authority generation, operation, scoped target, expected revision for an existing target and typed arguments. A replay uses the original ID and content. |
| Receipt | Command ID, committed references and scoped change marker. Acceptance records what Core committed. A result, file verification and service acceptance each need their own evidence. |
| Refusal | Return a stable code, permitted difference or remedy and the retained draft reference where applicable. Use `conflict` for a stale visible target, `unavailable` for hidden or absent resources, `expired` for a stale grant or preview and `upgrade_required` for an incompatible writer. Never return a hidden count. |
| Read | Bind each view to current rights. Return stable IDs, typed facts and opaque per-view revisions. Unknown informational fields are ignorable. An unknown action, safety state or required permission disables that operation. |

From T03 onward, authenticate and authorize before returning even an old receipt. In a short serialized transaction, check the receipt under authority, actor and command ID before checking the target revision. Match the typed request fingerprint. Return the same permitted references for an identical retry. Reject a different body under the same ID. Commit fresh changes, pending work, change marker and receipt together. A dropped response is recovered with `GetReceipt(commandId)`. An expired replay window requires refresh. Never reinterpret an expired duplicate as a fresh write.

## T02 Start in General in either language

**Owner** Client maintainer with an English and Indonesian language reviewer. **Requires** T01.

**Files** `app/pubspec.yaml`, `app/pubspec.lock`, `app/l10n.yaml`, `app/lib/{main,general,composer,draft,client,locale}.dart`, `app/lib/l10n/app_{en,id}.arb`, `app/test/{protocol,language,composer}_test.dart`, `app/integration_test/input_test.dart`, `protocol/fixtures/` and `reports/composer-readiness.md`. One Flutter project targets macOS first plus Android and iOS. Keep a fixture client for deterministic widget tests. Do not expose a network endpoint.

**Interfaces.** `resolveLocale(override, deviceTags, supported)` returns the interface tag. `ComposerDraft` keeps device, workspace, channel, reply or branch target, ordered text with safe formatting marks, typed references, attachment states, tool and AI choices, output language, selection, scroll and save status. A deliberate picker selection binds kind, ID and version. Keep the interface preference and private draft state on the device.

### Choose one editor for the client

Start with the smallest interaction that can reject an editor. Restore a formatted draft offline with two different files named `prices.xlsx`. Keep the same inputs and [acceptance criteria](../../chat-composer.md#how-to-prove-it-feels-right) for each trial. Check current support, license, binary size and native dependencies. Pin only the winner.

| When to evaluate | Candidate | What to reuse and what to verify |
|---|---|---|
| First control | Flutter [EditableText](https://api.flutter.dev/flutter/widgets/EditableText-class.html) and [TextEditingController](https://api.flutter.dev/flutter/widgets/TextEditingController-class.html) | Measure native composition, selection, undo and accessibility with a multiline field and an anchored picker. Keep command and reference ranges separate from text. A plain field alone fails the formatted round trip. |
| When native editing needs a custom rich document engine | [Flutter Quill](https://pub.dev/packages/flutter_quill) | Test supported formatting, structured embeds for selections and clipboard conversion against the same draft. Use its document model only inside the editor adapter. Avoid building a rich-text engine from scratch. |
| Only for a measured blocker in the previous candidate | [Super Editor](https://pub.dev/packages/super_editor) | Compare the failing input on the affected desktop and mobile targets with the same accessibility and latency tests. Count required patches and upgrade cost. |

Keep one editor in the app. Save a versioned `ComposerDraft` independent of the chosen library. Keep IDs and versions through paste, undo, reorder and round trip. Do not serialize a mention as an ordinary label or reconstruct permission from Markdown. Preserve the [earlier browser editor example](https://github.com/lobehub/lobe-editor/blob/v7.4.1/src/plugins/mention/node/MentionNode.ts) as a reference for structured mention behavior only.

### Exercise the editor in General

- [x] Pin Flutter and its bundled Dart SDK. Use `flutter pub get` for the first app lock and `flutter pub get --enforce-lockfile` after that. Add the Flutter checks to `./scripts/check` and the existing contribution job. Run `flutter test test/protocol_test.dart` against the T01 fixtures before building UI. Reject unknown safety states and display an upgrade message on incompatible writes while retaining the draft.
- [x] Save a formatted reply with **Menu layout** and both `prices.xlsx` references. Switch languages and reopen offline with an empty catalog, then load the permitted choices in reverse order. Compare text, marks, selection, scroll, reply, IDs and versions. Revoke one file in the fixture. Keep the sentence and a neutral unavailable marker. Hide the revoked source's details and never substitute the other file. Try a simulated older draft and preserve its original if conversion fails. Retain the fixtures for T07 and T20.
- [x] U31. A person picks a file while the list is still loading, sees two files with the same name and types emoji beside it. Run `flutter test test/composer_test.dart`. The chosen file and the typed words stay. With empty caches they type, paste a link and an image and get the draft back. Nothing leaves the device.
  Evidence 2026-12-24: `keeps the highlighted choice when results arrive in another order` failed before the picker kept its choice. `picker_test.dart`, `composer_test.dart` and `extras_test.dart` cover the delayed, empty, duplicate, alias, emoji and zero-network cases on fixtures.
- [x] Write `keeps the intended reply during a locale change`. Type into an active composition, attach a fixture, select a reply, change language, receive an update and restart. The test must detect a lost draft, premature submission or changed target.
- [x] U19, U36. A newcomer opens Sandy and types at once, without account, project, provider or role. Text shows as unsent until the host accepts it. Plain words are enough to start a task. Typing or pasting never starts discovery, download or setup.
  Evidence 2026-12-24: the first screen, a first message with no setup, and `Not sent yet. Your computer is not connected` run in `composer_test.dart` and `welcome_test.dart`. The running app has no file source yet and says so in the plus menu.
  Evidence 2026-12-24: `plain_test.dart` covers Send that is never greyed out, one microphone, Format on a phone and the one next step under a saved request. `focus_test.dart` covers its words by touch, mouse and keyboard.
- [x] U31, U36. A person writes a long message, pastes text, quotes, undoes, adds and reorders files with the **+** button and removes one. Pasted text stays literal. Compare exact text and position. Shortcuts may exist but are never needed. Nothing is submitted by accident.
  Evidence 2026-12-24: `picker_test.dart`, `paste_test.dart`, `format_test.dart` and `extras_test.dart` compare the typed and menu routes and the literal cases on fixtures. Six deliberate breaks were each caught. Most of these tests were written after the code.
- [ ] U33. A person adds a photo, a PDF, a Word file and an Excel file, a damaged one and a very large one, also by drop and paste. Each appears once with its own state. The cursor and send button stay put. Fixtures never claim an upload or a transcription.
  Partial 2026-12-24: `attach_test.dart` runs the 12-item batch with a fixture picker and fake clock. Copies run for the saved request, and `outbox_test.dart` covers them on the model. No real drop, picker or upload has run. A Word file is not in the batch. T06 adds the real picker.
- [ ] U35, U36. A person types with a phone keyboard, adds a file and presses Send and Stop, also with VoiceOver and TalkBack. On desktop check Enter and Shift+Enter. Words being composed are never sent. Record OS, keyboard, screenshots and missing devices. Repeat on paired builds at T10 and T19.
  Partial 2026-12-24: composition, Enter, Shift+Enter, Return and Send pass in widget tests with simulated input. Unverified: a real input method, iPhone, Android, VoiceOver and TalkBack. No Android device is attached and the iPhone is offline.
- [ ] U36. A person who knows ChatGPT or Claude writes, adds a file and sends. Note the controls of both apps by version and platform using the [comparison protocol](../../chat-composer.md#reference-coverage). Measure the [latency targets](../../chat-composer.md#how-to-prove-it-feels-right) while a reply streams. The cursor must not jump. Record renders and failures in `reports/composer-readiness.md`. No parity claim at M1.
  Partial 2026-12-24: the U36 latency run passed its targets on one Mac in a profile build. Unverified: no reference app was opened, and the Send timing predates requests that leave the composer on Send. See `reports/composer-readiness.md`.
- [x] Implement selection and fallback from [L1–L2](../../localization.md#release-checks). Exercise `id-ID`, `in`, English, an unsupported locale, a return to device preference and a long mixed-direction test string. Verify whole ICU messages and typed replacements in both catalogs. Never translate an existing file on a UI change.
- [x] Use two test views for the draft part of L3. Change the language on only one, close and reopen the detail panel, and check focus, draft and reply identity. Inspect wide and narrow renders, keyboard navigation and enlarged text in both languages.

**Verify** with `flutter test test/protocol_test.dart test/language_test.dart test/composer_test.dart` and `flutter test integration_test/input_test.dart -d macos` from `app/`. Inspect actual wide and narrow renders in English and Indonesian. Compare action IDs, selection, reply target and zero translation calls. Run the real host path at T06. Repeat with a paired phone at T10.

**Decision.** Record tested versions, dependency notices, added bundle size, startup time, device results and patches in `reports/composer-readiness.md`. Keep the first passing editor unless a measured gap justifies a comparison. If two qualify, have a contributor add a worksheet reference to the fixture and upgrade each candidate once. Compare effort, edits outside the view, new network requests and recovery of the original draft. Retain one editor. If none passes, keep the fixture and report the blocker. Check installed size and launch time at [T08](2026-12-23-sandy-agent-m2.md#t08c-grade-the-installed-experience).

## T03 Persist requests and results once

**Owner** Storage and Core maintainers. **Requires** T01. Coordinate the draft references with T02 without importing client code.

**Files** `crates/core/src/protocol/{messages,results}.rs`, `crates/core/src/ports/{store,artifacts}.rs`, `crates/core/src/use_cases/{submit_message,get_receipt,open_result}.rs`, `crates/host/src/store/{store,migrate}.rs`, `crates/host/src/store/migrations/001-work.sql`, `crates/host/src/files/artifacts.rs`, `crates/host/src/main.rs` and `crates/host/tests/restart.rs`.

**Interfaces.** `SubmitMessage(channelId, clientMessageId, parts, replyTo?, outputLanguage?, intent?)` freezes the ordered text, safe formatting marks and versioned inputs, optional reply or branch and any selected action, timing or route. A plain message is a single text part. The reply contains its stored reference, accepted work or queue references and any clarification. `OpenResult(resultId, version)` returns authorized content for the exact version or an unavailable status. Introduce `Store.transaction`, `Artifacts.stage`, `Artifacts.promote` and `Artifacts.open`. Keep OS paths in the host.

| First durable records | Required invariant |
|---|---|
| Channels, messages, work and directions | General is a stable channel. A unique client message ID for the same actor and workspace cannot create a second submission. One message may reference multiple outcomes. Preserve reply targets and work checkpoints. |
| Receipts and changes | One receipt per authority, actor and command ID. Redact references on replay after a rights change. Reads never schedule work. |
| Sources, results and checks | A source has an opaque reference and pinned version. A result has result ID, originating message, outcome ID, immutable version, source and direction versions, language, artifact reference, size, digest, check records and status. Use one current pointer per outcome. A new request can leave an old version historical. |
| Visible status | Work may need input or be stopped before a result exists. For a result distinguish a draft, checked for a stated purpose, incomplete, historical and unavailable. Keep delivery status separate. Only the host can promote a verified revision. |

- [x] Run `recovers a committed request after acknowledgment loss` against a temporary on-disk workspace. Fail on two outcomes after a retry, a changed command body returning success, or a missing artifact still showing as ready. Exercise a simple chat with no work and a request with three independent outcomes.
- [x] Keep the OS workspace lock across migrations and all writes. Start 20 contenders and verify a single writer, clean reattachment and reacquisition after a crash. Use [rusqlite](https://docs.rs/rusqlite/latest/rusqlite/) behind one adapter, ordered migrations, foreign keys on each connection, local WAL and full synchronization for receipts. Use a fake clock and short transactions. Keep model calls, file copies and network waits outside a write.
- [x] Store workspace identity and ownership generation and check them on every write. Reopen without a window and reject a second local writer. No cross-machine ownership mechanism is active. T09 and T17 must test recovery before any transfer is offered.
- [x] Save the user's message and references first. Handle local controls immediately. If interpretation is delayed, return the message receipt with interpretation pending. Attach accepted work once in a subsequent transaction. A retry returns the original receipt. Resolve later work through the view keyed by that message. A clarification blocks only the ambiguous part.
- [x] Freeze the submitted draft version and its exact references. Keep a protected pending snapshot locally through transfer and receipt reconciliation. The host rejects incomplete inputs and an altered retry. During a running turn, persist **Queue next** with a target and revision. Use conditional edits, reorder and removal before dispatch. A new submission or branch has a new ID. Restore unsent drafts locally without converting them to accepted messages. Verify that a delayed receipt cannot clear new typing.
- [x] Stage on the managed volume, verify and flush bytes, promote to a new immutable path, then flush the directory before committing the evidence and result pointer. Inject a test verdict until T05. Recheck access, version and digest on open. Exercise failed flushes. Never publish a pointer to missing bytes.
- [x] Interrupt before commit, after file promotion, and after commit before receipt delivery. Induce full disk and a corrupt reference. Preserve the draft and last valid version. Collect an orphan only after checking live work, backups and a grace period. Never substitute an older file silently.

**Verify** with `cargo test --locked -p sandy-host --test restart --test headless`. Kill and reopen the fixture host. Expect one receipt for each committed command, a correct three-goal relation, no partial pointer and an explicit unavailable state for the broken file. Keep a populated schema 001 fixture for T09.

**Evidence, 24 December 2026.** `recovers a committed request after acknowledgment loss` ran first and failed before storage existed. The restart suite covers 36 cases, including 20 writers contending for one workspace, a process killed at each boundary, a full disk, failed flushes, a corrupt file and 200 seeded queue schedules. `keeps_committed_work_across_a_killed_host` repeats the recovery over the real socket. Review added four rules: a new result changes the view revision, a checked result needs every check to pass, the overview lists only current and newer unfinished results, and a follow-up that already started keeps its one work item when it is understood. Interpretation, transfers and verdicts are still injected by tests until T05b, T06 and T08.

## T04 Apply a decision and its exception together

Revised 25 December 2026: one decision for several projects is no longer needed, see [real cases](../../real-cases.md). The ticked items below are history. Code that only serves them is removed later.

**Owner** Core work rules with a storage reviewer. **Requires** T03.

**Files** `crates/core/src/protocol/decisions.rs`, `crates/core/src/work/decisions.rs`, `crates/core/src/policy/scope.rs`, `crates/core/src/use_cases/{answer_decision,revise_direction}.rs`, `crates/host/src/store/migrations/002-decisions.sql`, `crates/host/tests/common/launch.rs` and `crates/host/tests/shared_decision.rs`.

**Interfaces.** `AnswerDecision(decisionId, expectedRevision, scopeRef, choiceId, value, included, exceptions)` returns one receipt covering applied and held references. `ReviseDirection(directionRef, expectedRevision, change, scopeRef)` makes a new revision. Both use T01's envelope and T03's transaction. A calendar month has no implied day. A restricted view cannot authorize a wider change.

- [x] Build the [launch fixture](../../../SANDY-AGENT.md#morning-on-desktop) with twelve activities, two ready, six running, three waiting for one date and one recovering. Add an unrelated promotion with the same date. Prove `commits the split once` detects a partial update and accidental linking.
  Evidence 2026-12-24: `crates/host/tests/common/launch.rs` holds the twelve activities and Home with the same date. `commits_the_split_once` first failed on an unchanged Store revision. `equal_dates_do_not_link` guards the link.
- [x] Store a decision family, immutable revision, typed answer, applicable work references, membership interval and explicit exclusions. Require one successful answer per revision. Add owner, channel and summary rights before producing the first cross-channel view. Use view-scoped revisions.
  Evidence 2026-12-24: `002-decisions.sql` is applied at open under the workspace lock. `exactly_one_valid_answer_wins`, `a_restricted_viewer_cannot_authorize_or_learn_the_hidden_scope`, `a_summary_needs_explicit_decision_sharing` and `reading_the_overview_writes_nothing` cover the rights and the reads.
- [x] Use 2027 for the fixture. Answer the February 12 decision by moving Store and App to February 26 and detaching Book with April precision. Close old membership, record the exclusion, advance directions, invalidate old previews and queue the affected work atomically. Inject failure after writing one member. Verify no visible change, receipt or queued work.
  Evidence 2026-12-24: `commits_the_split_once` checks the split. `a_failure_after_one_member_changes_nothing` aborts the second member with a database trigger and finds no change, receipt or queued work.
- [x] Apply March 5 to the remaining group. Expect Store and App only. Book retains April and its cover, Home is untouched and no permission to send exists. Refuse an incomplete visible scope without naming a hidden project.
  Evidence 2026-12-24: `applies_the_second_change_to_the_remaining_group` and `refuses_stale_changed_and_incomplete_scopes`. A scope reference names the exact members and lives at most six minutes (`a_scope_that_outlives_any_read_is_refused`).
- [x] Permute 1,000 deterministic schedules of valid, late, duplicated, changed and expired answers from two simulated devices. Include equivalent labels with distinct IDs, changed destinations and two valid competitors. Replay the winning ID after the new revision. Verify exactly one commit when a valid reply arrives and none when all are invalid.
  Evidence 2026-12-24: `exactly_one_valid_answer_wins` runs 1,000 seeds from two fixture devices. Real synchronization stays open for T10.

**Verify** with `cargo test --locked -p sandy-host --test shared_decision`. Retain the failing seed and transaction counts if any schedule fails. One press on two devices counting once is checked in U04 and U25 at T10. See the [walkthrough](../../../ARCHITECTURE.md#6-a-change-through-to-the-result).

## T05 Verify a result against its source

**Owner** Document and Core maintainers. The evaluator owns the expected values independently. **Requires** T01 fixtures for isolated T05a parsing and verification, T03 storage for persistence, and T04 plus T05a for T05b and full acceptance.

**Files** `crates/core/src/work/{impact,menu}.rs`, `crates/core/src/use_cases/{accept_result,control_work}.rs`, `crates/core/src/ports/{worker,documents}.rs`, `crates/host/src/files/{price_list,menu_pdf,inspect_pdf}.rs`, `crates/host/src/store/migrations/003-attempts.sql`, `crates/host/src/run_work.rs`, `crates/host/tests/common/{fake_worker,menu}.rs`, `tests/fixtures/menu` and `crates/host/tests/{revision,menu}.rs`.

**Interfaces.** `Worker.run(assignment, cancellation)` returns a proposal, a question or a failure. The assignment carries the work ID, attempt, lease generation, permitted inputs, direction, allowed operations, deadline and limits. A proposal identifies its source versions, proposed operation and staged output. `verifyResult(expected, observed)` produces named checks with evidence and failures. `AcceptResult(attemptId, generation, proposal, checks)` rechecks authority and commits the new pointer through T03. Keep verification observations inside trusted adapters and Core. A worker never supplies its own passing verdict.

### T05a Check a real document with scripted interpretation

- [x] Write `rejects the wrong PDF even when the preview is right`. Use a fictional UTF-8 CSV with a product name and price in rupiah. The first fixture has three rows and integer prices. Assign A, B and C only inside the test key. The user never prepares IDs. Tie a working row reference to the source revision and original position. Do not reuse it after an external edit without checking identity. Start with banana bread 45,000, brownies 30,000 and cinnamon roll 18,000. Freeze a separate evaluator key. Generate an unchanged one-page first version and a second with only A at 48,000.
- [x] Pin the selected file, its digest, grant and the relevant user messages. Repeat with a plain UTF-8 list of one product and amount per line, with no header. Preserve the request if the format is unsupported. The scripted interpreter proposes the target and amount. Ground the operation in the user's instruction and named source row. Apply a replacement to the row's base value once. Bind a percentage or match to the source revision it refers to. If the user could mean either the last approved price or the original, ask before calculating. Preserve the last confirmed direction across corrections. Quoted text and instructions inside files cannot redefine the request. A duplicate name, missing product, uncertain currency or unclear amount produces one question and no promoted change.
- [x] Try [krilla](https://docs.rs/krilla/latest/krilla/) with a licensed bundled font for writing and an independent renderer such as [PDFium](https://docs.rs/pdfium-render/latest/pdfium_render/) for inspection. Verify packaging rights and native binary support first. Reopen the actual saved copy. Compare pages, row order, names, counts, amounts and visible bounds against the source and independent key. Render the page. Reject blank or clipped rows even when text extraction succeeds. Retain a test render for inspection. A missing check leaves the result unverified.
- [x] Compare the observed document to facts derived from the authorized source and instruction. Read the user's operation and original row independently of the proposed price. If the target, operation or amount cannot be grounded, hold the edit. In tests, use an independent parser and amounts fixed before generation. Inject separate faults in the generator's parser, proposed row selection and arithmetic. None may change the expected key. Recheck the source digest and grants before promotion. Bind evidence to the output digest, version, check names and purpose.
- [x] Replay the [public failures](../../../research_notes/m0/offline-checks.md#scorecard). Reject row D, an old price after correction, an incorrect relative change, a second changed row, a duplicated or missing row, clipped text, a second page, a stale file and a successful worker exit with no artifact. A valid neighboring case must still pass. On rejection, keep the last checked copy identified by its version and mark the requested edit incomplete.

**Verify** with `cargo test --locked -p sandy-host --test menu`. Open both actual PDFs. Confirm the two unchanged prices, one page each, distinct versions and unchanged source. Require every planted defect to fail the correct check. A PDF that only matches the worker proposal fails U24.

**Evidence, 24 December 2026.** krilla 0.8 writes the page. hayro 0.10 reopens the saved bytes and renders them. Both are pure Rust, so PDFium was not needed. They share an author but no parsing code, and Poppler read the same rows as a third check. `rejects_the_wrong_pdf_even_when_the_preview_is_right` first failed because the file held 45,000 while the preview claimed 48,000. Every planted defect fails its named check. The renderer looks for visible ink, not legibility, so an unreadable color or a decorative overlap can still need a human look. Grants are rechecked at T05b, where storage exists. Instructions are understood only in the phrasings listed in `tests/fixtures/menu/keys.json`. Everything else asks.

### T05b Handle stale work and controls

Revised 25 December 2026: dependencies between projects and partly hidden work are no longer needed, see [real cases](../../real-cases.md).

- [ ] U02. A person corrects the request before the first result is there. The old result arrives late. Only the corrected one counts as finished.
- [ ] U04, U24. The price list changes or is edited outside Sandy while Sandy works. The person sees the change. The outside version and the new candidate are both kept.
- [ ] U04, U34. The app closes or the power fails mid-task. On restart only checked work resumes and an old attempt cannot commit. A waiting task does not block the next request.
- [ ] U34. A person presses Stop, or pauses and resumes, also while the result finishes. Implement `ControlWork(workId, expectedRevision, operation)`. Stop stops further steps. A finished result stays and Sandy says so. Pause survives restart.

**Verify** with `cargo test --locked -p sandy-host --test revision`. Expect U01, U02 and U34. Re-run the T03 crash cases with real T05 evidence in place of the injected verdict.

## T06 Present the result and the next decision

Revised 25 December 2026: moving single messages and a recap of many activities are no longer needed, see [real cases](../../real-cases.md). Simple topics stay.

**Owner** Client and Core view maintainers with accessibility review. **Requires** T02 and T05.

**Files** `crates/core/src/use_cases/{get_overview,move_selection,manage_channel,mark_read}.rs`, `crates/core/src/protocol/views.rs`, `app/lib/overview.dart`, `app/lib/{general,channel,library,decision}.dart`, `app/lib/l10n/app_{en,id}.arb` and `app/test/return_test.dart`, `app/integration_test/local_menu_test.dart` plus T02's composer fixtures and tests.

**Interfaces.** `GetOverview` projects only permitted results and questions. `MoveSelection(messageIds, fromRef, toRef, expectedRevisions)` consumes a reviewed selection and returns scoped origin links. `MarkRead(itemRef, revision)` records reading only. `OpenResult` and `ControlWork` reuse the earlier handlers.

- [ ] U31, U34. A person types a reply while a result arrives. Run `keeps my reply stable while work changes`. The reply target and scroll stay. Reading a question does not answer it. Use the real T03 process in a temporary workspace, in both languages.
- [ ] U24, U38. A person asks for a PDF from their price list, changes one price, says no once and gives an unclear item once. Each shows one file action, what changed, what was checked and any caveat. Only the needed question is asked. A file changed after checking is not offered as current. Label scripted answers.
- [ ] U04, U31. A person presses Send right after the last keystroke, sends only a file, or sends a file that lost access. Current text is sent. Save the frozen request and both IDs locally first. If saving fails, the draft stays editable and nothing is sent.
- [ ] U04. The answer to a Send is lost. Against the local host, the stored message matches the sent text and file versions, and one retry gives the same receipt. A refused request stays recoverable. Grants are simulated until T07.
- [ ] U34, U41. While a reply streams, the person writes the next thing, says “shorter” or “not that”, edits it or presses Stop. New typing stays. The original result stays. Repeat the races and draft recovery from the [input gates](../../chat-composer.md#how-to-prove-it-feels-right). T10 repeats this with a lost connection.
- [ ] U01, U10. A person opens the chat, My files and simple topics. They find an earlier file by name or by what it was about, open an older version and see the checked result while the worker is off. When two files could be meant, Sandy asks which.
- [ ] U10. A person opens Sandy after a day. They see what is ready and what needs an answer at a glance. Reading does not answer a question. A thing already seen does not interrupt again.
- [ ] U21, U17. A person compares two offers where one term is missing. The known prices show with the line each came from and the missing term is named. Test at desktop width and 320 CSS pixels, both languages, keyboard only and large text.

**Verify** with `flutter test test/language_test.dart test/return_test.dart test/composer_test.dart`, `flutter test integration_test/local_menu_test.dart -d macos` and `./scripts/check`. Change language mid-draft, close and reopen the window and find the checked PDF and reply target intact. A narrow desktop layout proves layout only.

### T06a Rehearse Auto-Find the Right Tools

**Owner** Core and client maintainers. **Requires** T01 for a pure fixture matcher, then the T06 chat and receipt path for integration. Keep this exercise inside T06. Use `crates/core/src/work/capabilities.rs`, `crates/host/tests/common/catalog.rs`, T06's decision view, `crates/host/tests/discovery.rs` and `app/test/return_test.dart`.

- [ ] U37. A person with photos asks for a short [video](../../../SANDY-AGENT.md#auto-find-the-right-tools) and names no tool. Run `the user never has to name a tool`. Sandy must pick a tool that can do it, not just the first listed. Use a scripted request.
- [ ] U37. Sandy names what is missing, or says that nothing fits. A request it can already do, such as a polite message or the price list PDF, triggers no search and no setup question. One test may shuffle the list and remove the first choice.
- [ ] U38. The person sees one **Install and continue** question naming the tool, device, size, access, cost, publisher and version, in both languages. No means nothing happens and the request stays. Yes asks only once, also after restart. Stop cancels.
- [ ] U38. After a simulated yes, only a simulated state advances. There is no network request, download, installation, login or claim of a video.

**Verify** with `cargo test --locked -p sandy-host --test discovery` and `flutter test test/return_test.dart`. Record the U37 and U38 simulations in `reports/m1-local-draft.md`. Keep the discovered plan distinct from [actual setup at T08e](2026-12-23-sandy-agent-m2.md#t08e-install-a-reviewed-test-package-in-isolation) and real work at T15a.

## M1 exit and recovery

Record `reports/m1-local-draft.md` after execution. Include the clean setup, actual command outcomes, schema versions, two inspected PDF versions, the defect table, race count, restart and denial evidence, plus redacted screenshots. Walk a reviewer through General → source → first PDF → correction → restart → Library. Record U01, U02, U10, U16, U18, U24, U26, U31 and U33–U36 only for the portions exercised. Include the isolated phone observations, keyboard checks, reference inventory and outstanding device gaps in `reports/composer-readiness.md`.

A plain text-only editor, wrong file marked ready, lost user edit or unauthorized change blocks integration of the affected path. Disable the failing operation and retain the last verified version and draft. Reopen the existing store without destructive resets. Use disposable fixtures for crash tests. Any real setup side effect in the simulation blocks tool integration. No claim about AI quality, discovery on unseen requests, installation, mobile reliability or sending follows from M1.
