# M1 local draft

This report is not complete. It holds the T05b part only. The M1 exit walkthrough in the [plan](../docs/superpowers/plans/2026-12-23-sandy-agent-m1.md#m1-exit-and-recovery) has not been run.

## T05b: stale work and controls, 24 December 2026

### What works in tests

- A check keeps its name and what was expected and found. Older text evidence still reads.
- A result becomes current only from the live attempt and Sandy's own checks.
- Interrupted work resumes once after a restart. Two places and a fixed turn for background work.
- Pause, resume and stop use one command in the Rust host and the Dart client. A control moves the revision a client sees, so a delayed one is refused.
- A published change stays when the file or the plan changes. A later instruction about the same product replaces one that never ran. After an outside edit Sandy asks once when a relative change lost its base.
- A request that met an unreadable file runs when the file changes. A direction the menu cannot follow, such as a date, is asked about.
- A storage error frees the lease and keeps a saved candidate.

### Command output

`./scripts/check` on macOS, rustc 1.100.1, Flutter 3.50.3. Exit 0.

| Target | Passed |
| --- | --- |
| sandy-core | 11 |
| sandy-host unit tests | 2 |
| boot | 7 |
| headless | 8 |
| menu | 19 |
| restart | 39 |
| revision | 54 |
| shared_decision | 23 |
| Flutter | 56 |

Flutter analyze reported no issues. Schema version is 3 (`003-attempts.sql`). No new direct dependency. Not run on Linux here.

### Gaps

- Dependencies on dates and decisions are not built. A changed decision does not yet mark a finished result that relied on it. `keeps the cover and rejects the old schedule` is not written. U01, U02 and U18 stay open.
- The worker is scripted, so this says nothing about AI quality. The loop is not wired into the running host.
- Tests read real files from a temporary folder. The owner's file grants come later.
- The source is read again inside the publish transaction. A file edited after that read and before the commit is not seen. T06 must check when the file is opened.
- An instruction Sandy asked about is replaced by the next one. This includes a question the worker raised about the instruction.
- General revision ids for shared decisions are still numbered per channel. That code is from T04 and was not changed here.
- A revised direction settles a clarification. There is no separate answer command.
- The restore part of U18 belongs to T09.
- Results outside General are still not listed in the General overview. Open questions from every granted channel now are.
- The crash tests kill the process. They do not prove durability against a power cut.
- The forty-seed race test does not record how often each order happened. Separate tests force each order.
