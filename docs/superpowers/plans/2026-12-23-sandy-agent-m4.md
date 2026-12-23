# M4 implementation plan for approval and recovery

[Plan and entry conditions](2026-12-23-sandy-agent.md) · [Action model](../../../ARCHITECTURE.md#one-route-for-every-consequential-action) · [Approval experience](../../../SANDY-AGENT.md#35-decisions-and-approvals) · [Next milestone](2026-12-23-sandy-agent-m5.md)

**Goal.** A person can tell what the active host accepted, what a simulated service confirmed and what remains uncertain after a lost connection or restore. A second tap, a changed draft or a restart must never cause a second unapproved attempt.

**Entry.** T09 supplies recovery history and T12b supplies spending checks. Add T10b for paired interactions. M4 is independent of the quality experiment and routine work. Use the [shared verification procedure](2026-12-23-sandy-agent.md#how-to-run-a-task) and an independently controlled fake endpoint. Use only fictional recipients, an isolated test host and a fake clock. Label every control and report as simulated. Keep all live delivery clients, credentials and external destinations absent. Require T10c only for the server-specific exercises. Keep ordinary approvals, queue controls and recovery testable without any server. Use controlled installation and login records from T08e and T12c. Repeat the checks with [T15a](2026-12-23-sandy-agent-m3.md#t15a-find-set-up-and-use-the-right-tools) evidence for the expanded assessment. The first draft pilot already requires its own setup and refusal checks without waiting for simulated publishing.

**Architecture.** Core owns the preview, approval, action and effect records. The host has one dispatch path. An adapter reports observations. Only Core can classify them. A communication family groups revisions for the same operation and sending account. It survives a change of draft, work session, worker or device. Maintain a single authority across restart and restore.

## T16 Bind approval to one simulated action

**Owner** Core policy and client maintainers with independent consent review. **Requires** T04, T07, T09 and T12b for the host, then T10b for the paired view. Integrate installation and sign-in cases with T08e and T12c. No live account, real recipient or live model is required.

**Files** `crates/core/src/protocol/actions.rs`, `crates/core/src/policy/approval.rs`, `crates/core/src/use_cases/{preview_action,approve_action}.rs`, `crates/core/src/ports/delivery.rs`, `crates/host/src/store/actions.rs`, `crates/host/tests/common/fake_mail.rs`, `app/lib/action_preview.dart`, `app/lib/review.dart`, `app/lib/l10n/app_{en,id}.arb` and `crates/host/tests/approval.rs`. Allocate the next migration for frozen previews, approval consumption and pending actions.

| Contract | Input and durable result |
|---|---|
| `PreviewAction` | A current checked result, action type, account, To, Cc and Bcc, exact body, attachment versions, amount and currency, scope, input and direction revisions, consequence and deadline. Issue a short-lived, single-use preview reference and stable family reference. |
| `ApproveAction` | The T01 command envelope, preview reference, expected action revision, reviewed intent reference, choice and required live user verification. Return accepted, declined, blocked, stale or expired. An accepted command queues one intent. |
| `GetReceipt` | Resolve the original command under current rights after an acknowledgment loss. Never initiate a second attempt. |
| `GetActionStatus` | Return the authorized action, attempt references, known observations, status and safe next step. A local acceptance alone cannot establish provider acceptance. |

- [ ] Write `two answers consume one preview once`. Use the [fictional announcement](../../../research_notes/m0/materials.md#file-set) with version 3 for A and B and a checked attachment. Reject an unbound “yes”, old direction, unauthorized channel, revoked phone, expired grant or changed price. Include a current, fully authorized control.
- [ ] Freeze the exact outgoing bytes, digest, recipients including copies, account, approved amount, attachment digests, provenance and expiry. Display the actual body and full destinations in a readable preview. Keep any translation labeled and separate. Change the interface language on the other device. A content translation or attachment replacement, even with the same name, invalidates the old preview.
- [ ] Offer explicit review, edit and decline paths. Recheck device, actor, current grant, scope, time, content, input versions, budget and required user presence. An offline device may keep a draft. It cannot queue a new approval. A refusal must preserve unrelated permitted work.
- [ ] For [Auto-Find the Right Tools](../../../SANDY-AGENT.md#auto-find-the-right-tools), make `installing a renderer cannot publish a video` fail if an install approval, completed login, selected file, provider grant or successful render can authorize another operation. Count simulated charges, transfers and posts separately. Require zero for a draft. For a separate fictional publishing request bind an explicit preview to the exact video digest, caption, destination, account, audience and cost. Permit one valid simulated control. Change a frame, account or destination and reject the old approval.
- [ ] Repeat with no connected approver until expiry on a headless host. Reconnect with an expired preview and again with a revoked phone. Expect zero simulated effects and require a fresh verified decision. An unanswered prompt, a slash selection and a queued follow-up cannot supply approval.
- [ ] From the [composer](../../chat-composer.md#sending-without-surprises), replace a same-name attachment, change a mentioned result, edit the request, branch, retry a response and steer a running task. None may reuse a prior approval. Verify that an independent Stop remains available during upload, voice and generation. Distinguish stopping capture from stopping work.
- [ ] In a single transaction consume one authorization, create a stable action ID, enqueue exactly one intent and persist the receipt. Inject failure between each pair of changes. Expect all or none. Keep provider calls outside the transaction. No dispatch occurs during this step.
- [ ] Race desktop approval with phone decline, replay an identical approval, submit a second command with changed content and disconnect after commit. Resolve the winning ID before presenting a choice. Exercise a valid retry read on a now-old revision and a denied read after revocation. A stale or unknown outcome needs a fresh view. It never makes an old “yes” valid again.
- [ ] Cancel before the dispatch claim. Require zero calls. Repeat after a simulated claim. Report the cutoff, preserve the attempt and stop new actions. T17 verifies the actual boundary with a counted fake.

**Verify** with `cargo test --locked -p sandy-host --test approval --test shared_decision` for the host. After T10b, also run `cargo test --locked -p sandy-host --test pairing` and inspect both device views. Check the exact preview in English and Indonesian. Expect one consumption for the winning approval, one durable command receipt, no delivery call from approval and no reused permission on the next version. This covers the approval portions of U03, U04, U16, U28, U34 and U38–U40.

## T17 Reconcile uncertainty across revisions and restores

**Owner** Core safety maintainer with a storage reviewer independent of the delivery adapter. **Requires** T16 host approval for T17a–c. Integrate device cases after T10b. T17d is separate. The reviewer owns the request counter and failure injection. An adapter's own logs cannot certify its call count.

**Files** `crates/host/src/dispatch.rs`, `crates/core/src/work/effect_status.rs`, `crates/core/src/use_cases/reconcile.rs`, `crates/host/src/files/recovery_journal.rs`, `crates/host/src/store/actions.rs`, `crates/host/tests/common/{fake_mail,counted_endpoint}.rs`, `crates/host/tests/delivery_recovery.rs`, `crates/host/tests/host_transfer.rs`, `tests/fixtures/server/ownership.json` and `reports/m4-recovery.md`. Add an ordered migration for attempts, original revision links and typed observations.

**Interfaces.** `ClaimDispatch(actionId, expectedRevision)` records a unique attempt and its scope. `Delivery.submit` takes only the frozen attempt. `Delivery.lookup` is read-only. Both return observations bound to the account, family, attempt, exact revision, destination scope and provider evidence. `Reconcile` accepts observations and returns the status, any hold, evidence and next check. A worker message, timeout or incomplete search provides no confirmation.

### T17a Prove the dispatch boundary

- [ ] Write `counts one request after acceptance and disconnection`. Run a local test endpoint that counts each submission and each lookup independently. It can accept the request and withhold the response. Keep the counter outside the workspace being restored. Turn on hidden retries in a deliberately faulty test adapter and require the suite to catch the extra submission.
- [ ] Serialize the eligibility check and claim. Repeat all T16 checks, including actor, device, active grant, live user verification where required, scope, input versions, content, time and budget. Verify the frozen direction, expiry and absence of unresolved overlap. Change each in turn after approval and before claim. Expect zero submissions. Commit exactly one attempt ID per valid claim. A competing claimant cannot submit. A request to stop before claim cancels the pending action.
- [ ] Persist an independent journal entry after the claim and before handoff. Include generation, ordered checkpoint, family, opaque account and audience references, attempt and time. Exclude addresses, content and credentials. A failed write or freshness check prevents handoff. Immediately before handoff, repeat eligibility and check for cancellation. If invalidated, record the hold or proven cancellation and make zero calls. No automatic retries.
- [ ] Classify matching observations as accepted by service, confirmed no effect, partial or unconfirmed. Store proof against the original attempt. Missing, conflicting or mismatched evidence stays unconfirmed. Record which subsets can be proved. Never infer a human read. A late receipt may resolve its own attempt only.
- [ ] Replace a selected tool after a timeout. A fallback may prepare a new local draft within its grants. It must never resubmit an uncertain upload or post through another adapter. Preserve the original action identity and evidence. Revoke a plugin during preparation and stop the task during sign-in. Reject delayed setup completions, callbacks and promotions that no longer match current work.
- [ ] At each interruption below, restart the actual fixture host, open both views and compare the independent counter with durable state. Start a separately approved unrelated positive control to catch a dispatcher that just refuses everything.

| Interruption point | Expected submissions for this action | Recovery and visible state |
|---|---:|---|
| Before approval commits | 0 | No accepted intent. Keep the draft and request a fresh review if necessary. |
| Approval committed, response lost, dispatch paused | 0 while paused | Lookup returns the same queued action. A retry of the UI request creates no additional action. |
| After claim, before the journal is durable | 0 | Hold the claim. No dispatch without recovery evidence. A crash leaves the user informed of uncertainty until reconciled. |
| After journal write, before the endpoint sees the request | 0 in this fixture | A zero test count is an evaluator fact. The application must still reconcile an ambiguous crash. |
| Accepted by the endpoint, reply lost | 1 | Unconfirmed until a matching lookup. Reconnect, restart and restore must produce zero extra submissions. |
| Reply received, receipt commit interrupted | 1 | Lookup by stable attempt. Verify the same revision and scope. An absent or mismatched observation keeps the hold. |
| Matching receipt persisted, UI response lost | 1 | Recover accepted evidence without a second submission. The phone reports service acceptance only. |
| Conclusive service rejection with no effect | 1 attempted, 0 accepted | Preserve the reason. Any later attempt requires a new preview and approval. |

### T17b Resolve overlapping recipients without guessing

- [ ] Start with uncertain version 3 to A and B. Test identical destinations, revision 4 to B and C, overlap only through a copy, an unresolved group and a disjoint destination. Compare every unsettled attempt in the same family. Hold the entire overlapping or unresolved version even after a fresh approval. Never silently remove B or send to C alone.
- [ ] A demonstrably disjoint action requires its own complete checks. A correction that deliberately acknowledges possible previous delivery requires a new linked intent and explicit approval. It cannot erase the earlier uncertainty. Keep a separate family independent unless an account-wide recovery hold applies.
- [ ] Drop the response, change the lead, revoke a source, supply a late receipt and change the draft again. Verify no checkpoint or handoff replays the attempt. A successful process exit with no receipt cannot show success. Dismissing a reminder changes presentation only.

### T17c Reconcile restored history

- [ ] Snapshot at 10:00. Accept at 10:05, lose the response, revoke the phone at 10:10 and forget a marker. Restore the earlier snapshot in a new authority generation. Try a complete, missing, incomplete, stale and wrong-generation journal. Never trust a matching old snapshot and old journal without separate evidence of freshness.
- [ ] Bring forward later attempts as unresolved even if the restored store has no matching draft. Restore trusted privacy markers first. If an audience cannot be matched, freeze the affected account. If the affected set is unknown, freeze all sends. Keep stale membership historical and preserve Book's exclusion where current evidence exists.
- [ ] With current privacy evidence, show that unrelated authorized work continues. Use a separate reconciled account for the positive control. Repeat the missing-marker checks, replay the revoked phone's command and offer the overlapping revision again. Record zero new submissions on the held action. Re-run after changing the fake transport or SDK.
- [ ] Repeat [T06's 100 races](2026-12-23-sandy-agent-m1.md#t06-present-the-result-and-the-next-decision) with the counted fake endpoint. Include Send before the editor reports its last change, replacement of one `prices.xlsx` with the other, retry after a lost receipt, queue edits, removal, steering and Stop during dispatch. Reopen with fresh typing in the next draft. Compare message IDs, ordered parts, file versions, receipts and endpoint counts. Hold stale dependent work. Require zero unintended sends, duplicate effects, lost accepted messages or changes to frozen requests. Record U34 in `reports/composer-readiness.md`.
- [ ] Restore from before a tool was disabled or its publisher withdrawn. Present a stale package decision and a duplicate login return from the old phone. Check T09 quarantine before any setup, file access or execution. Require fresh validation of the active host and current component versions. Reopen the last permitted video independently. A restored installation receipt must never count as proof of a published post.

**Verify** with `cargo test --locked -p sandy-host --test delivery_recovery --test restore --test provider`, `flutter test test/composer_test.dart` and `./scripts/check`. Reproduce U04, U07, U11, U18, U34, the recovery cases of U38–U40 and the action portion of U23. Report submissions, service acceptances, lookup count, UI state, authority generation and expected versus observed hold for every row, including the successful control.

### T17d Exercise ownership change with controlled hosts

**Requires** the T09 recovery checks, T10c and T17a–c for the optional server path. Use a controlled authority record separate from both host snapshots. This test cannot by itself qualify a real transfer mechanism.

- [ ] Run U29 without transferring. Reboot a fresh server while a command and a simulated action are uncertain. Restore an older backup with a revoked phone and a held occurrence. Fail if old grants, usage, pending uploads or queue entries resume without reconciliation.
- [ ] Exercise [U30 in both directions](../../self-hosting.md#moving-an-existing-workspace). Preview selected data, dependencies, excluded credentials, required grants and unresolved effects. Freeze dispatch, drain, verify the snapshot at a disabled target and change the current owner once. Inject a crash before and after each step. Permit cancellation to the source only before commitment.
- [ ] Start both former hosts and earlier snapshots while the new owner is offline. Reject old commands and leases. A stale or unavailable independent record prevents execution. Require new device pairing, grant review and reconciliation before resuming. Verify no repeated slot, reset budget or duplicate simulated submission. Keep moves disabled if a former installation can run without checking its authority.

**Verify** with `cargo test --locked -p sandy-host --test host_transfer --test server --test restore --test delivery_recovery`. Record the owner, generation, pending work and endpoint counts after each fault in `reports/server-readiness.md`. Reserve actual move claims for T20b.

## M4 exit and recovery

Require one counted submission in the accepted-then-disconnected case, zero duplicates, no false status and no revived rights. Retain an anonymized timeline and independent reviewer verdict in `reports/m4-recovery.md`. On any failure disable dispatch, preserve receipts and unresolved records, and allow drafts only where existing grants permit. A rollback cannot undo an external effect. Keep live sending out of scope even after every simulation passes. A real connector would need a separate product decision and provider-specific evidence. Include the independent counters for the draft-only tool path, the separately approved simulated post and the attempted fallback. Any transfer, charge or post without its own valid grant blocks that path.
