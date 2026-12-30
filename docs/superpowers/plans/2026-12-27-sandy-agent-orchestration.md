# Native AI agent orchestration implementation plan

**Goal.** A person asks once in the main chat. Sandy can run an eligible agent on their computer, check the result, and continue with another authorized agent without asking them to coordinate sessions or repeat the task.

**Architecture.** Sandy owns the conversation, plan, permissions, quota, work journal and final answer. A model may propose a plan. A local agent is a separate process that may use tools of its own. The Rust host must be able to observe, limit and stop that process. Flutter presents the same job in the main chat and in an optional project or channel.

**Stack and scope.** Rust, SQLite, the existing Flutter client and supervised local processes. This is part of [M3](2026-12-23-sandy-agent-m3.md#run-and-coordinate-installed-agents), [M4](2026-12-23-sandy-agent-m4.md#t17-reconcile-uncertainty-across-revisions-and-restores) and [M5](2026-12-23-sandy-agent-m5.md#t21b-expanded-decision). The design references are [coordination](../specs/2026-12-27-sandy-coordination-design.md) and [continuous context](../specs/2026-12-27-sandy-continuous-context.md). Follow the [existing review procedure](2026-12-23-sandy-agent.md#how-to-run-a-task) for each slice.

## What exists and what must change

As of 27 December 2026, the implementation under review at `0482ddb` exposes services, a limited second opinion and allowance information. `Brain::next_at` supplies a model step. `agent::run` advances one job through `once`. A tool call returns to the host for approval and recording. This does not make the service a controllable agent. `BrainMaker::Chatgpt` is not a Codex process. Importing instructions or listing an installed application confers no authority to run it.

The three primary acceptance targets are **Codex, Claude Code and Antigravity**. Implement the common controls once. Verify each route independently, including the account path and model actually used. The order below starts with the interface that exposes explicit turn state and approval requests. It gives no vendor a permanent advantage in automatic selection.

| Target | Connection to implement and evidence to obtain |
|---|---|
| Codex | Start [Codex app server](https://learn.chatgpt.com/docs/app-server) over local standard input and output. Correlate thread and turn events, approvals, interruption, actual model and completion. Use a new isolated thread for each new scope. |
| Claude Code | Evaluate the [programmatic interface](https://code.claude.com/docs/en/headless) under [Anthropic's integration terms](https://code.claude.com/docs/en/legal-and-compliance). Use only an eligible product integration and an enforceable budget. Never collect consumer sign-in tokens, borrow personal sessions or promise subscription reuse. Unavailable under current terms or cost limits is a valid recorded result. |
| Antigravity | Use the documented [ACP server](https://antigravity.google/docs/ide/extensions/acp/). Check [protocol negotiation](https://agentclientprotocol.com/protocol/initialization), isolated session creation, updates, approvals and cancellation on the installed version. A protocol handshake alone says nothing about tool restrictions. |
| DeepSeek Harness, Kimi Code and OpenCode | Extend the ACP path only where [the individual implementation](../specs/2026-12-27-sandy-coordination-design.md#choose-the-worker-and-model) supports it. Keep a separate capability and test record per product. Each follows the same promotion criteria. |

**Local interface check on 27 December 2026, outside Sandy.** Origin: Owner. On one Apple silicon Mac with empty temporary profiles, Codex 0.174.0 answered initialization and Antigravity CLI 1.6.4 answered ACP v1 initialization. Claude Code 2.1.318 listed structured output in help. OpenCode 2.4.2 listed ACP but its server exited before reporting readiness under these restrictions. No prompt, project, account or inference was used. Reproduce with the installed version and help commands, then initialize the two documented local transports in empty profiles and close before creating a session. None of these observations count as a working Sandy integration.

## Built first: the person's own AI programs as Sandy's brain

Owner, 28 December 2026: the first start asks which AI Sandy works with, several at once, and finds the programs on the computer by itself. This is one step before the workers below. A program only decides the next step. Sandy keeps running every tool, so the steps, permissions and journal stay the same whichever AI answers.

**Drivers.** Not one for each program. `crates/host/src/agents/ask.rs` speaks the Agent Client Protocol to all that know it. Claude Code and Codex need a way of their own. Everything else is one entry of data in `crates/host/src/agents/catalog.rs`: where the installers put it, who signs it, how it starts and which folders are its own.

**What holds a program back.** Each step is a new process in a macOS sandbox with a clean environment. It cannot read the person's folders, their keys or Sandy's own folder and writes only to its own folders. Each permission it asks for is refused.

**Checked on the owner's Mac.** `Real step` means a request through Sandy's own code came back as a valid tool call and then a final answer.

| Program | 28 December 2026 |
|---|---|
| Claude Code, Antigravity (Gemini), GitHub Copilot | Real step |
| Codex (ChatGPT) | Found and signed in. No request: the owner's allowance was used up |
| DeepSeek Harness, Qwen Code | Found and signed in. No request: it may cost money |
| Grok | Found, not signed in |
| Kimi, Muse (Meta), Cursor, Mistral, Goose, Kiro, Gemini CLI | Not installed. The entry follows their documents and is untested |
| OpenCode | Left out. Its protocol mode starts a shared service that keeps running |

The built app was opened on an empty profile the same day. The page came up by itself, named the seven programs found within 20 seconds and let a third be added. This also showed a fault that no test had: an empty chat never told the window what was found. It is repaired and has a test. **Agree and start** was not pressed, because it accepts terms in the owner's name.

**Open.** Pictures do not reach these programs. Windows and Linux have no such sandbox yet, so nothing is offered there. The free AI takes over when no chosen program is ready, not when one has used up its allowance. Anthropic does not let another product offer a Claude sign-in or pass on its credentials. Whether Sandy may start the person's own Claude Code needs an answer before any release.

## Rules for every slice

- Ordinary chat remains useful with no connected external agent. Use built-in tools for work they can check directly. The person never needs to pick a team or understand a protocol. Show the reason only if it changes their decision or they open **AI Agents**.
- Filter by capability and data scope, then cost and available capacity, before ranking. Recheck immediately before each dispatch and effect. The extra-spend default is zero. A logged-in application can still use credits. If the cost cannot be bounded, keep the draft and explain the block.
- Give the agent a temporary working copy containing only approved inputs. Isolate its environment, configuration, tools, network destinations and descendants. Do not inherit unrelated project hooks, plug-ins, account material or prior sessions. A local executable can send data online. Name the actual recipients before sharing.
- Sandy must mediate any access beyond that copy and any consequential action. When enforcement is impossible, limit the route to a proven narrower capability or withhold it. The original stays unchanged. Only the host validates and publishes the proposed result. A worker cannot grant access, install helpers, launch another agent or approve delivery. Route an approved tool setup through [T15a](2026-12-23-sandy-agent-m3.md#t15a-find-set-up-and-use-the-right-tools) and verify its actual capability before assigning work.
- Share the job limits across **all** child work, including planning, retries, review and replacements. All attempts together have at most 60 tool calls and 15 minutes. A new session does not reset either limit. A route whose internal activity cannot be bounded cannot perform tool work.
- An import, a saved way, a schedule and a connection are four separate things. A routine may reuse the existing grant within its exact scope. A new recipient, project, action or cost needs a new decision. After revocation or restore, invalidate old work before considering a new run.

## Review focus

One remaining shared request must not be spent twice. A late worker must not replace a correction. A new service must not inherit the first recipient's grant. A lost response must not duplicate a delivery. A project lock must survive language changes, restarts and quota exhaustion. The tests below cover these failures.

## Several tasks from one chat

**The owner, 28 December 2026,** with a picture of Claude Duet: "I chat in one conversation only, and there are tasks that are worked on in parallel. I want Sandy to have that capability too." They had said it before. This plan had put parallel work last, inside step 5, and the specification said that the next message waits its turn. That was the wrong reading. It comes before the installed agents below, because it helps with any brain and needs no other agent.

What it means is written in the [specification](../../../SANDY-AGENT.md#one-chat-several-tasks). It is separate from splitting one request among several agents, which stays in steps 4 and 5. The origin of the tests below is this owner request, with Use U02 and U34 for a correction and Stop.

- [x] Host: three workers, one job each, live words for each job, waiting for an earlier task, files kept apart, Stop for one task. Tests in `crates/host/tests/parallel.rs`.
- [x] App: every task shows its own state and its own Stop. A list beside the chat, or behind one line where there is no room. Tests in `app/test/tasks_test.dart`. Not yet seen with real answers in the running app.
- [ ] Try it with a real connected brain. Measure how often it waits when it should and when it should not, in both languages. The tests use prepared answers and say nothing about that. A first look on 28 December 2026: Nvidia's free `nemotron-3-nano-omni-30b-a3b-reasoning` got Sandy's own instructions, note and tool with eight made-up requests, four in each language, and one try each. It waited for the right task in the four that needed one and never in the other four. This was a bare request to the model, not a run of Sandy, and eight are few.
- [x] The free AI without an account works on its messages side by side too, since a person without an account would otherwise not have this at all. It is told the first words of the earlier free messages without an answer and can ask to wait for one. That message then leaves once more, to the same services. On 28 December 2026 three made-up messages at once went through the host to the real services, once in each language. In both, the third corrected the first. It waited, and its answer built on the first one. All three were done after 95.7 seconds in Indonesian and 12.4 in English. One run each.

## M3 implementation order

Each checkbox represents work still to do. **Origin** names where its tests come from, with the IDs of [real cases](../../real-cases.md). Add the named test first, demonstrate the failure, implement the smallest slice, rerun the focused tests and commit the verified change on its own branch. Under `crates/host/tests`, run a named Rust test with `cargo test --locked -p sandy-host --test native_agents <name> -- --exact`. Run the Dart checks from `app` with `flutter test test/agents_test.dart test/limits_test.dart test/language_test.dart`. Keep live trials opt-in and separate from credential-free CI.

### 1. Discover and connect a specific installation

- [ ] In `crates/host/tests/native_agents.rs` add `discovery_does_not_start_work`. **Origin:** Owner U22 and Misuse. Fixtures include an unknown executable, two versions and one signed-out application. Assert zero inference, zero automatic installs and no private profile reads. Duplicate entries must not grant two separate balances.
- [ ] Add `crates/host/src/agents/mod.rs` and the first discovery adapter in `crates/host/src/agents/codex.rs`. Check trusted installation metadata and version support before any probe. Do not execute arbitrary files found on the search path. Record a connection ID, installation fingerprint, supported capabilities, eligibility, model availability, account scope and allowance reference. Recheck after upgrades, sign-out or removal.
- [ ] Extend `crates/core/src/protocol_chat.rs`, `crates/host/src/store/control.rs`, `app/lib/client.dart` and `app/lib/general.dart`. Introduce list, add, inspect, reconnect and remove operations. Add language strings in `app/lib/l10n/app_en.arb` and `app/lib/l10n/app_id.arb`. Distinguish detected, connected, eligible, limited and unavailable. Keep the first screen focused on the message.
- [ ] Add `app/test/agents_test.dart` and extend `app/test/protocol_test.dart`. **Origin:** Use U16 and U17, and Fault for the older client. Verify older clients can read compatible state, unsupported actions fail closed, and changing language preserves the selected installation and unsent draft. Check the rendered 320-wide view at 200% text and a desktop window.

### 2. Make one real Codex run from chat possible

- [ ] Add `one_scoped_turn_produces_one_checked_result` and `denied_access_starts_no_worker`. **Origin:** Owner U22 for the checked result, Use U38 and Misuse U09 for the denial. Use a controlled subprocess in CI. Verify a change to a staged copy, an untouched original, a single accepted result and a journal entry with the actual producer. A denied data transfer must produce zero sends.
- [ ] In `crates/core/src/agent.rs` define a small worker contract alongside `Brain`. Start with `start(assignment) -> run_id`, `poll(run_id) -> event` and `cancel(run_id)`. An assignment binds the job revision, step, attempt, exact model and connection, grant version, allowed effects, input versions, deadline, allowance reservation and expected check. An event carries a run ID and sequence, with progress, a permission request, usage, proposed output, failure or confirmed exit.
- [ ] In `crates/host/src/store/journal.rs` and the next ordered migration under `crates/host/src/store/migrations`, atomically record intent and reserve capacity before launch. Bind every event to the current attempt. Persist the last accepted checkpoint, any outstanding effect and its receipt. Keep unresolved usage reserved through restart.
- [ ] Wire `crates/host/src/agents/codex.rs` into `crates/host/src/agent.rs`. Keep the current loop as the sole coordinator. Require the existing gate before an effect, inspect the actual file or patch independently and present the result in the originating chat. Decline a version that cannot enforce the required restrictions.
- [ ] Implement `stop_invalidates_a_late_agent_result` and `restart_does_not_repeat_a_started_turn` before a real trial. **Origin:** Use U34 for Stop, Fault U04 for the restart. Invalidate first, interrupt the entire worker, confirm it stopped and reconcile any pending effect. Retain the last checked result. If exit is uncertain, keep further writes blocked. Run the same path with a real eligible Codex installation and a fictional project. Record the diff, check, cancellation and behavior after reopening Sandy.

### 3. Add independent connectors

- [ ] In `crates/host/tests/native_agents.rs`, add `claude_code_honors_the_same_scope` and `antigravity_honors_the_same_scope`. **Origin:** Owner U22 for the connectors, Misuse U09 for the wrong model, the unexpected request and the revoked grant, Fault U04 for the malformed event and the closed process, Use U34 for cancellation. Reuse the previous lifecycle assertions and add wrong model, unexpected tool request, revoked grant, malformed event, closed process and cancellation cases.
- [ ] Add `crates/host/src/agents/claude_code.rs` for a permitted programmatic path. Validate structured events, actual model and terminal status. A plan that cannot be used for a third-party product remains unavailable. Never fall back to inherited billing.
- [ ] Add `crates/host/src/agents/acp.rs` for Antigravity. Negotiate the installed protocol, restrict the workspace and approved tools, correlate permission requests and discard messages for a closed session. Test refusal as well as success. **Origin:** Use U38 for the refusal, Fault U04 for the closed session.
- [ ] Run the same chat-to-result trial separately for each eligible agent. **Origin:** Owner U22. Then try DeepSeek Harness, Kimi Code and OpenCode individually. Capture unsupported operations and the reason each route is withheld. A failed connector must leave other routes usable. An implementation test double cannot pass the real-agent check.

### 4. Choose a worker and model for each step

- [ ] In `crates/core/src/policy/usage.rs` and new `crates/core/src/policy/selection.rs` add `shared_limit_has_one_winner`, `locked_model_never_falls_back`, `unknown_cost_stops_before_sharing` and `offline_reset_does_not_invent_credit`. **Origin:** Use U08 for the shared limit and the unknown cost, Owner U23 for the lock, Fault for the offline reset, Fault U04 for the crash. Start two attempts against the last shared request. Require exactly one reservation, including after a crash.
- [ ] Use a deterministic eligibility filter before ranking. Eliminate routes without the required modality, tool controls, account entitlement, data grant, quality floor or enforceable budget. Apply the user's **Lock** to the exact agent or model and **Prefer** only among eligible choices. In automatic mode use observed success on the needed capability, then latency, remaining allowance and total expected cost including retries. Prefer a direct checked operation when that suffices. Before introducing a decision model, compare its candidate ranking with a fixed eligible worker and the deterministic selector. **Origin of the comparison:** Owner U13 and Use U08. Measure missed capabilities, unnecessary escalation, task completion and total cost. No ranking can widen the eligible set.
- [ ] Track provider limits by shared allowance and time window across planning, execution, review and all projects. Reserve the enforceable maximum for an attempt before sending. Reconcile actual usage with reliable readings. Unknown quota and known exhaustion are different states. Show a percentage only with a current compatible numerator and denominator. Keep Sandy's own count separate. Do not use a model request to measure capacity.
- [ ] Save project choices for planning, execution and checking in the host. Extend the AI Agents view from step 1 to add, prefer, lock and return to automatic. Keep the controls optional. **Origin:** Owner U13 for the choices, Fault for missing balances, a disconnected agent and removal. In `app/test/agents_test.dart` verify independent project settings, identical model names, missing balances, simultaneous windows, a disconnected locked agent and removal while waiting.

### 5. Hand work over without losing the conversation

- [ ] Add `equivalent_agent_resumes_from_accepted_work`, `no_new_recipient_without_permission` and `correction_beats_late_completion` to the native host tests. **Origin:** Owner U23 for the limit, Misuse for the new recipient, Use U02 for the correction. Force the first worker to reach a limit halfway through. Assert one result version and no duplicate effect. A lock or missing grant pauses only the affected step.
- [ ] In `crates/host/src/agent.rs`, `crates/host/src/agent/review.rs` and `crates/host/src/store/journal.rs` record a short plan with dependencies, one checked output per accepted step and a bounded continuation. Carry the current intent, applicable decisions, versioned inputs, verified results, remaining question and next check. Exclude old prompts, unrelated projects, credentials and private agent state. Reopen sources if a fact is uncertain. Apply corrections and forgetting before selecting context.
- [ ] When a worker stops, reconcile its outstanding actions and usage before assigning a replacement. Increment the attempt revision, recheck permissions and send the minimum continuation. A change of provider requires an existing matching grant or a new decision. On return, show one coherent answer and any remaining limitation in the original conversation.
- [ ] Allow parallel work only for independent tasks with compatible quotas, on isolated snapshots or disjoint outputs. Give each result one writer and publish through the host. Verify `independent_reads_overlap_but_same_result_has_one_writer` and `shared_capacity_serializes_attempts`. **Origin:** Use U34 for work side by side, Use U08 for the shared capacity. Keep review read-only and optional. A model checking its own work cannot count as an independent service.

## M4 recovery and effects

- [ ] Extend `crates/host/tests/restart.rs`, `restore.rs`, `review.rs` and `simulated_send.rs` with process exit before launch acknowledgment, loss of the response after acceptance, restart during approval and restoration of a snapshot from before revocation. **Origin:** Fault U04 for the exits and the lost response, Fault U18 and Misuse U11 for the restored snapshot. Assert zero repeated effects, no obsolete permissions and no success without a checked receipt. Keep external delivery simulated.
- [ ] Extend `crates/host/tests/phone.rs` and `app/test/phone_test.dart`. **Origin:** Owner U25, Use U16 for the other locale, Misuse U11 for the removed phone. Stop or correct a delegated task from a paired phone in another locale, then reconnect. Both views must show the same revision, grant, result and pending decision. A removed phone cannot make a decision.
- [ ] Verify a repeatable flow uses only its approved scope. **Origin:** Use U28, Misuse for the scope, Fault for a missing input or a changed tool. Detecting a pattern can offer a routine. Until acceptance, nothing starts. After acceptance, check permissions and inputs on each run without asking again inside scope. Disable an unavailable or changed tool until revalidated. Record a missing input explicitly.

## M5 acceptance

Run the frozen build from ordinary chat in English and Indonesian. Keep a separate row for each installation and every tested ordered pair in `reports/pilot-readiness.md` for [the expanded assessment](2026-12-23-sandy-agent-m5.md#t21b-expanded-decision). Include build, OS, agent and version, account eligibility, model, language, data scope, quota observations, checked outcome, intervention, cost and reproduction steps. Classify each claim as passed, failed or unverified.

| Claim | Origin | Acceptance evidence |
|---|---|---|
| Visible | Owner U22 | The installation and its real availability appear. Missing limits stay unknown. |
| Can run a task | Owner U22 | A real installation completes permitted work from chat. Sandy opens or independently checks the result and the source remains intact. Record the test once per named agent. |
| Can be controlled | Use U34, Fault U04, Misuse | Stop, removal, denial, restart and a late completion leave the correct result and no unauthorized effect. |
| Can coordinate | Owner U23, Misuse for the unauthorized recipient | Two different eligible agents contribute to a single outcome. A forced limit moves unfinished work once to the approved replacement. Repeat with a lock and with an unauthorized recipient. Neither can silently switch. |
| Can work in parallel | Use U34 and U08 | Independent work overlaps, competing writes cannot both publish and two workers sharing the last request cannot both spend it. |
| Helps the user | Owner | Compare with one eligible worker on comparable unseen requests. Record time to a usable revision, repeated instructions, manual actions, total usage and cost, wrong answers and missed context. Report regressions as well as gains. |

The [unseen exam](../../../SANDY-AGENT.md#9-the-exam) and the separate people, language and real-phone requirements still apply. A passing menu, a simulated worker or one passing pair cannot establish general orchestration. Keep missing integrations explicitly open even when the draft-only assessment can be recorded. Do not enable a provider or publish a release through this plan.
