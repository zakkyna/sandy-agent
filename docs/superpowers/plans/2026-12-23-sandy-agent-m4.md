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

- [ ] U45, U38. A person presses Send on a message Sandy wrote and presses again on a second device. Run `two answers consume one preview once`. It is sent once. A loose “yes”, a removed phone or an expired yes sends nothing.
- [ ] U45, U16. The person sees the exact message, recipients and attachment before pressing Send. A changed text, recipient, file or translation needs a new yes.
- [ ] U38, U45. The person can edit or say no. Check access, time and content again before sending. Offline they keep a draft and cannot queue a yes. A no leaves other work running.
- [ ] U38. A person says yes to install a video tool and gets the video. Nothing is posted, sent or charged. Count with simulated endpoints.
- [ ] U26, U11. On a home server nobody answers before the yes expires, or the phone was removed. Nothing is sent and a new yes is needed.
- [ ] U45, U34. A person replaces an attachment, edits, retries or steers after pressing Send. No earlier yes is reused. Stop stays available during upload and writing.
- [ ] U04, U45. The app or computer fails while a yes is saved. Either one message is queued or none. Nothing is sent in this step.
- [ ] U45, U25. The person presses Send on the computer while the phone says no, or the answer is lost. One result wins and both devices show it.
- [ ] U34. The person presses Stop before sending starts. No call is made. After it started, show the cutoff and keep the attempt.

**Verify** with `cargo test --locked -p sandy-host --test approval --test shared_decision` for the host. After T10b, also run `cargo test --locked -p sandy-host --test pairing` and inspect both device views. Check the exact preview in English and Indonesian. Expect one consumption for the winning approval, one durable command receipt, no delivery call from approval and no reused permission on the next version. This covers the approval portions of U04, U16, U28, U34, U38 and U45.

## T17 Reconcile uncertainty across revisions and restores

**Owner** Core safety maintainer with a storage reviewer independent of the delivery adapter. **Requires** T16 host approval for T17a–c. Integrate device cases after T10b. T17d is separate. The reviewer owns the request counter and failure injection. An adapter's own logs cannot certify its call count.

**Files** `crates/host/src/dispatch.rs`, `crates/core/src/work/effect_status.rs`, `crates/core/src/use_cases/reconcile.rs`, `crates/host/src/files/recovery_journal.rs`, `crates/host/src/store/actions.rs`, `crates/host/tests/common/{fake_mail,counted_endpoint}.rs`, `crates/host/tests/delivery_recovery.rs`, `crates/host/tests/host_transfer.rs`, `tests/fixtures/server/ownership.json` and `reports/m4-recovery.md`. Add an ordered migration for attempts, original revision links and typed observations.

**Interfaces.** `ClaimDispatch(actionId, expectedRevision)` records a unique attempt and its scope. `Delivery.submit` takes only the frozen attempt. `Delivery.lookup` is read-only. Both return observations bound to the account, family, attempt, exact revision, destination scope and provider evidence. `Reconcile` accepts observations and returns the status, any hold, evidence and next check. A worker message, timeout or incomplete search provides no confirmation.

### T17a Prove the dispatch boundary

- [ ] U45, U04. The message is accepted and the answer is lost. Run `counts one request after acceptance and disconnection` against a local counter kept outside the workspace. A hidden retry in a faulty adapter must be caught.
- [ ] U45, U38. A phone is removed, a file or text changes or a limit is reached after the yes and before sending. Nothing is sent. Two claimers cannot both send. Stop before sending cancels.
- [ ] U04. Power fails around the send. A journal entry is written before handoff, without addresses or content. If it cannot be written, nothing is sent. No automatic retry.
- [ ] U45. The person sees accepted by the service, no effect, partial or “not certain”. Only matching evidence changes it. Never claim somebody read it.
- [ ] U45, U38. A send times out and Sandy tries another tool. It may prepare a draft but never sends again on its own. A late setup or login reply that no longer matches is ignored.
- [ ] U04, U45. Restart the real host at each point below and compare the counter with what both devices show. A separate approved message still goes through.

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

Revised 25 December 2026: overlapping recipient versions are no longer needed, see [real cases](../../real-cases.md). An uncertain message is simply not sent again.

- [ ] U45. The person wants to send again after “not certain”. Sandy says it may have gone out and asks for a new yes. The earlier attempt stays on record.
- [ ] U45, U04. The answer is lost, the AI changes or access is removed. Nothing is sent again. A finished process with no receipt is not success.

### T17c Reconcile restored history

- [ ] U18, U11. A message is accepted, the phone is removed and something is forgotten, then an older backup is put back. With a complete, missing or stale journal, never trust old data as current.
- [ ] U18, U45. After the restore, later sends show as “not certain”. If the recipient cannot be matched, sending is held. Deletions are applied first.
- [ ] U18, U45. After the restore, other allowed work runs. The removed phone and the held message still send nothing.
- [ ] U34, U04. Repeat the [T06 races](2026-12-23-sandy-agent-m1.md#t06-present-the-result-and-the-next-decision) with the counted endpoint: Send before the last keystroke, a same-name file swapped, a lost receipt, queue edits and Stop. No unwanted or double send, lost message or changed request. Record U34 in `reports/composer-readiness.md`.
- [ ] U18, U38. An older backup brings back a removed tool or an old yes. Nothing installs, reads or runs until checked. A restored install record never proves something was posted.

**Verify** with `cargo test --locked -p sandy-host --test delivery_recovery --test restore --test provider`, `flutter test test/composer_test.dart` and `./scripts/check`. Reproduce U04, U07, U11, U18, U23, U34, U38 and U45. Report submissions, service acceptances, lookup count, UI state, authority generation and expected versus observed hold for every row, including the successful control.

### T17d Exercise ownership change with controlled hosts

Revised 25 December 2026: moving a workspace between hosts is no longer needed, see [real cases](../../real-cases.md). The server restart check stays.

**Requires** the T09 recovery checks, T10c and T17a–c for the optional server path. Use a controlled authority record separate from both host snapshots. This test cannot by itself qualify a real transfer mechanism.

- [ ] U29, U11. A home server reboots while a message is uncertain, or an older backup returns. Removed phones, old limits, uploads and queued items do not resume without checking.

**Verify** with `cargo test --locked -p sandy-host --test server --test restore --test delivery_recovery`. Record pending work and endpoint counts after each fault in `reports/server-readiness.md`.

## M4 exit and recovery

Require one counted submission in the accepted-then-disconnected case, zero duplicates, no false status and no revived rights. Retain an anonymized timeline and independent reviewer verdict in `reports/m4-recovery.md`. On any failure disable dispatch, preserve receipts and unresolved records, and allow drafts only where existing grants permit. A rollback cannot undo an external effect. Keep live sending out of scope even after every simulation passes. A real connector would need a separate product decision and provider-specific evidence. Include the independent counters for the draft-only tool path, the separately approved simulated message and the attempted fallback. Any transfer, charge or post without its own valid grant blocks that path.
