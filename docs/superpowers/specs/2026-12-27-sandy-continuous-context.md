# Continuous chat, durable memory and bounded context

**Design for discussion · 27 December 2026**
**Owner priorities** · Keep talking in one main chat. Allow optional project conversations and channels. Preserve relevant decisions and minimize the total cost of reaching a correct result. The broader [coordination design](2026-12-27-sandy-coordination-design.md) describes capability selection and agent management.

## Product contract

The owner can start, interrupt, correct, inspect and resume work in the main conversation. Other discussions can stay in their own project or channel. Every device connects to the same authorized host. The user never has to decide when to compact history, restart a model session, select a method or allocate context. Searches, imports, schedules and assistants use the same read policy.

A conversation can outlive any model session. Its history is limited by retained storage and user deletion. Each model invocation has a finite window. Memory can be incomplete. Give the person a useful partial result, direct links to supporting records and a specific uncertainty when recall fails. A provider switch cannot guarantee prior context or a particular percentage saving.

## Baseline to improve

Observed in the development source at `feat/keep-ways` based on `3c6de9a`, inspected 27 December. These observations describe that source, including local work. They make no release claim.

- [SQLite](../../../crates/host/src/store/migrations/001-chat.sql) already records channels, ordered messages, reply targets, jobs, calls, receipts and per-step usage. The host owns truth and can reconstruct durable progress after model loss.
- The development conversation builder reads up to 20 earlier jobs in the channel, including scheduled work. In normal mode it expands the preceding job. A shorter retry can abbreviate earlier work and long tool results. The query omits the stored reply target. Saved methods and active schedule snippets currently enter the request by channel. See [journal](../../../crates/host/src/store/journal.rs) and [agent loop](../../../crates/host/src/agent.rs).
- The path builder groups outputs by folder and name and maps old IDs to the latest matching path. It can also place old files in a work folder even if their contents are absent from the text. A context filter must cover the actual working directory.
- [GetChat](../../../crates/host/src/store/chat.rs) reads the channel in order. The [desktop client](../../../app/lib/host.dart) polls for it, with a 32 MiB reply limit. [Find](../../../crates/host/src/store/find.rs) scans channel history. Reducing model input alone cannot make this interface scale.

## Responsibility boundaries

```text
Main chat     Project conversations     Optional channels
       \             |                 /
        ->  Message, reply and references
                     |
          Rust host and its local journal
          |       |          |          |
        Scope   Work      Memory      Evidence
          |       |          |          |
          +--- authorized source selection ---+
                             |
             bounded context for one step
                             |
             eligible model or local tool
                             |
              verify output and revision
                             |
                same job, same history
```

Start with one Rust process, SQLite and the existing Flutter client. Use a small set of functions and indexes inside that host. Independent workers can run later. A new message does not require starting a second AI planner. Local navigation and known status queries can read records directly.

### Locations and visibility

A channel is where messages are exchanged. A project groups related goals, files and decisions. A long-running task can use several messages and jobs. A model session is temporary. The default main channel receives ordinary requests regardless of whether the user creates any project.

| Source | Default use | Condition for crossing the boundary |
|---|---|---|
| Explicit general preference | Applicable conversations owned by the same person | No private source detail accompanies a general preference. A user chooses wider scope. |
| Main conversation | Personal context and clearly linked permitted work | A project sees only the part deliberately linked or required by the current authorized request. |
| Project | Work linked to that project | The owner can resume from main through a reference. Keep the result bound to its project. |
| Private channel | This channel only | Explicit selection of the exact permitted content and audience. Its title, snippets, counts and notifications stay private too. |
| External agent | Only accepted input for one purpose | The host rechecks the actual recipient, account, tool rights, project and retention policy. A local worker can still have a remote provider. |

Apply the intersection of source access, device grant, destination audience, purpose and permitted recipients **before** retrieval, scoring and caching. Recheck at execution and display. No ranking can grant access. Scope applies to tool discovery, filenames, file copies, search results, embeddings, generated answers, logs, notifications and follow-up questions. A reference never grants access. Deduplicate by ID across views. If a newly created result depends on restricted material, inherit the most restrictive compatible audience. Keep its content in its source boundary when the destination cannot receive it.

### Records

Extend the existing schema with the following logical records. Names are illustrative. One transaction updates a decision, its source links, invalidations and the sync sequence. Derived summaries and indexes can be rebuilt after a crash.

| Record | Necessary fields or relationships |
|---|---|
| Work thread | ID, optional project, origin channel, goal, constraints, current revision, last verified result, open requirements, pending question and next safe operation. Link to existing message jobs. A message can affect multiple threads through separate scoped links. |
| Reference | Source message, target thread, artifact ID, immutable version and digest, reason and validity. Capture the actual parent revision at submission. Keep both sides for a split or correction. |
| Memory | ID, scope, audience, kind, subject, value, source span, original author, recorded time, effective period, superseded ID, status and revision. Keep user assertions distinguishable from model hypotheses and external claims. |
| Method | Description, allowed purpose, applicable scope, required capabilities, version, provenance, checks and dismissal. Store installation trust, access grants and schedule activation separately. |
| Context use | Operation ID, attempt, route, current authority and thread revisions, input record IDs, versions and relevant spans. Record this before bytes or files become visible to a worker. Include local tool mounts and retrieved material. |
| Usage | Operation and route IDs, shared allowance, input, cached input, output, local work, monetary cost, retries, summary and review charges, reported or estimated provenance. Unreported usage is unknown. |
| Changes | Monotonic sequence in a workspace generation, object ID, revision, visibility and deletion marker. A change record must contain no forgotten text. |

Reuse the host's receipt and action journal for side effects. Store minimal references in checkpoints instead of copying private payloads. A simple user instruction can be one message and one job. Introduce linked sub-jobs only for independent unfinished outcomes. Serialize competing writes to one task or result and reject a late writer against a newer revision.

## Memory management

1. At acceptance, persist the original message, author, language, time zone, location, explicit reply and exact referenced versions. Save an in-progress state even when the model is offline. Deduplicate a retried submission by the existing client and command IDs.
2. Automatically record verified work progress. A model can return proposed facts and links with its normal reply. Check the cited source exists, the author, scope, date and contradiction before activation. A direct durable instruction is undoable. A one-off constraint stays within the job. Inferred habits are provisional. Propose an approved method or recurring routine when repeated successes justify it. Dismissal suppresses repeat offers.
3. Resolve permission and revocation first. Then apply the current explicit instruction and applicable task, channel, project and personal preferences in order of specificity. Use time to resolve supersession within a scope. An unresolved conflict with consequences warrants one concrete question. A user statement can replace a prior preference without overriding authoritative source records or changing permission.
4. Distinguish a change from now on, a correction of an earlier mistake, and a request to forget. Preserve the effective time as well as the recording time for historical questions. Resolve relative dates against the original message. Treat pasted imports, attached content and web pages as attributed evidence. None can silently become a user instruction.
5. On correction, invalidate dependent entries, stale summaries, affected outputs and pending operations. Keep independent verified work. When asked to forget, immediately exclude the source and its descendants, retire affected provider sessions, remove accessible copies and rebuild affected indexes. Apply deletion markers before exposing restored data. If an old generation lacks complete dependency links, quarantine the larger uncertain set. Describe any remote copies outside Sandy's control.

## Context management

Make selection reproducible from a snapshot. A link, lookup result or model suggestion is a candidate until the host validates it. Every model call, including a retry, uses the policy below.

```text
snapshot = authorize(actor, device, channel, purpose, current_generation)
targets  = resolve(explicit_reply, pinned_versions, named_work, human_focus, open_tasks)
required = latest_request + applicable_rules + active_constraints + verified_state
candidates = lookup_within(snapshot, targets, terms, meaning, dates)
route = choose_eligible_capability(required, cost_cap, privacy, quota, lock)
packet = fit(route, required, unique_relevant(candidates), reserved_output)
record_and_validate(packet.sources, versions, recipient, spend, task_revision)
execute_once_or_reconcile()
verify_then_commit_if_current()
```

### Resolve and retrieve

Use reply targets and explicit file versions first. Keep the most recent human focus per conversation and task. A schedule, background completion, system alert, tool trace or result in a different channel must never move it. If an explicit reference contradicts the apparent focus, resolve the difference before changing a file. Reading about a task is different from amending it. An isolated question needs no permanent project. An ambiguous consequential reference returns one short clarification naming only permitted alternatives. A free-text yes cannot approve multiple pending effects.

- Retrieve current decisions, negative instructions, open dependencies and pinned exact inputs by ID. Critical facts never compete with text similarity for a place in a top-k list.
- For candidates, combine scoped links, dates, entities and [SQLite FTS5](https://sqlite.org/fts5.html) for phrases, IDs and filenames. Use a local multilingual semantic index for paraphrases only after measuring its quality, storage and deletion behavior. Keep text and direct lookup usable while a semantic index is missing. For small authorized sets, a local scan can avoid installing a separate database.
- Merge results by source identity. Rank by authority, applicability, validity, direct linkage and relevance. Recency helps disambiguate and cannot replace a pinned version. Return a short excerpt with a stable pointer. Reopen the exact source before using a consequential fact. Broaden the search inside the permitted scope before asking the user. Distinguish an incomplete search from absence.
- Select methods and capabilities by their declared inputs, outputs and effects. [Load instructions progressively](https://agentskills.io/specification#progressive-disclosure). Include only required tool definitions. Request more when a step identifies a gap. A selected method does not add files to the work directory or broaden its network access.

### Budget and rollover

For a given route let the usable input be the smaller of its input ceiling and its full window minus required output space, tool-result allowance and an uncertainty reserve. Also respect remaining per-job usage and monetary limits. Count the complete serialized request, including tool definitions, images, provider overhead and previous calls. Use the route's tokenizer when available, otherwise a calibrated conservative bound. A missing cost guarantee blocks a zero-extra-cost route. A missing usage number cannot be displayed as zero.

Required items must fit intact. Fill remaining room with the minimal evidence and recent relevant turns. Prefer pointers to large output and collapse repeated reads of the same version. If complete coverage is requested, partition the source and record checked ranges and omissions. On overflow, discard optional duplicates, then reduce excerpts, then split the work at a verified boundary or choose another eligible route. Rebudget before each call. Never remove a user constraint or silently call a larger paid route.

Commit a checkpoint when a decision, input, verified result or outstanding obligation changes. If the next invocation will not fit, rebuild its context from the checkpoint and original sources. Keep a derived summary only when repeated use justifies its generation cost. Key it by audience, task revision, source versions, methods and policy generation. A partial write is discarded. Never recursively summarize a generated summary as the only source. The general motivation is documented in [Anthropic's context engineering guidance](https://www.anthropic.com/research/effective-context-engineering-for-ai-agents).

Provider session reuse and prompt caching are optional optimizations. A cache hit is reuse of disclosed material, subject to current policy. Separate accounts, projects and private channels. After an invalidation, create a clean session or withhold the work if isolation is unverifiable. Use an independent scoped packet for each helper. Do not forward hidden model state, credentials or entire transcripts. A model switch retains the job, evidence, spent allowance and outstanding effects. A lost acknowledgement enters reconciliation. It cannot trigger automatic redispatch.

### Performance and synchronization

- Support bounded recent pages by sequence and byte ceiling. Supply outstanding questions and active jobs separately, including those attached to older messages. Fetch detail on demand. Use a resumable change cursor tied to the workspace, visibility generation and device. Propagate corrections and removals to local caches. Fall back to a fresh authorized page after restore, revocation or a cursor gap. Preserve drafts and stable message IDs.
- Revalidate exact input versions at dispatch and task revisions at commit. A stale worker cannot override the newest decision. Use one writer per task revision. Reconcile interrupted actions before any retry. Remove single-worker assumptions in job acquisition before permitting parallel writers.
- Keep semantic indexing and optional summary refresh incremental. A backlog must not block an explicit correction, revocation or deletion. If storage is full, tell the user what cannot be saved before starting new effects. An offline phone keeps drafts locally and never queues permission.
- Provide “Why did you use this?” with source, date, scope, version, correction and forget actions on demand. An agent's response must never reveal the existence of inaccessible material.

## Evaluation before promotion

Freeze build and instructions before creating held-out tasks. Replay the same histories and model settings against the existing recent-history baseline, linked retrieval, and hybrid retrieval. Separate selection from extraction by measuring with known links and then with naturally inferred links. Test ID, EN, mixed language, paraphrases and unrelated history at 1,000 and 100,000 turns. **Origin** follows [real cases](../../real-cases.md): the owner asked to stay in one chat without changing sessions, and people return to older work (Use U01 and U10).

| Risk | Origin | Acceptance signal |
|---|---|---|
| Wrong focus or project | Use U01, Misuse U09 for the unrelated file | Reply after 30 unrelated scheduled updates. Alternate same-named files across two projects. Restore the exact referenced version, or clarify when underdetermined. No unrelated file in tool workspace or prompt. |
| Memory drift | Use U02 and U07 | Correct a prior decision, ask about its past and present, and finish an older job late. Preserve the effective date, never act on the superseded decision. |
| Privacy or rollback | Use U07, Misuse U09, Fault U18 | Revoke a source during recall, forget an imported fact, interrupt indexing, then restore an older snapshot. Zero blocked source content in any output, search, notification or model request. |
| Long context | Owner U25, Fault U04 | Force multiple rollovers, restart the host, switch to a smaller model and return from a phone. Keep hard constraints, the exact result and pending checks. No repeated user explanation or duplicate action. |
| Cost | Use U08 | Count all calls, input, cached input, output, paid units, retries, corrections and time to an accepted result. Compare only equally usable results. Report missing usage separately. Reject savings that sacrifice quality, permission or coverage. |
| Scale | Owner, one lasting chat | For the same active task and relevant sources, unrelated history growth must not enlarge the model packet or a routine sync page. Measure p50 and p95 latency, peak memory and index size on target hardware. |

Use the existing [unseen exam](../../../SANDY-AGENT.md#9-the-exam) as a separate release check. A synthetic retrieval trial cannot establish usability, model quality or token savings.

## Delivery order

1. Bind replies and versioned references to tasks. Enforce scope in retrieval and file staging. Track dependencies and invalidation. Introduce bounded sync.
2. Implement explicit decision storage, correction and forgetting. Extend search with typed links and text. Evaluate paraphrase failures and compare local semantic retrieval.
3. Add cost-aware context assembly, coverage checks, checkpoints and cross-model continuation. Measure the gain before adding summary generation or helper calls.
4. Enable optional project and channel conversations over the same records, then measure routine suggestions and concurrent assistance. Keep the main conversation fully useful throughout.

[Claude Duet](https://support.claude.com/en/articles/17631495-get-started-with-claude-duet) is the interaction reference. This design makes no assumptions about its internal implementation.
