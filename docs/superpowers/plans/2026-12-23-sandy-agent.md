# Sandy Agent Implementation Plan

**Written 23 December 2026. Rewritten 25 December 2026 · Rust host and Flutter client · M1 to M5**

**Goal.** Make Sandy a personal AI agent that anyone can use without technical setup. A person starts for free, asks for anything in everyday words and directs the same agent on their computer from a phone.

**Direction.** The owner, 25 December 2026: build what Sandy can do; do not script what people might ask. This wins over older text. A second decision that day: free AI models come first, and the sign-in with ChatGPT is a second way. The [specification](../../../SANDY-AGENT.md) describes the loop, brain, tools, gate, journal, honest results and exam.

[Session handoff](../../../CONTRIBUTING.md#continuing-a-task) · [Next work](#next-work-the-new-core) · [Task index](#task-index) · [Verification procedure](#how-to-run-a-task) · [PR lifecycle](../../../CONTRIBUTING.md#pull-request-lifecycle)

| Milestone | What it means |
|---|---|
| [M1 · T01–T06](2026-12-23-sandy-agent-m1.md) | Ask anything, get the file back |
| [M2 · T07–T11](2026-12-23-sandy-agent-m2.md) | On your own, safely, from the phone |
| [M3 · T12–T15](2026-12-23-sandy-agent-m3.md) | More brains, more tools, by the clock |
| [M4 · T16–T17](2026-12-23-sandy-agent-m4.md) | Send |
| [M5 · T18–T21](2026-12-23-sandy-agent-m5.md) | Assess readiness. [Both pilots on hold](../../../reports/pilot-readiness.md) |

## Where to start or resume

Read [CLAUDE.md](../../../CLAUDE.md), the **Current handoff** in [CONTEXT.txt](../../../CONTEXT.txt) and the [session guide](../../../CONTRIBUTING.md#continuing-a-task). Check branches, PRs and uncommitted work. Unfinished work on a branch is reused, not restarted.

## Delivery map

1. [Pieces 1 to 3](#next-work-the-new-core), one after another.
2. Installable app ([T08b](2026-12-23-sandy-agent-m2.md#t08b-integrate-the-desktop-without-widening-access)).
3. Backup ([T09](2026-12-23-sandy-agent-m2.md#t09-restore-data-without-reviving-authority)).
4. My files, search and memory ([T06](2026-12-23-sandy-agent-m1.md#t06-present-the-result-and-the-next-decision), [T07](2026-12-23-sandy-agent-m2.md#t07-enforce-permissions-through-memory-and-search)).
5. Phone ([T10b](2026-12-23-sandy-agent-m2.md#t10b-pair-revise-and-stop)).
6. [Several tasks at the same time from one chat](2026-12-27-sandy-agent-orchestration.md#several-tasks-from-one-chat). Then [run and coordinate installed agents](2026-12-27-sandy-agent-orchestration.md) within M3. Sandy delegates from ordinary chat. The first acceptance targets are Codex, Claude Code and Antigravity.
7. Exercise interruption and replacement in M4. Verify each agent and handoff separately in the expanded M5 assessment.

The exam harness ([T08c](2026-12-23-sandy-agent-m2.md#t08c-grade-the-installed-experience)) grows with piece 1. A missing phone, account or person holds only the claim that needs it.

## Next work: the new core

The three pieces below replaced T06, T08a, T08b and T12c. They are on `main`. For the remaining work, read the [task index](#task-index) and the [agent implementation plan](2026-12-27-sandy-agent-orchestration.md).

### Piece 1: ask anything

- **Adds.** Connect a brain, the loop, the journal, the gate by kind, `list_files`, `read_file`, `write_file`, `run_program`, answer and files in the chat, and Stop.
- **Brain.** One interface, the OpenAI "Responses" format first. Free models come first; which free brain is the default is open and being measured. The ChatGPT sign-in is the second way and has not been tried with a real account. One known trap: the sign-in wants tools grouped in a namespace, and the local model server silently drops such a group, so test that the brain can see its tools. A stand-in using the owner's own Claude Code may serve on the owner's Mac while the real route is not working; it is never shipped, because its terms are unclear and it adds the account's email address to each request, and it is deleted when the real sign-in works. OpenAI's sign-in documents cover open-source and locally hosted apps: a paid offer, or a service we host for others, needs OpenAI's agreement first. For a person's own server OpenAI has a guide that copies the sign-in from the computer. Sandy copies no login, so that way is not planned.
- **Rules.** Before the first text or file goes to an online brain, the person reads that it leaves the computer and whether it may be kept or used for training. [One yes at the start](../../../SANDY-AGENT.md#the-gate) covers the free AI and search. The names stand behind a link. A free service with unsuitable terms is not offered. A route whose extra cost cannot be ruled out or capped is not called. While no brain on the computer passes the exam, a person who wants nothing to leave the computer connects no online brain, and then nothing is sent. The choice of a brain that keeps everything on the computer comes with [T08a](2026-12-23-sandy-agent-m2.md#t08a-establish-feasibility-before-spending-on-packaging).
- **Old workspaces.** The new core has one clean schema. A workspace made by an older pre-release build is left untouched and is not opened: its chats and files do not appear.
- **Deletes**, in the same piece: the price list path and shared decisions. See [code the new core deletes](#code-the-new-core-deletes).
- **Shown in the app.** Write any request, with or without files. Quit the app or kill the program in the middle. Open it again: the answer and files are there. Then write a correction.
- **Proof.** The 14 known requests once each through the real app, results recorded. The set is [not in the repository](../../../SANDY-AGENT.md#9-the-exam); only its holder can run this. Kill tests in `host/tests/restart.rs`. No original changed.

### Piece 2: files you would hand on

- **Adds.** `make_document`, the look at its own pages, figures with an origin, a file card with the real first page, versions and "what Sandy did".
- **Shown in the app.** "Make an invoice, a chart, a photo sheet from this", then "larger letters", and open both versions.

### Piece 3: the internet and the first question

- **Adds.** `search_web`, `open_address` and the question for a yes or no.
- **Search.** Parallel is asked first, and Exa when Parallel does not answer. Neither needs a key, an account or a card. Only the search words are sent. The yes at the start covers it. Without that yes the first search asks once and names both companies.
- **Rules.** The program decides from the address and the words, before the name of a site is looked up. At most three questions stand at a time. After two noes or five addresses in one request nothing more is asked, and a request goes out at most twelve times. An address that Exa found is asked about like one Sandy put together. The sources under an answer come from the journal and not from the brain, also those of an earlier request that the answer names. Every site that was sent something is named.
- **Shown in the app.** Ask for something from today and get its source. See one plain question when an address was composed. Say no and still get an answer.
- **Proof.** `host/tests/internet.rs` takes a request the whole way through the loop, the gate, the journal and the real tools, with a pretend brain and a pretend internet: one question before the first search, an address from a file asked about before any lookup, nothing sent after a no, a kill while a question waits, searching turned off, and both companies failing.
- **Not proven:** the piece with a free model or a ChatGPT account, Exa through Sandy's own code, how long the two searches stay free and whether an app that many people install may use them, how well they find Indonesian pages beyond a few searches, whether ordinary people understand the question, and Linux.

**Not proven for all three:** that the free brain passes the exam, the ChatGPT sign-in, a Mac without developer tools, Linux, and confinement of the reader and renderer.

### Code the new core deletes

| Deleted from `main` with piece 1 | Also deleted, was only on `feat/t06-path` |
|---|---|
| `core/src/work/menu.rs`: all word rules and list checks | `host/src/scripted.rs` |
| `host/src/files/{price_list,menu_pdf}.rs`, packages `krilla` and `rustybuzz` | `core/src/use_cases/choose_target.rs`, `core/src/work/card.rs` |
| `core/src/protocol_decisions.rs`, `core/src/work/{decisions,impact}.rs`, `host/src/store/decisions.rs` | Total rules for price lists |
| `host/tests/{menu,shared_decision}.rs` and the list part of `revision.rs` | Tests `total.rs`, `card.rs`, `question.rs` |
| | The app's list sentences in both languages and the marked-price result screen |

One honest loss: the old path could prove each row of a price list. The new one cannot.

## Task index

Unit numbers are fixed because the owner's goal counts them. A retired or merged unit is settled by its line in the milestone file and needs no PR of its own.

| Unit | State | What happens |
|---|---|---|
| T00 | ongoing | Compare alternatives. Never blocks. |
| [T01](2026-12-23-sandy-agent-m1.md#t01-boot-a-private-workspace) | merged | Stays |
| [T02](2026-12-23-sandy-agent-m1.md#t02-start-in-general-in-either-language) | merged, device checks open | Stays |
| [T03](2026-12-23-sandy-agent-m1.md#t03-persist-requests-and-results-once) | merged | Stays |
| [T04](2026-12-23-sandy-agent-m1.md#t04-apply-a-decision-and-its-exception-together) | merged | One yes or no at the gate; shared decisions deleted |
| [T05a](2026-12-23-sandy-agent-m1.md#t05a-check-a-real-document-with-scripted-interpretation) | merged | Retired; code deleted |
| [T05b](2026-12-23-sandy-agent-m1.md#t05b-handle-stale-work-and-controls) | merged | Stop stays; a state and revision guard replaces leases; price replay deleted |
| [T06](2026-12-23-sandy-agent-m1.md#t06-present-the-result-and-the-next-decision) | local checks | File results and earlier requests. Independent use remains open. |
| [T06a](2026-12-23-sandy-agent-m1.md#t06a-rehearse-auto-find-the-right-tools) | retired | Covered by piece 3 and T15a |
| [T07](2026-12-23-sandy-agent-m2.md#t07-enforce-permissions-through-memory-and-search) | partial | Find, forget and saved ways. Broader [conversation continuity](../specs/2026-12-27-sandy-continuous-context.md) is open. |
| [T08a](2026-12-23-sandy-agent-m2.md#t08a-establish-feasibility-before-spending-on-packaging) | screened | Only a brain that passes the exam |
| [T08b](2026-12-23-sandy-agent-m2.md#t08b-integrate-the-desktop-without-widening-access) | merged, other Macs unproven | Installable, confined app |
| [T08c](2026-12-23-sandy-agent-m2.md#t08c-grade-the-installed-experience) | runner only | Synthetic inputs exercise the installed host. Both unseen sets are outstanding. |
| [T08d](2026-12-23-sandy-agent-m2.md#t08d-package-the-optional-linux-host) | open, late | Linux server |
| [T08e](2026-12-23-sandy-agent-m2.md#t08e-install-a-reviewed-test-package-in-isolation) | merged into T15a | Kind install |
| [T09](2026-12-23-sandy-agent-m2.md#t09-restore-data-without-reviving-authority) | built | Forgotten text joins with T07, removed phones with T10b |
| [T10a](2026-12-23-sandy-agent-m2.md#t10a-decide-whether-a-route-is-viable) | screened | Route not proven on phones |
| [T10b](2026-12-23-sandy-agent-m2.md#t10b-pair-revise-and-stop), [T10c](2026-12-23-sandy-agent-m2.md#t10c-pair-with-a-fresh-server) | local rehearsal | [Revise, reconnect and revoke](../../../reports/m2-phone.md#t10b-flutter-to-rust-loopback-27-december-2026). Real phones and server pairing remain open. |
| [T11](2026-12-23-sandy-agent-m2.md#t11-observe-first-use-and-an-unaided-return) | open | Never blocks |
| [T12a](2026-12-23-sandy-agent-m3.md#t12a-transfer-the-workflow-to-a-different-job) | retired | One exam request |
| [T12b](2026-12-23-sandy-agent-m3.md#t12b-select-a-route-and-reserve-its-cost) | partial | Free service usage and uncertain costs are guarded. Cross-agent capacity, preferences and locks remain open. |
| [T12c](2026-12-23-sandy-agent-m3.md#t12c-connect-one-eligible-service-at-a-time) | model access moved to piece 1, agent execution open | [Connect and coordinate installed AI agents](2026-12-27-sandy-agent-orchestration.md) |
| [T12d](2026-12-23-sandy-agent-m3.md#t12d-verify-voice-and-visual-input) | partial | Local input, review and recording attachment checks. Real-device quality remains open. |
| [T13](2026-12-23-sandy-agent-m3.md#t13-add-an-optional-independent-review), [T14](2026-12-23-sandy-agent-m3.md#t14-keep-claims-about-a-second-opinion-honest) | scripted | [A second opinion](../../../reports/review-quality.md) without tools. Quality gain unmeasured. |
| [T15a](2026-12-23-sandy-agent-m3.md#t15a-find-set-up-and-use-the-right-tools), [T15b](2026-12-23-sandy-agent-m3.md#t15b-schedule-a-draft) | restricted trial | [Tool setup](../../../reports/m3-private-tools.md) in a controlled fixture and scheduled drafts. No unrestricted installation. |
| [T16](2026-12-23-sandy-agent-m4.md#t16-bind-approval-to-one-simulated-action) | simulation | Approval is bound to the current preview. No external delivery. |
| [T17a–d](2026-12-23-sandy-agent-m4.md#t17-reconcile-uncertainty-across-revisions-and-restores) | simulation | [Recovery](../../../reports/m4-recovery.md) for uncertain outcomes and restores. Replacement of installed agents remains open. |
| [T18](2026-12-23-sandy-agent-m5.md#t18-verify-both-languages-and-accessibility), [T19](2026-12-23-sandy-agent-m5.md#t19-prove-both-phone-platforms-away-from-home), [T20](2026-12-23-sandy-agent-m5.md#t20-rehearse-upgrades-and-contributions) | partial | [Language, device and upgrade evidence](../../../reports/pilot-readiness.md#t18--english-and-indonesian) with outstanding checks. |
| [T21a, T21b](2026-12-23-sandy-agent-m5.md#t21-decide-what-is-ready) | hold | [Both assessments](../../../reports/pilot-readiness.md) recorded. No independent exam result yet. |

## How to run a task

One reviewed PR per completed unit or piece. Commands run from the repository root; `flutter` and `dart` run inside `app/`.

1. **Read the contract.** Open the unit, the matching part of the [specification](../../../SANDY-AGENT.md#3-how-sandy-works) and the [module boundaries](../../../ARCHITECTURE.md#3-repository-map-and-dependency-rules). Agree on shared inputs and outputs before splitting work.
2. **Make the failure visible.** Write the test with a prepared brain or controlled fixture and see the intended assertion fail. A skipped or broken test does not count.
3. **Green, then refactor.** Smallest change that passes. A review defect follows the same cycle.
4. **Verify the claim.** Run the focused test and `./scripts/check`. Then use the running app. A test cannot stand in for a real device, account, brain or person.
5. **Submit and integrate.** Follow the [PR lifecycle](../../../CONTRIBUTING.md#pull-request-lifecycle) and leave a [short checkpoint](../../../CONTRIBUTING.md#leave-a-short-checkpoint).

Every test names its origin ([real cases](../../real-cases.md)). No code recognizes a particular request, sentence or kind of document in order to handle it specially.

## Global constraints

- Repository documents are in English. The app starts with English and Indonesian.
- Extra charges are zero by default. Tests use fake time, prepared brains and fake services: no private files, paid accounts or real recipients.
- Never log in, install, send, pay or publish without the gate's rule for it.
- Sandy stays MIT. Check the license and notices of every package before adding it.
- No direct push to the default branch, unreviewed merge, release, deployment, live delivery or new spending.
- A changed original, a claim of something that did not happen, data sent without a yes, an unapproved charge or a duplicate send blocks the affected ability, whatever the scores.

## T00 · Compare the simplest credible alternatives

**Owner** Product and research. **Depends on** No code. **Record** [Pilot baseline](../../../reports/pilot-baseline.md) · [Continuity materials](../../../research_notes/m0/materials.md) · [First-use record](../../../research_notes/m0/first-use-record.csv) · [Continuity study](../../../research_notes/m0/field-guide.md)

Ongoing. It informs the product and never holds engineering.

- [x] Prepare the ten fictional changes using the [trial materials](../../../reports/foundation-evaluation.md#reusable-trial-materials). Fix expected outputs and a blinded acceptance rubric before showing any tools. Run the story on paper in both primary languages before testing software. Keep comprehension, technical behavior and actual user effort as separate findings.
- [x] Compare a familiar agent with one maintained decision note against unmodified xopc where available. Include direct use alone for the baseline. Record unavailable routes as unverified. Optionally include Orbital for code-heavy work. Use only approved test environments.
- [x] Record the [offline checks](../../../research_notes/m0/offline-checks.md) of two fresh xopc CLI profiles and 64 separate local model replies. Neither check used the desktop application or a phone.
- [x] Add the [technical task trial](../../../research_notes/m0/technical-trial.md) with nine bounded Claude Code runs, two further fresh xopc CLI profiles, two checked PDFs and a revised video. The installed renderer and existing account are explicit limitations.
- [ ] When people are available, let them ask for their own things on the existing alternatives and on Sandy. Count setup, sign-in, manual transfers, help, quality and cost. A simpler route may win.
- [ ] Owner. Reassess which parts earn their place and record it in `reports/m0-reassessment.md`.

Real sending, remote worker pools, managed hosting, automatic failover, a plugin marketplace, multi-user administration and a visual flow editor stay outside this plan.
