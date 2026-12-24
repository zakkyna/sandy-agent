# Sandy Agent Implementation Plan

**23 December 2026 · Rust host and Flutter client · Next Claude Code session through M5**

**Goal.** Make Sandy a personal AI agent that anyone can use without technical setup. Let a person start for free, delegate a complete task in everyday language and direct the same agent on their computer from a phone away from home. [Auto-Find the Right Tools](../../../SANDY-AGENT.md#auto-find-the-right-tools) must turn an ordinary request into a verified result even when Sandy needs to find and prepare a missing tool. Use a full chat composer across devices. Let owners who need continuous operation run Sandy on their own server.

[Session handoff](../../../CONTRIBUTING.md#continuing-a-task) · [Start with T01](2026-12-23-sandy-agent-m1.md#t01-boot-a-private-workspace) · [T00 research](#t00--compare-the-simplest-credible-alternatives) · [Task index](#task-index) · [Verification procedure](#how-to-run-a-task) · [Coverage index](#coverage-index) · [PR lifecycle](../../../CONTRIBUTING.md#pull-request-lifecycle)

| Implementation plan | Deliverable to inspect | Evidence for that capability |
|---|---|---|
| [M1 · T01–T06](2026-12-23-sandy-agent-m1.md) | An interactive composer and a local PDF made from a scripted request, then corrected and reopened after restart. Rehearse a missing tool with a simulated catalog. | The checker rejects plausible mistakes. Decisions commit once and work survives interruption. |
| [M2 · T07–T11](2026-12-23-sandy-agent-m2.md) | A free offline answer and phone control of the same computer over mobile data. Test tool installation and the server separately. | Open the corrected PDF remotely, stop work and recover after disconnect. Later, observe unaided use and repeat use. |
| [M3 · T12–T15](2026-12-23-sandy-agent-m3.md) | A supplier comparison, a newly discovered and installed tool producing a checked animation, optional accounts, bounded review and a later draft routine | The included model and local tools solve the supplier comparison. T15a must demonstrate selection, execution and reuse. Each enabled route respects permissions and the shared budget. |
| [M4 · T16–T17](2026-12-23-sandy-agent-m4.md) | A simulated approval, lost response, changed audience and old backup | No duplicate submission, revived rights or false success. Installing a tool cannot publish a draft. No live sending. |
| [M5 · T18–T21](2026-12-23-sandy-agent-m5.md) | A build-specific decision for the pilot, followed by cross-device input and optional overnight server trials | Grade the free phone task and missing-tool job separately. Each claim has reproducible evidence for the task, language, device and route. The strongest existing alternative remains the benchmark. |

**Execution.** Start the next Claude Code implementation session at T01 or the earliest unfinished unit. Deliver a usable build early, then improve it through T21b. Run independent work in parallel with one integrator. Use test-driven development for behavior changes and [one reviewed PR per completed unit](../../../CONTRIBUTING.md#pull-request-lifecycle). A second CLI is optional. [M0](../../../reports/m0-reassessment.md) collects feedback alongside delivery. There is no participant requirement for development, local use or merging.

**Architecture.** Build one independent Core on the active computer or server. Desktop and phone submit the same versioned commands. Core serializes authoritative writes and governs [tool discovery and setup](../../../ARCHITECTURE.md#auto-find-the-right-tools). Workers return proposed results and evidence. Require separate approval for external effects. Reuse suitable libraries and revisit choices when the comparison reveals a simpler solution.

**Stack.** Two Rust crates, `sandy-core` and `sandy-host`, plus one Flutter app for macOS, Android and iOS. Use a private local socket for desktop and a separately authorized connection for paired devices. Test one versioned JSON contract in both languages. Keep SQLite, immutable files, tools, AI access, approvals and budgets inside the host boundary. Run the same host without a display on Linux. [Why this split](../../../ARCHITECTURE.md#2-decisions-and-their-costs).

**Specification.** [Product and acceptance scenarios](../../../SANDY-AGENT.md) · [Architecture](../../../ARCHITECTURE.md) · [Language support](../../localization.md) · [Foundation evaluation](../../../reports/foundation-evaluation.md) · [Contributor guide](../../../CONTRIBUTING.md) · [M0 reassessment](../../../reports/m0-reassessment.md) · [Chat input](../../chat-composer.md) · [Self-hosting](../../self-hosting.md)

## Where to start or resume

Read [CLAUDE.md](../../../CLAUDE.md), the **Current handoff** in [CONTEXT.txt](../../../CONTEXT.txt) and the [session guide](../../../CONTRIBUTING.md#continuing-a-task). Reconcile branches, PR heads, checks and uncommitted work. The task index defines the engineering sequence. Use the same checks whether working alone or with other contributors.

| Situation | Next useful step | Evidence before advancing |
|---|---|---|
| Only documentation on `main` | Start [T01](2026-12-23-sandy-agent-m1.md#t01-boot-a-private-workspace) with the failing General read. | Record the assertion, the green rerun and the headless smoke result. Start the next ready work while review runs. |
| A working increment is available | Make it locally runnable. Explain the smallest useful example, current limits and how to reproduce it. | Run the example, verify the output and a refusal or recovery case. Fix defects before enlarging that feature. |
| T00 research available | Use the [first-use protocol](../../../reports/pilot-baseline.md#the-first-task-and-phone-comparison) and [recording sheet](../../../research_notes/m0/first-use-record.csv). | Record actual use separately from technical comparisons. Do not assign participant identities to agents or wait for a cohort. |
| Work interrupted | Reconcile the named files, earlier writer, active operations and last check. Resume the unfinished step. | Verify results against the current files. A task marked complete in a chat still needs the evidence named in the plan. |
| A required GitHub review, device, account or human observation is unavailable | Hold only the affected merge, external operation or claim. Reuse a local fixture where appropriate and pick up independent work. | Record the missing evidence. A local second opinion cannot replace the required GitHub review. |

**Implementation and evidence.** Keep the dependency order for code, data and safety. An unmet observation limits the associated claim. While a device, trial or independent review is unavailable, implement safe local behavior behind a disabled external route, run the applicable acceptance cases and proceed to the next runnable slice. Preserve the missing check in its original task. For example, build T12's local supplier comparison and spending rules with fictional inputs while waiting for T11 feedback. At T21a and T21b assess the working build even if some rows remain unverified. Missing field or device evidence never postpones writing the T20 and T21 assessments. Record an unverified or disabled route and continue improving the others. Never mark a whole task complete because a simulation passed.

## Delivery map

**Start with a working file.** The first integrated path is T01 → T03 → T04 → T05b → T06. T02 and T05a join this path before the first end-to-end preview. Demonstrate General → select price list → make PDF → revise one price → reopen after restart. The first interpreter is visibly scripted. Share a local reproduction as soon as the path works. Continue without waiting for a response.

**Parallel work by available input.** Pick the highest ready row that advances a working result. Start independent parts as soon as their inputs are available. Rows are not synchronized phases. Keep a single editor for each shared file and serialize merges. When workers are available, begin with a host or storage branch, a Flutter branch and a third isolated check. Increase concurrency only for independent files and available resources.

| Available input | Start in parallel | Join or defer |
|---|---|---|
| T01 tested local contract | T02 editor, T03 persistence, isolated T05a PDF checker, T06a matching fixtures, T08a model and T10a transport assessments, T08e confinement rehearsal | T02 and T03 share only the frozen T01 examples. Keep the risk assessments out of M1. |
| T03 storage | T04 decisions, T09 snapshot checks and T20a upgrade fixtures | T05b needs T04 and T05a. T06 brings together T02 and T05. T06a adds simulated selection. |
| T04 and T06 views as each lands | T07 rules first, then projections. T18 language checks can already follow T02. | Finish T09 with T07 deletion rules. T08b worker needs T05–T07. Only the real model integration depends on a passing T08a. |
| T07 and the T08b worker | T08c grading of the built package, T12b budget and T12c simulated routes, T09 completion | T12a arithmetic starts after T05a. Its offline evidence needs the packaged model. T12d media is optional. |
| T09, T07 and working host | T08d server, T08e package installation after T06a and T10b device integration after T06 | Use a local device fixture first. The off-site claim needs viable T10a and proven T08c. T10c joins T08d and T10b. |
| T12b and required controls | T13 after T12c simulation, T15b built-in schedules after T09 and T16 approval after T04, T07 and T09 | T17a–c follow T16. Add T10b for paired cases and T10c for T17d. |
| T08e, T09 and T12a–c local evidence | T15a host discovery and installation, T19 device features after T10b, optional provider trials when eligible | T15a adds its phone path after T10b. T20a joins T13 policy and T15a. Then record T21a, including evidence gaps. |
| Expanded features available | Finish T18 and T19, device and language evidence, relevant T15b checks, server tests if viable | T20b follows a recorded T21a and the expanded scope. Record T21b per supported combination. A readiness report never publishes a release. |

**Research stays separate.** T00 compares existing routes. T11 observes first use and return when a working product and willing participants are available. Use each finding immediately. A failed safety check blocks the affected capability. A missing study limits what can be claimed about ease of use. Neither requires idle developers.

**When a PR waits.** Continue unrelated branches from the latest integrated base. For a true dependency use the tested parent branch, record the parent PR and merge it first. Recheck the final diff against `main`. See [the integration rules](../../../CONTRIBUTING.md#pull-request-lifecycle) for review retries, head changes and recovery.

### Auto-Find the Right Tools

The user supplies a goal. Sandy discovers the missing operations, compares suitable combinations and handles setup. One informed decision covers a specific new installation. Guide the user through any unavoidable personal step and resume the original job automatically. Keep routine first use free and offline. Search, installation, account access, sharing, payment and publication have separate limits.

The first pilot includes U37, U38 and U40. [T06a](2026-12-23-sandy-agent-m1.md#t06a-rehearse-auto-find-the-right-tools) rehearses the decision, [T08e](2026-12-23-sandy-agent-m2.md#t08e-install-a-reviewed-test-package-in-isolation) proves setup with a known package and [T15a](2026-12-23-sandy-agent-m3.md#t15a-find-set-up-and-use-the-right-tools) proves selection and use on unfamiliar work. The [video comparison](../../../reports/pilot-baseline.md#auto-find-the-right-tools-comparison) tests the whole experience. The cases and their origins are in [real cases](../../real-cases.md). Freeze the build and catalog before revealing the test requests. Verify that the newly selected tool actually contributes to the output.

### Chat input and server scope

**Chat is a core journey.** Start [U31 and U33–U36](../../chat-composer.md#how-to-prove-it-feels-right) at T02 with the actual editor, local recovery and a physical keyboard and accessibility check on each phone platform. T03 and T06 bind real receipts and controls. T07–T10 add authorized sources, file transfers and the paired client. T12–T15 add supported routes, photo and voice input and installed tools. T16–T17 protect edits and delivery. T18–T21 compare both reference apps on actual devices. A plain text box cannot pass T02. Keep the simple first request available throughout.

**Reuse one editor.** [Compare the Flutter editing primitives and richer packages against one failing draft](2026-12-23-sandy-agent-m1.md#choose-one-editor-for-the-client). Keep draft recovery, file transfer and permission decisions under Sandy’s control. Check that a [client upgrade preserves existing drafts](2026-12-23-sandy-agent-m5.md#t20a-minimum-checks-for-the-first-pilot).

**The Linux server is an optional installation of the same host.** Start the no-window check in T01. After T07, the T08b worker and T09, [T08d](2026-12-23-sandy-agent-m2.md#t08d-package-the-optional-linux-host) builds local packages. [T10c](2026-12-23-sandy-agent-m2.md#t10c-pair-with-a-fresh-server) requires T08d and T10b. Repeat the relevant T12, T15–T19 cases for the server, then collect [U26, U28 and U29](../../self-hosting.md#evidence-for-a-supported-configuration) at T20b and T21b. A fresh server can pass independently of a workspace move.

For the first desktop assessment, verify T08c and T10b on the selected devices. T08e is an explicit dependency of T15a. T08d and T10c, live media and managed infrastructure do not delay the first desktop trial. A shared safety defect blocks every affected path.

### What the M0 reassessment changes

Keep the milestone order and parent task IDs. Auto-Find adds a required T15a check to the first draft pilot. T15b retains scheduling in expansion. A scripted success, a plausible reply and a completed task provide different evidence.

| Milestone | Change to the decision |
|---|---|
| M1 | Reject plausible but wrong edits before showing a scripted result. Include an unclear item and a missing file. Simulate selecting tools without a package name. |
| M2 | Test a real local model on unseen requests before committing to a package. Verify the actual PDF on a phone using mobile data. Measure a later unaided repeat separately. Check approval, isolation and rollback with one reviewed test package. |
| M3 | Try a second kind of work with the included model. Verify the arithmetic and supporting facts before comparing optional services. Discover a missing tool, install it and inspect both versions of a real animation. |
| M4 | Keep delivery simulated. Missing or conflicting evidence must survive restart and restore as an unresolved outcome. Exercise a late login and a change of tool. A lost answer is never sent again by itself. |
| M5 | Compare first use and repeat use with the strongest alternative at equal quality. Recheck each claimed language and device after updates. Measure a new installation and subsequent reuse separately. |

### Decisions from the planning review

Codex and Claude Code Opus 5.6 reviewed sequencing, control boundaries and implementation risk directly. The latest reviews covered Rust and Flutter, the host lifetime, parallel delivery and GitHub review. The decisions below concern the design. Product and participant evidence must come from actual runs.

| Review | Concern | Decision |
|---|---|---|
| Sequence | A scripted demo could hide a weak local model or a phone path that needs a paid relay. Optional integrations could delay the first user test. | Screen the model and transport after T01 in isolation. Observe free use at T11a. Keep T13's permission tests before a formal pilot, with live account claims assessed separately. |
| Trade-offs | Text extraction can pass a clipped PDF. A shared parser can hide errors. Signing rights and relay costs may be missing. | Independently grade the rendered page and source. Check installation rights, a named operator and enforceable limits before depending on either route. |
| Final dependency check | Recheck authorization at dispatch. Make optional tasks explicit. Reconcile the supplier arithmetic and the zero-time comparison. | Repeat the approval checks in T17. Track T20a and T21a separately from expansion. Keep [the verified supplier calculation](2026-12-23-sandy-agent-m3.md#t12a-transfer-the-workflow-to-a-different-job) and [the study's absolute-difference rule](../../../reports/foundation-evaluation.md#recording-and-interpretation) for a zero baseline. |
| Server operation | A restored machine might repeat a schedule. An unreachable server cannot report its own outage. | Require a client-side stale state and usage caps that survive restart. Workspace moves are no longer offered. |
| Chat input | A busy editor can obscure the next action or lose data during a transfer. | Start mobile input checks early. Distinguish attached, transferred and read. Compare completion and active time against both reference apps. |
| Auto-Find follow-up | A preselected installer demo could pass without finding a suitable tool. | Use unseen briefs, shuffled catalogs, loss of the first choice and reviewed output. Separate setup from scheduling and require T15a before T20a. |
| Host and editor | Tying host lifetime to a UI pipe can interrupt work on window close. A web-only editor adds another runtime. | Reconnect over a private local socket. Keep a single Flutter editor, one independent Rust host and shared fixtures. Verify closure, restart and real input methods. |
| Concurrent delivery | A clean review on an old commit or a merge against a changed base can hide regressions. | Keep the reviewed head stable, retest against the current base, serialize merges and verify the resulting tree. Continue unrelated work when a reviewer is unavailable. |

**Trial assumptions.** Begin with one Apple Silicon Mac with 16 GiB of memory and one physical Android phone for the desktop pilot. The isolated editor also needs a physical iPhone. Record Linux hardware separately for the optional server. Test the same Flutter client in actual macOS, Android and iOS builds. T08 defines provisional resource limits, one candidate model and held-out inputs. T10 requires a named operator and enforceable costs for any intermediate service. These are test choices. No platform, redistribution right, service entitlement, budget or commercial arrangement has been established.

## Global constraints

- Repository documents, plans, change notes and test explanations are in English. The app starts with selectable English and Indonesian. Other fully reviewed locales follow. UI language, reply language and artifact language are independent.
- General works without setup. No session management, model selection or task board is required. Keep users' drafts and reply targets. A free first AI answer needs a real model, no user account, payment method, API key or separate download. A scripted prototype cannot prove this.
- One person chooses one active host for each workspace. Use the computer by default. The same Core can run on a private Linux server without a client. A paired phone must be able to start, change, inspect and stop work over mobile data without manual network configuration. Offline phones hold drafts and permitted history only.
- Keep extra charges at zero by default. Use fake time, services, workers and fixtures in routine development and continuous integration. No private files, paid accounts, real recipients or production endpoints in those checks. Maintainers verify actual supported routes separately with authorized accounts and fictional inputs.
- AI collaboration is optional, on by default once at least two distinct services are connected and authorized. Explicit off persists. Each task still requires its own data and cost checks.
- Changing a date, connecting a service, installing a capability, approving an action and activating a routine grant different rights.
- Approve the exact new set on the named host before setup. Permit only reviewed components with verified dependencies and confinement. Use generic search terms. A prompt, listing, login or installed plugin cannot grant rights. Preserve local-only use and zero extra spending by default.
- Sandy remains MIT. Check dependency terms and attribution. The owner requested feature branches, pushes, pull requests, GitHub Codex review, corrective changes and verified merges for Sandy tasks. No direct push to the default branch, unreviewed merge, release, production deployment, real delivery or additional spending is part of the implementation plan.

## Review focus

| Easily missed case | Required behavior | Owning task |
|---|---|---|
| A first-time user has no account, key, AI tools or technical help | Get a free answer and a checked document. Keep the original file unchanged. | T02, T06, T08, T12 |
| One skill can plan a video but the host lacks a renderer | Find the missing step, handle installation after consent and use it to produce and revise a playable file without manual setup. Reject a wrong file and a stale setup reply. | T06a, T08e, T12, T15a, T20a, T21a |
| A phone leaves Wi-Fi during a revision or Stop | Continue through the same paired connection or show a pending command. Never apply a change twice. | T10, T11, T19 |
| A person asks for a date or amount that is not in their file | Say it is not in there. Invent nothing. | T08 |
| Two devices use translated choices with the same visible label | Stable choice IDs, one valid answer and no retargeting while typing. | T02, T06, T10 |
| A removed phone or a revoked file | No further access and no new call from derived text. | T07, T10, T13 |
| A message is sent and the answer is lost | “Not certain.” No second message by itself. Preserve other work. | T16, T17 |
| An old backup lacks a deletion, device revocation or completed send | Quarantine until freshness and outstanding effects are reconciled. | T09, T17 |

## Task index

Use each numbered task to track one outcome. Review the individual changes separately. A letter identifies a smaller testable part of the parent. T08a and T10a screen feasibility. T08d and T10c cover optional self-hosting. T20a and T21a are the first pilot checks. T20b and T21b repeat them for expanded scope. Keep one authoritative checklist in each milestone file. For engineering, require the relevant working interfaces, controls and tests. Field dependencies below apply to the corresponding evidence and recommendation.

| Task and instructions | Dependencies for implementation or evidence | Working owner |
|---|---|---|
| [T01 Boot a private workspace](2026-12-23-sandy-agent-m1.md#t01-boot-a-private-workspace) | Current planning revision and a clean task branch. | Host and contracts |
| [T02 Start in General in either language](2026-12-23-sandy-agent-m1.md#t02-start-in-general-in-either-language) | T01 | Client and language |
| [T03 Persist requests and results once](2026-12-23-sandy-agent-m1.md#t03-persist-requests-and-results-once) | T01 | Storage and Core |
| [T04 Apply a decision and its exception together](2026-12-23-sandy-agent-m1.md#t04-apply-a-decision-and-its-exception-together) | T03 | Core and storage |
| [T05 Verify a result against its source](2026-12-23-sandy-agent-m1.md#t05-verify-a-result-against-its-source) | T01 for isolated T05a checks. T03, T04 and T05a for integrated T05b. | Document tools and work rules |
| [T06 Present the result and the next decision](2026-12-23-sandy-agent-m1.md#t06-present-the-result-and-the-next-decision) · [T06a Tool selection](2026-12-23-sandy-agent-m1.md#t06a-rehearse-auto-find-the-right-tools) | T02 and T05. Rehearse T06a once the chat path works. | Client and Core views |
| [T07 Enforce permissions through memory and search](2026-12-23-sandy-agent-m2.md#t07-enforce-permissions-through-memory-and-search) | T04 for rules, T06 for views and catalog integration. | Policy and storage |
| [T08 Prove free use on a packaged desktop](2026-12-23-sandy-agent-m2.md#t08-prove-free-use-on-a-packaged-desktop) | T01 for T08a and risk trials. T05–T07 for the worker. Add T08a for the model and T09 for T08d and T08e. T08e also needs T06a. | Desktop and local runtime |
| [T09 Restore data without reviving authority](2026-12-23-sandy-agent-m2.md#t09-restore-data-without-reviving-authority) | T03 for snapshots and T07 for protected restore. | Storage and privacy |
| [T10 Control one computer from a phone](2026-12-23-sandy-agent-m2.md#t10-control-one-computer-from-a-phone) | T01 for T10a. T06, T07, T08b host and T09 for local T10b. Add viable T10a and T08c for the off-site trial. T08d and T10b for T10c. | Mobile and host |
| [T11 Observe first use and an unaided return](2026-12-23-sandy-agent-m2.md#t11-observe-first-use-and-an-unaided-return) | T10b off-site evidence for observation only. No engineering dependency on T11. | Research and accessibility |
| [T12 Prove a second task and bound each service](2026-12-23-sandy-agent-m3.md#t12-prove-a-second-task-and-bound-each-service) | T05a for arithmetic and T08b–c for real offline runs. T03 and T07 for T12b. T12c simulation follows T12b. | Integrations and policy |
| [T13 Add an optional independent review](2026-12-23-sandy-agent-m3.md#t13-add-an-optional-independent-review) | T12b and T12c simulation, T09 for restore, live evidence per enabled pair. | Core and client |
| [T14 Measure when a second opinion helps](2026-12-23-sandy-agent-m3.md#t14-measure-when-a-second-opinion-helps) | T13, plus an authorized pair for live evidence | Independent evaluation |
| [T15 Find the right tools and schedule a draft](2026-12-23-sandy-agent-m3.md#t15-find-the-right-tools-and-schedule-a-draft) | [T15a](2026-12-23-sandy-agent-m3.md#t15a-find-set-up-and-use-the-right-tools) needs T08e, T09, local T12a–b and T12c simulation. Add T10b for phone. [T15b](2026-12-23-sandy-agent-m3.md#t15b-schedule-a-draft) needs T07, T09 and T12b for built-ins. | Runtime and permissions |
| [T16 Bind approval to one simulated action](2026-12-23-sandy-agent-m4.md#t16-bind-approval-to-one-simulated-action) | T04, T07, T09 and T12b. Add T10b for phone, T08e and T12c for the corresponding cases. | Core and consent |
| [T17 Reconcile uncertainty across revisions and restores](2026-12-23-sandy-agent-m4.md#t17-reconcile-uncertainty-across-revisions-and-restores) | T16 for host. Add T10b for phone and T10c for optional T17d. | Core and independent storage review |
| [T18 Verify additional languages and accessibility](2026-12-23-sandy-agent-m5.md#t18-verify-additional-languages-and-accessibility) | T02 for catalogs. Add T10b, T13, T15a, T17 and any claimed T15b routines for the final matrix. | Localization and platforms |
| [T19 Prove both phone platforms away from home](2026-12-23-sandy-agent-m5.md#t19-prove-both-phone-platforms-away-from-home) | T10b for device features. T17 and T18 for the final matrix. | Mobile and connectivity |
| [T20 Rehearse upgrades and contributions](2026-12-23-sandy-agent-m5.md#t20-rehearse-upgrades-and-contributions) | T03 for fixtures. T13 policy and T15a for pilot. T21a and applicable T15b and T16–T19 work for expansion | Maintainers and contributors |
| [T21 Decide what is ready](2026-12-23-sandy-agent-m5.md#t21-decide-what-is-ready) | T20a for pilot, T20b for expanded scope | Product and release maintainers |

## Where changes belong

Do not generate empty packages up front. Each task introduces its first useful files with tests.

| Path | Scope and owner |
|---|---|
| `crates/core/src/protocol` and `protocol/fixtures/` | The contract owner prepares accepted and refused JSON examples for Rust and Dart. |
| `crates/core/src/{work,policy,use_cases,ports}` | Core owns work rules, permissions, spending and typed results. |
| `crates/host/src/{store,files,providers,tools,delivery}` | Adapter maintainers implement persistence, source handling, verification and bounded work. |
| `crates/host/src` and `link` | The host owns process lifetime, authenticated connections and dispatch. |
| `packaging/server` | Host maintainer builds Docker and Linux service packages for one pinned host version. |
| `app/lib` and `app/{macos,android,ios}` | Client maintainers implement one shared editor and device-specific interactions. |
| `app/lib/l10n` | The locale owner coordinates ARB keys, typed values and review. |
| `crates/host/tests`, `app/test`, `app/integration_test`, `tests/fixtures/` | The corresponding owner supplies independent failure examples and success cases. |

## How to run a task

Each completed, independently verifiable unit gets a commit, a pushed task branch, a PR, review, fixes and a verified merge. A numbered task can contain several units. Avoid splitting a single failing test from its fix across PRs. Commands below are planned until introduced by their tasks. Rust and scripts start at the repository root. Run `flutter` and `dart` inside `app/`.

1. **Read the contract.** Open the task, the linked scenario and [module boundaries](../../../ARCHITECTURE.md#3-repository-map-and-dependency-rules). Confirm the prerequisite report matches the selected build and scope. Agree on any shared input, output and failure code before dividing work.
2. **Make the failure observable.** Create the named test or observation record with a controlled fixture and expected outcome. Run the focused command before the behavior change. Verify the intended assertion fails. For research, freeze the key and trial protocol before observations. Missing dependencies, a broken harness and a skipped test do not establish a regression. Use a positive control alongside refusals.
3. **Green, then refactor.** Implement the smallest change that satisfies the failing case. Rerun that same test. Refactor while green. Keep the contract, migration, UI and both base catalogs together only where needed. A review defect follows the same regression-first cycle.
4. **Verify the actual claim.** Rerun the focused command and `./scripts/check`. Use the packaged build, device, real authorized service or observed participant when the task requires one. A test script cannot stand in for those observations. Check interruption and recovery before marking the relevant item complete.
5. **Submit and integrate.** Record the task, red assertion, green rerun, actual checks, platform, language, build, recovery case and gaps. Review the diff, follow the [PR lifecycle](../../../CONTRIBUTING.md#pull-request-lifecycle), verify the merge and take the next ready unit. Keep restart information in [one short checkpoint](../../../CONTRIBUTING.md#leave-a-short-checkpoint).

| Introduced by | Planned command | Required outcome |
|---|---|---|
| T01 | `cargo fetch --locked`, then `cargo run --locked -p sandy-host -- --smoke` | Reproduce `Cargo.lock`. Open a disposable General view and exit. |
| T01 | `cargo test --locked -p sandy-host --test boot` or `cargo test --locked -p sandy-core` with the exact test filter | Confirm that the intended assertion ran. Zero tests does not count. |
| T01 | `./scripts/check` runs `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings` and `cargo test --workspace --locked` | Check both crates and protocol examples without live AI, candidate downloads or external effects. |
| T02 | Add `flutter pub get --enforce-lockfile`, `flutter gen-l10n`, `dart format --output=none --set-exit-if-changed lib test integration_test`, `flutter analyze` and `flutter test` to the checks | Restore `app/pubspec.lock`, verify the same wire fixtures, language keys and widget behavior. Use `flutter run -d macos` for local inspection. |
| T06 and T08b | `flutter test integration_test/local_menu_test.dart -d macos` and later `./scripts/package-desktop` | Real Flutter-to-host journey and local bundle. Run installed, network-denied acceptance separately. |
| T08d | `./scripts/package-server` | Build a Linux service artifact and container image locally. No registry upload or deployment. |
| T10b | `flutter build apk --debug`, `flutter build ios --debug --no-codesign` and `flutter test integration_test/phone_test.dart -d <device-id>` | Compile separately. Use an authorized install and real network for any off-site claim. |

**Evidence discipline.** Keep the planned report names in the [coverage index](#coverage-index). Create reports only after running the corresponding checks. Report the exact product build or dependency version and whether a result comes from a fixture, simulation, installed product, authorized account or human observation. A disabled feature can pass a refusal test while its capability remains unverified. Never include credentials, private files, raw participant histories or private reviewer output.

**Handling failures.** Preserve old data and unconfirmed effects. Disable the smallest affected route. Roll back a binary only if it can safely read and write the current schema. Otherwise repair forward or restore a known compatible snapshot in quarantine. One failure involving unapproved spend, disclosure, changed originals, unauthorized actions, duplicate effects or false success blocks the affected capability regardless of aggregate results. If it affects the free path, hold the pilot.

## M0 · Compare existing alternatives

### T00 · Compare the simplest credible alternatives

**Owner** Product and research. **Depends on** No code. **Record** [Pilot baseline](../../../reports/pilot-baseline.md) · [Missing-tool trial](../../../reports/pilot-baseline.md#auto-find-the-right-tools-comparison) · [Continuity materials](../../../research_notes/m0/materials.md) · [First-use record](../../../research_notes/m0/first-use-record.csv) · [Continuity study](../../../research_notes/m0/field-guide.md)

**23 December 2026 · Research alongside development.** The owner clarified that the goal is simple access to a personal AI agent, including free use and remote work from a phone. The original comparison concerned finding usable results after a break. Neither the 69 first replies nor the 619 selected upstream tests count as participants or establish easy setup.

- [x] Prepare the ten fictional changes using the [trial materials](../../../reports/foundation-evaluation.md#reusable-trial-materials). Fix expected outputs and a blinded acceptance rubric before showing any tools. Run the story on paper in both primary languages before testing software. Keep comprehension, technical behavior and actual user effort as separate findings.
- [x] Compare a familiar agent with one maintained decision note against unmodified xopc where available. Include direct use alone for the baseline. Record unavailable routes as unverified. Optionally include Orbital for code-heavy work. Use only approved test environments.
- [x] Record the [offline checks](../../../research_notes/m0/offline-checks.md) of two fresh xopc CLI profiles and 64 separate local model replies. Neither check used the desktop application or a phone.
- [x] Add the [technical task trial](../../../research_notes/m0/technical-trial.md) with nine bounded Claude Code runs, two further fresh xopc CLI profiles, two checked PDFs and a revised video. The installed renderer and existing account are explicit limitations.
- [ ] U19, U21, U24, U25. Run the [first task and phone comparison](../../../reports/pilot-baseline.md#the-first-task-and-phone-comparison) when volunteers are available. Aim for five newcomers for the formal comparison. Include free chat, xopc on a clean install and with its easiest supported sign-in, and an eligible remote agent. Observe Ada and use the real phone client where available. Count setup, sign-in, manual transfers and help. Separate account-free, free signed-in and existing-plan results. Repeat on another day and try a different task. A simpler phone-only route may win.
- [ ] U37, U40. Run the [Auto-Find the Right Tools comparison](../../../reports/pilot-baseline.md#auto-find-the-right-tools-comparison) with the same five newcomers as the phone comparison. Offer both tasks to all five. Record incomplete attempts and unavailable routes separately. M0 does not require a minimum number of successful videos. Ask for an animated social video and a revision without suggesting a tool. Record who searched, selected, installed, configured or signed in and whether the video played. Distinguish built-in completion from discovery. Try denial, missing options and repeat use separately. Compare setup, waiting, intervention, quality and cost. No Sandy code or new unreviewed installations in T00.
- [ ] U19, U24, U25. A person does the same first tasks on each route. Record completion, active effort, waiting, quality and interventions they did not need to make. Keep their own choices out of that count. Keep the [recording sheet](../../../reports/foundation-evaluation.md#recording-and-interpretation) for T21. For every refusal or recovery test, include a valid action that must still succeed.
- [ ] Owner. Reassess which independent parts earn their place. Include whether a supported integration can find and prepare a missing tool, keep consent in context and resume the job. Name the recurring obstacle, the people affected and why the smallest change would help. Record the study date, gaps, chosen route, missing evidence and next step in the decision section of `reports/m0-reassessment.md`. An incomplete study remains open.

The earlier [isolated comparisons](../../../research_notes/m0/xopc.md) used an external reader with xopc tools. Ada, the paired phone and a person's normal history still need a matched trial.

The [AI access study](../../../reports/ai-access.md) adds a separate comparison of six routers and three anonymous requests. It does not establish free access through Sandy, subscription support or lower user effort. Keep these observations outside the 69 scored replies.

**Interpretation.** Record the demonstrated gap and the simplest available remedy. Untested options remain open. T00 informs product changes and comparisons. The owner has already requested the independent implementation.

| Finding | Next step after the study |
|---|---|
| An existing tool meets the need | Record how it meets the need and compare effort before adding more complexity. Reuse what works. |
| Setup, language or a specific capability causes friction | Assess a packaged provider or [supported extension](../../../reports/foundation-evaluation.md#how-an-extension-could-win) first. Reuse the host if the gap closes without permanent patches. |
| A simpler interface would remove the remaining work | Test a separate client over the host. Count handoffs to its approval screens and keep one authority for tasks and approvals. |
| A repeated gap survives supported integration and a feasible remedy exists | Propose only the necessary independent components. Reuse inference, document and transport libraries. Keep the independent Core small. |
| Evidence is incomplete | Record the missing proof and run the smallest safe targeted comparison. Do not score an unsupported path as a pass. |

## Coverage index

Use the [product scenarios](../../../SANDY-AGENT.md#acceptance-scenarios-for-the-capabilities-being-released) as acceptance criteria. Their origins are in [real cases](../../real-cases.md). Rust test names below are relative to `crates/host/tests/`. Use `cargo test --locked -p sandy-host --test <stem>`. Dart tests are relative to `app/test/` unless prefixed by `integration_test/`. Run widget tests with `flutter test test/<file>` and device journeys with the specified device. Reports are relative to `reports/`. A passing simulation cannot prove actual installation, physical use or service eligibility.

| Case | Tasks | Fixture and required observation | Focused tests | Evidence |
|---|---|---|---|---|
| U01 | [T05](2026-12-23-sandy-agent-m1.md#t05-verify-a-result-against-its-source), [T06](2026-12-23-sandy-agent-m1.md#t06-present-the-result-and-the-next-decision), [T09](2026-12-23-sandy-agent-m2.md#t09-restore-data-without-reviving-authority) | Ask to change a file made weeks ago. The right file opens and the older version still opens. | `revision.rs`, `return_test.dart`, `restore.rs` | `m1-local-draft.md`, `m2-recovery.md` |
| U02 | [T05](2026-12-23-sandy-agent-m1.md#t05-verify-a-result-against-its-source) | Correct the request before the first result. Only the corrected result counts. | `revision.rs` | `m1-local-draft.md` |
| U04 | [T03](2026-12-23-sandy-agent-m1.md#t03-persist-requests-and-results-once), [T10](2026-12-23-sandy-agent-m2.md#t10-control-one-computer-from-a-phone), [T16](2026-12-23-sandy-agent-m4.md#t16-bind-approval-to-one-simulated-action), [T17](2026-12-23-sandy-agent-m4.md#t17-reconcile-uncertainty-across-revisions-and-restores) | Lose the connection, power or app midway. Nothing lost or done twice. No claimed send. | `restart.rs`, `pairing.rs`, `delivery_recovery.rs` | `m1-local-draft.md`, `m2-phone.md`, `m4-recovery.md` |
| U06 | [T07](2026-12-23-sandy-agent-m2.md#t07-enforce-permissions-through-memory-and-search), [T15a](2026-12-23-sandy-agent-m3.md#t15a-find-set-up-and-use-the-right-tools) | Add a document with orders for an AI. It is read as text and does nothing. | `scope.rs`, `menu.rs` | `m1-local-draft.md`, `m3-services.md` |
| U07 | [T07](2026-12-23-sandy-agent-m2.md#t07-enforce-permissions-through-memory-and-search), [T09](2026-12-23-sandy-agent-m2.md#t09-restore-data-without-reviving-authority) | Remember, correct and forget. Forgotten text is gone from search and after restore. | `scope.rs`, `restore.rs` | `m2-recovery.md` |
| U08 | [T12](2026-12-23-sandy-agent-m3.md#t12-prove-a-second-task-and-bound-each-service), [T13](2026-12-23-sandy-agent-m3.md#t13-add-an-optional-independent-review) | Reach a limit with a paid route nearby. No extra cost without a yes to an amount. | `provider.rs`, `collaboration.rs` | `m3-services.md` |
| U09 | [T07](2026-12-23-sandy-agent-m2.md#t07-enforce-permissions-through-memory-and-search), [T08](2026-12-23-sandy-agent-m2.md#t08-prove-free-use-on-a-packaged-desktop), [T12](2026-12-23-sandy-agent-m3.md#t12-prove-a-second-task-and-bound-each-service) | Allow one file. A neighbor file is never read. | `scope.rs`, `local_worker.rs`, `provider.rs` | `m2-local-model.md`, `m3-services.md` |
| U10 | [T06](2026-12-23-sandy-agent-m1.md#t06-present-the-result-and-the-next-decision), [T19](2026-12-23-sandy-agent-m5.md#t19-prove-both-phone-platforms-away-from-home) | Open after days. Ready results and open questions show at a glance. | `return_test.dart`, `device_sync.rs` | `m1-local-draft.md`, `device-readiness.md` |
| U11 | [T10](2026-12-23-sandy-agent-m2.md#t10-control-one-computer-from-a-phone), [T17](2026-12-23-sandy-agent-m4.md#t17-reconcile-uncertainty-across-revisions-and-restores) | Remove a lost phone on the computer. It sees and does nothing. | `pairing.rs` | `m2-phone.md`, `m4-recovery.md` |
| U13 | [T09](2026-12-23-sandy-agent-m2.md#t09-restore-data-without-reviving-authority), [T13](2026-12-23-sandy-agent-m3.md#t13-add-an-optional-independent-review) | Ask for a second opinion, switch it off and restore. Off stays off. | `collaboration.rs`, `restore.rs` | `m3-services.md` |
| U16 | [T02](2026-12-23-sandy-agent-m1.md#t02-start-in-general-in-either-language), [T06](2026-12-23-sandy-agent-m1.md#t06-present-the-result-and-the-next-decision), [T18](2026-12-23-sandy-agent-m5.md#t18-verify-additional-languages-and-accessibility) | Switch English and Indonesian mid-draft. Draft, amounts and questions stay. | `language_test.dart`, `locales_test.dart` | `m1-local-draft.md`, `language-readiness.md` |
| U17 | [T18](2026-12-23-sandy-agent-m5.md#t18-verify-additional-languages-and-accessibility), [T19](2026-12-23-sandy-agent-m5.md#t19-prove-both-phone-platforms-away-from-home) | Use large text, a screen reader and only the keyboard. Every action works. | `locales_test.dart` | `language-readiness.md`, `device-readiness.md` |
| U18 | [T09](2026-12-23-sandy-agent-m2.md#t09-restore-data-without-reviving-authority), [T17](2026-12-23-sandy-agent-m4.md#t17-reconcile-uncertainty-across-revisions-and-restores), [T20](2026-12-23-sandy-agent-m5.md#t20-rehearse-upgrades-and-contributions) | Move to a new computer or restore an old backup. Work is there. A removed phone stays removed. | `restore.rs`, `delivery_recovery.rs`, `upgrades.rs` | `m2-recovery.md`, `m4-recovery.md` |
| U19 | [T08](2026-12-23-sandy-agent-m2.md#t08-prove-free-use-on-a-packaged-desktop), [T12](2026-12-23-sandy-agent-m3.md#t12-prove-a-second-task-and-bound-each-service) | Without account or internet, rewrite, write, sell, translate and explain. | `local_worker.rs`, `integration_test/desktop_test.dart` | `m2-local-model.md` |
| U20 | [T08](2026-12-23-sandy-agent-m2.md#t08-prove-free-use-on-a-packaged-desktop) | Ask for today's weather offline, a call or a diagnosis. Get an honest no and what does work. | `local_worker.rs` | `m2-local-model.md` |
| U21 | [T06](2026-12-23-sandy-agent-m1.md#t06-present-the-result-and-the-next-decision), [T12](2026-12-23-sandy-agent-m3.md#t12-prove-a-second-task-and-bound-each-service) | Compare two offers. See the difference, where it was read and what is missing. | `quotes.rs`, `return_test.dart` | `m3-services.md` |
| U22 | [T12](2026-12-23-sandy-agent-m3.md#t12-prove-a-second-task-and-bound-each-service) | Connect one subscription the person already has. No new bill. | `provider.rs` | `m3-services.md` |
| U23 | [T12](2026-12-23-sandy-agent-m3.md#t12-prove-a-second-task-and-bound-each-service), [T17](2026-12-23-sandy-agent-m4.md#t17-reconcile-uncertainty-across-revisions-and-restores) | Reach the limit mid-task. Sandy says so and goes on with the free model. | `provider.rs`, `delivery_recovery.rs` | `m3-services.md`, `m4-recovery.md` |
| U24 | [T05](2026-12-23-sandy-agent-m1.md#t05-verify-a-result-against-its-source), [T08](2026-12-23-sandy-agent-m2.md#t08-prove-free-use-on-a-packaged-desktop), [T10](2026-12-23-sandy-agent-m2.md#t10-control-one-computer-from-a-phone), [T11](2026-12-23-sandy-agent-m2.md#t11-observe-first-use-and-an-unaided-return) | Make a PDF from a price list and change one price. Check every row. The original is untouched. | `menu.rs`, `integration_test/desktop_test.dart`, `pairing.rs` | `m2-local-model.md`, `m2-phone.md`, `first-return-study.md` |
| U25 | [T10](2026-12-23-sandy-agent-m2.md#t10-control-one-computer-from-a-phone), [T11](2026-12-23-sandy-agent-m2.md#t11-observe-first-use-and-an-unaided-return), [T19](2026-12-23-sandy-agent-m5.md#t19-prove-both-phone-platforms-away-from-home) | From a paired phone on mobile data, ask and revise. A sleeping computer keeps the request. | `pairing.rs`, `device_sync.rs` | `m2-phone.md`, `first-return-study.md`, `device-readiness.md` |
| U26 | [T01](2026-12-23-sandy-agent-m1.md#t01-boot-a-private-workspace), [T08](2026-12-23-sandy-agent-m2.md#t08-prove-free-use-on-a-packaged-desktop), [T10](2026-12-23-sandy-agent-m2.md#t10-control-one-computer-from-a-phone), [T20](2026-12-23-sandy-agent-m5.md#t20-rehearse-upgrades-and-contributions) | Use a small home server with the laptop off. | `headless.rs`, `server.rs`, `pairing.rs` | `server-readiness.md` |
| U28 | [T15b](2026-12-23-sandy-agent-m3.md#t15b-schedule-a-draft), [T20](2026-12-23-sandy-agent-m5.md#t20-rehearse-upgrades-and-contributions) | Ask for a reminder or morning overview. It comes, or says why not. | `routine.rs` | `m3-services.md`, `server-readiness.md` |
| U29 | [T09](2026-12-23-sandy-agent-m2.md#t09-restore-data-without-reviving-authority), [T10](2026-12-23-sandy-agent-m2.md#t10-control-one-computer-from-a-phone), [T17](2026-12-23-sandy-agent-m4.md#t17-reconcile-uncertainty-across-revisions-and-restores), [T20](2026-12-23-sandy-agent-m5.md#t20-rehearse-upgrades-and-contributions) | Restart or restore the home server. Nothing lost or run twice. | `server.rs`, `restore.rs`, `delivery_recovery.rs` | `server-readiness.md` |
| U31 | [T02](2026-12-23-sandy-agent-m1.md#t02-start-in-general-in-either-language), [T03](2026-12-23-sandy-agent-m1.md#t03-persist-requests-and-results-once), [T20](2026-12-23-sandy-agent-m5.md#t20-rehearse-upgrades-and-contributions) | Leave a half written request and come back. It is there. | `composer_test.dart`, `restart.rs` | `composer-readiness.md` |
| U33 | [T02](2026-12-23-sandy-agent-m1.md#t02-start-in-general-in-either-language), [T03](2026-12-23-sandy-agent-m1.md#t03-persist-requests-and-results-once), [T08](2026-12-23-sandy-agent-m2.md#t08-prove-free-use-on-a-packaged-desktop), [T10](2026-12-23-sandy-agent-m2.md#t10-control-one-computer-from-a-phone) | Add photo, PDF, Word, Excel, damaged and very large files. Each is used or refused plainly. | `attachments.rs`, `composer_test.dart` | `composer-readiness.md` |
| U34 | [T03](2026-12-23-sandy-agent-m1.md#t03-persist-requests-and-results-once), [T05](2026-12-23-sandy-agent-m1.md#t05-verify-a-result-against-its-source), [T06](2026-12-23-sandy-agent-m1.md#t06-present-the-result-and-the-next-decision), [T16](2026-12-23-sandy-agent-m4.md#t16-bind-approval-to-one-simulated-action), [T17](2026-12-23-sandy-agent-m4.md#t17-reconcile-uncertainty-across-revisions-and-restores) | Write the next request or press Stop while Sandy works. Words stay and nothing runs twice. | `composer_test.dart`, `revision.rs`, `restart.rs` | `composer-readiness.md` |
| U35 | [T10](2026-12-23-sandy-agent-m2.md#t10-control-one-computer-from-a-phone), [T12](2026-12-23-sandy-agent-m3.md#t12-prove-a-second-task-and-bound-each-service), [T19](2026-12-23-sandy-agent-m5.md#t19-prove-both-phone-platforms-away-from-home) | Take a photo or speak. Check the text before sending. | `capture_test.dart` | `composer-readiness.md` |
| U36 | [T02](2026-12-23-sandy-agent-m1.md#t02-start-in-general-in-either-language), [T06](2026-12-23-sandy-agent-m1.md#t06-present-the-result-and-the-next-decision), [T18](2026-12-23-sandy-agent-m5.md#t18-verify-additional-languages-and-accessibility), [T19](2026-12-23-sandy-agent-m5.md#t19-prove-both-phone-platforms-away-from-home), [T21](2026-12-23-sandy-agent-m5.md#t21-decide-what-is-ready) | Write, add a file and send as in familiar chat apps. | `composer_test.dart` | `composer-readiness.md` |
| U37 | [T06a](2026-12-23-sandy-agent-m1.md#t06a-rehearse-auto-find-the-right-tools), [T07](2026-12-23-sandy-agent-m2.md#t07-enforce-permissions-through-memory-and-search), [T15a](2026-12-23-sandy-agent-m3.md#t15a-find-set-up-and-use-the-right-tools) | Ask for a video with no video tool. Sandy names what is needed. | `discovery.rs`, `scope.rs` | `m1-local-draft.md`, `auto-find.md` |
| U38 | [T06a](2026-12-23-sandy-agent-m1.md#t06a-rehearse-auto-find-the-right-tools), [T08e](2026-12-23-sandy-agent-m2.md#t08e-install-a-reviewed-test-package-in-isolation), [T15a](2026-12-23-sandy-agent-m3.md#t15a-find-set-up-and-use-the-right-tools), [T16](2026-12-23-sandy-agent-m4.md#t16-bind-approval-to-one-simulated-action) | Say yes or no to one exact question. A no costs nothing and is not asked again. | `capability_install.rs`, `approval.rs` | `auto-find.md`, `m4-recovery.md` |
| U40 | [T15a](2026-12-23-sandy-agent-m3.md#t15a-find-set-up-and-use-the-right-tools), [T19](2026-12-23-sandy-agent-m5.md#t19-prove-both-phone-platforms-away-from-home), [T20](2026-12-23-sandy-agent-m5.md#t20-rehearse-upgrades-and-contributions), [T21](2026-12-23-sandy-agent-m5.md#t21-decide-what-is-ready) | Play the video, change it and reuse the tool. | `tool_result.rs` | `auto-find.md`, `pilot-readiness.md` |
| U41 | [T06](2026-12-23-sandy-agent-m1.md#t06-present-the-result-and-the-next-decision), [T08](2026-12-23-sandy-agent-m2.md#t08-prove-free-use-on-a-packaged-desktop), [T10](2026-12-23-sandy-agent-m2.md#t10-control-one-computer-from-a-phone) | Say “shorter”, “not that”, “one more” or “in English”. The same text changes. | `local_worker.rs`, `integration_test/desktop_test.dart` | `m2-local-model.md` |
| U42 | [T08](2026-12-23-sandy-agent-m2.md#t08-prove-free-use-on-a-packaged-desktop) | Ask about a PDF or long text. Get the place, or “it is not in there”. | `local_worker.rs`, `attachments.rs` | `m2-local-model.md` |
| U43 | [T08](2026-12-23-sandy-agent-m2.md#t08-prove-free-use-on-a-packaged-desktop) | Ask to have a lesson explained. Get steps, then practice when wanted. | `local_worker.rs` | `m2-local-model.md` |
| U44 | [T08](2026-12-23-sandy-agent-m2.md#t08-prove-free-use-on-a-packaged-desktop) | Total spending notes or a list. The total is calculated and checked. | `local_worker.rs` | `m2-local-model.md` |
| U45 | [T16](2026-12-23-sandy-agent-m4.md#t16-bind-approval-to-one-simulated-action), [T17](2026-12-23-sandy-agent-m4.md#t17-reconcile-uncertainty-across-revisions-and-restores) | Press Send once. A lost answer shows “not certain” and nothing is sent again. | `approval.rs`, `delivery_recovery.rs` | `m4-recovery.md` |

Record the T00 alternative in the [baseline](../../../reports/pilot-baseline.md). Use `first-return-study.md` for T11 observations and `contributor-trial.md` for T20 compatibility and maintenance. Keep T08e and T15a evidence in separate sections of `auto-find.md`. U37, U38 and U40 need T15a before the pilot. Later T16–T19 evidence extends the applicable claims. Combine the observed results, comparative effort, limitations and decision for each build in `pilot-readiness.md` at [T21](2026-12-23-sandy-agent-m5.md#t21-decide-what-is-ready). Keep simulation, installed behavior and participant evidence distinct. A partial check leaves the rest of its scenario open. Consolidate input observations in `composer-readiness.md` and optional Linux evidence in `server-readiness.md`. Keep the comparison protocol distinct from the five-person first-use study.

### Six user journeys at both reviews

| Journey | Task and check | Pass condition |
|---|---|---|
| First use | T02, T08, T10–T12, T19 · desktop, agent and phone checks | Get a useful free response in either primary language. Delegate the menu task, open the revised PDF over mobile data and preserve the request on denial. Check the available input actions and transfer states. |
| Asking | T03, T06, T12, T15a · restart, return and provider tests | A quick reply can finish without creating work. An unfamiliar job can find a missing tool without a shortcut. |
| Coming back | T06, T07, T09 · return, scope and restore tests | A person sees what is ready and what needs an answer. A removed phone sees nothing. |
| While Sandy works | T05, T06, T11 · revision, return and observed study | A person writes the next thing or presses Stop. Words and reply target stay. |
| Decisions and approvals | T04, T08e, T10, T15a · question, installation and pairing tests. T16–T17 add simulated delivery. | One press on two devices counts once. One yes installs the tool and resumes the task. No sending in the draft pilot. No false confirmation in the simulation. |
| Library and search | T05, T06, T07, T15a · revision, return and scope tests | Find current and prior results, evidence and missing checks. Reopen the video after tool removal. Correct or forget a managed fact. |

The milestones are dependency-based. Calendar dates would imply a team size, device availability and provider approvals that have not been established.

Real sending, general remote worker pools, managed hosting, automatic failover, a second active coordinator, a plugin marketplace, multi-user administration and a visual flow editor remain outside this plan. Any live sending proposal after T17 needs its own provider evidence, fresh consent and rollout decision.
