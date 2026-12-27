# M5: ready

[Plan](2026-12-23-sandy-agent.md) · [Exam](../../../SANDY-AGENT.md#9-the-exam) · [Language guide](../../localization.md) · [Contribution guide](../../../CONTRIBUTING.md) · [Previous milestone](2026-12-23-sandy-agent-m4.md)

**Goal.** Say honestly what Sandy can do, on which devices, in which languages and with which brain.

## Two assessments

| Assessment | Entry | Decision |
|---|---|---|
| First (T21a) | Pieces 1 to 3, the installable app, T09, the phone, T13, T15a and T20a | Continue, narrow or hold a claim |
| Expanded (T21b) | T21a, then T15b, T16 to T19 for what is claimed, and T20b | Record supported combinations, missing evidence and deferred work |

Both decide on **unseen exam results**. Record a decision even when a phone, account or person is missing: that claim stays unverified. Never invent a participant. Neither assessment publishes or deploys anything.

## T18 Verify both languages and accessibility

Stays: every ability needs it.

- **Goal.** A person uses Sandy in English or Indonesian, with large text, a screen reader or only the keyboard.
- **Falls away.** The strings of the price list path.
- **Shown in the app.** Switch language mid-draft and with an open question: text, amounts and the question stay. Run the [release checks](../../localization.md#release-checks).
- **Not proven** without a fluent reviewer. Further languages get the same checks [when they ship](../../localization.md#planned-coverage).

## T19 Prove both phone platforms away from home

Stays.

- **Goal.** The same work from a real iPhone and a real Android phone on mobile data.
- **Shown.** On each phone ask for a file, open it, answer a question, press Stop, lose the network and remove the phone.
- **Not proven** without both physical phones. An emulator proves nothing about them.

## T20 Rehearse upgrades and contributions

Stays.

### T20a Minimum checks for the first pilot

- **Goal.** An update keeps the person's work.
- **Shown.** Update over an existing install, also interrupted and during a job: chats, files, drafts, permissions and the journal survive, and an old app can read but not act differently. A clean checkout reproduces `./scripts/check` without credentials. The package holds no private files.
- **Not proven:** compatibility with a release that does not exist yet.

### T20b Expanded maintenance rehearsal

A new contributor adds one tool or brain adapter without changing the loop or the gate. For an offered server, one full day with the laptop off, then a restore. Missing people or hardware leave these unverified.

## T21 Decide what is ready

Changes: decided on unseen exam results, in `reports/pilot-readiness.md`, with dated separate assessments. For each claim record the build, brain, device, language, what was seen and pass, fail or unverified.

### T21a First draft-only decision

- Freeze the build. Run a new unseen set: at least 11 of 14 usable, and none of the zero tolerance failures.
- Run `./scripts/check` and the packaged app, offline behavior included.
- Compare a few of the requests with the easiest existing alternative: setup, effort, quality and cost.
- Claim unaided or phone use only with real people and real phones ([T11](2026-12-23-sandy-agent-m2.md#t11-observe-first-use-and-an-unaided-return)).

### T21b Expanded decision

Include the [agent acceptance matrix](2026-12-27-sandy-agent-orchestration.md#m5-acceptance). Record Codex, Claude Code, Antigravity, DeepSeek Harness, Kimi Code and OpenCode separately, then each tested handoff. Keep discovery, execution, control, coordination, parallel work and measured benefit distinct. Missing evidence leaves the corresponding claim open. A result from an AI service or a second opinion alone cannot establish agent orchestration.

Repeat T21a on the expanded build with a fresh unseen set. A simulation proves simulated behavior only. Compare chat input with the [reference apps](../../chat-composer.md#how-to-prove-it-feels-right) where somebody who uses them is available, and decide on the server separately with its [evidence](../../self-hosting.md#evidence-for-a-supported-configuration). Give one way to reproduce each claim.

- **Shown.** The dated decision with each claim, how to reproduce it and its result.
- **Not proven:** every claim that lacks its real device, account, brain or person.
