# Simulated sending and recovery

27 December 2026 · [M4, T16 and T17a–c](../docs/superpowers/plans/2026-12-23-sandy-agent-m4.md)

The local simulator counted one submission when the host died after acceptance.
Restarting the host added zero. Sandy showed **not certain** because the receipt
had not been saved. A new request with a partly overlapping audience showed a
warning, required its own approval and reached the simulator once.

## Where the host stopped

The [host test](../crates/host/tests/simulated_send.rs) runs a separate process
with a temporary workspace and a scripted model. The local fake service sees
only an attempt ID and the digest of the approved action. Its receive callback
signals the parent process. The parent owns the counter, kills the child and
starts another child on the same workspace. Each row starts with a fresh chat.

| Kill point | Calls before restart | Extra calls on restart | Chat after restart |
|---|---:|---:|---|
| Preview shown, before approval | 0 | 0 | Waiting for approval |
| Approved, before the worker claimed it | 0 | 0 | Canceled |
| Claim saved, before writing the independent record | 0 | 0 | Not certain |
| Independent record saved, before handoff | 0 | 0 | Not certain |
| Simulator accepted, before it replied | 1 | 0 | Not certain |
| Simulator replied, before recording the receipt | 1 | 0 | Not certain |
| Approval expired at handoff, cancellation saved | 0 | 0 | Canceled |
| Acceptance saved, before the model got the result | 1 | 0 | Accepted by the simulator |
| Model's tool result saved | 1 | 0 | Accepted by the simulator |

After each row a separately approved request reached the simulator once.
The interrupted worker never had permission to try again. The host also
replayed the saved acceptance or cancellation to the model after a crash.

## What the tests cover

- Two concurrent replies to one edited preview produced one approval and one
  conflict. The old preview could no longer be approved. Repeating the winning
  command returned the same receipt. Only fictional addresses under
  `example.invalid` and zero cost are supported.
- Replies from an unauthorized actor, revoked device generation, stale
  authority or a session missing the channel grant were refused. Granting
  search access left the preview unchanged.
- A refusal, pause, stop, expired approval, changed text, changed recipient,
  changed fee, revoked authority or missing attachment prevented the handoff.
  A stop after handoff kept the original receipt.
- A waiting preview acquired a new question ID and a warning when another
  receipt was lost. Deleting that earlier request removed the visible card.
  The warning survived by retaining only a channel marker. Redacting the
  source of a verified action hid the preview without creating a new warning.
- Restoring a backup from before the submission added no calls. A backup
  taken before an edit showed one unconfirmed attempt without the older
  text. A missing, shortened or mismatched record held sending. An older
  workspace that had never supported simulations could still upgrade.

The independent file lives outside the chat backup. It carries IDs, sequence
by position, time, generation and digests. It omits addresses, text, attachment
contents and credentials. A backup cannot grant permission. When the evidence
does not agree, keep drafts and leave the simulator on hold. An unconfirmed
attempt warns on any new simulated send in that chat, even for a different
recipient.

## Reproduce

```sh
export CARGO_BUILD_JOBS=2 RUST_TEST_THREADS=2
cargo test --locked --offline -p sandy-core --lib policy::simulation
cargo test --locked --offline -p sandy-host --test simulated_send
```

The focused run passed one core test and 19 host tests on macOS. All examples
use synthetic data. These results cover the host and protocol. Real delivery,
two physical screens, removed phones, a second computer and a home server
reboot remain outside this evidence. A real connector needs separate approval.
