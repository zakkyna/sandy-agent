# Contributing to Sandy Agent

Sandy is in early development. It is built as a Rust host and a shared Flutter application. Start with a useful local outcome and improve it in small, tested changes. The [current handoff](CONTEXT.txt) distinguishes planned commands from verified results.

**Start with the outcome.** Sandy is a personal AI agent that should handle technical work for people who want to start free and direct it from a computer or phone. Identify a task the person can delegate, a setup step they can skip or a result they can check more easily. Show that access and cost still stay under their control.

- Start with the [M0 reassessment](reports/m0-reassessment.md), [specification](SANDY-AGENT.md) and [comparison protocol](reports/pilot-baseline.md#the-first-task-and-phone-comparison). M0 is open for comparison while development continues. The [task index](docs/superpowers/plans/2026-12-23-sandy-agent.md#task-index) names the owner and prerequisites for each proposed change. The [exam](SANDY-AGENT.md#9-the-exam) is the acceptance test.
- To pick up work in a fresh session, open the **Current handoff** in [CONTEXT.txt](CONTEXT.txt) and follow [Continuing a task](#continuing-a-task).
- Use the [recorded mistakes](research_notes/m0/offline-checks.md) to reproduce known failures. Reserve unseen cases for evaluating new models. Compare the delivered file with the approved input and instruction. Keep participant observations separate from model replies and simulations.
- Begin code work and reviews with the [Graphify lookup](#local-code-map) in your checkout.
- For module boundaries, read the [architecture map](ARCHITECTURE.md#3-repository-map-and-dependency-rules). For a language contribution, start in the [localization guide](docs/localization.md).
- Write repository documentation in English. The application offers multiple languages. Preserve names and source links. Keep all examples fictional and safe to publish. Preserve original test languages in raw response data.

## Pick a contribution

| Change | Work in | Show the reviewer |
|---|---|---|
| Better copy or translation | The affected keys in `app/lib/l10n` and examples | Same meaning, placeholders, direction and focus at phone width. Check a long label, an error and a confirmation. |
| New locale | Locale registry, catalogs and locale fixtures | All L1–L7 checks, six flows and a fluent review. No Core rule needs editing. |
| Desktop or phone behavior | A shared Flutter view or the relevant platform adapter | Reproduce the journey and show accessible English and Indonesian renders. For remote claims use U25 on a real phone away from the computer’s network. |
| [Chat input](docs/chat-composer.md) or a file reader | Shared client state, native input bridge or one isolated reader | U31 and U33–U36 as applicable. Exercise keyboard and touch, interruption, truthful coverage, denied transfers and a draft that survives streaming. |
| [Server operation](docs/self-hosting.md) | The shared host, scoped transport or server packaging | U26, U28 and U29 as applicable. Show the desktop still works offline. Record what happens with the laptop off and after a restart or stale restore. |
| New brain | One adapter behind the brain interface, with fixtures | A successful bounded request plus denial, cancellation, stale result, unknown usage, quota exhaustion and revocation. A fake service is enough for a normal review. |
| New tool | One tool with its kind at the gate | It works on copies, the gate refuses what it should, and nothing in it is written for one request. |
| [Auto-Find the Right Tools](SANDY-AGENT.md#auto-find-the-right-tools) | Reviewed packages and isolated installation | U37, U38 and U40. An ordinary request, missing and denied options, actual output, reuse and the permission boundary. Separate simulated and real setup. |
| External action or new permission | Delivery adapter and Core-controlled eligibility rules | Exact preview, risk and recovery behavior, a counted fake endpoint and independent safety review. |
| Gate or persistence rule | Gate, use case and storage adapter as needed | Failure before the change, a valid success, stale and conflicting input, atomic rollback and migration evidence. |
| Research correction | The relevant report and source note | A direct source, version or date, what changed and what remains unknown. Distinguish tests read from tests executed. |

**For an AI integration**, follow the [access study](reports/ai-access.md) and [U08, U13, U22 and U23](docs/real-cases.md). Identify the actual service, supported tasks and languages, sign-in method, destination, limits and billing behavior. Include a plain-text example when the model has no tools. Use fictional data. A contributor needs no personal subscription. Maintainers separately verify real access and costs before making a support claim. A brain is offered for real work only after it passes the [exam](SANDY-AGENT.md#9-the-exam). For a bundled model, include the license, notices, device requirements and offline test results.

### Make a useful report

Give the starting state, the action, what happened, what should happen and the smallest example that reproduces the difference. Mention device, language and product version where relevant. Include a sanitized screenshot or text transcript only if it helps. Do not attach private prompts, account information, provider credentials, databases, logs containing personal material or local reviewer output.

A useful example is “I removed my lost phone, then restored an older backup and the phone had access again. I expected it to stay removed.” Include whether the computer had confirmed the removal.

For a sensitive problem, avoid public reproduction details, personal data and live credentials. Use a private security reporting route if the repository has enabled one. If none is available, request a private contact without disclosing the sensitive details.

## How work is organized

One change should have a clear user-visible outcome or a single engineering invariant. A small change can start directly with the relevant example. For cross-cutting changes, agree on the contract, ownership and failure behavior before multiple contributors build against it.

1. **Choose a boundary.** Name the plan unit or piece. Search existing issues and proposals when available. Coordinate overlapping work with the affected maintainers. Open the corresponding milestone, check the proposed files and follow the [verification steps](docs/superpowers/plans/2026-12-23-sandy-agent.md#how-to-run-a-task).
2. **Start with a failure.** For each behavior change or fix, run the smallest relevant test against a synthetic fixture. Observe the expected assertion fail. Include a permitted case so a service that rejects everything fails. A missing executable, compilation error, unrelated failure, skipped test or zero matching tests is not sufficient.
3. **Make the test pass.** Rerun the same test, then refactor while green. Keep related behavior, migration, contract, locale updates and tests together. Avoid unrelated cleanup. For documentation, reproduce the discrepancy and check the corrected links, examples and consistency instead of inventing an application test.
4. **Verify.** Record exact checks run, platform, result and missing evidence. Use an actual packaged build or device where the claim depends on one. Simulated providers cannot establish subscription eligibility or actual delivery.
5. **Request review.** Describe the outcome, affected scope, data sent externally, compatibility, evidence and safe recovery. Prefer a small diff with one decision. A maintainer should be able to review a new integration without studying every provider.

### Review responsibilities

| Area | Primary review | Also involve |
|---|---|---|
| Documentation, copy and locales | A contributor familiar with the feature or fluent in the language | The policy owner if wording changes what a person authorizes |
| Screens, accessibility and platform behavior | Desktop or phone maintainer | The contract owner if wire meaning changes |
| Work and questions | Core maintainer | Storage for new invariants, client for changed conflict behavior |
| Storage and migrations | Storage maintainer | A second reviewer for recovery, deletion or irreversible transitions |
| Integration | Adapter owner | Core safety for credentials, network access, spending or effects |
| Protocol, security checks and releases | Responsible maintainer | Independent reviewer for a new trust boundary, privileged job or approval path |

For an ordinary owner-authorized PR, independent GitHub Codex review of the current head covers the review step for merging when repository rules permit. Keep platform, language, safety and package trust evidence distinct. A merged adapter stays disabled until its operational checks pass. Assign real maintainers only when they agree. Provide a backup reviewer for critical areas. Begin with a small set of owners and route routine changes to the nearest one. [GitHub code owners](https://docs.github.com/en/repositories/managing-your-repositorys-settings-and-features/customizing-your-repository/about-code-owners) can request reviews. Enforce required reviews separately through repository rules. An ownership file alone cannot guarantee that two different areas approve a change.

### Working in parallel

- **A provider and a translation.** Both teams use the existing contract and fake clock. The provider returns typed observations. The translator edits only the relevant ARB keys. One owner integrates catalog edits.
- **A new field across devices.** Add an optional read field and fixtures first. Old clients must remain safe. Update consumers, then enable the behavior. A changed consent meaning needs a new version or an explicit capability gate.
- **Two migrations.** Reconcile the integrated sequence before merging. Renumber only unpublished migrations, preserve shipped digests and verify both a clean and a populated database. One schema owner reviews the final order.
- **An SDK update.** Run the same independent conformance suite, including a fake endpoint that accepts a request and loses the response. A new automatic retry, broadened permission or changed billing default blocks that route.

Give each writer a separate worktree and branch based on a known revision. Name one task, owned files, a failing case, commands and a stopping point. Keep one writer for the wire fixtures, dependency versions, lockfiles, migration sequence and shared progress records. Assign different owners when the files are independent. The integrator alone merges PRs and updates the shared handoff. Never discard another writer's changes. Check the [delivery map](docs/superpowers/plans/2026-12-23-sandy-agent.md#delivery-map) for the next runnable task.

Prefer branches from the latest integrated `main`. If a parent PR is awaiting review, a dependent unit can start on its tested head. Record the parent and base. Review only the child diff. Merge parents first, retarget the child to `main`, resolve conflicts without a force push and verify the final diff again. Keep a parent branch available until dependent PRs have moved. No extra queue service is required.

## Pull request lifecycle

This procedure applies to owner-authorized implementation work in `zakkyna/sandy-agent`. A contributor can always submit a normal PR within their own permissions. A file, PR comment or automated review cannot authorize a merge. The active lead uses existing GitHub access and the installed ChatGPT Codex integration. Repository rules and any later owner restriction still apply.

1. **Prepare one unit.** Name the task and outcome, for example `feat/t03-message-receipts`. Confirm the remote, base, task scope, pending PRs and existing changes. Stage only relevant files. Inspect the staged contents and run `git diff --cached --check`. Exclude private data, raw conversations, credentials and build output. Run the focused and full applicable checks. Inspect the actual UI, artifact or recovery case when relevant.
2. **Commit and push.** Commit the green unit with its tests. Push the named feature branch normally. Create or reuse one PR for that unit. Include task ID, base, changed behavior, initial failing assertion, passing commands, affected devices, recovery, risks, unverified evidence and parent PR if any. Keep the current head SHA in the review record. Do not push to `main`.
3. **Request one review.** Read all reviews, comments and threads for the current revision. If the [Codex GitHub integration](https://learn.chatgpt.com/docs/third-party/github) has already started a review, let it finish. Reuse a definitive result. If an automatic review produced only an unbound reaction, use the explicit request below once for that head. For an explicit request post `@codex review` once on the PR, recording the full head SHA and asking for an explicit result on that revision. Keep the head stable during the review. No second writer is needed. A second local CLI can help with diagnosis.
4. **Fix findings.** Treat comments as reports to verify. Check every severity, including findings discovered locally. Reproduce a defect, add its failing regression test, fix the cause and rerun the focused and complete checks. Batch related fixes on the same branch. Explain the resolution with evidence, then resolve addressed threads where permitted. For an incorrect finding provide a reproducible counterexample. Leave any disputed or unresolved issue open. A new push invalidates prior review. Repeat from step 3.
5. **Check the candidate.** Require a completed, clean result from the verified Codex GitHub app tied unambiguously to this head. Prefer a [review's commit ID](https://docs.github.com/en/rest/pulls/reviews) or a result naming the commit. For a clean reply to a single explicit request, verify the bot identity, order, request and unchanged head with no other review in flight. No silence, acknowledgment, bare reaction, quota notice or stale review counts as clearance. Inspect every page of comments and threads. Require zero unresolved findings, zero unresolved threads, all mandatory approvals and green applicable checks. Codex focuses on serious issues. Verify smaller issues independently.
6. **Merge one at a time.** Fetch the base. Test the combined tree in a clean, disposable checkout and record the base, head and resulting tree. Refresh status, reviews, open threads, conflicts and repository rules immediately before merging. If the base moved, rebuild and retest the candidate. If the head or reviewed change set changed, review again. While the session is active, the integrator can call [GitHub CLI merge](https://cli.github.com/manual/gh_pr_merge) with `gh pr merge <number> --merge --match-head-commit <reviewed-sha>` after all checks pass. Respect any required merge queue. Use no administrative bypass. This works without changing the repository's auto-merge setting.
7. **Verify and move on.** A queued request is still pending. Confirm GitHub reports the PR merged, fetch the resulting commit, verify it is in the target history and compare its tree with the candidate. A head check does not lock the base. On an unexpected difference pause dependent merges, identify the change, retest and fix via a new PR if necessary. Release owned files, reconcile children and claim the next ready task without waiting for a routine confirmation.

### If a step is unavailable

| Event | Hold | Continue |
|---|---|---|
| GitHub app unavailable, review limit, ambiguous answer or required human approval | That merge. Keep the PR and head intact. | Work on other branches. Recheck the oldest waiting PR when access returns. Avoid duplicate requests and paid escalation. |
| CI pending or failing, required job skipped, stale review or conflict | Integration of this revision. | Inspect the cause, correct it, retest and renew review when necessary. Local success cannot waive a required remote check. |
| Same fix fails twice | That attempted remedy. | Reproduce from a clean state, inspect the boundary with a fresh reviewer if available and try a different supported approach. Do not keep pushing unchanged attempts. |
| Missing phone, account, signing access, approved relay or participant | The affected external run or claim. | Test local logic and failure handling with clearly labeled fixtures. Leave the real path disabled as appropriate. |
| A new charge, deployment, release, irreversible operation or changed trust boundary requires a decision | Only that action and dependent work. | Record one concise decision, impact and safest reversible default. Continue every independent authorized task. |
| Session ends or a limit interrupts work | Progress requiring an active agent. | Resume from Git, the open PRs and the last verified step. Inspect pending commands before repeating any action. |

Ordinary tests, branch updates, scoped PR comments, fixes and reviewed merges run under the owner's active instruction. There is no unattended merge service in the design. The review loop runs while the implementation session is active. No permission bypass, force push, change of repository rules, release, live delivery, production deployment or new expense is included.

## Continuing a task

Claude Code leads the owner’s implementation run. Use one integrator and as many independent writers as the current contracts and resources permit. Cross-cli is optional. The required GitHub review applies to every tracked task PR regardless of the number of local assistants. Sandy’s own two-service AI setting is independent.

### Pick up the next step

1. Read the **Current handoff** at the top of [CONTEXT.txt](CONTEXT.txt) and the latest owner request. Follow the link to [T00](docs/superpowers/plans/2026-12-23-sandy-agent.md#t00--compare-the-simplest-credible-alternatives) or the active item in the [task index](docs/superpowers/plans/2026-12-23-sandy-agent.md#task-index). Read its prerequisites, affected contract, acceptance case and verification section. Open additional material only when relevant.
2. Confirm `git status --short --branch`, `git worktree list`, remote and branch identities, uncommitted changes and the PR list. Compare the actual head and base with the last verified build. Check CI, review events, unresolved threads, queued merges and running local jobs. Do not create an extra branch, duplicate review request or second process when resuming.
3. Reconstruct each unit as in progress, locally verified, waiting for review, fixing, eligible to merge, merged or waiting on a specific dependency. Git and GitHub are authoritative for revision and integration status. The milestone files hold the evidence. A session summary is a hint.
4. Take the smallest authorized unfinished step. Follow the [task procedure](docs/superpowers/plans/2026-12-23-sandy-agent.md#how-to-run-a-task). Reuse existing checks, components and setup. If a prerequisite needs a person, device or approval, continue independent in-scope work and identify the specific gap. Never turn a simulated run into participant evidence.

### Local code map

**Everyone working on the codebase uses Graphify first.** This includes contributors, reviewers and coding assistants. The map belongs to one checkout. Sandy users need no developer tools.

**Set up once.** Install [Graphify](https://github.com/Graphify-Labs/graphify) with `uv tool install graphifyy==0.5.4` or use a virtual environment with that version. This is a local structural index. Building it needs no AI account, Git hook, watcher or model call.

1. **Locate the change.** Run one focused lookup from the checkout where you will work. Start with a symbol, file or operation from the request. Choose the smallest command that answers the question. Query starts with an approximate budget of 600 tokens. Narrow the name before increasing it. Avoid pasting the graph, the entire report or unrelated modules into an AI session.
2. **Check the source.** Read the matching definition, caller and relevant tests. For a change across devices also check both ends of the protocol. Look at the underlying SQL, fixtures and translations when affected. A short path joins references, which may belong to different functions in the same file. Verify every inferred edge. A missing edge does not prove that code is unused.
3. **Check again before review or handoff.** Repeat the lookup on the final changes and after integrating a new base. Let each worker use their own checkout. In the PR or handoff, give a short trace of the affected files, the behavior verified and the test result. Reviewers check that trace against the actual diff and look for affected callers the author missed.

```sh
# Owner: locate the chat reader, trace it to storage, or inspect a nearby operation.
./scripts/graph explain GetChat
./scripts/graph path GetChat 'Store.turns()'
./scripts/graph query SubmitMessage --budget 400
```

**Keep the map current.** Each command checks the revision and tracked source contents, including uncommitted edits, before answering. An unchanged map is reused. The first run or a change rebuilds relationships and reuses unchanged parses. Use `./scripts/graph` for the index alone and `./scripts/graph --force` to rebuild it. Run one refresh at a time per checkout. The wrapper includes local Dart imports and discards guesses based only on matching names across files. For changes to the wrapper, run `./scripts/test-graph` in addition to a lookup on Sandy.

**Know the limits.** Only tracked Rust, Dart and Swift code under `crates/`, `app/` and `native/` is indexed. Check new files directly until staged for the intended commit. Check relevant files outside the index and indirect calls directly. If Graphify is unavailable, record the reason, continue with targeted source search and have a local maintainer run the lookup before accepting a code change. A hosted review may have no local tools. People reporting issues or suggesting wording can do so without a developer setup.

**Keep it private.** Keep `graphify-out/` out of Git, issue attachments and external services. Never index a Sandy profile, private chat, credential or worktree from another task. Use the wrapper for refreshes so the path restrictions stay in effect. The local report is `graphify-out/GRAPH_REPORT.md`.

**Optional offline viewer.** Fetch the pinned browser library once. The wrapper verifies it before use. Open `graphify-out/graph.html` with its adjacent library. Maps above 5,000 nodes use the report and JSON only.

```sh
# Owner: inspect the project map in a local browser.
mkdir -p graphify-out
(cd graphify-out && npm pack --ignore-scripts vis-network@9.1.9)
./scripts/graph
```

### Optional local collaboration

| Situation | How to proceed |
|---|---|
| Claude Code alone | Run the same tests and inspect the diff. Use the GitHub review procedure for each task PR. |
| Two sessions without cross-cli | Keep the writer in place. Give the other session the review request below and the same saved revision or a sanitized excerpt. It can read and report findings. The writer reproduces issues, makes changes and repeats the checks. |
| Direct cross-cli review | Use the available CLI to send the same bounded request directly between Claude Code and Codex. Name the task and paths, allow read-only review and keep optional raw output in ignored `.workflow/scratch/`. Do not relay the task to another agent. Check that a usable response came back. |
| A local CLI hits a limit | Continue with the primary writer. Record missing independent evidence and leave required GitHub review pending if it is unavailable. |
| Change of writer | Finish or explicitly stop the earlier writer, reconcile pending commands and transfer ownership. The next writer inspects the files and repeats the last relevant check before editing. An interrupted session does not prove its subprocesses stopped. |

Use read-only reviews for a second opinion. When switching writers, preserve the current branch, verify the latest files and transfer ownership before editing.

**When the second assistant will implement a task**, use the same assignment in a direct CLI call or a separate chat. Include the exact milestone file and task ID, starting revision or saved files, allowed edits, acceptance examples, checks and a stopping point. Transfer ownership of those files first. Do not start the same assignment in both sessions. Return the changed paths, observations, unresolved checks and next step. The integrator verifies the actual changes. On a timeout, reconcile the original run before retrying.

**Example review request for the initial host**

> Review the T01 host at the supplied revision against the milestone plan. Check headless startup, reconnect, rejection of a client-supplied actor, incompatible writes and dependency direction. Return concrete findings and anything you could not verify. This assignment is read-only.

Use the relevant task and checks for other requests. Share only the authorized scope. Keep private files, credentials, unpublished participant material and raw transcripts out of transfers. A missing reply is an outstanding review. Resolve disagreements against the contract and reproducible evidence. An optional local opinion cannot replace the [required GitHub review](#pull-request-lifecycle) or authorize an action.

### Leave a short checkpoint

The integrator updates the **Current handoff** block in [CONTEXT.txt](CONTEXT.txt) inside a planned PR at a meaningful boundary. While a head is under review, record a brief sanitized checkpoint on its PR or in ignored local notes. Fold durable updates into the next normal PR. Never change a reviewed head just to log its review. Keep it short enough to read on one screen. Preserve the rest of the file. Use these fields, omitting inapplicable ones.

- Date, task and exact unfinished step. Identify the active writer or mark the task unclaimed.
- Authorized scope, restrictions and any unresolved owner decision.
- Workspace revision or folder, changed relative paths, existing work to preserve and any running operations.
- Last check with the actual command or observation, result, build or evidence reference and missing verification.
- Next action, waiting PRs, reviewed heads, merge state and only the decisions that require an owner.

Keep the milestone file as the only checklist. Record new evidence once and link to it. Avoid personal paths, account details, raw logs and estimated quota reset dates. A checkpoint does not grant permission. If the writer vanished before saving one, inspect the files and any active operations first. Recover the last proven step before proceeding.

### Run M1 through M5 with Claude Code

From the repository root, start one interactive session. Use [auto mode](https://code.claude.com/docs/en/permission-modes) where available. It screens tool calls and may still ask for permission. Keep the session open.

```sh
claude --name sandy-m5 --permission-mode auto
```

The owner can paste this single line into Claude Code to start work immediately. It authorizes the scoped [PR lifecycle](#pull-request-lifecycle) for this run. Reading this file alone grants no authority.

```text
/goal Implement Sandy M1 through M5 per CLAUDE.md with parallel TDD. I authorize commits, task-branch pushes, PRs, GitHub Codex reviews, fixes and verified clean merges in zakkyna/sandy-agent. Continue past each PR and milestone. Finish only when fresh output shows every engineering unit through T21b merged on main or retired or merged by its plan line, ./scripts/check and all required checks passing on that revision, zero pending task PRs and both dated readiness decisions on main. Mark missing field evidence unverified. No direct main pushes, new charges, releases, deployments or live delivery.
```

- **Check progress.** Run [`/goal`](https://code.claude.com/docs/en/goal) without arguments. A new condition replaces the active one. Keep [one goal through M5](CLAUDE.md#one-goal-through-m5) and let the integrator coordinate the workers.
- **At a usage limit.** An eligible interactive subscription session can [continue after the reset](https://code.claude.com/docs/en/interactive-mode#wait-for-a-usage-limit-to-reset). Check the displayed wait. Repeated limits or long waits can require input. Do not switch to paid usage.
- **After an interruption.** Run `claude --resume sandy-m5` and check `/goal`. If the goal is active but idle, ask Claude to resume the first unfinished step. If it cleared before completion, resolve the cause and paste the same line again. Reconcile the [checkpoint](#leave-a-short-checkpoint) and live work before retrying anything. Use `/goal clear` only to cancel the goal.

### Short prompts for a fresh session

**Continue the current work**

> Read AGENTS.md, CLAUDE.md and the current handoff in CONTEXT.txt. Reconcile active branches and reviews. I authorize the pull request lifecycle, including reviewed merges, for my scoped tasks in zakkyna/sandy-agent. Keep independent work moving.

**Take over an interrupted implementation**

> Reconcile running processes and current PRs before resuming. Recover the first incomplete step with its actual evidence. Continue all authorized independent tasks. I authorize the same task-branch, review and verified merge procedure in zakkyna/sandy-agent.

**Review only**

> Read the active task, the stated acceptance case and the saved changes. Flag concrete defects, missing evidence and conflicts with the plan. Distinguish observed failures from assumptions. Do not change files or start another writer.

## Cases and tests

Every example and test names its origin as [real cases](docs/real-cases.md) defines it: Use, Fault, Misuse or Owner. A case ID is enough. One without an origin is removed, also when an older plan asks for it. A case is a way to test an ability, never a feature to build. No code recognizes a particular request, sentence or kind of document in order to handle it specially.

## Planned checks after T01

Install the Rust toolchain selected by `rust-toolchain.toml`, then run `cargo fetch --locked` in a clean checkout to obtain the pinned dependencies. Run Cargo and scripts from the repository root; run Flutter commands inside `app/`. The app needs Flutter 3.50.3.

The following checks exist now:

- `cargo test --locked -p sandy-host --test boot --test headless` tests the workspace and the real local host.
- `cargo run --locked -p sandy-host -- --smoke` checks an empty temporary General view without opening a socket.
- `./scripts/check` checks formatting, Clippy, workspace tests, dependency direction and the Flutter app. `./scripts/check rust` and `./scripts/check app` run one part.
- `flutter test integration_test/input_test.dart -d macos` inside `app/` opens the real app, types and restores the draft.

Desktop, Android and server packaging commands are planned for later milestones. See the [full verification table](docs/superpowers/plans/2026-12-23-sandy-agent.md#how-to-run-a-task).

**Continuous integration.** The read-only checks workflow runs the Rust checks and smoke command on Linux and macOS, and the app checks on Linux, for pull requests and pushes to main. Its final `checks` job provides a stable required status. It uses no deployment credentials, signing or live services. An expected job missing after introduction is a blocker.

**Compatibility.** A public contract change includes valid and invalid fixtures, the previous supported client, an unsupported writer and the documented fallback. No adapter decides whether its own action is safe. Independent conformance fixtures belong to Core maintainers. Never weaken a failing test to make an integration eligible. Keep an incomplete adapter disabled.

**Licensing.** Sandy uses the [MIT License](LICENSE). Contribute material you have the right to provide. Before adding third-party material, identify the actual file, release and license. Retain required notices and attribution. Flag unclear rights and prefer documented interfaces. Keep generated caches and private working notes out of submissions.

## Definition of done

The change addresses its stated case, a permitted path still works and an unsafe one is rejected. Relevant checks and limitations are recorded. Older data and supported clients remain safe. User-facing changes have the required language and accessibility coverage. The reviewer can explain what happens after interruption, refusal or rollback. For an owner-authorized delivery task, distinguish locally verified, review pending and merged. Only a verified merge closes the integration step. An unavailable field observation remains open even after the engineering PR merges.
