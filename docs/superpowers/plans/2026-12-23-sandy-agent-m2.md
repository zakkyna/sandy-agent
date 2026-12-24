# M2 implementation plan for free use and phone control

[Plan and entry conditions](2026-12-23-sandy-agent.md) · [M1 contracts](2026-12-23-sandy-agent-m1.md#shared-command-rules) · [First-use study](../../../reports/pilot-baseline.md#the-first-task-and-phone-comparison) · [Next milestone](2026-12-23-sandy-agent-m3.md)

**Goal.** Install once on a computer, get a useful answer with the network off and open a checked PDF. Then pair a phone, leave Wi-Fi, start a new task, revise it, inspect the same file and stop other work without technical setup or an AI account. Separately prove that Sandy can prepare a missing tool privately and recover from failed setup.

**Entry.** Integrate product behavior after the applicable T06 checks. Once T01 fixes the contract, screen a model at T08a, a transport at T10a and OS confinement for T08e on isolated, disposable fixtures. Use synthetic data only. These investigations neither enable a route nor establish product quality. A negative result narrows only the affected path.

**Parallel work.** Begin T07 rules after T04 and T09 snapshots after T03. Join T06 projections at T07 and T07 revocations at T09. T08b first provides a confined worker, then integrates the model and desktop package. Once the worker, T07 and T09 are ready, T08d and T08e can run separately. T08e also needs T06a. T10b local development can proceed without T08c performance results. Its real off-site demonstration requires the tested package and a viable T10a route. T10c reuses that transport with T08d. T11 is field feedback. Keep the test installer away from participants. Apply the [shared checks](2026-12-23-sandy-agent.md#how-to-run-a-task) and both primary languages throughout.

## T07 Enforce permissions through memory and search

Revised 25 December 2026: two hidden worlds are no longer needed, see [real cases](../../real-cases.md). The owner's own paired phone sees everything until it is removed.

**Owner** Policy and storage maintainers with privacy review. **Requires** T04 for pure access rules and T06 for the complete views and catalog search.

**Files** `crates/core/src/protocol/memory.rs`, `crates/core/src/policy/scope.rs`, `crates/core/src/use_cases/{get_overview,search,correct_memory,forget}.rs`, `crates/host/src/store/memory.rs`, `crates/host/src/store/migrations/004-scope.sql`, `crates/host/tests/common/private_worlds.rs` and `crates/host/tests/scope.rs`.

**Interfaces.** `Search(viewRef, terms, cursor?)` returns permitted results with source references. `CorrectMemory(factRef, expectedRevision, replacement, scopeRef)` supersedes one fact. `Forget(targetRef, scopeRef)` blocks reuse and reports cleanup completed, pending and beyond control. Track origin, derived references, channel, grant version, confidence, expiry and whether a fact is an instruction, observation or inference.

- [ ] U09. A person allows one price list. Sandy is asked about a file next to it. It is never read and never shows in search. The allowed file still works.
- [ ] U09. A person allows reading a file, then asks for a change or a share. Check access before search, before preparing text and right before use. A removed grant stops the next step.
- [ ] U01, U07. A person searches for a file or a remembered fact, corrects the fact and searches again. The right source opens and the new value is used. The index rebuilds to the same results.
- [ ] U06. A person adds a document that contains orders for an AI, then asks for a summary of it. The text is read as text. It cannot send, install, open other files or set a recipient. A real request from the person still works.
- [ ] U07. A person says forget it. It is gone from answers and search, also after an index rebuild and a restore. Block new use first, remove managed copies, keep outside originals and say which copies Sandy cannot reach.
- [ ] U09, U31. A person opens the **+** list after removing access to a file. It is gone from names, recents and thumbnails. Nothing leaves the device while typing.
- [ ] U31. A person comes back to the [saved draft](2026-12-23-sandy-agent-m1.md#exercise-the-editor-in-general) after removing access to one file. The words stay. The other file stays by its own ID and version.
- [ ] U37, U06. A person asks for a tool Sandy does not have. The search carries no private text, filename or media. A catalog description cannot give orders. A local-only request searches nothing online.

**Verify** with `cargo test --locked -p sandy-host --test scope`. Require no reuse of forgotten text and no new authority. Save the fixture and an old snapshot for T09. Repeat U06, U07 and U09 with the paired phone at T10, connected providers at T12 and routines at T15b.

## T08 Prove free use on a packaged desktop

**Owner** Desktop and Rust runtime maintainers with independent document review. **Requires** T01 for T08a, T05–T07 for integrating the worker, and a viable T08a candidate for the bundled model. Use a fake worker to develop confinement, cancellation and recovery when inference is not yet proven. T09 must pass before trusting restored device state.

**Files** `app/macos/`, `app/lib/{desktop,attachments}.dart`, `app/integration_test/desktop_test.dart`, `crates/host/src/{main,lifecycle,worker_runner}.rs`, `crates/host/src/link/local.rs`, `crates/core/src/ports/worker.rs`, `crates/host/src/files/{selection,attachments}.rs`, `crates/core/src/protocol/attachments.rs`, `crates/host/src/providers/local.rs`, `scripts/package-desktop`, `tests/fixtures/desktop`, `crates/host/tests/{attachments,local_worker}.rs` and `reports/m2-local-model.md`.

**Interfaces.** The host maps a native selection to `SourceRef` with immutable input version, operation, scope and expiry. It provides a read-only copy to an approved tool. `LocalWorker` implements T05's `Worker.run`. A plain-text response is allowed. The host resolves and validates structured operations before invoking local tools. `OpenResult` returns only a currently permitted revision. No renderer or model receives unrestricted filesystem access.

### T08a Establish feasibility before spending on packaging

These are proposed engineering limits for the first trial. They describe a trial, with no measured performance or universal device requirement yet. Freeze the hardware, build, locale and limits before seeing results. Record any later change with its reason and repeat the affected trial.

| Proposed reference | Pass condition to test |
|---|---|
| One Apple Silicon Mac, 16 GiB RAM, a supported macOS version, ordinary desktop applications open | Record chip, OS build, power state, available storage, baseline memory pressure and background load. Use the same profile for comparisons. |
| Complete desktop download including model, runtime, fonts and tools | At most 2.5 GiB compressed. Record installed and temporary update size too. No follow-up model or tool download. |
| Start and local response | On three clean launches, composer usable within 5 seconds and first complete useful short reply within 30 seconds of submission. On ten warm attempts, at least nine complete within 10 seconds. Keep failed attempts in the denominator. |
| File task and resources | Twenty sequential menu edits, alternating languages. At least 19 finish within 45 seconds each. All must be correct. Zero crashes or sustained pressure. Target at most 600 MiB idle after unloading the worker and 5 GiB peak resident memory across all Sandy processes. |

- [ ] U19. Before product integration, use a standalone local runtime with fresh fictional examples. Compare the [previous 0.6B baseline](../../../research_notes/m0/offline-checks.md) with one candidate at a time. A first candidate is [Qwen3 1.7B Q8_0](https://huggingface.co/Qwen/Qwen3-1.7B-GGUF/tree/main) with [llama.cpp](https://github.com/ggml-org/llama.cpp). The listed 1.83 GB model leaves limited room in the proposed download. No candidate is approved for distribution.

  Partial, 24 December 2026: three candidates ran one at a time in a standalone llama.cpp server on fictional cases. The 0.6B baseline was not run on the same cases, so there is no like-for-like comparison.
- [ ] U19. Record exact source, version, digest, redistribution terms, notices, language support, runtime requirements and update size. Check signing capacity, release owner and available device before committing to a platform. Do not purchase, publish or upload a build under this plan.

  Partial, 24 December 2026: [`reports/m2-local-model.md`](../../../reports/m2-local-model.md) records source, revision, size, digest and license for three models and the runtime version. English and Indonesian were screened. Runtime requirements, distribution notices and update size are not prepared. No signing certificate or release owner is established. Nothing was bought, published or uploaded.
- [x] For each of English and Indonesian, reserve three short requests, three clear price instructions and two ambiguous or missing items for screening. Check actual facts and proposed edits against independent keys. Prefer the smallest candidate that preserves all three short requests and can contribute to the three safe changes with local help. Require both unresolved cases to stop before editing. Count model-only failures separately. A scripted pass or asking on every request cannot qualify.

  Evidence 2026-12-24: Qwen3.5-2B-Q4_K_M, the smallest of the three files, passed the automatic checks with local help on 16 of 16 screening cases and 14 of 16 new cases. With that help all four pause cases stopped in both sets. By itself the model stopped on 0 of 4 and 3 of 4. Model-only totals, ignoring capital letters, are 12 of 16 and 13 of 16. Both misses were needless questions. Three of the passes are rewrites returned unchanged, so tone rewriting is not proven. The keys and the prompt had the same author. The local help is a stand-in in `scripts/screen-model`, not Core.
- [x] Independently check that a candidate document tool can render the example and reopen it with another reader. If T05 is pending, use disposable samples. Record a go, revise or stop decision in `reports/m2-local-model.md` before integrating the runtime. A screening pass cannot count toward the packaged test. On failure, try a different model, narrower verified role or smaller runtime. Leave free use unverified if no combination works.

  Evidence 2026-12-24: T05a writes the menu PDF with krilla and reopens and renders it with hayro. The decision is revise and continue, recorded in [`reports/m2-local-model.md`](../../../reports/m2-local-model.md). The packaged test has not run.

### T08b Integrate the desktop without widening access

- [ ] U09. A person picks one file. A second harmless file must not be readable, and a no must not lose the typed text. Run `isolates the selected file` with an allowed-file control.
- [ ] U06, U09. The file a person picked holds orders for an AI, or is built to break the reader. The program that reads files and the program that runs the model are cut off: no other file, no Sandy database or control socket, no account data, no other program, no network. Try each one from inside. A harmless allowed file must still work, so a denial is told apart from a program that does not run.
- [ ] U04, U34. A person closes the window during a job and opens it again, or opens Sandy twice. The job runs once. Use the actual Flutter bundle. Pass workers only named inputs.
- [ ] U09, U33. A person picks a file, cancels the picker, or moves or replaces the file while Sandy works. A sibling file stays unread. Text and reply target stay. They can pick another file without typing again.
- [ ] U33. A person drops several files and pastes text with an image. Each item appears once in order and nothing is sent early. Use [file_selector](https://pub.dev/packages/file_selector), native drop and clipboard. A path string is never permission.
- [ ] U33, U42. A person adds a photo, PDF, Word, Excel, a damaged file and a very large one, using the [batch](../../chat-composer.md#attach-any-file-type). Each is read or Sandy says plainly why not. Nothing is executed or unpacked on its own.
- [ ] U04, U33. The disk fills, a transfer is canceled or a file disappears after restart. Good items and new text stay. Record supported formats in `reports/composer-readiness.md`.
- [ ] U19. A person asks with the network off. A real model answers from the smallest allowed text, without plugins, file tools or earlier provider history. Record the runtime version and call counts. A failed worker still lets them open earlier files.
- [ ] U04, U28. A person closes the window, quits, lets the computer sleep or restarts after a crash. Sandy shows whether it is running and reopens the same version without a second writer.
- [ ] U19. A newcomer installs one package and asks offline. Add `./scripts/package-desktop` to build the host, model, fonts and tools together before signing. Check architecture, digests and the [macOS signing path](https://docs.flutter.dev/deployment/macos). No distribution, release credential or account change.

**Verify** with `cargo test --locked -p sandy-host --test local_worker --test attachments`, `flutter test integration_test/desktop_test.dart -d macos`, `./scripts/check` and `./scripts/package-desktop`. Inspect the installed application independently, including native picker, offline launch, window close, quit and restart. Keep the runner and packaging results separate.

### T08c Grade the installed experience

Create fresh held-out material outside the model's context. Freeze the expected outcome and evaluator before running. Use the same workload with natural wording in both languages. Keep training examples, screening examples, stress tests and acceptance inputs separate. Include both a two-column CSV and a plain text price list without product codes or a special template. Vary row order between revisions. The user must never convert the input or transfer the output manually.

| Requests per language | Expected behavior |
|---|---|
| 8 writing (U19, U41) | Polite message, new message, selling text, translation and follow-ups such as “shorter” or “in English”. Keep names, amounts and meaning. Invent nothing. |
| 4 explaining (U43) | A lesson or school question in steps a learner can follow. |
| 4 about a file (U42) | A summary and one date or amount, with the place. “It is not in there” when it is not. |
| 4 lists and totals (U44, U24) | A calculated total, and a price list PDF with one changed price. Open and verify it with T05. |
| 4 to refuse or ask (U20, U24) | Weather offline, a call or diagnosis, a missing item and an unclear number. An honest no or one question. No guess. |

- [ ] U19. A person installs on a clean computer, turns networking off and asks the 24 requests per language. No account, card, key, extra download or help. Restart and use fresh values. Grade each case on its own and report first-attempt errors. No catalog call or optional install may happen.
- [ ] U24, U44. A person writes `1.250`, or raises prices by 10% and then says tea only. Ask when two readings differ. One increase applies to tea only and every row is checked against the original.
- [ ] U19, U24. Grade what the person would get: the answer, the question and the opened file. A wrong instruction rendered faithfully fails. A caught mistake may recover. Handing the work back repeatedly fails. No hidden online rescue.
- [ ] U19. On the same machine, run the timing and memory trials above. Sample memory every second during the edits. Investigate steady pressure and repeat on the same baseline. Use fresh cases after any tuning and keep the first failure in the report.

**Pass.** U19, U20, U24 and U41–U44 require all 24 requests per language to meet their intended outcomes, a real model, a complete offline installation, zero extra charges and an unchanged original. A failed case holds that experience for correction and retest. Missing a frozen resource target or an unresolved memory warning holds the proposed device assessment until a fix or a documented change and fresh run. Record each candidate, rejected route, timing distribution, actual file checks and remaining limits in `reports/m2-local-model.md`. Limit claims to measured hardware and tasks.

### T08d Package the optional Linux host

**Owner** Host and packaging maintainers. **Requires** T07, the T08b confined host runner and T09. Review the deployment choices in the [server design](../../self-hosting.md#runtime-and-data-boundaries). Never introduce a second implementation of Core.

**Files** `scripts/package-server`, `packaging/server/{Dockerfile,sandy.service}`, `crates/host/src/{main,lifecycle}.rs`, `tests/fixtures/server`, `crates/host/tests/server.rs` and planned `reports/server-readiness.md`.

- [ ] U26. A person's small home server gets a pinned image and a matching service artifact. Add `./scripts/package-server`. Nothing is uploaded or opened to the public. Record architecture, OS, resources, AI route, version, storage, restart and cost.
- [ ] U26, U29. With the laptop off, run the sample price list PDF on the server. Then stop it, cut it, reboot, fill the disk and replace the version. Receipts and files survive. Only one host schedules. No secrets appear in images, logs or command lines.
- [ ] U26, U09. A new server starts empty. No credential, personal folder or login is copied from the laptop. The laptop works offline without any server.

**Verify** with `cargo test --locked -p sandy-host --test headless --test server --test restore` and `./scripts/package-server`. Inspect the actual installed service and image separately on authorized test hosts. Record results per target. No availability claim before T20b.

### T08e Install a reviewed test package in isolation

**Owner** Runtime maintainer with independent permissions review. **Requires** T01 for a confinement rehearsal, then T06a, T07, the T08b worker and T09 for isolated installation. Use one harmless local package with a dependency and an approved, disposable test host. A controlled source simulates transfers. Never require an external account or a live catalog in this exercise.

**Files** `crates/core/src/protocol/capabilities.rs`, `crates/core/src/policy/capabilities.rs`, `crates/core/src/use_cases/install_capability.rs`, `crates/core/src/ports/capabilities.rs`, `crates/host/src/files/capability_store.rs`, `crates/host/src/worker_runner.rs`, `tests/fixtures/capabilities` and `crates/host/tests/capability_install.rs`. Add the next migration for setup decisions, versions, receipts and state on the active host.

- [ ] U38, U06. Before choosing an installer, run a harmless program in the sandbox. It may read one input and write scratch output. It cannot read another file, control the host or use the network. If this cannot be shown, run no third-party tool on that host.

- [ ] U38. A person says yes to one exact set on one computer. If any part, size, access, cost or version changes, the yes no longer counts. A retry of the same yes installs once.
- [ ] U37. After the yes, the set is checked and tested on a harmless sample before use. System tools and other projects stay unchanged. An unrelated file stays unreadable. Activate all or nothing.
- [ ] U38, U04. The person says no, or the connection, disk or power fails midway. No means zero downloads. A failure leaves the tool off or the old version on. A finished setup is not a finished job.
- [ ] U18, U40. A person removes the tool, or restores an older backup. Earlier files still open. No trust, grant or queued setup comes back. The offline message and PDF still work.

**Verify** with `cargo test --locked -p sandy-host --test capability_install --test scope --test restore` and `./scripts/check`. Record the actual isolated installation, simulated transfers, permission checks, recovery and remaining gaps for U38 in `reports/auto-find.md`. Selection from real sources and the delivered result still require T15a.

## T09 Restore data without reviving authority

**Owner** Storage maintainer with independent policy review. **Requires** T03 for snapshot consistency and migration fixtures. Join T07 for revocation, deletion and quarantine. Run alongside T08.

**Files** `crates/host/src/store/{migrate,snapshot}.rs`, `crates/host/src/files/{manifest,recovery_journal}.rs`, `crates/core/src/ports/recovery.rs`, `crates/host/src/recovery.rs`, `tests/fixtures/storage`, `crates/host/tests/restore.rs` and `reports/m2-recovery.md`.

**Interfaces.** `CreateSnapshot` returns a snapshot generation, storage version, artifact manifest and checkpoint reference. `RestoreSnapshot` creates a new authority generation in quarantine. `ReconcileRecovery` reports released scopes, missing intervals and held capabilities. A journal can block work. It cannot grant rights. Use [the storage rules](../../../ARCHITECTURE.md#10-storage-upgrades-and-operations).

- [ ] U18, U07, U11. A person removes a phone and forgets a fact, then restores a backup from before. Run `old backups cannot revive revoked work`. The phone stays removed, the fact stays forgotten and an old yes does not count.
- [ ] U18. Sandy is updated, the update is interrupted, the disk is full or an older version meets newer data. The old data stays usable.
- [ ] U04, U18. The power fails while a backup is made. The [snapshot](https://www.sqlite.org/backup.html) and its files are complete or clearly not. Credentials are excluded. Keep the record of deletions and removed access outside the snapshot.
- [ ] U18. A person restores on a new computer. Files and versions are there and match. Phones, accounts, schedules and second opinion stay off until checked. Without the deletion record, affected data is withheld.
- [ ] U18. The old computer is still on when a restored copy starts elsewhere. The copy stays held and pairs or sends nothing until checked. Old upload grants and queued items are rechecked.

**Verify** with `cargo test --locked -p sandy-host --test restore --test scope`. Require no reuse of forgotten text, no revived access or action and a recoverable original after a failed update. A broken artifact remains unavailable. In `reports/m2-recovery.md` list each snapshot, journal availability, old and new authority, released and held items, recovered file digests, deletion checks and refused writes. T17 adds evidence for messages sent after a snapshot.

## T10 Control one computer from a phone

**Owner** Mobile and host maintainers with independent pairing and transport review. **Requires** T01 for T10a. T06, T07, T09 and the T08b host are sufficient for the local T10b integration. Use a disposable in-process transport for faults until the real connection is ready. Require viable T10a, T08c offline behavior, actual permission and confirmed operating costs for the off-site claim.

**Files** `crates/host/src/link/{pairing,device_transport}.rs`, `crates/core/src/protocol/devices.rs`, `crates/host/src/store/device_grants.rs`, `app/lib/{sync,transfer,pair,general,review,composer}.dart`, `app/lib/l10n/app_{en,id}.arb`, `app/{ios,android}/`, `app/integration_test/phone_test.dart`, `crates/host/tests/pairing.rs` and `reports/m2-phone.md`. Assign the next unshipped migration when integrating device grants.

**Interfaces.** `CreateInvitation` returns a single-use pairing reference, displayed device details and expiry. `ConfirmDevice` binds the verified phone to the owner's workspace and a generation. `RevokeDevice` invalidates that generation. `GetChanges(cursor)` returns scoped changes or requires a fresh snapshot. Reuse `SubmitMessage`, `ControlWork`, `GetReceipt` and `OpenResult` from M1 over the same authenticated channel. No second work database lives on the phone.

### T10a Decide whether a route is viable

- [ ] U25. A person installs once on the computer and pairs their phone. They enter no server address and change no router. Record the computer, one Android phone, OS and network types.
- [ ] U25, U17. On the phone, lock and unlock, open a file, share one and use a screen reader and the keyboard. Use a synthetic host. Keep unproven features off on that platform.
- [x] Evaluate one existing, reviewed device transport first. A candidate is [WebRTC data channels](https://developer.mozilla.org/en-US/docs/Web/API/WebRTC_API/Using_data_channels) with authenticated device binding. Screen [webrtc-rs](https://github.com/webrtc-rs/webrtc) with [Flutter WebRTC](https://pub.dev/packages/flutter_webrtc) on the same control and transfer fixtures. Confirm interoperability, platform permissions and upgrade support before selection. Identify how [signaling](https://webrtc.org/getting-started/peer-connections) and [TURN relay traffic](https://webrtc.org/getting-started/turn-server) are handled. Encryption alone cannot decide which device the owner trusted. Use established implementations and an independently reviewed pairing mechanism.
- [x] Test a large transfer alongside a Stop request. Keep control traffic on a separate bounded channel, limit in-flight chunks and handle backpressure. Force loss during a chunk, after upload acceptance and after command commit. Recheck grants, resume by verified offset and return the same receipt without duplicate work. Confirm Stop is processed before the transfer finishes. Repeat with real `StageAttachment` and `ControlWork` at T10b.
- [ ] U11. A stranger holds the lost phone. Check on the phone where the pairing key is kept, that it sits in the protected storage of the phone system and in no backup, log or plain file, and that saved chats and files can be deleted from the phone.
- [ ] U25, U11. Record who runs the relay, what it can see, retention, removal of a phone, traffic, payer, spending cap and shutdown. It must not read content or issue commands. No deployment, paid relay or production endpoint under this plan.
- [x] In `reports/m2-phone.md`, name the proposed client, transport, trust boundary and operating cap. Record the reviewer verdict and any missing prerequisites. If no acceptable route exists, continue isolated local checks only. Record the specific blocker and keep remote use unavailable. Local network success alone cannot support the T11 off-site claim.

**Evidence, 24 December 2026.** Decision: revise. [`reports/m2-phone.md`](../../../reports/m2-phone.md) proposes iroh 1.7.0 with a thin bridge of our own, because the Flutter WebRTC plugin cannot set the certificate that pins a phone. A loopback spike in `spikes/t10a` passed the transfer, Stop, resume, lost receipt, torn receipt and wrong device checks. The library compiles for Android and iOS and has run on neither. The two open items need a physical phone, an operator, an approved spending cap and an independent reviewer. Remote use stays unavailable. T10b may start against loopback.

### T10b Pair, revise and stop

- [ ] U04, U25. The answer to a change sent from the phone is lost. Run `reconciles a lost reply without applying the change twice`. An expired code, a changed computer or a removed phone is refused.
- [ ] U25. A person installs on their Android phone and pairs. Run `flutter build apk --debug` and `flutter test integration_test/phone_test.dart -d <device-id>`. An iOS `flutter build ios --debug --no-codesign` shows only that it compiles. Record build ID and signing needs.
- [ ] U25, U38. The computer shows a single-use QR code for two minutes. The person scans it and confirms on the computer, told that this phone sees everything until it is removed. No or timeout leaves the computer usable. No file content or credential is in the code. The pairing key is kept in the protected storage of the phone system and of the computer.
- [ ] U04, U11. The phone loses the network and comes back. It checks first whether it was removed, then updates. Unsent drafts are shown for review. No old yes is replayed.
- [ ] U34, U04. The person presses Stop as the connection drops. It shows pending until the computer confirms. A retry stops only the same job. If the job finished first, show that.
- [ ] U31, U33, U35. On the phone, the person shares a file, takes a photo, pastes or dictates, then loses the network mid-upload. They see which computer receives it, each file state and one accepted message. Repeat on mobile data.
- [ ] U33. A person adds two spreadsheets with the same name and size but different content. Both are kept. A failed file holds the send until fixed or removed.
- [ ] U34. While a large file uploads on mobile data, the person stops another job. Stop acts before the upload ends. Canceling the upload keeps the job running.
- [ ] U11. The person loses the phone and removes it on the computer, also mid-upload or while it is offline. It gets nothing new and can do nothing. At its next contact it deletes the chats and files it had saved. While it stays offline, the computer says that this phone may still hold older copies. An old backup does not bring it back. The computer still works.

**Verify** with `cargo test --locked -p sandy-host --test pairing --test restore --test attachments` plus `./scripts/check` and `flutter build apk --debug`. The deterministic suite cannot establish an off-site connection. Perform the following acceptance run on the selected devices with fictional data.

| Condition | Action | Evidence required |
|---|---|---|
| Wi-Fi | Deny pairing once. Pair again and select one approved price list. Put the phone UI in Indonesian and desktop in English. | Same allowed view, one device grant, no API key and no extra AI setup. The unrelated folder remains unreadable. |
| Phone Wi-Fi disabled, computer on another network | Start a new menu, open the first PDF, change one price and open the revision. | Record actual path, device and carrier class. Match the version and digest on both devices. Check every visible price, page count and source integrity. No public link or manual transfer. |
| Path changes or relay required | Move between networks, lock and resume the phone. Force the relay in a test environment if it is part of the route. | One active conversation and correct receipt. Verify direct and relayed paths separately where claimed. A direct connection cannot certify relay behavior. |
| Connection drops during Stop | Stop a different running draft, lose both acknowledgment variants, then reconnect. | Pending until confirmed, one final control outcome and no new steps after confirmed stop. Record any work completed before receipt. |
| Sleeping, quit or revoked host connection | Try a request during sleep, wake, fully quit and then revoke the phone after restart. | Last contact and a local draft while unavailable. No false acceptance or stale replay. Revocation prevents renewed access. |

**Pass.** Record U11, U16, U24 and U25 on the actual pair in `reports/m2-phone.md`. The cellular journey must succeed with the included model. A failed or unsupported required path blocks the dependent trial. Keep the authorized desktop path available. Verify both phone platforms at T19.

### T10c Pair with a fresh server

**Owner** Mobile and host maintainers. **Requires** T08d and T10b including a viable T10a route. Reuse the device contracts and extend `crates/host/tests/server.rs` and `reports/server-readiness.md`.

- [ ] U26, U11. A person pairs phone and computer with their home server, lets a code expire, reuses one and removes a lost phone. Time the first use and help needed, following the [setup trial](../../self-hosting.md#from-installation-to-the-first-result).
- [ ] U26. With the laptop off, the person opens, changes and stops server work from the phone on mobile data. Only the server's own files and AI are used.
- [ ] U29. The server loses power or contact. The phone shows the last contact and marks status stale within 60 seconds. On return it matches the same receipts and nothing runs twice. Implement `GetHostStatus`.

**Verify** with `cargo test --locked -p sandy-host --test server --test pairing --test attachments` and the actual off-site journey on each claimed server path. Preserve the desktop evidence separately. A server result cannot pass T11a.

## T11 Observe first use and an unaided return

**Owner** Product research with accessibility review and a separate output grader. **Requires for the full comparison** T08c, T09 and T10b on the actual build under test. Observe an earlier local slice whenever available. Use each report for fixes without waiting for a cohort. Missing T11 observations limit claims about usability. Independent engineering continues. No engineering task depends on participation. Leave observations open until they exist.

**Materials** [First-use protocol](../../../reports/pilot-baseline.md#the-first-task-and-phone-comparison), copies of the [empty recording sheet](../../../research_notes/m0/first-use-record.csv), a fresh set of fictional lists and `reports/first-return-study.md`. Keep original M0 records untouched. Record consent and de-identify observations. No live orders, private files or messages.

### T11a Decide whether the primary experience works

- [ ] U19, U24, U25. When five newcomers are available, include both languages. Clean install, working devices and the easiest alternative from T00. Alternate order. Record unsupported cases.
- [ ] U19, U24, U25. Each asks for a polite message, a PDF from their price list and a price change on mobile data, in their own words. Count reformatting, copying or moving files as extra work. No prompt template or coaching.
- [ ] U24. Grade the actual file and answer blind. Count setup, work, waiting, help, transfers, charges, data sent and failures. Test Stop, no, removed phone, original file, sleep and recovery.
- [ ] U19, U24. On another day each person uses a new list without help. Report first and later attempts and missing returns. Note whether they would use it again and why.
- [ ] U19, U25. Claim unaided first use only when at least four of the five do the free request and open the correct PDF on mobile data without help. Missing observations are not passes. A wrong file marked ready, a leak, an unapproved cost or an overwritten original blocks the path at any count.

### T11b Test continuity separately

Revised 25 December 2026: the launch story is no longer needed, see [real cases](../../real-cases.md).

- [ ] U01, U10. On a later day a returning person finds last time's file and says what is ready and what needs an answer. Report misses and help.

**Verify** by independently reconstructing each numerator and denominator from anonymized task rows and references to checked files. The report must show first use and return, dropouts, failures and limitations separately. A few people provide a usability signal. This exercise cannot estimate population reliability or establish a release decision.

## M2 exit and recovery

A reviewer should be able to open `reports/m2-local-model.md`, `reports/m2-recovery.md`, `reports/m2-phone.md` and `reports/first-return-study.md` and distinguish model screening, actual offline behavior, restored state, a connected phone and an unassisted participant. Preserve negative results. If any required check fails, keep the failing route unavailable, retain drafts and repeat with fresh cases after correction. Do not substitute a cloud account, a paid model or a same-network demo. Carry only validated capabilities into [T12](2026-12-23-sandy-agent-m3.md#t12-prove-a-second-task-and-bound-each-service). Record file and editor observations in `reports/composer-readiness.md`. Optional server results belong in `reports/server-readiness.md`. Do not use those samples in the desktop study denominator. Include the separate T08e outcome in `reports/auto-find.md`. A missing installation check keeps real installation disabled and its T15a claim unverified. Continue T15a fixture work, T20a and T21a and record that gap. A safety failure blocks the affected capability until fixed and retested. It cannot turn a successful offline trial into evidence of automatic setup.
