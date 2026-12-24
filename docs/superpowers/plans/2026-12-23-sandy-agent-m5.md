# M5 implementation plan for pilot and expanded readiness

[Plan and entry conditions](2026-12-23-sandy-agent.md) · [Language guide](../../localization.md) · [Contribution guide](../../../CONTRIBUTING.md) · [Acceptance scenarios](../../../SANDY-AGENT.md#acceptance-scenarios-for-the-capabilities-being-released)

**Goal.** Decide exactly which tasks people can complete without help, on which devices and in which languages. Show whether the result saves work compared with the easiest existing route and whether contributors can change one part without breaking the others.

**Design.** Use the same Core, one Flutter application, typed contracts and generated ARB catalogs. Build on the T01 checks, T08 packaged artifact, T10 paired connection, T12 provider boundary and [T15a tool selection and setup](2026-12-23-sandy-agent-m3.md#t15a-find-set-up-and-use-the-right-tools). No new runtime or release service belongs in this milestone. Use the [shared verification procedure](2026-12-23-sandy-agent.md#how-to-run-a-task).

## Two assessments

| Assessment | Entry | Evidence allowed | Decision |
|---|---|---|---|
| First draft-only assessment | Technical work through T13 in pilot scope including T08e, plus T15a, then T20a → T21a | Check the packaged local model, tool discovery, approved installation, actual outputs and reuse. Record one computer, one phone on mobile data, both primary languages and any first-use observations separately. | Continue, narrow or hold a specific claim. No live sending or public release. |
| Expanded assessment | T21a decision and the T15b and T16–T19 checks for the scope claimed, then T20b → T21b with fresh results | Recheck the first experience, claimed devices, languages, services, routine behavior, chat input against both reference apps, simulated delivery recovery and optional server operation. | Record supported combinations, missing evidence and deferred work. No automatic publication or deployment. |

Record a local decision even when field, platform or service evidence is missing. T00 supplies alternatives and T11 supplies feedback. Both can inform later changes. No participant count controls a branch, merge, local build or next milestone. Never synthesize a participant. An absent observation leaves only the relevant claim unverified.

T20a fixtures can start at T03. The complete pilot rehearsal needs T13’s deterministic checks and T15a. Run T20a and T21a even if a required observation is missing. Report the narrower verified scope and withhold the unsupported recommendation. A real pair is optional. Assess the actual editor, safe files, Auto-Find and supported device combination at T21a. Keep T08d, T10c, T12d, T15b and T16–T19 independent. At T20b and T21b recheck the expanded build with the [composer comparison](../../chat-composer.md#how-to-prove-it-feels-right) and a [separate server assessment](../../self-hosting.md#evidence-for-a-supported-configuration). Full coverage requires both phone platforms. Name missing features and verify that unsafe or unproven routes remain disabled.

## T18 Verify additional languages and accessibility

Revised 25 December 2026: M1 to M5 ship English and Indonesian, see [real cases](../../real-cases.md). Further languages stay in the [localization guide](../../localization.md#planned-coverage) and get the same checks when they ship.

**Owner** Localization and platform maintainers. **Requires** T02 for catalogs. The expanded matrix uses T10b and stable user-facing states from T13, T15a and T17, plus any claimed routines. Fluent human review is evidence for a language claim. No translation waits on a future feature.

**Files** `app/lib/l10n/app_{en,id}.arb`, `app/lib/{locale,format}.dart`, `tests/fixtures/locales`, `app/test/locales_test.dart` and `reports/language-readiness.md`. Update the English and Indonesian catalogs with any missing strings. Keep translations separate from English documentation.

**Interfaces.** Reuse `resolveLocale` and `ComposerDraft`. A locale registry entry binds a language tag, fallback policy, direction, supported catalog version and review status. The client receives stable action codes and typed amounts, dates and choices. The reviewed document, target and approval refer to the original bytes and IDs.

- [ ] U16. A person switches English and Indonesian while typing. Run `language changes preserve the intended action`. No raw key, lost draft, early send or cut recipient. A complete view still works.
- [ ] U16. A person does the same journeys in English and Indonesian, also after following the device language again. Release only reviewed text.
- [ ] U16, U17. A fluent reviewer runs the [release checks](../../localization.md#release-checks) in both languages. Freeze the text before T19 and add physical phone notes there.

| Checks | Concrete proof to include in the language report |
|---|---|
| L1–L2 | Offline first launch and restart, chosen language, complete messages and no request to an outside translator. |
| L3–L4 | One question seen in two languages, one valid answer. Keep month, time zone, currency, unclear dates and the reviewed file unchanged. |
| L5 | Narrow screen, large text, keyboard only and a screen reader. Inspect screenshots and use the screen. |
| L6 | A missing safety text or old client keeps risky buttons off and the draft safe. |
| L7 | Reviewer, language, build, platforms, flows, open defects and results by language. |

- [ ] U16. A person uses Indonesian on the phone and English on the computer while checking an English document. The document stays unchanged. Asking to translate it makes a new version that needs a new yes.
- [ ] U16, U31, U33–U36. A person switches language while typing with a queued correction and files half added. Text, prices and status stay. A screen reader announces them and nothing sends by itself.
- [ ] U37, U38, U16. A person switches language while a tool install or sign-in waits. The tool, size, price and choice stay. A screen reader tells yes, no, unavailable and partial apart. Exercise U37, U38 and U40 in both languages.
- [ ] U19, U24. Run T08 and T12 again with new input in each claimed language. Check prices, items, quantities and missing amounts. Name any language that changes only the screen text.

**Verify** with `flutter test test/locales_test.dart test/language_test.dart test/composer_test.dart` and `./scripts/check`. Require U16, U17, L1–L7 and a human review for each shipped language. A frozen catalog allows T19 to run while full platform evidence remains open. A failed new pack stays unavailable. A regression in an existing language blocks the affected build until corrected.

## T19 Prove both phone platforms away from home

**Owner** Mobile maintainer with connection and accessibility review. **Requires** T10b for sharing and notification work. Add T17 cases and T18’s frozen catalog candidates for the final matrix. Rerun affected cells after a string or behavior change.

**Files** `crates/host/src/link/device_transport.rs`, `app/lib/{pair,review,share,notifications}.dart`, `app/lib/sync.dart`, `crates/host/tests/device_sync.rs` and `reports/device-readiness.md`, with related evidence in `reports/composer-readiness.md` and `reports/server-readiness.md`.

**Interfaces.** Keep T10's session and receipts. A notification contains a generic hint and an opaque reference only. Resolve it after current authorization. A shared attachment first becomes a private local draft. The user selects a destination before transfer. New device features cannot change the owner's grants.

- [ ] U25, U04. The phone changes network while a result is open. Run `recovers an opened result after a network change`. A second notification does not answer twice. An expired code or removed phone keeps the draft, and a new valid action still works.
- [ ] U25. A person uses a real iPhone and a real Android phone on Wi-Fi and mobile data with the [T10 matrix](2026-12-23-sandy-agent-m2.md#t10b-pair-revise-and-stop). Check builds and record device, OS, network, path and permissions.
- [ ] U24, U25. On each phone, change a price on mobile data and open the PDF. It matches the computer. Lose the connection during Stop, let the computer sleep and remove the phone. It resolves once or says not certain.
- [ ] U37, U38, U40. On each phone, ask for a video with the tool missing. Say yes once, lose the reply and get one receipt. The tool installs on the named computer only. Play the video on mobile data.
- [ ] U33, U11. A person shares a picture, cancels once, then sends it. A notification shows no content. With push off, the next refresh still shows the question. A removed phone gets nothing.
- [ ] U31, U33–U35, U17. On both phones, with touch and hardware keyboards, large text, VoiceOver and TalkBack, add files, dictate, take a photo and lose the network during upload. The draft returns. Record gaps.
- [ ] U26, U29. Where T10c passed, turn the laptop off and use the server from the phone on mobile data. Disconnect and return. Check the result, stale status and phone removal.
- [ ] U45. A person presses Send on a locked or dropping phone. No offline yes is sent. A removed or old app fails safely. Count calls at the independent endpoint.

**Verify** with `cargo test --locked -p sandy-host --test device_sync --test pairing --test delivery_recovery` plus `flutter test test/composer_test.dart` and actual device evidence. When T12d capture is included also run `flutter test test/capture_test.dart`. For U10, U11, U16, U24, U25, U37, U38 and U40 report each OS and network separately. An emulator, responsive layout or successful Android result cannot establish iPhone behavior. A missing required cell leaves full two-platform readiness open.

## T20 Rehearse upgrades and contributions

**Owner** Repository and release maintainers with independent storage, client and integration review. **Requires** T03 for early compatibility fixtures. Join T13 policy and T15a for the full T20a rehearsal. T20b follows the recorded T21a assessment and relevant T15–T19 changes. A local assessment with open field observations can advance.

**Files** `.github/workflows/checks.yml`, `.github/CODEOWNERS` when real owners agree, `crates/host/tests/{protocol,upgrades}.rs`, `tests/fixtures/compatibility`, `CONTRIBUTING.md` and `reports/contributor-trial.md`.

**Interfaces.** Maintain separate protocol, storage, catalog and application versions. Save independently versioned, fictional fixtures for the oldest supported client, previous supported minor, current build and incompatible writer. With one protocol version, explicitly identify simulated compatibility examples. Never imply a previous release exists.

### T20a Minimum checks for the first pilot

- [ ] U18, U04. A person updates the computer but not the phone, or during a job. Run `older clients cannot reinterpret a choice`. An old app can read but not act in a changed way. The draft stays and one job keeps one receipt.
- [ ] Fault. A contributor's clean checkout may not match ours. Run `cargo fetch --locked`, `flutter pub get --enforce-lockfile` in `app/`, then `./scripts/check`, with no credentials. A bad dependency, stale fixture or duplicate migration fails by name.
- [ ] U18, U19, U25. A person updates over an existing install, is interrupted or restores. Run `./scripts/package-desktop` and the [T10b](2026-12-23-sandy-agent-m2.md#t10b-pair-revise-and-stop) phone builds. The free price list task, original file, permissions, drafts and files survive.
- [ ] U31, U18. A person opens a draft saved before the update, offline. Text, formatting and both file versions are there. Unreadable drafts are kept, never overwritten or sent.
- [ ] U37, U38, U40. An update changes a tool, denies it or is interrupted, or the person removes it. The approved set stays until the new one passes T08e. Old files still open. Run T15a again.
- [ ] Fault. A release could carry private files. Inspect the archive: model, runtime, fonts, notices and sources. No user data, diagnostics or `.workflow/`. Publication stays separate from contributor jobs.

**Verify** with `cargo test --locked -p sandy-host --test protocol --test upgrades` plus the T08–T10 physical checks and T15a packaged runs. Cross-check the installation and output evidence in `reports/auto-find.md`. Record exact versions and examples in the pilot section of `reports/contributor-trial.md`. T21a can now assess this build.

### T20b Expanded maintenance rehearsal

- [ ] Owner. A new contributor adds a fake provider, another a language text change, without Core edits. Note setup time, collisions and help. Use the [review responsibilities](../../../CONTRIBUTING.md#review-responsibilities).
- [ ] Fault. An editor update could break old drafts. A new contributor adds one reference type and updates the editor. Run `flutter test test/composer_test.dart` with T20a's offline recovery. Record changes outside the editor and new network requests.
- [ ] Owner. A contributor adds one reviewed tool through the existing adapter. It works without a tool-specific branch in Core, can be removed and reused offline.
- [ ] Fault. Two changes use the same migration number. Renumber the unshipped one. Fresh and filled stores still work. Run the fake delivery tests after changing a retry.
- [ ] Misuse. An outside contribution must not reach release secrets. Check against [GitHub's secure workflow guidance](https://docs.github.com/en/actions/reference/security/secure-use). No privileged setup, publication or setting change.
- [ ] U18. Repeat T20a with the expanded devices and recovery. A maintainer rebuilds the evidence from the written steps and notes anything they had to know by heart.
- [ ] U26, U28. For each server offered, run a full day on a disposable Linux install with the laptop off, including a morning PDF. Run `./scripts/package-server` and the server, routine and restore tests. Record runs, duplicates, resources and cost. No login or software moves from the laptop.
- [ ] U29, U11. Cut power, drop the network, fill the disk, update and restore the server. Removed phones stay removed and no held action runs. The desktop still works without it. Record U26, U28 and U29 in `reports/server-readiness.md`. One run is no uptime promise.

**Pass.** The provider and language contributions fit their designated areas. The editor upgrade preserves earlier drafts, requires no change to Core's submission rules and introduces no unapproved traffic. An incompatible client cannot act, a migration collision fails before integration and a clean checkout reproduces the checks. Missing contributor sessions leave the maintenance claim unverified. Keep the affected scope out of the expanded recommendation.

## T21 Decide what is ready

**Owner** Product and release maintainers with an independent grader. **Requires** T13, T15a and T20a for T21a. T21b requires the expanded evidence and T20b. **Record** `reports/pilot-readiness.md` with dated, separate assessments. A merge of the readiness report does not release the product.

**Inputs.** The [coverage index](2026-12-23-sandy-agent.md#coverage-index), [real cases](../../real-cases.md), T00 comparator and reports from T01–T13, T15a and T20a are the minimum. Check the reports for the local draft, offline model, storage recovery, composer, phone, observed use, services and contributor trial. Include `reports/auto-find.md` and the actual redacted file checks. Use T15b and T16–T19 evidence for added claims. Bind each row to a build and environment. Do not carry an old result across a change that could affect it. Record build, case ID, task, input variant, expected outcome, observed evidence, evidence type, reviewer and pass, fail or unverified. For an omitted feature include the disabled-state check. Require `reports/server-readiness.md` only for server claims.

### T21a First draft-only decision

- [ ] U19, U24, U25, U31, U33, U34. On the candidate, run `./scripts/check`, `./scripts/package-desktop` and the T10b phone build. Follow the [journeys](2026-12-23-sandy-agent.md#six-user-journeys-at-both-reviews) and [first-use protocol](../../../reports/pilot-baseline.md#the-first-task-and-phone-comparison): offline, phone on mobile data, no, disconnect, recovery, accessibility and local-only. Unsupported tools cannot start.
- [ ] U19, U21, U24. Compare with the easiest route from T00 using new files and a blind grader. When newcomers are available, include both languages and repeat on a later day. Count every attempt and never pool groups.
- [ ] U37, U38, U40. Newcomers ask for a short video from photos in everyday words, with the [comparison](../../../reports/pilot-baseline.md#auto-find-the-right-tools-comparison). Check one yes, setup, playback and a change without new setup. Count help, time, size and cost.
- [ ] U37, U38, U40. Replay on the candidate with new requests revealed after the build is frozen: a no, a lost reply, a canceled login and nothing fitting. A scripted pick or manual install does not count.
- [ ] U24, U37. Report attempts, dropouts, setup, work, waiting, help, corrections, quality and cost. For matched correct pairs report the median time difference. Claim a time gain only with no lower completion or quality.
- [ ] U21. Grade a new offer comparison with a changed winner. One price list does not prove broad usefulness. Keep subscription and second opinion evidence separate from local results.

**Evidence for an unaided-use claim.** Apply two separate study targets to the same five newcomers. At least four must complete the free first request and open the correct revised PDF unaided on mobile data. Separately, at least four must create and revise the checked animation through Auto-Find without coaching, manual technical setup, an additional account or charges. Allow the approved tool download in the video trial. Report both counts, the overlap and all five attempts per task, including missing observations. Require T15a, less paired effort at comparable quality and all safety checks for the pilot scope. Never offset a failed task with a faster result on another. Hold that claim for missing required evidence or a recurring failure. Show the number of matched pairs with each median. Never count a failed or missing attempt as a fast success. Narrow a claim that only applies to one task or first use. Prefer the simpler alternative if it performs as well. A restricted optional feature must be demonstrably disabled.

### T21b Expanded decision

- [ ] U18, U28, U45. Repeat T21a on the expanded build with T15b and T16–T19 for what is claimed. Mark each item passed, failed or not verified. A simulation proves simulated behavior only.
- [ ] U36. Regular ChatGPT, Claude or WhatsApp users write, add a file and send on desktop, iPhone and Android with the [reference comparison](../../chat-composer.md#reference-coverage). It passes when it meets “Same feel as the apps people know” in the [targets](../../chat-composer.md#how-to-prove-it-feels-right). Without such a person the owner's own use counts and is named as that. Record failures and unmeasured platforms in `reports/composer-readiness.md`.
- [ ] U36, U34. A person types and sends while a reply streams. Repeat the [T02 measurements](2026-12-23-sandy-agent-m1.md#exercise-the-editor-in-general) against the [targets](../../chat-composer.md#how-to-prove-it-feels-right). A fast number never excuses lost input.
- [ ] U26, U29. Decide on the Linux service and Docker separately. Name package, host, storage, connection and AI route. Check the full day run, lost phone and restore. Turn off only unsupported setups.
- [ ] U01, U10. Review the T11b findings. Fix a return step people miss before claiming it.
- [ ] Owner. Issue a local recommendation with supported tasks, devices, languages, routes, costs, limits, disabled features and open risks. Give one way to reproduce each claim and the smallest failed step for each hold.

**Verify** by having a reviewer trace the report to each check, recompute the comparison and replay one successful case and one refusal from a clean setup. An unauthorized charge, exposure, action, overwritten source, duplicate effect or false confirmation blocks the affected scope regardless of averages. If the defect reaches the default path, hold the pilot. Preserve the prior compatible build or use a forward repair. Never reset data to get a green report.

**Boundary.** Submit the evidence through the authorized [PR procedure](../../../CONTRIBUTING.md#pull-request-lifecycle). Merging a report never authorizes deployment, distribution, live delivery or fees. Use temporary, authorized test infrastructure only. End test access after the rehearsal. No production host, extra coordinator or permanent device access follows from the assessment.
