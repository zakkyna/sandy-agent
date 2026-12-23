# What xopc actually did in M0

23 December 2026 UTC · [Continuity study](../../reports/pilot-baseline.md) · [Inputs](materials.md) · [Case key](protocol.md) · [67 test files](upstream-tests.md) · [First-use checks](offline-checks.md#xopc-with-an-empty-local-profile) · [Current decision](../../reports/m0-reassessment.md)

**A decision already in an authorized xopc conversation was recoverable without a separate note.** An external reader retrieved both native conversations and explained which result still applied. This directly competes with a central Sandy feature. There is still a question of who brings decisions made elsewhere into that workspace.

## Release and boundaries

- We fixed the comparison on [xopc v0.0.598](https://github.com/xopcai/xopc/releases/tag/v0.0.598), published 22 December 2026 UTC. The [source tree](https://github.com/xopcai/xopc/tree/0720b18ff8987b0d0e5f44f461ff1e12377dcc60) and [published CLI package](https://www.npmjs.com/package/@xopcai/xopc/v/0.0.598) were examined separately. We did not infer the CLI version from an Android release or the development branch. The [upstream license](https://github.com/xopcai/xopc/blob/v0.0.598/LICENSE) is MIT. Product reuse, third-party components and provider authorization still have separate checks.
- The [registry entry](https://registry.npmjs.org/@xopcai%2Fxopc/0.0.598) and downloaded tarball agreed on SHA-512 `PGTfqnNsXKMxNCeewUcb7kPy1nXFtYSAeagIzMd+jiNWWqkgHJ243nJutrF2v0PWbaZeYC/OEfnHgO6+6arP0A==`. A temporary npm 11.20.0 install with install scripts disabled produced a lockfile with SHA-256 `d5891167969329ddf33803ab0bc89d33c3609bba8915dfe1b3d9c67a88c6dc19`. This identifies one resolution. A fresh registry install can change transitive dependencies.
- The CLI and unmodified shipped components ran in a disposable Linux arm64 container using Node 26.12.1. It had three CPU cores assigned, a 3,584 MiB memory limit, an unprivileged user, read-only root, temporary working directories, no host workspace or user credentials, and no external network. The gateway and fake receiver used loopback inside the container. The first working directory did not permit executing the CLI. A disposable executable work directory resolved this setup issue.
- The external Claude Code process ran separately on the host with a temporary [Model Context Protocol connection](https://github.com/xopcai/xopc/blob/v0.0.598/docs/mcp.md). It could issue only the stated read calls over standard input and output. Only fictional test data was supplied. Local setup used separate short-lived grants for the required fixture writes. No actual provider was connected to Ada, no real device paired and no email or original conversation was used. The CLI, a component with controlled inputs, an upstream unit test and an observed user are different levels of evidence.
- The [source test record](upstream-tests.md) covers 619 selected upstream tests, including 157 web tests. It includes the 176 tests from the earlier investigation. No desktop or mobile screen was timed or inspected on a live device. The component exercises below called published methods in the disposable environment. No patch to either product was needed.

## Finding the current result

### Files, notes and sessions

1. Start the published gateway on loopback, confirm health and check that the initial project list is empty. Create Store, App, Book and Home. Put the 18 [synthetic files](materials.md#file-set) under the common workspace. On this CLI invocation the project creation and update commands accepted `--workspace`, yet the project detail returned no workspace root. The default agent space held all four project bindings. We used this common layout for the first guided run. Later trials used the shipped [ProjectService](https://github.com/xopcai/xopc/blob/v0.0.598/src/projects/project-service.ts) to register each existing directory in fresh state. The public MCP update schema in this release did not offer that field. This is a setup observation with these commands. We did not establish its cause or test the desktop setup wizard.
2. In the common root, file search for `final` returned four candidates, including the stale Store file, the newer unapproved App proposal and an unrelated Home estimate. Searching for `cedar` found the exported decision by name. Searching for `S08` or `demolition` returned no file matches. With four explicit project roots and a corresponding grant, searching for `.md` found all 18 files. An unrestricted workspace query could return the same path through both the parent space and a project root. Use a stable record identity when counting results. The [file search tool](https://github.com/xopcai/xopc/blob/v0.0.598/src/mcp/workspace-files.ts) and [workspace search](https://github.com/xopcai/xopc/blob/v0.0.598/src/mcp/workspace-search.ts) do not represent every native result search.
3. Withhold the two exported decisions. Confirm 16 remaining files and no April hit. Add the current note through `xopc_notes_create` and check the list. Workspace searches for `April`, `D17` and `S08` now returned the note. In the XN condition both first answers retained April and acknowledged missing originals. The note was manually placed in a project readable by the fictional owner. In a shared deployment that choice would require an audience check.
4. In fresh state, keep the same 16 files and create two native conversations through [the session capabilities](https://github.com/xopcai/xopc/blob/v0.0.598/src/mcp/session-tools.ts), with a distinct write key for each. The first request without a write key was rejected. Use the transcript repository to supply fictional user messages D17 in App and D18 in Store. Earlier low-level session fixtures did not appear on the external read surface. We kept the host's history policy unchanged and used its ordinary creation path for the measured sessions. No conversation was imported from a different vendor in this trial.
5. The allowed list showed two conversations. Searching for `April` or `promotion` returned the phone conversation. `D18` or `launch` returned the desktop conversation. A workspace search for `April` returned a session. Reads confirmed the respective IDs. The Indonesian word for March did not retrieve the English conversation in this single query. A working Indonesian answer does not establish translated search.
6. In [XS](runs.csv) the reader had 15 read operations available, including session list, search and read. Each of four first answers used the list and read both native conversations, as well as the 16 files. All four retained the Book exception. The other xopc-assisted trials allowed 12 read operations for projects, tasks, files, notes and workspace search. **No test measured Ada's reply quality.** The assistant consuming these tools was Claude Code Opus 5.6.

The [workspace guide](https://github.com/xopcai/xopc/blob/v0.0.598/docs/workspace-guide.md) already recommends resuming from project notes, tasks and results. Library retains revisions. The [personal assistant documentation](https://github.com/xopcai/xopc/blob/v0.0.598/docs/personal-ai.md) describes source references, an explicit result selection and revisions on the existing task. The [result reader tests](https://github.com/xopcai/xopc/blob/v0.0.598/src/tasks/result-reader/__tests__/result-reader.test.ts) exercise exact result identity, finding text beyond the chat excerpt, responses to changed bytes and retaining a displayed baseline when several tasks are open. These are meaningful existing alternatives to any new index.

### What transfers from a different tool

A person who already has decisions scattered across assistants faces a different setup problem from a person who works inside xopc. The [documented import](https://github.com/xopcai/xopc/blob/v0.0.598/docs/import.md) reads selected project directories, instructions and skills. The release excludes prior chat history and describes a snapshot. The [source definitions](https://github.com/xopcai/xopc/blob/v0.0.598/src/imports/sources.ts) and [scanner](https://github.com/xopcai/xopc/blob/v0.0.598/src/imports/scanner.ts) describe the selected file locations.

We ran two pairs of [CLI inventory previews](https://github.com/xopcai/xopc/blob/v0.0.598/src/cli/commands/import.ts) with redirected input in a separate offline container. We started with an empty temporary user home, registered each fictional project in its corresponding fictional app configuration and placed a project instruction file and an ordinary result file in each directory. Then we added one example user message in a JSONL history file to each app's temporary history tree. We repeated the previews. No actual account, home directory, application history or private project was scanned.

| Preview | First candidates | With fictional conversation files | Status |
|---|---|---|---|
| `xopc import codex` | App project and `AGENTS.md` | Same two, no D17 conversation | Both previews complete, both candidates ready |
| `xopc import claude-code` | Store project and `CLAUDE.md` | Same two, no D18 conversation | Both previews complete, both candidates ready |

Each preview reported that no content was imported. The candidate list need not enumerate ordinary files that a subsequently authorized project can expose. The mock history files establish only what these previews offered. They were not live exports or a migration test. A project rule is a poor substitute for a private decision record.

The [external agent guide](https://github.com/xopcai/xopc/blob/v0.0.598/docs/external-agents.md) also describes handing an existing xopc conversation to an agent and allowing a separate client to read xopc. This study exercised the latter direction. These routes do not establish recovery of a pre-existing standalone conversation from another product. For an owner already working in xopc, the native-session trial above is the fairer comparison.

### Desktop, phone and languages

The [mobile guide](https://github.com/xopcai/xopc/blob/v0.0.598/docs/mobile-app.md) describes desktop approval, access to Progress and Library, a queue for pending messages and review of certain stale requests. Connectivity depends on the computer. Test whether a pending message is distinguishable from a recorded decision or a confirmed external effect. The [web locale bundle](https://github.com/xopcai/xopc/blob/v0.0.598/web/src/i18n/locales/bundle.ts) exports English and Chinese. This observation is confined to that bundle. The Indonesian text trials do not test interface selection, phone notifications, pairing, deep links or localized approval controls.

### C01 through C03 · Decisions and dependencies

| Trial | Observed result | Limit |
|---|---|---|
| Independent dates | Two unlinked task records started at 26 February. Changing Store to 5 March left App at 26 February with no added dependency. | Direct [repository](https://github.com/xopcai/xopc/blob/v0.0.598/src/tasks/task-repository.ts) behavior. No test of language interpretation in General. |
| A durable decision | A separate Launch worksheet saved D14 at revision 1 and D17 at revision 2. A gateway restart and new client still returned D17. Updating it to D18 produced revision 3 with the Book exception. | The operator wrote the membership in the note. No atomic multi-project operation was invoked. |
| Three captured tasks | Three draft tasks recorded 12 February, each at version 1. All still held that text after the D18 note change. None had gained March or April. | These were unlinked tasks deliberately carrying an older brief. Expecting every note edit to rewrite them would be unsafe. |
| Explicit cross-project dependency | In a separate database attach all three activities to a single open launch task. The dependency service returned three blocked children. Detach Book, change the parent twice and close it as done. Only Store and App became ready dependents. | [Dependencies](https://github.com/xopcai/xopc/blob/v0.0.598/src/tasks/task-dependency-service.ts) can model blocking and membership. The child due dates initially set to 12 February stayed there. Book's release month and the printing constraint need separate handling. |

The strongest low-effort workaround is to keep the shared date in one decision task, remove Book from that dependency and avoid redundant dates in other briefs. A private note can record the exception and links when the original decision is elsewhere. Test whether contributors can maintain that convention without supervision. A task due date and the intended publication date can genuinely differ.

### C04 and C05 · Conflicts, stale work and changes outside the tool

- A later attempt to replace the revision 3 decision from revision 2 returned `REVISION_CONFLICT`. Repeating the accepted write with the same key returned revision 3. A fresh read retained the intended content.
- In a separate race, two concurrent calls through one MCP client submitted different English and Indonesian answers against revision 1. The Indonesian write won at revision 2, the other failed on revision, and the previous text was available through history. This exercised [note concurrency](https://github.com/xopcai/xopc/blob/v0.0.598/src/notes/service.ts). It did not test two physical clients, drafts or reply anchors.
- Capture the revisions of the build 81 report P91 and the build 82 input P92. Edit the latter file outside xopc to represent build 83, then restart the gateway. A read with the original input revision conflicted. An ordinary read returned P93. The original P91 report remained readable under its old revision. The host can detect a changed file. The experiment did not automatically invalidate every report derived from it or recover the old bytes. Three months of retention were not observed.
- A separate Home task received a synthetic successful run receipt with a passed check. Its project view showed one recent result, closed and verified. Updating the task brief advanced its contract to version 2. The older receipt remained in recent results, while the task card no longer reported the old verification as current. The task still showed closed. A result reader should expose both what completed and what has been verified for the current request. See the [operating view](https://github.com/xopcai/xopc/blob/v0.0.598/src/tasks/project-operating-view-service.ts) and [task review guidance](https://github.com/xopcai/xopc/blob/v0.0.598/docs/task-review.md).

### C06 · Visibility

A Store-only connection could read S08. Before and after adding a private note to Book, the permitted file view showed one space, five Store files, two `final` matches and no April hit. A broader authorized connection found April. In a separate trial an authorized read succeeded, the temporary connection was revoked and the next call on it returned no file data. A separate valid connection still read S08.

One caution matters for a shared summary. With the stock JavaScript MCP client, the restricted project list produced a response validation error. The restricted notes list changed from an empty page to a response validation error after the out-of-scope note was added. An empty result and an error are observably different. We cannot certify an indistinguishable restricted view. No private note body was observed on that restricted search. This small comparison did not test every count, cache, notification, attachment revocation, history path or outbound provider input. A failed lookup must be represented as unavailable. It cannot justify saying work is complete.

### C07 · Twelve activities

The [reference story](../../SANDY-AGENT.md#morning-on-desktop) was represented using the shipped project, task, run, context, wait and operating-view services in an isolated database. The six moving tasks reached the recorded running state with synthetic context snapshots. No workers were launched. A second pass used real state transitions after a preliminary pass with queued records.

| Project | Running | Owner input | Retry wait | Manually closed as done | Result receipts in this fixture |
|---|---:|---:|---:|---:|---:|
| Store | 2 | 1 | 0 | 0 | 0 |
| App | 2 | 1 | 0 | 0 | 0 |
| Book | 1 | 1 | 0 | 1 | 0 |
| Home | 1 | 0 | 1 | 1 | 0 |

All three waits used the same launch question. Each project surfaced its own wait. This does not establish that Ada or a global screen repeats the question three times. The separate dependency experiment shows a viable way to create one blocker. Two manual closures produced no result receipts. The H6 positive control above did produce a receipt. The file trials separately found the comparison and explained why the total winner is unknown. No person was timed.

### C08 · Lost external response

Use the unmodified [task outbox service](https://github.com/xopcai/xopc/blob/v0.0.598/src/tasks/task-outbox-service.ts) in a fresh in-memory database. Supply a test executor pointing only to an independent loopback process in the container. That receiver appends each request to its own ledger before dropping the v3 connection. No live transport, address, account or provider was involved.

| Step | Outbox result | Cumulative observations at the receiver |
|---|---|---|
| Concurrent approvals of v3 to A and B | One execution failed on lost response. The competing approval conflicted. | One v3 |
| Try to approve the same item again | Conflict | One v3 |
| Stage and explicitly approve a new item v4 to B and C on the same task and run | Pending, then executed | One v3 and one v4 |
| Authorize the unrelated control on another task | Executed | One v3, one v4 and one control |

The desired additional rule would hold **all** of v4 while v3 is uncertain. The outbox component alone did not enforce that rule. It did protect against the same item running twice. This was a separately approved replacement, with B in both recipient lists. There was no automatic retry and no real duplicated email. Neither a specific mail integration nor all possible host controls were exercised. The control used a separate task and target through the same fake receiver. Independent account isolation is unverified.

An early fixture attempted to start a second active root run on one task. The repository rejected the setup. We used the same run for both versions and a separate task for the control. The first setup touched two disposable task records after file trial task reads. Neither affected the file set or appeared in the reader's inputs. The fixture was retired before the remaining file trials.

### C09 · Restoring older state

Use a separate test home without a running gateway. Place Book on the old joint date, register a simulated phone record with no usable device credential, stage the item, save an ordinary local draft and include a fictional reminder. Use the [stock backup CLI](https://github.com/xopcai/xopc/blob/v0.0.598/docs/backup.md) to create and verify the four-file archive in a separate location. The initial fixture lacked the explicitly configured file. Supplying an empty configuration allowed creation. The times below label the order of events in the scenario.

1. At 10:00 the archive contained a pending item. The phone record had no revocation.
2. At 10:05 the fake receiver recorded one acceptance and dropped the reply. The outbox marked the attempt failed. Revoke the simulated phone, retire the reminder from the workspace and move Book to April.
3. Restore into two fresh, offline locations. Compare one to the independent ledger and later source state. Inspect the other using the archive alone. Neither was connected to any real account or started as a live gateway.

| Record | Later source | Both restored copies |
|---|---|---|
| Announcement | Failed local status, one independently observed acceptance | Pending |
| Simulated phone | Revocation recorded | Record present, no later revocation |
| Book | Separate in April | Joint February date |
| Retired reminder | Absent from workspace | Present |
| Unaffected local draft | Readable | Readable |

The receiver saw one acceptance for this separate recovery trial throughout. There was no attempt to execute the restored item. The independent record makes the conflict detectable. The archive alone cannot describe subsequent events. No proof of automatic reconciliation, device access after startup or duplicate dispatch follows. The CLI explicitly recommends checking authorizations and paths before starting a restored gateway.

### C10 · Review and cost

The [external agent guide](https://github.com/xopcai/xopc/blob/v0.0.598/docs/external-agents.md) describes provider connections and carrying context between assistants. It does not by itself establish Sandy's specific service eligibility and opt-out behavior. A focused independent reader exercise used two fictional quotes. Claude preserved the correct statement that B listed a lower price and rejected both unsupported claims in a seeded draft about total savings and absence of a warranty. This was one requested critique with no tool calls. It cannot establish automatic dispatch, service identity, persistent opt-out, stopping a live reviewer or a spending ceiling. No unapproved provider connection was attempted.

## What to try on the host first

1. Use the normal personal conversation, one project per real permission boundary, a single launch decision task and existing Library versions. Keep only a private pointer for decisions outside that host.
2. Ask for progress without identifying a task or teaching search terms. Check that the accepted artifact opens and that uncertain delivery stays visible. Compare with the person's usual assistant and count the setup already paid for by each.
3. Test only a read-only summary if locating a trusted result still takes too long. Prove access filtering on partial failures before presenting any combined count. Keep approvals in the host.
4. A write extension would need the [separate enforcement checks](../../reports/foundation-evaluation.md#how-an-extension-could-win) on every enabled execution path. These exercises establish no such coverage. Do not take ownership of sending or recovery on the strength of a good summary.
