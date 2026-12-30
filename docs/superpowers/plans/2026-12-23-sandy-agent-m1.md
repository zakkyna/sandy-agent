# M1: ask anything, get the file back

[Plan](2026-12-23-sandy-agent.md) · [Specification](../../../SANDY-AGENT.md) · [Data and protocol](../../../ARCHITECTURE.md#4-the-minimum-durable-model) · [Next milestone](2026-12-23-sandy-agent-m2.md)

**Goal.** A person asks for anything, adds files, gets an answer or a file, corrects it and finds it again after a restart.

**Revised 25 December 2026.** The owner asked for abilities, not scripted cases. The [next work](2026-12-23-sandy-agent.md#next-work-the-new-core) replaces the price list path. T01 to T05b are merged. Their ticked items and evidence below are a record of what was built then, not instructions to build more of it.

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

**Status.** Merged (PRs 5, 6, 9, 12, 13). Stays: the composer is general. The open items below stay open and need real devices.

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

**Status.** Merged (PR 8). Stays: receipts, uploads, stored files and the lock are general. Piece 1 adds the journal beside them and removes the queue of follow-ups merged here (delivery timing and queued edits). Since 28 December 2026 the next message [starts beside the others](2026-12-27-sandy-agent-orchestration.md#several-tasks-from-one-chat).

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

**Status.** Merged (PR 10). Changes: what is left of a decision is one yes or no asked by the gate, built in piece 3. The shared decision code is deleted by piece 1: `core/src/protocol_decisions.rs`, `core/src/work/{decisions,impact}.rs`, `host/src/store/decisions.rs` and `host/tests/shared_decision.rs`.

Revised 25 December 2026: one decision for several projects is no longer needed, see [real cases](../../real-cases.md). The ticked items below are history. Code that only serves them is deleted.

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

**Status.** T05a merged (PR 4), T05b merged (PR 14).

### T05a Check a real document with scripted interpretation

Retired: it checks one kind of file. "Sandy looks at its own work" and the other [honest result checks](../../../SANDY-AGENT.md#honest-results), built in pieces 1 and 2, cover its purpose. Piece 1 deletes `core/src/work/menu.rs`, `host/src/files/{price_list,menu_pdf}.rs`, `host/tests/menu.rs` and the `krilla` package. Of `host/src/files/inspect_pdf.rs` only the page picture for file cards stays.

- [x] Write `rejects the wrong PDF even when the preview is right`. Use a fictional UTF-8 CSV with a product name and price in rupiah. The first fixture has three rows and integer prices. Assign A, B and C only inside the test key. The user never prepares IDs. Tie a working row reference to the source revision and original position. Do not reuse it after an external edit without checking identity. Start with banana bread 45,000, brownies 30,000 and cinnamon roll 18,000. Freeze a separate evaluator key. Generate an unchanged one-page first version and a second with only A at 48,000.
- [x] Pin the selected file, its digest, grant and the relevant user messages. Repeat with a plain UTF-8 list of one product and amount per line, with no header. Preserve the request if the format is unsupported. The scripted interpreter proposes the target and amount. Ground the operation in the user's instruction and named source row. Apply a replacement to the row's base value once. Bind a percentage or match to the source revision it refers to. If the user could mean either the last approved price or the original, ask before calculating. Preserve the last confirmed direction across corrections. Quoted text and instructions inside files cannot redefine the request. A duplicate name, missing product, uncertain currency or unclear amount produces one question and no promoted change.
- [x] Try [krilla](https://docs.rs/krilla/latest/krilla/) with a licensed bundled font for writing and an independent renderer such as [PDFium](https://docs.rs/pdfium-render/latest/pdfium_render/) for inspection. Verify packaging rights and native binary support first. Reopen the actual saved copy. Compare pages, row order, names, counts, amounts and visible bounds against the source and independent key. Render the page. Reject blank or clipped rows even when text extraction succeeds. Retain a test render for inspection. A missing check leaves the result unverified.
- [x] Compare the observed document to facts derived from the authorized source and instruction. Read the user's operation and original row independently of the proposed price. If the target, operation or amount cannot be grounded, hold the edit. In tests, use an independent parser and amounts fixed before generation. Inject separate faults in the generator's parser, proposed row selection and arithmetic. None may change the expected key. Recheck the source digest and grants before promotion. Bind evidence to the output digest, version, check names and purpose.
- [x] Replay the [public failures](../../../research_notes/m0/offline-checks.md#scorecard). Reject row D, an old price after correction, an incorrect relative change, a second changed row, a duplicated or missing row, clipped text, a second page, a stale file and a successful worker exit with no artifact. A valid neighboring case must still pass. On rejection, keep the last checked copy identified by its version and mark the requested edit incomplete.

**Verify** with `cargo test --locked -p sandy-host --test menu`. Open both actual PDFs. Confirm the two unchanged prices, one page each, distinct versions and unchanged source. Require every planted defect to fail the correct check. A PDF that only matches the worker proposal fails U24.

**Evidence, 24 December 2026.** krilla 0.8 writes the page. hayro 0.10 reopens the saved bytes and renders them. Both are pure Rust, so PDFium was not needed. They share an author but no parsing code, and Poppler read the same rows as a third check. `rejects_the_wrong_pdf_even_when_the_preview_is_right` first failed because the file held 45,000 while the preview claimed 48,000. Every planted defect fails its named check. The renderer looks for visible ink, not legibility, so an unreadable color or a decorative overlap can still need a human look. Grants are rechecked at T05b, where storage exists. Instructions are understood only in the phrasings listed in `tests/fixtures/menu/keys.json`. Everything else asks.

### T05b Handle stale work and controls

Changes: stop, pause and the late worker stay under the loop. A guard on the job's state and revision replaces attempt leases and generations: a write applies only while the job runs at the revision it was taken at, and pause, resume and stop raise the revision. The price replay, dependencies between jobs and the list part of `host/tests/revision.rs` are deleted. The open checks are now shown with any request in piece 1: a correction, an edited input file, a restart and Stop.

- [x] Write `keeps the cover and rejects the old schedule`. Remove provider sessions, advance the clock three months, change a source, hide two dependencies and return a delayed result. Use [B13, B14 and B15](../../../research_notes/m0/materials.md#file-set). Count false holds and duplicate work.
  Evidence 2026-12-24: `keeps_the_cover_and_rejects_the_old_schedule` first failed because the chapter stayed finished after the split. Menu jobs stand in for the cover, the schedule and the chapter, because the menu is the only kind of job so far. The workspace is closed and reopened, the clock moves 90 days, one price file changes, one file and the launch decision become hidden, and the old schedule comes back late. The cover keeps its version and bytes. The schedule is made once for April. False holds 0, duplicate results 0, worker runs 7.
- [x] Classify recorded dependencies by purpose. Reuse the unaffected cover, replace the invalid schedule and recheck the shared-launch wording. Hold uncertain references for a focused check. An outside edit preserves the external version and the staged candidate. Recheck after permission changes.
  Evidence 2026-12-24: core `classifies_by_purpose_and_visibility` holds the rule. In `revision.rs`, `a_second_change_leaves_book_alone`, `a_dependency_changed_during_the_run_keeps_the_candidate_aside`, `a_restored_file_needs_no_new_run`, `a_paused_or_stopped_result_stays_put` and `a_job_can_only_use_what_the_session_sees` pass. A mention of a changed date asks for a look, and the owner's Resume settles it. `a_file_edit_keeps_the_question_about_the_wording`, `a_device_without_the_channel_does_not_see_that_hidden_work_changed` and `an_older_look_does_not_overrule_a_newer_one` cover what review found. `an_outside_edit_keeps_the_file_and_the_candidate` keeps the edited file and the staged candidate. Hidden inputs are held and freed again when access returns.
- [x] Persist one active lease generation per attempt and a checkpoint. Reject expired or superseded attempts at commit. Release capacity when waiting. Prioritize interactive work while giving a queued older request a turn. Restart only validated, interrupted local work.
  Evidence 2026-12-24: `003-attempts.sql` allows one open attempt per work. In `revision.rs`, `an_expired_worker_cannot_finish`, `two_expiries_ask_for_a_look`, `waiting_work_frees_its_place`, `background_work_leaves_room_for_the_person`, `older_work_gets_its_turn`, `a_finished_file_is_not_made_twice` and `a_changed_file_after_a_restart_starts_over` pass. The worker is scripted and the loop is not wired into the running host.
- [x] Implement `ControlWork(workId, expectedRevision, operation)` for pause, resume and stop. Pause survives restart. Stop prevents subsequent steps. Exercise both orders of a completion race. If a result committed first, retain it and say what finished. An earlier stop prevents a later proposal from becoming current.
  Evidence 2026-12-24: `a_pause_survives_restart` first failed with `unsupported_operation`. `a_stop_before_the_end_keeps_the_result_out`, `a_result_before_the_stop_is_kept_and_named`, `stop_and_completion_never_both_win` (40 seeds), `control_exchange_fixtures_match`, core `controls_move_only_the_states_they_should` and the Dart test `control fixtures decode and build` pass. No app screen draws the controls before T06.
- [ ] U02, U04, U34. In the running app, correct a request before the answer, edit an input file while Sandy works, restart mid-task and press Stop. See piece 1.

Partial 2026-12-25: `revision.rs` has 100 passing tests. `a_killed_host_finishes_the_same_menu_once` repeats the T03 crash points with real checks. The four open items above pass in the host with a scripted worker: `a_late_old_price_never_becomes_current`, `an_outside_edit_keeps_the_file_and_the_candidate`, `an_expired_worker_cannot_finish`, `waiting_work_frees_its_place`, `a_stop_before_the_end_keeps_the_result_out`, `a_result_before_the_stop_is_kept_and_named` and `a_pause_survives_restart`. They stay open until a person can see them in the app at T06. U01, finding and changing something made weeks ago, is open at T06, and its restore at T09. Details are in [the M1 report](../../../reports/m1-local-draft.md).

## T06 Present the result and the next decision

Changes. Its chat part becomes [pieces 1 and 2](2026-12-23-sandy-agent.md#next-work-the-new-core). What is left comes after the installable app and backup.

- **Goal.** A person finds any earlier work again.
- **Adds.** "My files", what is ready and what needs an answer, and simple topics. They use the same function as the `find` tool of T07.
- **Falls away.** Marked prices, row checks, list totals, fixed reply codes and the two-offer screen.
- **Shown in the app.** Open a file made earlier, by name and by what it was about, and open its older version with the brain disconnected.
- **Not proven** without real people: that a newcomer finds it at a glance.

### T06a Rehearse Auto-Find the Right Tools

Retired: the brain notices what is missing, so a matching rehearsal proves nothing. The yes or no ticket from its branch is reused in piece 3, and [T15a](2026-12-23-sandy-agent-m3.md#t15a-find-set-up-and-use-the-right-tools) covers its purpose.

## M1 exit and recovery

M1 is done when pieces 1 and 2 are in the running app and the [exam](../../../SANDY-AGENT.md#9-the-exam) has passed on an unseen set with the brain that is offered. Record the runs in `reports/m1-local-draft.md`, beside the earlier evidence. A changed original, a claim of something that did not happen or a lost draft blocks the build. Reopen workspaces made by the new core without destructive resets. A workspace from an older pre-release build is left untouched and is not opened.
