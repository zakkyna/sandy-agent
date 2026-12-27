# M4: send

[Plan](2026-12-23-sandy-agent.md) · [The gate](../../../SANDY-AGENT.md#35-decisions-and-approvals) · [Action model](../../../ARCHITECTURE.md#one-route-for-every-consequential-action) · [Previous milestone](2026-12-23-sandy-agent-m3.md) · [Next milestone](2026-12-23-sandy-agent-m5.md)

**Goal.** A person knows what was sent, what was not and what is uncertain. Nothing goes out twice.

**Entry.** T09 and T12b. T10b for the phone cases. Sending stays simulated: a fake service, made-up recipients and no live credentials.

## T16 Bind approval to one simulated action

Changes: this is the gate's **install, money and send** rows.

- **Goal.** One yes does exactly one thing.
- **Adds.** A send tool against a fake service, and the question that shows the account, recipients, full text, attachments and cost.
- **Falls away.** A separate preview and approval flow per kind of action.
- **Rules.** The yes is bound to the content. Any change voids it. Check access and content again before sending. A no is remembered and costs nothing. Stop before sending cancels.
- **Shown in the app.** Ask to send, edit the text, see a new question, say yes on two screens: one call at the fake service.
- **Not proven:** anything about a real service.

## T17 Reconcile uncertainty across revisions and restores

Apply the [agent recovery checks](2026-12-27-sandy-agent-orchestration.md#m4-recovery-and-effects) to replacement workers too. A lost acknowledgment must be reconciled before a retry. Never let an old worker publish after a correction or a stop. Delivery remains simulated.

Stays: "begun without an outcome", with a request counter outside the program that the adapter cannot edit.

### T17a Prove the dispatch boundary

- **Goal.** A lost answer shows "not certain".
- **Adds.** The send tool writes "begun" before handing over. After a restart it is never repeated by itself.
- **Shown.** Kill the program before the yes, after the yes, after "begun", after the service accepted and before the outcome was written. The counter never exceeds one, and a separate approved message still goes through.
- **Not proven:** how a real service reports or repeats a send.

### T17b Resolve overlapping recipients without guessing

Revised 25 December 2026: overlapping recipient versions are gone, see [real cases](../../real-cases.md). Sending again after "not certain" needs a new yes that says it may already have gone out. Covered by T17a's rule and check.

### T17c Reconcile restored history

After an older backup returns, sends that may have happened show "not certain", removed phones stay removed and nothing is sent or installed until checked.

- **Shown** with the fake service and counter.
- **Not proven:** a restore on a second computer, and any real service.

### T17d Restart or restore a home server safely

Stays, late. Needs T10c. A reboot or an old backup on the server resumes no held send, upload or queued item.

- **Shown.** Reboot a server, then restore an old backup, with a held send at the fake service: the counter does not move.
- **Not proven** without a test server and a phone.

## M4 exit and recovery

One counted submission in the accepted-then-disconnected case, no duplicates and no false status. Record the timeline in `reports/m4-recovery.md`. On failure turn sending off and keep drafts. A real connector needs its own decision by the owner.
