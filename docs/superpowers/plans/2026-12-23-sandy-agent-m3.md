# M3 implementation plan for model choice and bounded assistance

[Plan and entry conditions](2026-12-23-sandy-agent.md) · [M2 evidence](2026-12-23-sandy-agent-m2.md#m2-exit-and-recovery) · [AI behavior](../../../SANDY-AGENT.md#7-token-saver-model-choice-and-ai-collaboration) · [Next milestone](2026-12-23-sandy-agent-m4.md)

**Goal.** Prove [Auto-Find the Right Tools](../../../SANDY-AGENT.md#auto-find-the-right-tools) on a job the computer cannot yet do. Compare two offers accurately using the included model and local tools. An eligible subscription can lead a job on its own. For difficult work, a second authorized service can challenge the draft. Return one answer, preserve the user's choices and keep routine work available for free.

**Entry.** Use T05’s result verifier, T07’s permission rules and T09’s recovery checks as each becomes relevant. Improve the build from T11 observations when available. Keep T11b findings specific to continuity. Use approved test sources and transfers for discovery and setup. No paid trial, sign-up, public release or real delivery follows from this plan.

**Scope.** The [first draft assessment](2026-12-23-sandy-agent-m5.md#t21-decide-what-is-ready) covers the free local task, T12 controls, T13 default and opt-out tests and T15a discovery. A real subscription, a second service, voice and the optional server are independent. Require direct evidence before enabling each. T14 and T15b feed expansion. Apply the [shared verification procedure](2026-12-23-sandy-agent.md#how-to-run-a-task). Give each route a refusal path and keep unsupported controls disabled.

## T12 Prove a second task and bound each service

**Owner** Integration, policy and host maintainers. Core owns conformance checks. **Requires** T05a for arithmetic fixtures, T08b–c for the actual offline model run, T03 and T07 for accounting and T12b for fake provider and sign-in checks. Recheck recovery after T09. Only paired interactions require T10b. Keep one capability per testable change and assess service eligibility separately.

**Files** `crates/core/src/protocol/services.rs`, `crates/core/src/work/quotes.rs`, `crates/core/src/policy/{routing,budget}.rs`, `crates/core/src/use_cases/{interpret,connect_service,handoff}.rs`, `crates/core/src/ports/worker.rs`, `app/lib/{ai_preferences,capture}.dart`, `app/test/capture_test.dart`, `app/lib/ai_usage.dart`, `app/lib/l10n/app_{en,id}.arb`, `crates/host/src/providers/{local,connected}.rs`, `crates/host/src/store/usage.rs`, `crates/host/src/worker_runner.rs`, `crates/host/tests/common/fake_provider.rs` and `crates/host/tests/{quotes,provider}.rs`. Add provider-specific files only with their supported integration. Add the next migration for scoped connections, budgets, reservations and checkpoints.

**Interfaces.** Keep `Worker.run` and `verifyResult` from T05. Introduce `DescribeService` returning upstream identity, client and model version, capabilities, language, authentication mode, execution limits, billing evidence and time checked. `SelectRoute` consumes task requirements, current grants, preferences and remaining limits. It returns a local operation, an eligible worker with reason, or a concrete blocker. `ReserveUsage` and `SettleUsage` operate on one root request, service and attempt. A model cannot select its own privileges. Describe capabilities per host, input type and operation. Keep dictation, full voice, file extraction, camera and live sharing independently selectable and independently revocable.

### T12a Transfer the workflow to a different job

- [ ] U21. A person has two offers and a minimum quantity and asks which is better. Run `compares whole packs including delivery` with the [supplier key](../../../reports/pilot-baseline.md#the-first-task-and-phone-comparison). Lowest unit price, a missing cost as zero or rounding down must fail.
- [ ] U21. The person asks in English or Indonesian with no account. The real model finds each amount, unit, delivery term and currency in the offer and shows where. Local code computes whole packs and adds delivery once. No silent currency conversion.
- [ ] U21, U44. A person needs at least 100 bottles of water. Shop A sells 24 for Rp45,000 and delivers for Rp20,000: 5 boxes, Rp245,000. Shop B sells 40 for Rp70,000 and delivers for Rp10,000: 3 boxes, Rp220,000. Show the Rp25,000 saving. If B's delivery is missing, ask, or say B wins below Rp35,000. No order is placed.
- [ ] U21. The person tries fresh offers with another winner, a tie, an exact multiple, a missing charge and a changed file. Grade answer, place and arithmetic separately. Nothing is ordered.
- [ ] U41, U21. After the comparison the person says “shorter” or asks “what if”. The same answer changes. A what-if changes no file.

**Verify** with `cargo test --locked -p sandy-host --test quotes` and an offline packaged run on the T08 reference machine. Preserve short-answer, menu and supplier results separately by language and task. A later paid success cannot rescue the required free path.

### T12b Select a route and reserve its cost

- [ ] U08. A person on a subscription reaches its limit while a paid route is nearby. With fake providers, nothing is sent or charged before permission and a charge is never counted twice.
- [ ] U08, U22. Opening, searching, scheduling, exact arithmetic and Stop need no paid call. Filter by allowed place, language, cost and reliability first. Honor “stay on this computer” and a chosen service.
- [ ] U36, U38. A person picks an action with the plus button or in plain words. It works with a checked, permitted route, or Sandy says why not and keeps the draft. A service's file limits never limit what may be added to Sandy.
- [ ] U37. A person asks for something no current tool does. Pass the missing step to T15a. No worker or reviewer installs software. Downloads, retries and service fees count in the same task limit.
- [ ] U42, U33. A person shares a partly readable spreadsheet or a file no reader opens. Only allowed, read parts go to a service. Sandy says what was read.
- [ ] Optional after T10c, U26. On the home server, use its own model or authorized connection. No silent upload, copied login or paid fallback. Record hardware, cost and actual inference.
- [ ] U08, U22. Before each call, reserve the most it can use against the request, user and service limits. Parallel attempts and retries never exceed a limit. Keep tokens, subscription quota and money apart.
- [ ] U04, U08. A call is canceled, interrupted or reports twice. Count it once. Free only proven unused capacity. Unknown extra charges block the call before anything is sent.
- [ ] U08, U23. With Token Saver on or off, one request upgrades at most once on its own. After two failures the same method stops and Sandy says why. Spend and sharing never grow to recover.

### T12c Connect one eligible service at a time

- [ ] U22, U09. A person connects, declines, interrupts or removes an AI service on the computer or phone, with a fake provider first. They see what would be shared and whose account is used. The draft stays and the free model still works.
- [ ] U19. A person who never connects anything still gets every free result offline. An optional local runtime really stays local.
- [ ] U22. The person signs in with the official client. Offer a connection only when sign-in, rights, terms and billing tests pass. Keys never reach the chat or model. Use only authorized test accounts.
- [ ] U22, U38. A person is asked to sign in for one step. They see service, reason, access and account, or choose another way. Cancel, wrong account, two returns, Stop, expiry and removal resume the step once or not at all.

| Route | Engineering exercise | What blocks activation |
|---|---|---|
| Codex | Evaluate the [local app server](https://developers.openai.com/codex/app-server/) and [managed sign-in](https://developers.openai.com/codex/auth/). Exercise a single-service draft with an eligible ChatGPT account and no other planning model. Check actual workspace policy and credited usage. | Wrong account, inherited metered billing, unsupported permissions, unclear credit use or missing proof of containment. |
| Claude Code | Evaluate the published, unmodified client. Check [product conditions](https://code.claude.com/docs/en/legal-and-compliance) and [plan behavior](https://support.claude.com/en/articles/15036540-use-the-claude-agent-sdk-with-your-claude-plan) for the exact mode. The user signs in with that client. Preserve its supported authentication choices. | A third-party Claude login or credential proxy, unverified distribution rights, unsafe execution profile, unbounded usage credits or silent switch to API billing. |
| Optional public guest request | Simulate refusal, a single previewed public excerpt, a rate limit and refusal in local-only mode. Require clear destination, retention, terms and zero extra cost before any real trial. | Private context, silent retry, automatic fallback, durable access or any dependence of the free local path on the guest service. |
| Other services | Add one bounded adapter with the same evidence. Support a text-only worker without tool calls. A metered connection remains optional and disabled in this pilot. | Unknown upstream, unverifiable cost or an untestable capability claim. |

- [ ] U22. A person with one subscription gets a checked result with no second account or key. A role that cannot be confined is refused. No support claim from simulation.
- [ ] U23, U04. The subscription reaches its limit or drops mid-task and a file was changed or removed meanwhile. Sandy continues with allowed, current material or says what is waiting. Nothing is repeated on its own.
- [ ] U23, U24, U25. The optional service runs out or is disconnected. The price list change from the phone still works with the included model, with no charge and no request to buy. Repeat with fake delivery at T17.

### T12d Verify voice and visual input

- [ ] U35. A person takes a photo or speaks, denies access, cancels, gets a call or loses the phone connection. Capture stops and temporary input is cleared. The draft stays.
- [ ] U35. A person dictates offline with a phone or computer. Try [whisper.cpp](https://github.com/ggml-org/whisper.cpp/blob/v1.9.6/README.md#memory-usage), `tiny` first, `base` if errors need it. Check notices, size, memory, battery, time and price errors by language. Typing works without it.
- [ ] U35, U16. A person dictates Rp45,000 in Indonesian and English, edits it to Rp48,000 and sends. Only the edited text is used. Audio leaving the phone needs a yes first and no leaves the draft.
- [ ] Owner, optional, never a condition of this task. A person talks live, interrupts, mutes, reads captions and returns to text, or shares a screen or window. Recording is shown and stops at once. A microphone yes never gives camera or screen access.
- [ ] U35. Run `flutter test test/capture_test.dart test/composer_test.dart`, then check recording, text and stop on each device and service. No unapproved transfer or lost draft. Record U33–U35 in `reports/composer-readiness.md`. Unproven media stays off.

**Verify** with `cargo test --locked -p sandy-host --test provider --test scope` and `./scripts/check`. Record U08, U09, U19–U25, U33–U35 and U38 where applicable in `reports/m3-services.md`. List version, permissions, actual destination, allowed task, usage certainty, scope, evidence and removal procedure for each route. Label fake checks explicitly. Disable a failing optional adapter without changing the user's selection or erasing work.

## T13 Add an optional independent review

**Owner** Core policy and client maintainers with integration review. **Requires** T12b and T12c simulated routes. Run the restored opt-out case with T09. A real service pair is required only for a live claim. Repository PR review and this optional product feature have separate permissions and state.

**Files** `crates/core/src/policy/collaboration.rs`, `crates/core/src/use_cases/review.rs`, `crates/core/src/protocol/review.rs`, `app/lib/ai_preferences.dart`, `app/lib/ai_usage.dart`, `app/lib/l10n/app_{en,id}.arb`, `crates/host/tests/common/fake_reviewer.rs` and `crates/host/tests/collaboration.rs`. Extend the protected recovery history and persist the preference revision.

**Interfaces.** Extend the T12 settings. `SetAIUsage(expectedRevision, tokenSaver, collaboration)` stores two independent preferences. Collaboration has automatic, explicit on and explicit off states behind one switch. `PlanReview` returns skip with reason or a bounded reviewer and budget reservation. `ReviewPacket` contains one evidence question, permitted excerpts, pinned work and preference revisions and expiry. `Critique` contains references, material differences and uncertainty. It carries no executable instruction.

| Setup or change | Required result |
|---|---|
| Default with fewer than two eligible services | No second call. Installation, one guest call, duplicate aliases, two models of one service or unverified upstreams cannot create a pair. |
| Second distinct service connected and authorized for review | Before the grant, explain the allowed excerpts, service, possible quota use and how to opt out. After the second grant the default is on, subject to any saved override. Recheck task rights before any call. |
| Routine request, a file the reviewer may not see or one-AI override | Zero automatic reviewer calls even with the switch on. A specific one-task request cannot override data or spending limits. |
| Eligible complex task with a tested pair | One lead proposal, at most one independent critique and one revision. Return one answer. Require exactly one critique in the eligible test. |
| Opt out, reconnect, add a third service or restore old data | Explicit off persists. A one-task review leaves it off. Suspend automatic review if the latest preference is uncertain. |
| Withdrawal, exhaustion, changed source or expired permission | Stop pending work. Drop stale criticism. Never forward it to the lead. Continue only permitted work and disclose an omitted material or requested check. |

- [ ] U13, U08. A person has two services, or two names for one. Run `counts upstream services and preserves opt-out`. Aliases count once. After switching off, restart and restore, no second call happens on computer or phone.
- [ ] U13. A person asks for a second opinion. One service drafts and another checks, only with permitted excerpts and no tools. If only one may see the material, one checked answer comes back with a note.
- [ ] U13. A person switches it off while a review waits or runs. It does not start or its result is discarded. One review asked after that leaves the saved setting off.
- [ ] U13, U09. A person sends several files, one AI may not see some. Removing the reviewer's access mid-transfer leaks no names or content. A one-message choice leaves the next message's default.
- [ ] U13. The person gets one answer checked against the real file. **See review** appears only after a completed review, with what changed and any disagreement.

**Verify** with `cargo test --locked -p sandy-host --test collaboration --test restore` and `./scripts/check`. Record U13 and actual call counts in `reports/m3-services.md`. Verify refusal, withdrawal, data flow and shared limits on each proposed live pair before enabling it. Join T15a before [T20a and T21a](2026-12-23-sandy-agent-m5.md#two-assessments). Keep the free path available even if every optional integration is unavailable.

## T14 Keep claims about a second opinion honest

Revised 25 December 2026: the scoring study is no longer needed, see [real cases](../../real-cases.md). What people do complain about is an agent that claims more than it did. T14 keeps the check for that.

**Owner** Evaluation maintainer who did not build T13. **Requires** T13.

**Files** `app/lib/l10n/app_{en,id}.arb` when a text claims too much, and `reports/review-quality.md`.

- [ ] U13. A person turns on the second opinion and reads what Sandy says about it, in both languages. No text promises a better answer. It says what was checked and by whom.
- [ ] U13. `reports/review-quality.md` holds a dated line: whether a second opinion improves answers is not measured, and what a measurement would need. It stays "not verified" until two eligible, authorized services were compared.

**Verify** by reading every text of the second opinion in the running app in both languages, with pictures, and `./scripts/check`.

## T15 Find the right tools and schedule a draft

### T15a Find, set up and use the right tools

**Owner** Runtime and Core maintainers with separate reviewers for component trust and output quality. **Requires** [T08e](2026-12-23-sandy-agent-m2.md#t08e-install-a-reviewed-test-package-in-isolation), T09, T12a’s checked local job, T12b and the T12c sign-in simulation for the host. Add T10b for the paired exercise. Work alongside T13 and T16. Keep T14, T15b, live subscription access, voice and server operation off this path.

**Files** Extend T06a's matching rules and T08e's installation contract. Add `crates/core/src/use_cases/resolve_capabilities.rs`, `crates/host/src/providers/catalog.rs`, reusable readers and output checks for the supported formats, shared decision text in `app/lib/l10n/app_{en,id}.arb`, the desktop and phone decision views, `tests/fixtures/capabilities` and `crates/host/tests/{discovery,capability_install,tool_result}.rs`. Reuse T03 receipts, T05 acceptance, T07 scope checks, T10 pairing and T12 budgets.

**Contract.** The lead describes required operations and output checks. Core matches the permitted inventory and queries a catalog adapter only for missing operations. Each candidate describes its input and output formats, publisher, origin, version, dependencies, supported hosts, required access, license, download size and running cost. Core can select a compatible combination, request one specific decision or record a gap. Preserve a minimal reason for selection or exclusion. A search result, installer receipt and checked output are separate records.

- [ ] U37. A person asks for a video from photos with no video tool. Run `a different catalog still solves the task` with a frozen build. Sandy must find a fitting tool, not a fixed name or first listing. A missing option is reported honestly. Use official and reviewed community sources and label dated snapshots. A listing alone never runs anything.
- [ ] U37. Sandy uses what is already there first. Searches name only general operations, never private text. A skill that only plans, a paid option, the wrong computer or too much access is rejected. It also works with a text-only model.
- [ ] U38, U06. Another maintainer checks publisher, source, license, pinned versions and isolation before a tool is offered. Unknown or withdrawn trust is refused. The newcomer is never asked to judge package safety.
- [ ] U37, U38. The person sees one **Install and continue** with computer, purpose, size, cost, access, publisher and versions on either device. After yes, a real reviewed tool is installed and tested with no terminal. A sign-in step continues from where it stopped. No password in chat.
- [ ] U09. During the real run the tool reads only the chosen photos. An observer confirms other files, logins and network places stay closed. A removed file is not used again. If this cannot be verified, the tool stays off.
- [ ] U38, U04. The person says no, loses the connection or removes access. They are not asked again for the same no. A different tool needs its own yes. A sign-in never allows an upload or a post.
- [ ] U36, U37. A person picks an installed tool with the plus button or asks in words. The same version is used. Two similar names are told apart. A removed version needs a new choice.
- [ ] U37. For each row below, one test removes the preferred tool and then all fitting tools. Sandy picks another or says nothing fits. A correct refusal is not a delivered result.

| Task family for fresh briefs | Independent checks |
|---|---|
| [Animated social video](../../../reports/pilot-baseline.md#auto-find-the-right-tools-comparison) | Start without a renderer. Use the included model, a real approved download and local processing with no AI account or extra fee. Play the exported MP4 independently, check motion, photos, wording, timing and framing. Repeat after a correction. Reopen both versions. |
| Turn fictional receipt photos into a table | Reopen the workbook with an independent reader. Compare rows, dates, currency, amounts and total against the source key. An unreadable amount must remain unresolved. |

- [ ] U37, U40. The video and the receipt table must really be made. A demo, a list or a finished setup does not count. A wrong file is rejected even if the tool says success.
- [ ] U40, U25. On the phone the person changes the video, opens it and reuses the tool with no new download. Disabling the tool keeps old files. Nothing is posted or charged.

**Verify** with `cargo test --locked -p sandy-host --test discovery --test capability_install --test tool_result --test provider` and `./scripts/check`. Independently repeat the real packaged runs. In `reports/auto-find.md` record U37, U38 and U40 by host, language, catalog revision, selected components, consent, setup and reuse counts, time, charges, actual file checks and gaps. Separate simulated and live evidence. Label simulated sign-in explicitly. A real connection stays unavailable until [T12c](#t12c-connect-one-eligible-service-at-a-time) passes for that service, including account switching, revocation and return to the job. Record a missing or assisted run as a gap in T20a and T21a. A false success, unauthorized action or leak blocks the affected route until corrected and retested. Neither outcome prevents an honest assessment of the rest of the build.

### T15b Schedule a draft

**Owner** Runtime and policy maintainers. **Requires** T07, T09 and T12b for scheduling with an approved built-in. Test a newly installed tool after T15a and a server job after T10c. Neither the schedule nor T14 delays T21a.

**Files** `crates/core/src/work/routines.rs`, `crates/core/src/protocol/routines.rs`, `crates/host/src/scheduler.rs`, `crates/host/src/store/routines.rs`, `app/lib/routine.dart`, `app/lib/l10n/app_{en,id}.arb` and `crates/host/tests/routine.rs`. Add the next migration for schedules and occurrences.

**Interfaces.** `SetRoutine` takes a separately confirmed trigger, time zone, source grants, approved procedure revision, output, limits and missed-run policy. `ControlRoutine` pauses, resumes or stops one schedule. A logical occurrence binds routine ID and scheduled local slot or reporting period. An equivalent schedule edit cannot create the same occurrence twice.

- [ ] U28, U38. A person asks for a reminder or morning overview. They see it before turning it on. An earlier install or login gives no right to run alone. Run `installation cannot authorize a send` with a counted delivery fake.
- [ ] U28, U06. Sandy offers a morning overview with time and zone. No leaves the request unchanged. Text inside a document never turns it on.
- [ ] U28. The computer is off for days. On return the person gets one current overview, or a note that it did not run and why. Past reminders are skipped. Check times that are skipped or repeated with a fake clock. Allowed things are not asked again.
- [ ] U28, U18. The person pauses, resumes or stops it, or a source is unreadable or removed. A run happens once. A restored backup holds schedules until approved.
- [ ] U28, U26. After T10c, the home server makes the morning PDF with no phone or laptop connected. Show the time and limit first. Restart or move the clock back. It does not run twice and no extra cost appears.

**Verify** with `cargo test --locked -p sandy-host --test routine --test restore --test scope` and `./scripts/check`. Verify U28, U06 and U09 using a counted draft store and zero delivery calls. Add a routine search result to the T07 test. Record the tested schedule, clock transitions, permissions and rollback in `reports/m3-services.md`. For enabled server paths also run `cargo test --locked -p sandy-host --test server --test routine` and record U28 in `reports/server-readiness.md`. Keep simulated time distinct from the T20b overnight trial.

## M3 exit and recovery

Demonstrate the offer comparison with optional services disconnected. Show an unseen request, a new installation, an independently checked result and a revision that reuses the tool. Show the exact reason a route was excluded and an opted-out review after restore. For T15b separately demonstrate missed-run recovery without any send. A policy failure disables that route, invalidates pending packets and preserves unresolved reservations. A failed capability update restores only a verified prior version with no expanded grants. The [delivery simulation](2026-12-23-sandy-agent-m4.md) uses the same scope, reservation and recovery rules. Its prerequisites do not include live model access.
