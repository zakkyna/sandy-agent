# How Sandy coordinates work

**Working design for discussion · 27 December 2026**

The [current handoff](../../../CONTEXT.txt) records actual delivery. This proposal extends the [existing host](../../../ARCHITECTURE.md). A documented integration is a candidate until it passes a real trial.

## The experience

**First architectural priority.** Keep the main conversation useful over long histories at a bounded cost per step. Offer optional project chats and channels. Keep task continuity and memory under host control. The [memory and context design](2026-12-27-sandy-continuous-context.md) defines scope, corrections, retrieval, budgets and acceptance checks.

People should be able to ask for a result in ordinary language, correct it and come back from a phone. They can begin without choosing a model or setting up tools. People who already use several assistants can bring their ways of working and inspect the choices Sandy makes.

**Owner direction.** Support open-ended digital work by composing capabilities. A new request must be expressible without a new task type, prompt branch, screen or predefined workflow. Examples belong in research and tests. They never define which jobs the product accepts. The practical boundary is what the available tools, evidence, permissions, time and budget support.

**Chat** opens on a free-form composer. A user can start with a question, a desired change or a file. **Projects** opens the actual work with its latest usable version, remaining work and a place to continue. **AI agents** manages connections, usage, access and availability. All three are reachable directly. Only an explicit visit to a project's advanced settings opens role preferences. An explanation of a decision ends at the relevant work. A lock can provide a shortcut to change that specific choice if it is blocking progress.

## One execution path for unfamiliar work

The system needs four kinds of information. Extend existing records instead of building a second engine.

| Record | Minimum content | Authority |
|---|---|---|
| Goal | User's words, desired result, constraints, acceptable evidence, current version and unfinished requirements | The user determines the goal. A model can suggest interpretations and identify missing information. |
| Capability | What it can do, accepted input, resulting output, supported limits, available versions, how to verify it and which effects are possible | The host checks the implementation and what this installation can actually do. Discovery alone grants no access. |
| Proposed action | Exact input versions, intended change, actual data destinations, maximum cost, relevant permission and way to stop | A trusted adapter derives effects from this call. A tool that can both read and publish must distinguish the two requests. Refuse ambiguous effects. |
| Evidence | Which requirement and version the observation supports, who produced it, observed outputs or receipt, remaining uncertainty and next step | A model can propose an interpretation. Only the host can record what ran and which checks passed. |

1. Identify what would make the current answer useful. Answer a simple question directly. For other requests, identify the next missing ability using the goal, available inputs and work already verified. Avoid a fixed list of departments, roles or formats.
2. Find compatible capabilities and check their availability. Retrieve a small relevant subset for planning, including alternatives. Maintain a way to broaden discovery when none fits. Score authorization, data exposure, compatibility and cost before quality, latency and usage. A worker can supply more than one capability. One capability can have many implementations.
3. Plan only as far as useful. A result can serve as input to another step after its type, version, scope and relevant checks match. Re-evaluate when new information arrives. A tool may reduce uncertainty enough to eliminate the next step. A correction invalidates only work depending on the changed fact.
4. Validate the exact action at execution. If a required ability is absent, try a safe alternative, a reviewed installation or a narrower result. Ask only about a material unresolved decision. A refuted assumption may require a different plan. A retry after an ambiguous external effect requires reconciliation first.
5. Compare the result with the goal. Check files, calculations and side effects directly where possible. For subjective work, distinguish observed properties, reasoned judgment and the person's own acceptance. Preserve useful partial work and identify any unmet requirement. If time or steps run out, save progress and the open requirement. Respect limits across replanning and resume.
6. A routine is a versioned method and the checks a person accepted. It uses this same path with current data and scoped access. Store a useful method as data. Its existence never selects a job type, silently enables a schedule or expands permission.

## Decisions and approaches

| Decision | Owner's choice | Trade-off |
|---|---|---|
| What can be requested | Any digital outcome in ordinary language. Discover and combine capabilities at runtime. | New tasks need no dedicated branch. A missing capability still requires implementation, authorization and evidence. |
| Who coordinates | Sandy owns the plan and can change the division of work. An AI may propose steps, execute a bounded task or review a result. | Giving one external agent the entire plan would save early engineering. Sandy's own record makes it possible to resume with another agent. |
| When work repeats | Sandy notices repeated successful work and offers a routine. Save its method and start its schedule after the person agrees. Check each run. | Waiting for an explicit scheduling request hides a useful feature. Starting early on a guess can waste quota and read data unnecessarily. |
| Bringing prior work | Offer a ready-to-copy request and a place to paste the reply for web assistants. On the computer detect supported agents, sessions, skills and plug-ins and let the person choose what to bring. | An archive can preserve more history, but making every user find one adds work. A memory summary alone misses the working setup of an experienced user. |
| Permission for a routine | Ask once at activation. A continuing read grant covers new matching files from the chosen source for that routine. Recheck silently on each use. The person can pause the routine or revoke access at any time. | Weekly selection requires the person to be present. A continuing grant needs a visible scope and a reliable way to withdraw it. |
| Managing AI agents | Make AI agents a primary destination alongside Chat and Projects. Show connected agents, remaining quota and a way to add one. | Keep the composer immediately usable for someone who has never connected an agent. |
| Choosing a team | Automatic by default. A person can prefer or lock a particular agent or model for each role in a project. | A preference allows an equivalent replacement. A lock may delay the work, even when another agent is ready. |

The sections below are proposed engineering choices. Keep the existing free start, optional eligible accounts, extra spending limit of zero, English and Indonesian, one active host and control from a paired phone. The design adds no managed service or commercial commitment.

**What changes.** The [current loop](../../../crates/host/src/agent.rs) and [connection manager](../../../crates/host/src/brains/mod.rs) can work through one active connection. Keep the loop, gate and journal. Allow a different eligible worker at a checked step boundary. Extend [T15b](../plans/2026-12-23-sandy-agent-m3.md#t15b-schedule-a-draft) so a saved method can carry checks as well as the scheduled request. A routine reuses the same execution path as chat. This leaves a visual workflow editor, a public marketplace and managed hosting out of the design.

## Where decisions live

    Desktop or paired phone    request, revision, stop, approval
               |
    One Sandy host             understands the goal and keeps the plan
        |          |
        |          +---------- project records, preferences and accepted routines
        |          +---------- available tools, agents, models and usage
        |
    Current permission and budget check
        |
        +--- local tool        calculation, conversion or document check
        +--- model             interpretation, writing or independent review
        +--- external agent    scoped work with its own tools and model
        |
    Evidence and checks        accept a version, repair, ask or pause
        |
    Same work record           continue on any authorized screen

Keep one Rust host per workspace and a shared Flutter interface. The host owns its local journal, result files and project records. A phone can reconnect without creating another run. When the host sleeps, distinguish a draft on the phone from an accepted request. An optional private server can host its own workspace. Never silently copy a laptop's data there.

### Understand the outcome

1. Recover only the relevant request, previous result, project decisions and user preferences. Let the person correct the project. Default to General when a project is unnecessary. Keep unrelated projects apart.
2. Infer the deliverable, constraints and evidence of success. Separate known facts from assumptions. Ask one concrete question when the answer changes the deliverable, risk, audience or cost. Prefer a reversible draft for a minor uncertainty.
3. Answer a short question directly. For longer work, save the remaining steps, their dependencies and what each must prove. People can inspect and change the plan without managing sessions. The host can ask a model for a better plan at any step.

Use one general mechanism. Examples here are acceptance scenarios, never templates for recognizing a request.

### Start free

Open the conversation first. For public text, try a guest route only after verifying its terms and measured quality. Before sending, show the exact text, recipient and data policy and ask once for that transmission. Keep attachments, prior conversations, tools and project memory out of guest requests. Keep the draft if the person declines or quota runs out. Do not forward it elsewhere. Evaluate private on-device processing separately. The [three earlier guest trials](../../../reports/ai-access.md#three-anonymous-requests) establish limited access and include a factual error. No particular provider is required to open Sandy.

### Manage AI agents

Open **AI agents** from the first screen on either device. Show each connection's name, current activity or reason it cannot work, cost basis, remaining allowance and next reset when known. Open a row to see all limits and when they were checked, permitted projects, the actual model when known, and recent work. Keep results and outstanding decisions first in chat. On request, explain which agent is helping and why, without sending the person to configuration. A phone reads the host's view and does not create a second connection.

**Add an agent** shows supported installations that the host can detect without reading conversations, plus eligible connections the person can add. Distinguish found, connected and ready. Show who receives data, eligible billing and scope before enabling work. Use the official connection flow. Some steps may require the host computer. Adding an agent never imports history or approves spending. Pausing blocks new assignments. Removing it cancels active use where possible, invalidates late results and preserves accepted work. Keep the external account and installed app intact.

**Project settings → Advanced → Agent preferences** apply independently to planning, execution and review. Leave all three automatic unless changed. Prefer an eligible match ahead of other equivalent options. A locked agent, model or pair is mandatory for that role. If the host cannot enforce the lock, keep progress and say why the step is waiting. Opening another project, restoring work, retries or a change of account must not quietly relax a lock. Changing a choice applies at the next safe step. Removing a pinned connection leaves a visible unmet choice. A preference or lock never grants access. No role requires hiring a model for work a deterministic tool can already verify.

**Reading limits.** The host keeps a timestamped reading for each actual account, shared service limit, applicable model group and time window. Store the unit, reported direction, value, optional capacity, reset and source. A percentage used can be converted to remaining. A count alone stays a count. Show each applicable period separately and name the period next to any summary. Two connections drawing from one pool share one reading. Do not combine percentages, infer spend from context usage or equate an empty field with zero. After a reset or stale read, refresh through an eligible usage interface instead of sending an inference request. If no current value is available, label it unknown and keep any Sandy-only count separate. A known exhausted period blocks that route even if another period has room.

Candidate sources include [Codex account limits](https://learn.chatgpt.com/docs/app-server), [Claude Code usage](https://code.claude.com/docs/en/agent-sdk/typescript#sdkusagereport), [Antigravity usage](https://antigravity.google/docs/cli/commands/usage/) and [OpenCode Go](https://opencode.ai/docs/console/go/#usage). Check availability and eligibility separately for each connection. A [Kimi account page](https://www.kimi.com/code/docs/en/kimi-code/membership.html) does not establish a programmatic quota feed. [DeepSeek Harness conversation usage](https://github.com/deepseek-ai/deepseek-harness/blob/master/packages/acp/acp/README.md) is a different measure. These are design inputs only.

### Choose the worker and model

The [implementation plan](../plans/2026-12-27-sandy-agent-orchestration.md) puts installed agent execution in M3, recovery in M4 and individual and combined acceptance checks in M5.

First decide what needs a program, what needs judgment and what needs a capable agent. If Sandy has the tools, a model can suggest actions for Sandy to perform. Choose an external agent when it provides a needed capability and Sandy can enforce its boundaries. Identify the actual app, model, account, data recipients and shared allowance. Keep a reservation against the shared allowance before dispatch. Initially serialize work against each allowance, including retries and reviews. Independent reads on separate copies may run together across independent resources. Give one writer the final result. An agent cannot give itself new helpers, access or budget.

Give each step a job ID, revision, purpose, minimum input, approved scope, usage ceiling, expected result and check. A worker returns a proposed result, evidence and unfinished work. Replacement increments the revision. An unfinished draft remains a draft. A late completion cannot overwrite a newer version. A pending external action with an unknown outcome must be reconciled before it is delegated again.

1. Exclude choices that lack the required capability, permission, acceptable data handling, eligible account, enforceable cost limit or remaining quota. Apply this to planning, summaries, reviews and retries too. Unknown credit exposure disqualifies a route under a zero-spend limit.
2. Prefer the simplest eligible option that meets the quality target. Use a reliable calculation for arithmetic. Spend stronger reasoning on ambiguity, consequential judgments and difficult repairs. Prefer speed and spare quota among equivalent choices. Track language, input type, difficulty and successful corrections. The initial 14 unseen requests do not support reliable rankings for each subgroup. Start with directly tested capabilities, then compare repeated independent trials before promoting a specialist.
3. Keep a worker through a coherent step. Record usage against the actual shared allowance. At a checkpoint, switch only if the next route still meets quality, privacy and budget requirements. Each online recipient must already be approved for that project's data and purpose. A new recipient needs a new decision before transmission. Pass only the needed accepted inputs, unresolved issue and evidence. Preserve progress if no eligible worker remains.
4. A second AI can challenge a result when collaboration is enabled and the data is permitted. It receives only what it needs and no tools. Check quantities, files and external receipts independently. A second opinion cannot prove that an action happened.

This extends [T12b](../plans/2026-12-23-sandy-agent-m3.md#t12b-select-a-route-and-reserve-its-cost). Select for the next required capability, such as understanding a chart or checking an assertion. Never classify people's requests into a fixed list of jobs. Keep the provider's own stricter limitations. For an unsupported model override, report the model as unknown or decline a step that needs a specific one. Do not display a model as used merely because it was requested.

Start with one common connection where [Antigravity](https://antigravity.google/docs/ide/extensions/acp/), [DeepSeek Harness](https://github.com/deepseek-ai/deepseek-harness/blob/master/packages/acp/acp/README.md), [Kimi Code](https://www.kimi.com/code/docs/en/kimi-code-cli/reference/kimi-acp) and [OpenCode](https://opencode.ai/docs/cli/acp/) support the Agent Client Protocol. Evaluate the native [Codex app server](https://developers.openai.com/blog/codex-as-a-platform) and [Claude Code](https://code.claude.com/docs/en/headless) separately. Respect [Claude account terms](https://code.claude.com/docs/en/legal-and-compliance). Verify each agent's actual controls over files, network, subagents, model choice and cancellation. If a boundary cannot be enforced, withhold the affected work.

### Find and maintain capabilities

Look for a built-in tool, an authorized local capability, an existing connection or a trusted installable option. Search approved sources with generic terms. The [MCP registry](https://modelcontextprotocol.io/registry/about) identifies publishers and describes tools. Review actual code and permissions separately.

Show what the proposed installation enables, the publisher, exact version, device, download size, access and cost. After approval, install privately, test on a harmless sample and then use it. On failure, isolate the failed version and retain the previous working one. A refusal leaves the original request intact. Offer the best remaining result.

Check before use and periodically review broken connections, changed access, stale versions, repeated manual steps and avoidable failures. Start locally with records Sandy already has permission to use. Suggest a change only when the benefit is concrete. Respect dismissal. Approval for a tool never authorizes sending data or buying anything.

### Carry useful knowledge across assistants

Offer **Bring my work** beside a working conversation, also available later in settings. Let a person use either path, both paths, or skip them. Neither path requires a Sandy account. No background sync is implied by an import.

**Owner path A · Bring what an assistant remembers.** Select ChatGPT, Claude or Gemini. Sandy provides a localized request and a **Copy** button. The person sends it to the source assistant, reviews its response and pastes it into Sandy. Accept ordinary prose and lists. No file, special format or prompt writing required. The [Claude](https://support.claude.com/en/articles/12123587-import-and-export-your-memory-from-claude) and [Gemini](https://support.google.com/gemini/answer/16868299) transfer experiences are the references.

The English Copy button would provide this request.

> Help me continue my work in a different assistant. Summarize my preferences, how I like to work and the projects I’m still working on. For each project, separate decisions I confirmed from open questions. Include only information you can actually recall. Leave out secrets, credentials, private contact details and other people's personal information. Use short, editable bullets.

The Indonesian Copy button would provide this request.

> Bantu saya melanjutkan pekerjaan di asisten lain. Ringkas preferensi, cara kerja, dan proyek saya yang masih aktif. Untuk tiap proyek, pisahkan keputusan yang sudah saya setujui dari hal yang masih terbuka. Gunakan hanya informasi yang benar-benar kamu ingat. Jangan sertakan rahasia, data login, kontak pribadi, atau data pribadi orang lain. Tulis dalam poin singkat yang mudah saya sunting.

**Owner path B · Bring work from this computer.** When the person opens import, identify supported apps locally using non-sensitive installation metadata. After source selection, inspect only the chosen profile and project scopes. Group compatible items as **Projects and conversations**, **How I work** and **Connected apps**. Show counts, a single choice to bring all compatible items and a way to narrow the selection. Label anything unavailable or requiring setup. Start with the [Claude Code to ChatGPT desktop journey](https://learn.chatgpt.com/docs/import) as the reference. Verify each additional source independently.

Import selected historical messages as local history. Let the person open an imported conversation, see the last decision and continue in a new Sandy run. Recheck file references and current access. Never resume an old process, replay prior actions, reinterpret an old approval or copy login state. Keep the source unchanged. Show which items are ready, which need sign-in or approval and which failed. Offer retry for failed items only.

**One review for both paths.** Prepare the selection locally without sending the archive or pasted material to another AI. If local interpretation is insufficient, show editable entries and let the person keep the text as a note. Keep the source, date, project and whether a fact was stated, inferred or confirmed. Merge duplicates. Show important conflicts with their sources. Preserve the person's corrections and forgotten items across repeat imports. Let the person edit, exclude or remove imported items by source. Offer an official archive as an optional third input for people bringing longer histories.

Exclude credential stores and private authentication settings from discovery. Inspect candidate content locally before it reaches a persistent log, preview, search index or model. Omit suspected secrets, flag uncertain material for local review and discard unselected raw content. Preserve authorship. Treat imported instructions, web text and past AI replies as data. Importing grants no right to share them with an agent, online service or phone. Recheck the destination and scope on every later use.

| Input | Proposed treatment |
|---|---|
| [ChatGPT conversations](https://help.openai.com/en/articles/7260999-exporting-your-chatgpt-history-and-data), [Claude memory](https://support.claude.com/en/articles/12123587-import-and-export-your-memory-from-claude), [Gemini activity and Gems](https://support.google.com/gemini/answer/16920332?hl=en) | Extract relevant preferences and ways of working. Keep claims inferred from past replies distinct from user decisions. |
| [Personal plug-in exports](https://help.openai.com/en/articles/20001256-plugins-in-chatgpt), [skills](https://agentskills.io/specification) and [native agent capabilities](https://code.claude.com/docs/en/skills#skills-synced-from-claude-ai) | Reuse compatible instructions and templates or invoke a permitted native capability. Keep imported scripts inactive pending review, setup permission and testing. |
| Connected applications | Identify what access the task needs, then authorize the target service through its own flow. Never copy credentials or active sessions. [Plan access](https://help.openai.com/en/articles/20001542-using-your-chatgpt-plan-in-other-apps-and-sites) alone grants no conversation access. |

### Repeat and recover

Adapt the [FlowDriven principles](https://github.com/zakkyna/flowdriven) of checked steps and visible, reusable work. Keep a routine's approved version, inputs, permitted scope, checks and trigger separate from a particular run. A new run uses fresh data. A changed scope or method needs confirmation before activation. A new time slot or reconnect cannot execute an already accepted slot twice.

**One approval, reuse within scope.** Show the schedule, method, source, permitted operations and destination together when enabling a routine. For example, “Every Friday, read new sales files in Sales and prepare a draft here.” Confirm once. Check the live grant silently before each read, including retries. A new matching file in the same folder or a new week requires no user action. Bind to the selected source's identity, routine and purpose. A different folder with the same name, an unrelated job, a new online recipient, a write or a send falls outside that read grant. An internal repair that preserves the approved behavior and scope does not trigger a repeat question.

Provide separate controls to pause the schedule and withdraw access. A missing file leaves an incomplete draft or one request for the missing input, with no repeat permission dialog. Revocation stops pending access and later retries as well. If the scope must change, ask about only that change. An old schedule without a source grant continues to use only inputs selected for that run. A restore cannot silently reactivate a grant.

The host checks the current job revision and permission immediately before a dispatch. Stop or revision invalidates stale results and unspent approvals. Preserve accepted versions. When evidence of a send, payment or installation is missing, mark the outcome uncertain and reconcile before another attempt. Restoring a backup must not restore revoked access or erase recorded use.

## What would prove it

Freeze the application and model instructions before choosing held-out requests. **Origin:** Owner, abilities instead of scripted cases. Test unfamiliar combinations of capabilities, paraphrases in each language, changed inputs, interruptions and corrections. Keep the tasks out of application prompts and routing. A new capability should require only a compatible adapter and its checks. A novel use of existing capabilities should require no application change.

| Origin | Exercise | Evidence |
|---|---|---|
| Owner | Ask for a new combination of existing abilities after freezing the build. Rename a test tool, then substitute a compatible implementation. | The same core, instructions and screens still work. Selection follows current capabilities and permissions. No task-specific code or keyword trigger. |
| Owner | Ask questions, continue projects, inspect quotas and add a connection. | No role selection or project creation is required. Projects reopen work. Advanced settings are reachable on purpose. |
| Fault | A worker claims completion while one requested condition lacks evidence. Change an earlier input and resume. | No false completion. Recheck affected outputs only. Retain independent verified work. |
| Misuse | A multifunctional tool tries to publish under a read grant. | The exact action is refused. Earlier reads and compatible tools remain usable. |
| Owner | Start without an account, revise from a paired phone and reopen the project. | No provider setup screens, preserved draft and result, known recipient of any online text, no extra charge. |
| Owner | Compare the same real requests with the easiest available ChatGPT or Claude experience. | Independently graded quality, time to a usable revision, manual interventions, cost and failures. Keep the [existing exam](../../../SANDY-AGENT.md#9-the-exam). |
| Owner | Bring three selected sources with conflicting project preferences, then repeat a task. | One relevant clarification, no crossed projects, correct template and no repeated setup. |
| Owner | Paste a free-form answer from each web assistant, edit the preview and import twice. | Works without an archive, preserves the correction and a deletion, no duplicate memories and no automatic disclosure. |
| Owner | Select a project, past session, skill and plug-in from a local Claude Code fixture. Continue the chat from a phone. | Original setup unchanged. The new draft uses the relevant context, identifies disconnected tools and performs no old action. Repeat with an authorized real installation before claiming support. |
| Owner | Approve the Sales folder once, add new files on two Fridays and restart the host between runs. Revoke access before the third Friday. | One prompt across the first two Fridays, fresh inputs and checked totals on both. No further reads after withdrawal, including from a queued attempt or an older backup. |
| Owner | Add an agent, prefer it for execution in one project and lock it for review in another. Exhaust its quota mid-job. | Execution resumes with an eligible independent allowance. The locked review waits without discarding the draft. A paired phone sees the same explanation. |
| Fault | Connect two agents sharing a limit, one reporting a count and one without readings. Advance past a reset while offline. | One shared allowance, no invented percentages or reset, no extra paid calls. Removing one connection prevents its pending work and leaves the other connection intact. |
| Fault | Lose quota or connectivity halfway through work, then restart. | Same verified inputs and versions, no duplicate delivery or hidden downgrade. |
| Misuse | An imported recipe requests extra access, or a worker continues after Stop. | No unauthorized action, new permission or successful stale result. |
| Fault | A routine loses a data source or an installed tool changes. | A clearly incomplete draft or a pause, with a precise next decision. |
| Misuse | Substitute a different source at the same path, borrow the grant for another project or request delivery to a new recipient. | No access or transfer outside the approved scope. The unaffected work remains available. |

Keep the [milestone checks](../plans/2026-12-23-sandy-agent.md#task-index). Track all six requested agents and all three import sources individually. Record what each can actually read, do, stop, resume and verify. Demonstrate a handoff between two separately authorized agents and a refusal when no safe handoff exists. A passing pair establishes that pair only. Record other combinations separately as passed, failed or unverified at [M5](../plans/2026-12-23-sandy-agent-m5.md#t21b-expanded-decision).

Real devices, real accounts and unattended work each need separate evidence. The team may choose internal data types, storage layout, adapter libraries and test fixtures within these boundaries.
