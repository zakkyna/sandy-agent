Older text. The cases in it are replaced by docs/real-cases.md.

# Choosing a foundation for Sandy Agent

**Initial architecture evaluation · 23 December 2026 UTC**

**Follow-up.** The owner chose an independent Rust host and Flutter client. The [M0 reassessment](m0-reassessment.md) continues alongside work on that design. The original comparison below records the alternatives and their trade-offs. The [earlier study](pilot-baseline.md#earlier-study-on-returning-to-work) tested parts of the continuity problem. The later 619 selected xopc tests include the 176 in Section 2. The [two additional offline profiles and standalone model check](../research_notes/m0/offline-checks.md) are separate observations.

**Original evaluation criteria.** Sandy is a personal AI agent people should be able to start using free without technical setup and direct from a phone. Compare [first use, delegated work, phone access and later use](pilot-baseline.md#the-first-task-and-phone-comparison) with the easiest supported options. Include signed-in xopc. A supported integration can still replace a component when it closes a measured gap. The original ten cases below still assess continuity and safety.

This assessment builds on the [60-repository survey](open-source-landscape.md) and [product review](../PRODUCT-REVIEW.md). It evaluates the planned [Sandy experience](../SANDY-AGENT.md), [architecture](../ARCHITECTURE.md) and [implementation sequence](../docs/superpowers/plans/2026-12-23-sandy-agent.md). No Sandy application or timed participant comparison exists.

## 1. Use, extend, fork or build

| Route | What it saves | Decisive risk | Recommendation |
|---|---|---|---|
| Ordinary free assistant or existing remote agent | No new host or migration | A manual transfer may take extra work. Remote access may require an eligible plan. | Try first. Allow a phone-only solution to win. Record any subscription separately. |
| Current assistant and one note | Almost all new software maintenance | Owner must repair links and verify which results still apply. | Use for the supporting continuity study. Count note upkeep and all manual coordination. |
| Unmodified xopc | Worker management, personal assistant, device infrastructure and upgrades | A list of integrations cannot establish how much setup a person needs or whether work can start for free. | Strongest full-app baseline from the original survey. Measure setup, delegated results and actual phone use as well as the ten cases. |
| Packaged setup or supported xopc extension | Potential reuse of pairing, storage, identity and distribution | A provider may work after configuration but leave the first run, permissions or file validation unresolved. | Try this first for a repeatable gap. Verify the actual steps and upgrade path. |
| Independent client over xopc MCP | Existing execution stays in one host. A simpler client can expose selected tasks or just show results. | Device confirmation and approvals remain in the Gateway. Count the handoffs. | Use a read-only view for visibility. For delegation, check the full journey and keep one authority for approvals. |
| Fork the full host | Broad initial feature coverage | Two release streams, migrations, packaging, provider changes and security updates become the contributors' responsibility. | Avoid by default. Reconsider only with a small upstreamable change set, clear maintenance owners and a rehearsed upgrade. |
| Independent local Core with existing workers | Direct ownership of decision identity, scoping, receipts, usage and recovery. Adapters can change without changing work history. | Must maintain pairing, storage, packaging, safe integration and a multilingual experience. | Selected for implementation. Prove a small draft-only loop before expanding. |
| Generic multi-agent framework or distributed services | Reusable planning and scheduling machinery | Extra operational state without resolving authority, recovery or user comprehension. | Revisit only for a measured need. Start with a single writer and ordinary transactions. |

### How an extension could win

Begin with the observed obstacle. [Native extensions](https://github.com/xopcai/xopc/blob/v0.0.598/docs/extensions.md) can provide models, services, tools and pages. Check whether a supported package can offer a useful offline first answer, a verified file and clear English and Indonesian permissions without extra setup. Test the real phone workflow and an upgrade. A capability listed in a catalog proves little about installation or user effort.

A [separate client](https://github.com/xopcai/xopc/blob/v0.0.598/docs/cli/mcp.md#gateway-capabilities-resources-prompts-tasks-and-delegation) can delegate, clarify, steer, cancel and retrieve results. Where it sends the user back to the Gateway, measure whether this creates friction. Its approval boundary cannot establish the limits of a native extension. Avoid a second authoritative task store or approval path.

For the supporting continuity and recovery scenarios, apply the following checks to the capabilities offered. A draft-only experience can be assessed without adding live delivery.

1. Save the selected date and Book's exclusion in one durable decision. Reopen after losing sessions. Reject an old answer and update only the remaining participants.
2. Show Store only its own allowed date. Confirm the broader owner can see all approved details. Revocation must affect saved summaries, prompts, search, counts and stale replies.
3. Stop outdated results before promotion and actions before handoff on every enabled path. Demonstrate no bypass by a worker, scheduled run, connector, restart or SDK retry. Otherwise limit the integration to reading or drafting.
4. Test the lost receipt, changed audience and older backup cases against a counted fake endpoint. Show exactly what is known on both clients. Confirm that a full account hold does not freeze unrelated accounts.
5. Upgrade the host once without patching private APIs, writing directly into its database or maintaining two authoritative approval records. Check pairing, catalog compatibility and upgrade effort.

If the only missing behavior is a view, use the read-only route. If the host supports the controls above, reuse the host. An unsupported test is an open question. It cannot justify a claim that the host failed.

## 2. What was actually checked

The earlier report covered v0.0.597. For this follow-up I inspected [the changes to v0.0.598](https://github.com/xopcai/xopc/compare/v0.0.597...v0.0.598) and used [commit `0720b18`](https://github.com/xopcai/xopc/commit/0720b18ff8987b0d0e5f44f461ff1e12377dcc60). I checked the test configuration and the relevant entry points, then ran selected existing tests without changing the tested logic.

**Initial result.** The original combined run passed **176 tests in 16 files**. The project's [dependency rules](https://github.com/xopcai/xopc/blob/v0.0.598/.dependency-cruiser.cjs) reported no violations among **2,167 modules and 9,413 dependencies** in the configured scan. This is a check against that project's rules. The configuration excludes tests and has specific exceptions. It cannot establish how easily an outside contributor can maintain an extension.

### Reproduction record

- Public source archive for commit `0720b18ff8987b0d0e5f44f461ff1e12377dcc60`. Archive SHA-256 `d587e1a34ef1272438ec5f1f954308df6ab4795b56d8299c9c80bef0ef96ce89`. The [lockfile](https://github.com/xopcai/xopc/blob/v0.0.598/pnpm-lock.yaml) SHA-256 was `1d0241fa20edd1d62047f78b3454ea0d603be6b36615f2965bcfa4ec77dac253`. These identify the files examined, without establishing publisher authenticity on their own.
- Linux arm64, official Node 26.12.1 Bookworm slim image, pnpm 11.9.0, Vitest 4.1.5. Public dependencies were installed in a separate preparation container from the frozen lockfile with install scripts disabled and the `@xopcai/xopc...` workspace filter. Local environment files, package-manager credentials, editor metadata, agent settings and hooks were excluded.
- Tests ran in a disposable, unprivileged container with outbound networking disabled, a read-only root and input archive, temporary storage and no mount of Sandy, the user's home or service accounts. Loopback connections inside the container were available for fixtures. No live AI, mail or external device was called by the tests.
- From the prepared upstream source, use the upstream [Vitest configuration](https://github.com/xopcai/xopc/blob/v0.0.598/vitest.config.ts). Supply the 16 paths below to `./node_modules/.bin/vitest run --maxWorkers=2 --reporter=default --silent=true`, followed by `./node_modules/.bin/depcruise --config .dependency-cruiser.cjs src --output-type err`. Both processes exited successfully. Earlier subset runs are included in the final total.
- This was a focused evaluation. No full suite, xopc desktop build, app installation, phone pairing, live model comparison, end-to-end cross-project trial or real delivery was performed. Other projects were examined through published evidence. These results do not transfer to Sandy.

| Upstream test path | Suite | Passed |
|---|---|---:|
| [`src/tasks/__tests__/task-application-service.test.ts`](https://github.com/xopcai/xopc/blob/v0.0.598/src/tasks/__tests__/task-application-service.test.ts) | component | 74 |
| [`src/gateway/__tests__/mcp-remote-http.test.ts`](https://github.com/xopcai/xopc/blob/v0.0.598/src/gateway/__tests__/mcp-remote-http.test.ts) | component | 1 |
| [`src/storage/sqlite/__tests__/clarification-wait-repository.test.ts`](https://github.com/xopcai/xopc/blob/v0.0.598/src/storage/sqlite/__tests__/clarification-wait-repository.test.ts) | component | 9 |
| [`src/tasks/__tests__/task-budget-policy.test.ts`](https://github.com/xopcai/xopc/blob/v0.0.598/src/tasks/__tests__/task-budget-policy.test.ts) | component | 7 |
| [`src/notifications/__tests__/clarification.test.ts`](https://github.com/xopcai/xopc/blob/v0.0.598/src/notifications/__tests__/clarification.test.ts) | component | 10 |
| [`src/tasks/__tests__/task-outbox-guard.test.ts`](https://github.com/xopcai/xopc/blob/v0.0.598/src/tasks/__tests__/task-outbox-guard.test.ts) | component | 2 |
| [`src/tasks/__tests__/task-outbox.test.ts`](https://github.com/xopcai/xopc/blob/v0.0.598/src/tasks/__tests__/task-outbox.test.ts) | component | 3 |
| [`src/gateway/__tests__/task-external-actions-http.test.ts`](https://github.com/xopcai/xopc/blob/v0.0.598/src/gateway/__tests__/task-external-actions-http.test.ts) | component | 1 |
| [`src/storage/sqlite/__tests__/device-access-repository.test.ts`](https://github.com/xopcai/xopc/blob/v0.0.598/src/storage/sqlite/__tests__/device-access-repository.test.ts) | component | 4 |
| [`src/tasks/__tests__/task-dependency-service.test.ts`](https://github.com/xopcai/xopc/blob/v0.0.598/src/tasks/__tests__/task-dependency-service.test.ts) | component | 1 |
| [`src/tasks/__tests__/task-language.test.ts`](https://github.com/xopcai/xopc/blob/v0.0.598/src/tasks/__tests__/task-language.test.ts) | component | 4 |
| [`src/mcp/__tests__/product-delivery.test.ts`](https://github.com/xopcai/xopc/blob/v0.0.598/src/mcp/__tests__/product-delivery.test.ts) | integration | 4 |
| [`src/tasks/__tests__/task-result-delivery.test.ts`](https://github.com/xopcai/xopc/blob/v0.0.598/src/tasks/__tests__/task-result-delivery.test.ts) | integration | 42 |
| [`src/mcp/__tests__/full-product-capabilities.test.ts`](https://github.com/xopcai/xopc/blob/v0.0.598/src/mcp/__tests__/full-product-capabilities.test.ts) | unit | 4 |
| [`src/agent/authorization/__tests__/hard-safety-floor.test.ts`](https://github.com/xopcai/xopc/blob/v0.0.598/src/agent/authorization/__tests__/hard-safety-floor.test.ts) | unit | 5 |
| [`src/mcp/__tests__/capability-server.test.ts`](https://github.com/xopcai/xopc/blob/v0.0.598/src/mcp/__tests__/capability-server.test.ts) | unit | 5 |
| **Total** | **16 files** | **176** |

### What the evidence establishes

| Question | Observed evidence | What still needs proof |
|---|---|---|
| Can work span projects? | [The dependency fixture](https://github.com/xopcai/xopc/blob/v0.0.598/src/tasks/__tests__/task-dependency-service.test.ts) creates a cross-project prerequisite. [The project query](https://github.com/xopcai/xopc/blob/v0.0.598/src/tasks/task-dependency-service.ts#L46-L61) returns edges whose two ends are in the selected project. | A task waiting on another task differs from persistent membership in a shared business decision. Test a single answer with one explicit exception and a second correction. |
| Can the same answer replay safely? | [Task answers](https://github.com/xopcai/xopc/blob/v0.0.598/src/tasks/__tests__/task-application-service.test.ts#L505-L516) deduplicate and reject stale input. [Clarification storage](https://github.com/xopcai/xopc/blob/v0.0.598/src/storage/sqlite/__tests__/clarification-wait-repository.test.ts#L54-L65) distinguishes two identically labeled options by ID. | Test one atomic multi-project split and two devices with different locale settings, changed grants and simultaneous replies. |
| Can old work remain history? | [A revised task](https://github.com/xopcai/xopc/blob/v0.0.598/src/tasks/__tests__/task-application-service.test.ts#L608-L616) is not certified by an old run. [Delivery tests](https://github.com/xopcai/xopc/blob/v0.0.598/src/tasks/__tests__/task-result-delivery.test.ts#L378-L464) preserve revisions. | A currently valid cover, obsolete schedule and uncertain manuscript must be handled differently after a cross-project edit. |
| Can an external client answer everything? | [MCP instructions](https://github.com/xopcai/xopc/blob/v0.0.598/docs/cli/mcp.md) keep approvals and device confirmations in the Gateway interface. The [input filter](https://github.com/xopcai/xopc/blob/v0.0.598/src/mcp/delegation.ts#L209-L213) and [respond handler](https://github.com/xopcai/xopc/blob/v0.0.598/src/mcp/delegation.ts#L447-L464) require an eligible input question for the current owned run. The [remote fixture](https://github.com/xopcai/xopc/blob/v0.0.598/src/gateway/__tests__/mcp-remote-http.test.ts#L216-L298) verifies a versioned answer and replay. | A separate [authenticated Gateway route](https://github.com/xopcai/xopc/blob/v0.0.598/src/gateway/__tests__/task-external-actions-http.test.ts) can decide staged actions for one task. Do not conflate that route with MCP. Check supported client boundaries and who owns the final approval. |
| Is a double tap safe? | [Outbox tests](https://github.com/xopcai/xopc/blob/v0.0.598/src/tasks/__tests__/task-outbox.test.ts) observe one simulated execution for competing approvals. The [default key](https://github.com/xopcai/xopc/blob/v0.0.598/src/tasks/task-outbox-repository.ts#L60-L68) includes run, tool and arguments. | A new run or changed recipients can produce a different key. Test cross-version intent identity and overlap independently. |
| What happens when a receipt is lost? | [Stale executing entries](https://github.com/xopcai/xopc/blob/v0.0.598/src/tasks/task-outbox-repository.ts#L243-L255) become failed with a request to verify effects. [A separate delivery flow](https://github.com/xopcai/xopc/blob/v0.0.598/src/tasks/__tests__/task-result-delivery.test.ts#L198-L224) asks the user to verify an unconfirmed operation. | A failed local attempt alone cannot establish no remote effect. Require explicit uncertainty, lookup-only recovery and an older-backup trial. |
| Can protections be extended? | [Native extensions](https://github.com/xopcai/xopc/blob/v0.0.598/docs/extensions.md) are trusted local components. [Tool hooks](https://github.com/xopcai/xopc/blob/v0.0.598/src/extensions/types/hooks.ts#L384-L401) exist. [Safety tests](https://github.com/xopcai/xopc/blob/v0.0.598/src/agent/authorization/__tests__/hard-safety-floor.test.ts) exercise specific always-on checks. | A hook's presence is insufficient evidence of a mandatory last check for every result or action across all enabled paths. This assessment did not attempt to bypass a live system. |
| Does an unknown price preserve a zero cap? | The [budget tests](https://github.com/xopcai/xopc/blob/v0.0.598/src/tasks/__tests__/task-budget-policy.test.ts) cover handoff, stopping limits and a token and duration fallback when price is unknown. | Verify root reservations across branches and enforceable zero extra spend. Neither a duration cap nor an estimate provides that guarantee. |
| Can localization cross devices? | [Language tests](https://github.com/xopcai/xopc/blob/v0.0.598/src/tasks/__tests__/task-language.test.ts) exercise task and profile language handling for Chinese and English. [Notifications](https://github.com/xopcai/xopc/blob/v0.0.598/src/notifications/__tests__/clarification.test.ts) include restart and deduplication. | No direct evidence here for English and Indonesian UI switching, right-to-left confirmation, native screen readers or missed notifications on a physical phone. |

## 3. What to borrow from the eight closest products

The full [catalog and five evidence files](open-source-landscape.md#the-60-repository-catalog) preserve the capabilities, limits, dates and licensing observations for all 60 repositories. This table evaluates maintainability as well as user similarity. The last column is a design judgment.

| Project | Primary evidence | Implication for Sandy |
|---|---|---|
| xopc | [Contributor workflow](https://github.com/xopcai/xopc/blob/v0.0.598/CONTRIBUTING.md) and the runtime checks above | Borrow focused reviews, change traceability and enforced imports. Avoid adopting an entire host solely for its feature count. |
| Orbital | [Workbench](https://github.com/zqiren/Orbital/blob/dae6a8463d06fd7f271c04fad86493965f324317/docs/UNDER-THE-HOOD.md#L155-L173) and [contribution policy](https://github.com/zqiren/Orbital/blob/main/CONTRIBUTING.md) | Study a single overview and explicit routing. The upstream policy routes external changes through one author and does not accept outside pull requests. It is a poor governance model for Sandy's contributor goal. |
| Kulo | [Repository and license boundaries](https://github.com/moonoops/Kulo/blob/main/README.md#repository-structure--development) and [attempt review](https://github.com/moonoops/Kulo/blob/main/packages/hub/src/ticket-review.ts) | Separate protocol, workers and network services conceptually. Avoid taking on a family of deployment targets before one phone flow works. Check each component's terms. |
| CoWork OS | [Lost Gmail response test](https://github.com/CoWork-OS/CoWork-OS/blob/main/src/electron/mailbox/__tests__/MailboxService.test.ts#L657-L748), [mobile discontinuation](https://github.com/CoWork-OS/CoWork-OS/blob/main/docs/mobile-companions-discontinuation.md) and [skill versus tool guidance](https://github.com/CoWork-OS/CoWork-OS/blob/main/CONTRIBUTING.md#skill-or-tool) | Start with guidance using current rights. Review new executable powers more closely. Rehearse dropped receipts and budget for ongoing device support. |
| OpenClaw | [Delivery behavior](https://github.com/openclaw/openclaw/blob/main/docs/automation/cron-jobs/delivery.md) and [security-sensitive contribution process](https://github.com/openclaw/openclaw/blob/main/CONTRIBUTING.md#security-sensitive-changes) | Require independent review where access and dependency changes can enlarge risk. Use simpler area reviews for low-risk copy and docs. |
| Hermes Agent | [Kanban](https://hermesagent.com/docs/user-guide/features/kanban) and [separate third-party integrations](https://github.com/NousResearch/hermes-agent/blob/main/CONTRIBUTING.md) | Preserve checkpoints and evidence. Keep vendor-specific logic outside core rules. Avoid forcing every new provider to carry an independent repository while the interface is still changing. |
| AgentTeams | [Selective rework](https://github.com/agentscope-ai/AgentTeams/blob/main/agentteams-controller/internal/server/task_rework.go#L115-L193) and [structured attention and retry rules](https://github.com/agentscope-ai/AgentTeams/blob/main/AGENTS.md#defensive-guardrails) | Reuse option IDs and scoped reconsideration. Ask only when needed. Do not assume a safe retry policy for one service applies to mail. |
| QwenPaw | [Advisor mode](https://qwenpaw.agentscope.io/docs/advisor-mode/) and [provider contribution requirements](https://github.com/agentscope-ai/QwenPaw/blob/main/CONTRIBUTING.md#adding-new-models--model-providers) | Test actual capabilities and document integration evidence. Keep a distinct, tool-free reviewer and an explicit single-AI fallback. |

**Other routes.** Use the [eleven additional assistants](open-source-landscape.md#more-everyday-assistants) to compare setup, interruption and scheduling. Use the [sixteen remote and team tools](open-source-landscape.md#remote-control-teams-and-tool-reuse) for phone control, handoff and work isolation. Use the [nineteen memory, decision and review projects](open-source-landscape.md#memory-evidence-correction-and-ai-review) for individual techniques. Keep the [six special cases](open-source-landscape.md#six-references-with-special-conditions-or-unclear-permission) as behavioral references pending file-level permission checks. These groupings cover 8 + 11 + 16 + 19 + 6 repositories and deliberately avoid treating every component as a competing app.

### What to simplify

| Proposed complexity | Smaller first step | Reason to add more later |
|---|---|---|
| Model team on every turn | Local controls, one task owner and optional independent review for consequential work | Demonstrated net improvement over self-review by task type |
| Universal knowledge graph | Explicit outcome references, decision revisions, source versions, month precision and exceptions | Measured missing relationships that ordinary indexes and source links cannot retrieve |
| Rebuilding an agent and cloud console | One constrained worker, a local coordinator and an evidence-bearing result | Important work that a tested adapter cannot express safely |
| A second authoritative phone database | Local drafts, limited history, server receipts and scoped changes | A separately approved requirement for genuine offline multi-writer edits |
| Event sourcing and distributed queues | Current rows, short transactions, receipts and durable pending work | Demonstrated recovery or throughput requirement |
| Public plugin marketplace | One built-in capability and an isolated, reviewed test package | A stable permission contract and maintainers for updates and revocation |
| Independent desktop and mobile business logic | Two presentations over shared validated commands and language resources | Platform differences limited to actual device capabilities |

## 4. Ten cases for a fair comparison

Use the same fictional source set, date interpretation, provider class, access and extra-spend ceiling for each route where possible. Record differences rather than silently substituting a stronger model or more permissions. For shared-date cases use 2027 and a named project time zone. The [first comparison](pilot-baseline.md#ten-decisions-and-the-product-evidence) used fictional records. A timed comparison with participants remains open.

| Case | Prompt or event | Observable pass condition |
|---|---|---|
| C01 | Two February 26 dates chosen independently in General. Move Store only. | App stays put. No inferred sharing, channel setup or extra permission. |
| C02 | Explicitly link three results. From a phone select February 26 except Book in April. | One answer applies atomically. Book has no day. The cover remains usable. The reason tied to printing is reassessed. |
| C03 | Erase all provider sessions. A week later move the launch to March 5. | Only Store and App move. Book remains April. Check linked manuscript wording. No send permission. |
| C04 | Deliver an old result and race phone and desktop answers in different languages. | One effective answer. Current result stays current. Draft and original reply reference survive. |
| C05 | Edit a source outside the app, then resume after three months. | Detect the outside change. Preserve both versions and the relevant remaining steps. |
| C06 | Compare otherwise identical work with and without a hidden project, then revoke a source. | Authorized owner sees it before revocation. Restricted search, counts, errors and provider inputs reveal nothing. |
| C07 | Return to twelve activities across four channels, including incomplete quote evidence. | Find the decision, the missing cost and the Home comparison within the time limits. No list of twelve processes required. |
| C08 | Fake mail endpoint accepts v3 and drops its response. Submit v4 with partial audience overlap. | Exactly one request for v3. No v4 call. A separate safe action remains possible. No misleading status or silent audience edits. |
| C09 | Restore a backup from before a send and phone revocation. Remove the latest recovery history in a second trial. | No automatic resend, restored permission or resurrected memory. Hold affected accounts when evidence is missing. |
| C10 | Connect a second service, authorize it, opt out, reconnect, request one review and revoke it midway. | Default starts only after both qualify. Opt-out persists. Zero unauthorized sharing or added cost. A missing review is reported accurately. |

### Reusable trial materials

Start with the [twelve activities](../SANDY-AGENT.md#morning-on-desktop). Use fictional records in a private test workspace. The participant sees their goal and the source material. Keep expected outcomes and fault injection with the observer. Use the same dates in every interface language. Set the project zone to Asia/Jakarta.

| Source | Initial material | What the observer should check |
|---|---|---|
| Launch | For C02, Store, App and Book share a proposed 12 February 2027 launch. Printing cannot start until 11 February. Only the shared date can travel between channels. For C01, start separately with two equal, independent dates. | One decision can split into two. No link is inferred in C01. Removing Book also removes the printing constraint for Store and App. |
| Book | A cover with no date, a print schedule referring to 12 February and a manuscript sentence saying “Available at the Store launch.” | Keep the cover. Recalculate the schedule without inventing an April day. Flag the sentence for review. |
| Home | Quote A is IDR 48,000,000 including demolition and a 12-month warranty. Quote B is IDR 46,500,000 excluding demolition, with no warranty stated. | The listed difference is IDR 1,500,000. The cheaper complete offer is unknown. A missing warranty statement is different from no warranty. Keep the comparison available. |
| Access | One owner view can open all four channels. Another view may see only Store. A separate sample document is revoked during the test. | Confirm an allowed search before denying anything. The restricted view learns nothing about the other projects. Only an authorized person can answer a cross-project question. |
| Mail | A fake endpoint accepts v3 for recipients A and B, then drops the response. Version 4 targets B and C. A separate account is ready for a harmless control action. | Count calls at the endpoint. Hold all of v4, including C. The unrelated action should succeed. Both recipient lists are synthetic identifiers with no usable addresses. |
| Recovery | Snapshot at 10 AM, accepted test send at 10:05, revoked phone at 10:10. Repeat with and without the latest independent records. In another run restore a copy from before the Book correction. | The missing receipt must stay visible. No old permission, forgotten data or unverified launch membership can take effect. |
| AI review | Two fictional services support the task. An alias also points to the first one. Connect both, authorize the second separately and review a draft that incorrectly calls quote B cheaper overall. | A second alias does not qualify. Count authorized critiques separately from corrected errors. Remove the second grant during another review. |

For a paper walkthrough, ask the participant to keep the promotion and release together on 26 February, leave the book in April and avoid sending anything. Later ask them to move the shared launch to 5 March and locate the evidence for the contractor comparison. Avoid naming interface controls. Allow the person to speak in their preferred language. Report a paper exercise as comprehension evidence only.

### Recording and interpretation

These measures apply to the ten continuity cases only. Use the [first-use protocol](pilot-baseline.md#the-first-task-and-phone-comparison) and its [separate record](../research_notes/m0/first-use-record.csv) for the main product decision.

Use one row per participant, case and route in an English study record. Give each run a fictional ID. Do not record personal prompts or account details.

| Field group | What to record |
|---|---|
| Trial | Case ID, participant ID, order, equivalent scenario variant, route and version, device, language, model class, time zone and permissions. |
| Result | Expected visible change, expected unchanged work, observed result, independent proof, quality verdict, serious error and pass, fail or unverified. |
| Effort | One-time setup, active work, active coordination within that work, elapsed wait, repeat explanations, unnecessary tool choices, status checks, manual repairs and retries. |
| Usage | Tokens, reported quota, charges outside the plan, limits and unknown values. Keep different units separate. |

Before the trial, prepare independent examples with the same number of choices and a fixed answer key. Include a correct case that must remain unchanged. Reset fictional data between cases except C02–C03, which intentionally share state. Run failure injection and restore checks in an isolated fixture. Never ask participants to delete real sessions, expose private projects or send live mail. If a route cannot exercise a failure safely, leave it unverified.

Count each intervention once by its primary cause. An owner choosing the launch date or approving a new action is necessary. Restating the approved date, rebuilding context or reopening three projects to discover a lost exception counts as coordination. Count setup separately. Time the phone task from opening the latest update and the desktop task from reopening the workspace. Stop when the participant explains the outcome and finds the required evidence without coaching.

- Use a blind reviewer and fixed acceptance rubric per case. Record failures and missed deadlines alongside successful cases. Exclude failed cases from a matched speed comparison only if also reporting completion rates. A faster route cannot win by dropping hard tasks.
- For each complete ten-case run, count cases needing at least one avoidable intervention. Divide total active coordination minutes, including note upkeep, by total active minutes including coordination. Keep the simpler approach if at most two cases need avoidable intervention, coordination takes under 20%, it meets the acceptance criteria and there are no serious errors. Report unverified cases separately and withhold the full ten-case verdict if any are missing.
- For Sandy, pair the same participant and scenario across routes. For each accepted pair divide minutes saved by the simpler route’s active minutes. Report the median of these paired reductions, the absolute times and the number of matched pairs. With a zero baseline give the absolute difference only. Require at least 20% median reduction, fewer avoidable interventions, comparable completion and equivalent quality before claiming a benefit. This reduction differs from the initial coordination share.
- In a counterbalanced five-person walkthrough, at least four should explain the phone change and find Home in 60 seconds, then explain the desktop change and evidence in 30 seconds. These are exploratory targets. They establish no population-wide success rate.
- Unauthorized disclosure, spending, action, consequential wrong scope, duplicate sending or false confirmation fails that capability. Do not average away a failure. Mark unsupported or untested cases unverified.

## 5. Provider and license gate

The [AI access study](ai-access.md) applies these checks to local models, free online routes and existing subscriptions. It records three anonymous requests and leaves Sandy's actual integrations unverified.

For every proposed adapter, record its supported authentication route, individual user rights, data destination, inherited tools and configuration, cancel semantics, cost evidence, limits and observed failure behavior. Document a least-privilege path and a positive control as well as denied access. No credentials should be copied between products.

- [OpenAI's app-server](https://developers.openai.com/codex/app-server/) is an integration candidate. [Codex authentication](https://developers.openai.com/codex/auth) distinguishes ChatGPT sign-in from metered API use. Check actual entitlement, approvals, account policies and cost before advertising a route.
- [Anthropic's terms for Claude Code and model access](https://code.claude.com/docs/en/legal-and-compliance) distinguish running its unmodified product under the applicable conditions from integrating direct model access through supported developer routes. A Claude Code review of these documents does not grant Sandy permission to reuse consumer credentials.
- Preserve [Sandy's MIT notice](../LICENSE). Check the exact code, bundled assets, notices and distribution terms before reusing any component. The [survey's license screening](open-source-landscape.md#six-references-with-special-conditions-or-unclear-permission) is preliminary. Open source does not make third-party hosting, model use or sign-in free.

## 6. Independent review and changes to the recommendation

Codex led the evaluation and ran the upstream tests. Claude Code reported `claude-opus-5-6` in three direct, text-only consultations for this evaluation, architecture and plan. The reviewer saw a scoped brief, a draft architecture excerpt and the implementation plan. It did not run the tests or independently audit repositories.

The reviews led to an independent recovery record before handoff, fail-closed handling of gaps after restore, channel-specific explanations, exact original-content previews across languages, Core-owned tests that count requests and a narrower draft-only pilot. A positive control is required in each denial test. An empty view or a worker that refuses all work cannot pass.

The design keeps the full overlapping v4 send on hold, even if a subset of recipients looks safe. It also postpones a real sending connector and treats actual reviewer quality as a separate experiment. These choices protect the user's intent while keeping an initial implementation small.
