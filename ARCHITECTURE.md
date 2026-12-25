# Sandy Agent architecture

**Implementation design for Rust and Flutter · 23 December 2026 · The [current handoff](CONTEXT.txt) names what is built**

Sandy is a personal AI agent. A person describes a result. Sandy plans and performs the technical steps, checks the work and returns the result within that person's permissions. Start free on a supported computer and let a paired phone direct the same agent over mobile data. For overnight operation, the user can choose a private Linux server. The [same chat composer](docs/chat-composer.md) works with either host. A contributor should be able to improve one tool, integration, translation or view without changing how the rest of the agent operates.

**Owner decision.** Build a small independent host while [comparing existing alternatives](reports/m0-reassessment.md#what-would-justify-building-independently). Use what works from established libraries. Test the first usable slice early. Keep changes reversible as feedback comes in.

**Runtime.** A Rust host runs the agent on a computer or a private Linux server. One Flutter app presents the conversation on desktop, Android and iOS. A person can close a window, reconnect from a phone and see the same checked file. The host owns the workspace, so a client disconnect never doubles as a Stop request. Sleeping hardware cannot serve a phone. Use the optional server for continuous operation.

Read the [product scenarios](SANDY-AGENT.md), [foundation evidence](reports/foundation-evaluation.md), [delivery sequence](docs/superpowers/plans/2026-12-23-sandy-agent.md) and [contributor guide](CONTRIBUTING.md) alongside this document. Rust for desktop and server execution and Flutter for mobile are owner decisions. Reusing Flutter for desktop presentation is an engineering choice. Reconsider that view alone if measured editing or accessibility failures cannot be resolved.

## 1. What the first slice proves

Start with a draft-only task that produces a file from a selected source. For the [bakery example](SANDY-AGENT.md#a-first-task-worth-delegating), read one approved price list, interpret the requested change, generate a separate PDF and verify the rendered contents against the source and the instruction. Give the person the checked file. Keep the original untouched. If a check fails, preserve the work and explain what is still wrong.

Use the existing worker, file and result boundaries. A candidate model can propose the intended change. A local tool performs exact calculations and formatting. Core checks access, source versions and evidence. An optional connected agent can replace the planning step without changing the user's conversation, approval rules or source access. Keep provider setup, execution details and recovery out of the ordinary request.

**Order of proof.** Start with scripted failures as well as successes. Use fresh English and Indonesian tasks to evaluate a real model before committing to the package. Verify the packaged application offline, then open the checked revision on a real phone over mobile data. Local inference should need no cloud AI account. Remote control requires a reachable host. Check transfer to a second kind of task with new supplier quotes. The separate launch scenario exercises continuity after session loss. The [server installation](docs/self-hosting.md) has its own evidence track. Live delivery stays outside both.

**Implementation references.** Use [the command rules](docs/superpowers/plans/2026-12-23-sandy-agent-m1.md#shared-command-rules) from the first working host. After T01, [model screening](docs/superpowers/plans/2026-12-23-sandy-agent-m2.md#t08a-establish-feasibility-before-spending-on-packaging) and [transport assessment](docs/superpowers/plans/2026-12-23-sandy-agent-m2.md#t10a-decide-whether-a-route-is-viable) can run in isolated environments. Keep these experiments out of the M1 application. Integrated desktop and phone checks require the permission and recovery evidence in the [task index](docs/superpowers/plans/2026-12-23-sandy-agent.md#task-index).

### The shape of the system

    Flutter desktop                  Flutter on a paired phone or computer
           |                                |
     Private local socket                  Paired encrypted channel
           |                                |
           +----- validated commands and scoped queries -----+
                                                            |
                          One Rust host on the computer or Linux server
                                   |          |             |
                              Work rules   Access rules   Use cases
                                   |          |             |
                                   +---- one commit path ---+
                                               |
                              SQLite state and immutable result files
                                               |
                               durable requests for permitted work
                                               |
                                 Core checks just before dispatch
                                    /                     \
                       Restricted worker             Service adapter
                      proposal and evidence          receipt or uncertainty

Only Core can accept an answer, make a result current, authorize an effect or change a budget. The worker cannot write the database. Both clients submit the same commands. AI helps interpret, plan, draft and critique. Deterministic rules apply decisions and determine what can be claimed. A process boundary enables isolation only with actual credential, file, tool and network restrictions.

## 2. Decisions and their costs

| Choice | Why start here | What would change the choice |
|---|---|---|
| Independent MIT Core, existing workers | One component can own task state, permission, cost limits, file verification and recovery across devices. | Reconsider if a supported integration delivers the same outcomes with less effort. See the [decision matrix](reports/foundation-evaluation.md). |
| Modular monolith in one repository | A single correction can atomically update a decision, membership and pending work. One release keeps compatible versions together. | Split a process for trust, a measured resource problem or an independently shipped platform. Enable a host change only after verified handover. |
| One [Cargo workspace](https://doc.rust-lang.org/cargo/reference/workspaces.html) and two Rust crates | `sandy-core` owns rules. `sandy-host` owns OS access and wires them to real storage and workers. Run the same binary without a display. | Add another crate when it removes a demonstrated dependency, build or isolation problem. A separate crate alone cannot confine untrusted code. |
| One [Flutter app](https://docs.flutter.dev/platform-integration/desktop) with adaptive desktop and phone views | Share the editor, draft format, translations, command mapping and accessibility tests. Use native pickers, sharing, secure storage and notifications at the edges. | Compare another editor only for a measured gap. Test the real keyboards and screen readers before claiming parity. |
| A private local connection and a separate paired connection | Both carry the same commands. The UI can reconnect without embedding the agent or opening an HTTP port. | Test a local [Unix socket](https://doc.rust-lang.org/std/os/unix/net/struct.UnixListener.html) with [Dart](https://api.dart.dev/dart-io/InternetAddressType/unix-constant.html) on macOS first. Add a platform-specific adapter only for a supported target that needs one. |
| [SQLite](https://www.sqlite.org/lang_transaction.html) through one [rusqlite](https://docs.rs/rusqlite/latest/rusqlite/) adapter, with immutable files | A single transaction can change a decision, its affected work and a receipt. Start with literal search. | Add [FTS5](https://www.sqlite.org/fts5.html) only if representative search fails. Keep the live database and its journal on one host. |
| Typed request and response messages with a resumable change feed | Local IPC and a paired device can share validation, conflict handling and evidence. | Introduce an external public SDK only after independent implementations demonstrate stable requirements. |

Pin tested toolchains and commit `Cargo.lock` at T01 and `app/pubspec.lock` at T02. Recheck library terms, native binaries, bundled model weights and fonts before distribution. Start with standard Rust, [Serde](https://docs.rs/serde/latest/serde/) and JSON. Use ordinary Flutter state and generated localizations. Add a runtime, queue, index or service only in response to a demonstrated need. No broker, cloud account, mandatory vector store, public plugin SDK or hosted backend is required to make the first PDF.

### Host lifetime

- **T01 and T03.** Run `sandy-host serve` in an isolated workspace. One process owns the OS lock for its lifetime. Acquire the lock before creating the socket or touching stale endpoints. A losing launch connects to the authenticated owner or reports a safe conflict. A newer program replaces an older one, never the reverse, and the workspace must be owned by this user and closed to other writers. Closing a connection only releases that session. A one-shot `--smoke` run uses private temporary state and exits.
- **T06 and T08b.** The desktop opens the existing private endpoint first and can start the bundled host once if absent. Use a private per-user runtime directory and verify local ownership in both directions through OS identities and a protected session binding. File names, process IDs and the first connecting client cannot establish ownership. Keep the worker outside this directory. Test the packaged app and its entitlements. Do not silently fall back to a public or unauthenticated port.
- **The macOS app runs outside App Sandbox.** Measured on 2026-12-25 on macOS: a process inside App Sandbox cannot apply a second confinement (`sandbox-exec: sandbox_apply: Operation not permitted`), so the T08b worker could not be locked in, while outside it that works. The app and `sandy-host` therefore carry no sandbox entitlement, and the worker gets its own strict confinement in T08b.
- **Close, quit and restart.** Closing the window keeps authorized work available while the host is running. An explicit host shutdown stops new starts, checkpoints running work, preserves uncertain actions and exits cleanly. Offer background and login operation only with the owner's choice. On version mismatch, negotiate compatibility before any write. Drain incompatible work safely before replacing the binary. A server uses its own service manager, never a desktop login.
- **T10.** Reuse the command handler through the paired device channel. A remote client neither launches a second host nor opens the workspace database. Treat a lost connection as an unknown response. Look up the original receipt before resubmitting. For an offline phone show last contact and pending edits. A pending Stop is distinct from a confirmed stop.

### Build only the part in use

| Stage | First change that earns its place | Leave out until needed |
|---|---|---|
| T01–T03 | Open General, preserve a draft and accept one message once across restart. | AI runtime, remote transport, background installation and a general job scheduler. |
| T04–T06 | One work revision, one attempted edit and an independently checked file. A scripted interpreter makes errors reproducible. | General workflow language, automatic downloads and real external effects. |
| T07–T11 | Apply access rules, recover safely, run a local model, pair one phone and prove isolated setup separately. | A second host for the same workspace and any dependency on an online AI account. |
| T12–T17 | Validate another job, bound service usage, find and reuse tools, schedule drafts and simulate delivery. | Automatic provider escalation, paid fallback and actual delivery. |
| T18–T21 | Check languages, devices, upgrades, contributor effort and readiness by capability. | Publishing or enabling an unverified route. |

## 3. Repository map and dependency rules

Create each area at first use. Start with `crates/core/src/lib.rs`, `crates/host/src/main.rs` and the first contract fixtures. These are ownership boundaries, not a request to scaffold all modules. A module can stay in a single file until splitting makes it easier to test or review.

| Proposed path | Owns | Allowed dependencies |
|---|---|---|
| `crates/core/src/protocol` | Public request, response, change and refusal types with version rules. | Rust data types and serialization only. |
| `crates/core/src/work` | Outcomes, directions, decisions, exceptions, versions, acceptance and review rules. | Pure Rust. Pass time and identifiers as inputs. |
| `crates/core/src/policy` | Access, spending, revocation, approval and dispatch decisions. | Only data and rules. No provider code. |
| `crates/core/src/use_cases` | Apply a user action to the latest authorized state and describe changes and pending work. | Protocol, work, policy and any small local port needed by that use case. |
| `crates/core/src/ports` | Narrow interfaces introduced only when a use case needs an external dependency. | Core types. Prefer a value or function argument when sufficient. |
| `crates/host/src/store` and `files` | SQLite transactions, ordered migrations, snapshots, staged files and cleanup. | Core types, database and OS APIs. A transaction applies the checked change set without duplicating the rule. |
| `crates/host/src/providers`, `tools` and `delivery` | Provider mapping, confined workers, document checks, installation and receipt lookup. | Core contracts and the relevant integration only. Workers have no database handle. |
| `crates/host/src` and `link` | Binary entry, composition, session authentication, local and paired transports, lock, lifecycle and dispatch. | The only place that wires concrete adapters to Core. No Flutter dependency. |
| `packaging/server` | Optional Docker image and Linux service for the same host release. | Consume a pinned build. No independent scheduler, AI routing or business rules. |
| `app/lib` | Flutter views, composer, drafts, typed client, synchronization, platform adapters and `l10n` catalogs. | The protocol and platform APIs. No direct database, model or tool access. |
| `protocol/fixtures` and `tests/fixtures` | Wire examples shared by Rust and Dart, then synthetic task inputs and expected outputs. | Data only. No production credentials, private files or test accounts. |
| `crates/host/tests`, `app/test`, `app/integration_test` | Cross-boundary Rust tests and `common` helpers, Dart unit and widget tests, real client journeys. | Test-only dependencies. Keep pure Rust unit tests next to rules. |

Within each feature, keep a rule and its unit test together. Expose a small documented entry point. Keep raw SQL in the storage adapter, provider SDK types in their respective adapter and UI copy in the locale catalogs. No catch-all shared module, generic workflow engine, service locator or global writable state. Build one additional adapter before generalizing its interface.

**Enforcement.** Cargo should show one internal edge, `sandy-host` → `sandy-core`. Keep the Core dependency list small and inspect changes to it. Use Rust module privacy, Dart analysis and fixture tests before adding a specialized dependency checker. New protocols, migrations and lockfiles have one writer at a time. An adapter must pass the same behavior tests without importing another adapter or changing a rule.

## 4. The minimum durable model

A user works with messages, results and decisions. Internal records below exist to keep those three trustworthy. Add the rows for a capability when that capability is introduced.

| Record | Identity and fields | Rule it protects |
|---|---|---|
| Channel, message | Stable channel ID, allowed sources, message ID, author, time, reply target and referenced versions | General is a conversation and permitted view. Ordinary chat can end without creating work. |
| Input selection and attachment | Message part ID, ordinal, kind, scoped reference, version, digest when applicable, coverage and recipient | The submitted snapshot preserves explicit choices. Temporary uploads grant no authority. Missing bytes cannot pass as a complete input. |
| Workspace owner | Workspace ID, host ID, ownership generation, activation state and latest verified handover reference when applicable | One active writer and scheduler. Restoring a snapshot cannot grant authority to another host. |
| Work | Outcome ID, owning channel, acceptance criteria, state, priority, deadline, current direction revision, checkpoint | A goal survives new sessions, provider replacement and restarts. |
| Decision and membership | Decision ID and revision, question, source, authorized actor, typed value, linked outcome IDs, effective revision range and explicit exceptions | Equal values do not create a link. A detached outcome stays detached until an authorized new decision reconnects it. |
| Direction and input | Immutable work revision, relevant decision revisions, selected source versions, precision, constraints and dependency purpose | A worker proves which inputs it used. A change in another project alone cannot invalidate everything. |
| Attempt | Attempt ID, work ID, pinned inputs, lease generation, worker, actual model and service when known, access and billing mode, checkpoint, usage reservation and result | A delayed or superseded attempt cannot publish as current. A replacement is accountable for its own access and cost. Never store credentials here. |
| Result and evidence | Outcome ID and version, artifact reference, provenance, checks, failed or missing checks, current pointer and status | A usable comparison can still be incomplete for choosing a contractor. A source claim can be checked. |
| Device and grant | Device identity and generation, actor, channel, source, service, capability, scope, expiry and revocation version | Reading a summary, changing a date, exporting data and sending are distinct. |
| Tool selection and installation | Work revision, operation, host, reviewed package and dependency digests, approval, state, test evidence and revocation | A valid installation can be reused on its host. Each job checks input rights separately. Removing a tool preserves completed output. |
| Command receipt and change | Stable command ID, principal, authority generation, normalized request fingerprint, outcome references and sequence | A reconnect does not apply the same command twice. Replay must recheck current read access. |
| Budget and reservation | Root request, branch, service, allocation, actuals, certainty and settlement status | Concurrent branches share the limit. Tokens, subscription quota and extra money remain separate. |
| Approval, action and attempt receipt | Exact reviewed content and destinations, owner, expiry, action family, action ID, attempt ID, provider reference and evidence | An approved action may still be unsent or uncertain. A new version cannot inherit permission. |
| Memory, deletion and routine | Origin, layers derived from it, scope, confidence, deletion marker, procedure revision, zone, missed-run rule and occurrence ID | A summary inherits source restrictions. Restoring or changing a clock must not revive revoked work. |

Use opaque identifiers. Never use translated text, a channel name, title, date or provider conversation ID as a key. Persist a calendar month without a day, a date without a time and a timestamp without losing its named scheduling zone. Keep the source of the year explicit. For the fixtures below use 2027. Resolve a missing year before an irreversible action.

**Storage constraints.** Enforce one successful answer per decision revision, one current result pointer per outcome, one receipt per authority, actor and command ID, one consumption per approval, one active lease generation per attempt and one occurrence per routine and scheduled slot. Use unique constraints, foreign keys and conditional writes inside the same transaction as the state change. A later correction creates a new revision and preserves history. Prefer current rows with a compact audit history over rebuilding state from a complete event log.

## 5. Commands, queries and synchronization

Define wire types in `sandy-core` and decode only the required client fields in Dart. Keep provider and database formats private. Use shared valid and rejected examples in `protocol/fixtures/` for both suites. [Reject unexpected input fields](https://serde.rs/container-attrs.html) on closed write types, including attempts to supply an actor. Preserve forward-compatible informational reads. Avoid flattening a structure that must reject unknown fields.

**Initial exchange.** One UTF-8 JSON object per line on the local control channel. Start with one outstanding request per connection, a 64 KiB provisional frame cap before buffering and a bounded read deadline. Handle split characters, combined frames, invalid input, a closed peer and an oversized line. Close a desynchronized connection. Keep diagnostics out of the channel. A longer text or file uses a separate scoped transfer. While streaming, keep control and cancellation responsive. Reuse the same payloads over a message transport without requiring newline framing there.

| T01 example | Expected wire value |
|---|---|
| Read | `{"protocol":{"major":1,"minor":0},"operation":"GetOverview","viewRef":"general"}` |
| Fresh reply | `{"status":"ok","protocol":{"major":1,"minor":0},"view":{"viewRef":"general","revision":"0","results":[],"questions":[],"work":[]}}` |
| Request that claims an actor | `{"status":"refused","protocol":{"major":1,"minor":0},"code":"invalid_request"}` |
| Unsupported major on a write | `{"status":"refused","protocol":{"major":1,"minor":0},"code":"upgrade_required"}` |

T01 exposes the read and safe refusals only. T03 introduces the first accepted write. Treat IDs, revisions and cursors as opaque strings. Carry ordered text and reference parts across the boundary. Keep Dart's selection offsets inside the editor so emoji and non-Latin text cannot shift references in Rust. Test round trips and refusals in both languages. A user initiating a job does not hold a connection open until completion. Commit a receipt, then query the work by reference.

| Interaction | Request | Reply or durable effect |
|---|---|---|
| `SubmitMessage` | Stable command and message IDs, channel, ordered text, formatting marks and reference parts, optional reply or branch, output language, route and delivery timing | Revalidate the frozen snapshot. Store one message and any accepted work or queued intent. Return their references or a scoped clarification. |
| `GetComposerOptions` | Channel, device scope, capability version and permitted source | Filter by access before caching. Search locally as the user types. A choice identifies an action, skill or input version. |
| `InstallCapability` | Core-issued preview reference, task revision and decision on an exact component set for one host | Return the decision receipt. Track download, sample check and activation separately. Neither approval nor installation marks the task complete. |
| `StageAttachment` | Consented host, draft and item IDs, content length and expected digest | Return a scoped, expiring transfer reference. Transfer bytes separately with bounded, resumable writes. Verify and finalize before submission. |
| `GetHostStatus` | Paired device and workspace | Return host identity, authority generation, eligible operations, last accepted sequence and scoped blockers. The client derives reachability from contact time. |
| `AnswerDecision` | Decision ID, expected revision, visible scope reference, typed answer, included outcomes and explicit exceptions | One receipt listing applied and held references that the caller may see, or no change and a conflict. |
| `ReviseDirection` | Current direction reference, expected revision, proposed change and intended scope | New revision, affected outcomes and safe next work. |
| `ControlWork` | Work ID, expected revision and pause, resume or stop | Acknowledged control state plus separately identified effects already started. |
| `ApproveAction` | Single-use preview reference, action revision, exact reviewed intent reference, expiry and required user verification | Accepted, declined, stale, expired or blocked. Acceptance queues an action. It makes no claim of delivery. |
| `GetReceipt` and `GetOverview` | Original command ID or an allowed view and cursor | Current authorized evidence or an explicit need to refresh. Reading never starts a send. |
| `GetChanges` | Device-bound opaque cursor and negotiated protocol version | Authorized changes and a new cursor, or a fresh scoped snapshot when stale. |

Every write also includes the protocol major, command ID generated before submission, target version when applicable and current authority generation. The host establishes the actor and device from the authenticated session. Reject attempts to assert a role in a payload. A preview is issued by Core and names the real scope and version. A restricted view cannot approve a broader hidden change.

**Processing order**

1. Authenticate, check current device generation and access, validate the schema and canonicalize typed values. Reject unknown consequential fields. Retain original approved content bytes.
2. In a short write transaction check the command receipt first. Identical authorized retries receive the existing reference, even if its original revision is now old. A different body under the same ID is a conflict. Redact or deny prior references when access has changed.
3. For a new command, compare the expected revision and membership, relevant grants, expiry, budget and state. Reject stale or incomplete scope as a whole. Return a permitted difference and a chance to reissue deliberately. A stale reply must never be silently applied to the latest version.
4. Commit changed records, receipt, necessary pending work and a change marker together. Acknowledge only after commit. No AI call, network operation or large file copy belongs inside this transaction.
5. Refresh the view. On acknowledgment loss, query the original ID. If no accepted request can be established, ask for a fresh preview for sensitive work. Preserve a draft without replaying approval.

Keep command receipts through the accepted replay window. Beyond it invalidate that device cursor and require a fresh snapshot. Never execute an expired duplicate as new. Preserve action identity and unresolved attempts across ordinary history cleanup. Keep receipts minimal enough to remove personal content while still preventing duplicate actions.

**Compatibility.** Start at protocol 1.0. Negotiate major, minor, feature flags and the minimum supported client. Minor changes add optional read fields. Older clients ignore unknown informational fields. Unknown control states disable the action. Changes to consent, recipient meaning, existing field types or required fields need an explicit version transition. Test the previous supported minor against the current host and the current client against that host version. Reject incompatible writes before dispatch, keep local drafts and explain the upgrade. Keep protocol, storage schema, catalog and app release versions independent.

**Recovery of views.** A device receives only permitted changes. Cursors are opaque and bound to the view, device, principal and authority generation. Exclude global counts, gaps and hidden channel names. Apply permission changes before resuming a feed. If data is missing or an authorization boundary changes, discard the affected cached projection and request a fresh snapshot. Use a generic notification as a wake-up hint. A missing push must never erase a decision.

**Changing a channel.** A move request identifies the selected messages and their source and destination revisions. Preview the selection and check both scopes. Commit the move once or preserve the original on conflict. A move cannot silently add readers, broaden model access or transfer an action grant. Preserve the user’s draft and position. Resolve links to the origin only for viewers who can still read it. Renaming and archiving use the stable channel ID. Archiving asks separately about pausing routines.

### Chat input and submission

Keep [editing](docs/chat-composer.md) independent of streaming, model inference, previews and transfers. The platform editor owns native composition, accessibility and selection. Shared client logic normalizes deliberate selections, undo groups, draft recovery and the ordered request. Preserve user text verbatim. Convert clipboard formatting into a small set of safe marks and links. Discard executable markup, remote embeds and hidden content. Round-trip a collapsed paste without changing its original text. Keep optional suggestions outside the draft until accepted. A slash command or mention becomes structured only on explicit selection. Never interpret pasted text, filenames or a provider response as a grant.

Store unsubmitted drafts in protected device storage scoped to the user, workspace, conversation and reply. Bind temporary uploads to a single owner, destination and expiry. Clean up discarded items. Stream large files outside IPC control messages and database transactions. Verify size, bytes and version. An isolated reader returns supported coverage and provenance. Unknown formats can remain opaque. Allow bounded local previews only through a trusted reader. Prevent automatic execution, external lookups or model disclosure.

Freeze the exact user intent before the submission starts. If attached bytes are still in transit, keep that request pending locally. File transfers and request acceptance have separate receipts. Link verified inputs to the message atomically. Preserve typing in a successor draft while reconciling the original. A queued message holds a target, revision and independent queue entry ID. Edits, removal and reordering use conditional writes until dispatch claims it. Recheck scope before execution. **Steer now** uses `ReviseDirection` and **Stop** uses `ControlWork`. A late queued edit must report what already started. Branches and regenerated answers never inherit external approval.

## 6. A decision through two changes

The following is a design walkthrough. It does not report an executed Sandy test. Combined messages below are for an owner view permitted to see all named channels, reasons and effects. Store alone sees only its own date. A device with narrower access never sees Book's existence, exception or printing constraint.

| Event | One authoritative change | Visible effect |
|---|---|---|
| Three projects explicitly share launch decision D1. Home has no link. | Link Store, App and Book with permission to share only the date. Independent dates that happen to match stay unlinked. | One question. No customer list, source code or print price crosses channels. |
| Phone answers D1 with February 26 except Book in April. | Close D1 with one accepted answer. Create D2 for Store and App, close Book's membership, record the exclusion and create a separate month-only Book decision B1. Advance affected directions and invalidate stale previews in the same commit. | “Store and App use February 26. Book moves to April. Printing no longer constrains the others. No printing day has been chosen.” |
| Desktop answers D1 later. | A replay of the same command reads its receipt. A competing answer receives a stale conflict. | Show the current decision and offer to change it deliberately. |
| A late print schedule, old cover and manuscript arrive. | Hold the obsolete schedule. Keep the cover if its inputs remain valid. Recheck language tied to the promotion before accepting the manuscript. | Identify what stayed, what needs work and why. |
| Provider sessions disappear. The user requests March 5. | Use current D2 membership and source revisions. Advance to D3 for Store and App only. Leave B1 and Home unchanged. | One update and a new draft. No send permission. |
| A provider may have accepted announcement v3 before an outage. | Track the uncertain v3 attempt separately from D3. Keep v4 as a draft and hold overlap until evidence or a separately approved correction. | “The previous announcement may have gone out. I haven't sent another.” |

**Impact rule.** Start with exact recorded references to a decision, input or requirement. Classify an output as unaffected, invalidated or uncertain. Reuse unaffected evidence, schedule only invalidated parts, and hold uncertain parts for a focused check. An AI can flag missing relationships for inspection. It cannot authorize sharing or decide that an uncertain artifact is safe. Keep the relation between Book and the shared launch in history without reviving its membership. Track false holds as well as failures to stop stale work.

**Scope safety.** If a hidden channel is involved, an unprivileged request must look the same as one for an unavailable target. To avoid exposing even the existence of a hidden dependency, offer an action only through a scoped authority covering its full visible effect. Separate groups with conflicting sharing boundaries. Never disclose a hidden count or ask the user to approve unseen work. Use opaque per-view versions, invalidate only affected projections and keep explanations in their permitted channel. Test two otherwise equal worlds with different hidden membership, including stale replies and conflict codes. Do not expose a global revision counter.

## 7. Execution, results and external effects

### Work and checkpoints

A work item moves from queued to running, then to waiting, paused, interrupted, needs review, complete or stopped. A manual pause is durable. The worker releases its slot while waiting. Keep bounded concurrency, reserve capacity for interactive requests and avoid starving older work. A worker leases one attempt with an expiry and generation. Only a current generation can propose a current result. Expired local analysis can be rescheduled after validation. An expired external attempt requires reconciliation.

Workers get selected inputs, target revision, permitted operations, budget and a deadline. Use separate staging directories. Recheck current versions and grants before accepting their proposals. If a user edited the source, retain both versions and show the conflict. Do not apply an edit to the user's original unless the adapter can protect against a change between verification and replacement. Offer an exported copy when conditional replacement is unavailable.

**What counts as a correct result.** Check the permitted source version and the user's latest instruction independently of the proposed edit. For the menu, identify the intended row, derive the requested price, open the generated PDF and compare every row and the page count. Verify that the original is intact. For quotes, compute whole packs and delivery from the authorized figures. If the target or a decisive amount is ambiguous, ask one focused question. A self-consistent wrong proposal, an absent file or a successful process exit without evidence cannot pass. Bind the checks to the exact file revision opened on either device.

**Artifact consistency.** Write to a temporary file on the managed volume, finish and verify the bytes, then promote to a new immutable location before committing its metadata. Keep the current pointer and evidence in one transaction. A crash before commit can leave an unreferenced file. Collect it only after checking live work, backup references and a grace period. A missing or corrupt referenced file makes the result unavailable until verified recovery. Never silently point to an older file as current.

### Auto-Find the Right Tools

Keep [tool discovery](SANDY-AGENT.md#from-request-to-capability) inside the existing work and permission rules. The lead describes required operations. Core matches the host inventory and asks a catalog adapter about gaps. The adapter returns candidate facts and provenance. Only Core can select an eligible combination, request installation approval or report a gap. Use generic operation names in permitted lookups. No remote search while typing or on the bundled offline path.

Resolve the exact dependency set before showing the choice. Bind the preview to host, scope, versions, integrity records, access, cost and expiry. After approval, the host stages the set privately, verifies it, runs a confined sample and switches to the working version only if the decision is still current. A failed or interrupted setup leaves a trusted prior version or a disabled tool. Reconcile the original receipt before retrying. See [T08e](docs/superpowers/plans/2026-12-23-sandy-agent-m2.md#t08e-install-a-reviewed-test-package-in-isolation).

For an official sign-in, checkpoint the blocked step. On return verify the account, current grants, revision and budget. Resume once or keep the job paused. Run with selected material only, verify the delivered artifact and store the versions used. [T15a](docs/superpowers/plans/2026-12-23-sandy-agent-m3.md#t15a-find-set-up-and-use-the-right-tools) exercises this path across tools. A paired phone directs the active host. It never acquires a second installer or copies the owner's credentials.

### One route for every consequential action

All actions use a reviewed intent. No worker, reviewer, client, routine, shortcut or connector may bypass this route. Delivery tests use a fake service only. A real delivery service needs explicit approval and proof that its credentials and network access remain inside the approved adapter. For delivery, show the exact outgoing bytes in a readable preview with full destinations. Any translated explanation is labeled as a separate aid. Bind approval to the immutable original and its digest. A content edit, including translation, invalidates the preview.

| State | How it is entered | Allowed next step |
|---|---|---|
| Draft | A result is ready for review. | Edit or request an exact preview. |
| Awaiting approval | Core freezes the account, operation, recipients, body, attachments, amount, intent family, inputs, direction, scope and expiry. | Decline, expire, revise or approve this exact intent. |
| Queued | Core atomically consumes one approval and records one action with a stable ID. | Recheck or cancel before dispatch. |
| Dispatching | A single claimant atomically records a unique attempt after verifying the current grant, revisions, account, cost and absence of a conflicting effect. | Confirm the independent recovery record, then issue one bounded call with provider duplicate protection where available. Every automatic SDK retry must be disabled or proved safe. |
| Accepted by service | Evidence is tied to this exact attempt and destination. | Show the receipt. Do not imply human receipt or reading. |
| Confirmed no effect | The provider or an assured local check establishes that no effect occurred. | Explain the cause. Require a fresh preview and approval before a new send. |
| Unconfirmed | Timeout, crash after the claim, lost acknowledgment, insufficient evidence or ambiguous partial acceptance. | Query evidence only. No automatic resend. Keep the status visible with a next check or manual resolution path. |
| Canceled or superseded before dispatch | A pending action is invalidated before the dispatch claim. | Keep history. A new version needs a fresh preview. |

The dispatch claim is the local cutoff. Recheck any newly visible cancellation immediately before handing off. A cancellation or revocation after handoff cannot retract a remote call. Stop subsequent actions, retain evidence of this one and say what is uncertain. Late receipts update the original attempt even if its result was superseded. They never promote an old result or create a new action.

**Recovery record before handoff.** Start with independent deletion and revocation checkpoints for local restore in T09. Add dispatch entries only with the simulated action path in T17. An old backup can omit an accepted call. After committing the claim and before handing over any request, persist a minimal record in a protected, independently retained recovery journal outside the database restore set. Store account and operation references, action family, attempt ID, time, sequence and privacy-preserving audience references. Include no message body, address list or credentials. Bind each entry to the workspace generation. The journal can veto or quarantine work and cannot authorize it. If a write or recheck fails, do not dispatch. A crash in this gap creates a conservative hold. Regular startup must reconcile pending claims against both stores.

A replacement computer may lack the journal or a trustworthy latest checkpoint. Treat a missing interval, a rolled-back copy or unresolvable audience as unknown. Freeze affected accounts, or all sends when the set is unclear. Reconcile against authoritative provider records or separately preserved evidence. Where evidence remains unavailable, keep the route draft-only and show the gap. Never resolve uncertainty by restoring an older snapshot or simply checking a box. No separate cloud ledger is needed for the draft-only slice.

**Version overlap.** Tie a revision to its original communication and sending account. Compare actual recipients, including copies, with every unsettled attempt in that family. When membership is unresolved, such as a dynamic list, treat overlap as possible. Hold the entire new send on any overlap. Never trim recipients automatically. Keep unrelated communications independent. If partial acceptance is provable, show separately confirmed and unknown subsets. A correction is a new, self-contained action that explicitly acknowledges possible prior delivery and receives fresh permission. Record the link to the uncertain original without declaring it resolved. A user may close the reminder without converting uncertainty into proof.

**Recovery.** Local deduplication prevents competing local claims. It cannot guarantee a remote effect exactly once. After a crash, reconcile dispatching records by their stable reference without treating timeout, absence in a partial search or a local retry ID as proof. A route unable to support truthful recovery stays draft-only. See [OWASP transaction authorization](https://cheatsheetseries.owasp.org/cheatsheets/Transaction_Authorization_Cheat_Sheet.html). Adapters return typed observations rather than deciding success. Core classifies them, defaulting to unconfirmed. The Core team owns independent adapter tests that count actual requests at a fake endpoint after acceptance followed by disconnection. Rerun these on SDK and transport changes.

## 8. Providers, collaboration and cost

### One worker interface

Separate the way a model is reached from the work it may lead. Use the same worker interface for a local text model, an authorized online call and a signed-in agent. Keep the runtime, provider SDK and authentication details in their respective adapters. A normal chat request needs no persistent team of agents, separate router service or second model to plan it.

| Route | Test before offering it |
|---|---|
| Included local model | Package weights and runtime together under their own terms. Check integrity and run offline on a clean supported computer. Verify the actual request succeeds without downloads, accounts, telemetry or a background network request. |
| Optional local runtime | Confirm the selected model runs locally. An endpoint on the same computer could still forward requests. Reject remote inference when local-only is selected. |
| Anonymous online trial | Restrict to a one-time, previewed public text request. Disclose the destination, possible downstream processing, logging, retention and limits. Deny access to memory, tools, files and hidden context. Do not retry elsewhere. |
| Official signed-in agent | Verify the account, authorization method, plan, tool isolation and billing behavior. Leave login and account credentials with the official client. Refuse an unsafe execution mode even if sign-in succeeds. |
| Optional metered connection | Require a separate grant and a provable maximum across all attempts. Keep it disabled by default. |

Start with plain text. The adapter declares what it can accept and return, including language, context, tool and cancellation limits. Verify those claims with representative tasks. A small model may rewrite text while Core supplies a total computed by a local tool. If the model cannot supply a reliable structured proposal, limit it to drafts. It never has to format a privileged command correctly to keep a user safe.

The [offline model check](research_notes/m0/offline-checks.md#scorecard) exposed wrong rows and lost context in a standalone model. Use its public examples to test rejection and clarification. Evaluate new candidates on unseen tasks by language, version and hardware. Grade interpretation, tool results and the final artifact separately. Verify that routine work still succeeds with no connected service after quota exhaustion or a model update.

An eligible agent may lead interpretation, planning, execution in isolation and verification. It requests further assignments through Core. Bound inherited tools, history, hooks, plugins, subprocesses and network access before giving it project context. If that cannot be demonstrated, offer only a proven isolated operation or disable the route. See the [AI access study](reports/ai-access.md) for candidate integrations and open questions.

**Claims about actions.** Render authoritative amounts, permissions and action states from Core records. For questions about an order or send, compose the relevant sentence from a verified state and its evidence. Exclude unchecked model prose about the effect from that reply. A pending receipt must remain uncertain even when a model asserts delivery or failure. Keep an absent or mismatched receipt unresolved across restart and restore. Reconcile it against the exact attempt before deciding whether any retry is safe.

### Selecting and changing services

A service connection records its provider identity, authentication route, supported models, boundary of execution, evidence of costs, account entitlement and the time capabilities were checked. Two aliases of one service cannot count as independent providers. Record common model families when known and avoid claiming independent evidence merely because two tools gave the same answer.

Count a service once across models, accounts and gateway aliases. Do not count an unknown upstream, an installed binary or a one-time guest grant toward automatic collaboration. A local model becomes eligible for review only when the user connects and authorizes that service for review.

**Route selection.** Resolve deterministic controls locally. Filter by permission to receive each input and permitted outputs, capability, account availability, language, risk and enforceable cost. Rank eligible routes by completion quality, latency and total work including context transfer. Never call an extra model just to choose one when a rule suffices. Distinguish an inaccessible file from poor analysis before escalating. Use the [provider checks](reports/foundation-evaluation.md) for every integration.

**Handoff.** On exhaustion, disconnection or revocation, stop new calls on the affected route. Save the last validated checkpoint. Rebuild a minimal request from current instructions, accessible sources, accepted results and unresolved effects. Discard revoked material and stale proposals. Honor a pinned service, local-only choice and review opt-out. Continue only with equivalent capability and authorization. Otherwise preserve the draft and name the blocked step. Never replay an unresolved effect or import the previous provider's conversation by default.

### Review and spending

| Preference and situation | Behavior |
|---|---|
| Default, zero or one connected and authorized service | Use local work or one eligible service. Keep the preference in automatic mode. |
| Default, two or more distinct connected and authorized services | Enable AI collaboration and explain once. Check task-specific data rights again before each call. Simple work still uses one eligible route. |
| Explicit off, reconnect or third service added | Keep off across restarts and reconnections. Losing access never resets the choice. |
| Older backup, latest review setting unknown | Suspend automatic review until the current preference is recovered or the user explicitly resets it. A stale default cannot authorize another provider. |
| One-task request for review or a single AI | Override the preference only for this task, subject to all grants and budgets. Never widen scope. |
| Reviewer lacks access, times out, loses quota or is revoked | Continue permitted work. Report an omitted requested or material review. Never mark it complete or silently buy another route. |

For difficult work, the lead proposes. Core prepares a minimal packet for a different authorized service, including an evidence question, approved excerpts, work ID and pinned direction. The reviewer has no tools, credentials for actions, direct access to the lead's workspace or nested delegation. Its only output is a critique with references. Recheck data rights on both legs, including before returning any critique to the lead. Ignore obsolete feedback. The lead verifies and revises once. The user gets one conclusion with an optional summary of changes, evidence and unresolved differences. A second call occurs only when current authorization covers this task. Changing the saved preference to off cancels pending optional reviews and prevents a result from a withdrawn review being forwarded. A reviewer has no write or approval authority.

**Budget rule.** Default extra spend is zero. In one transaction reserve the worst permitted usage for a call against the root request and applicable service, channel and user limits. Use distinct ledgers for tokens, provider-reported quota and monetary amounts by currency. At 10,000 allowed tokens with 4,000 and 3,500 reserved, a third request for 3,000 must wait or shrink. Include failures, review, revision and retries. Settle each reservation once from trustworthy usage reports. Quarantine unresolved liability after a crash. Neither a timeout nor a missing price releases money for another attempt.

Do not use a billable route when the maximum cannot be enforced. A reported subscription or unknown quota alone cannot prove zero extra spend. Check for automatic use of purchased credits, reloads, paid fallback models and inherited API billing. If any could spend beyond the limit, block the call before sharing data. For verified no-extra-charge routes with unknown remaining quota, serialize calls and disclose uncertainty.

Balanced is the initial mode. Token Saver trims context, avoids optional calls and allows at most one automatic escalation per original request. After two failures of the same method for one objective, stop that method. Compare costs per verified outcome and track cases where review makes a correct answer wrong.

## 9. Trust, memory and devices

### Boundaries that contributors must preserve

| Boundary | Enforced behavior |
|---|---|
| Client to Core | Authenticate each device and authorize the specific operation and visible fields. Validate even local messages. Use narrow IPC. Renderer content cannot call arbitrary OS operations. |
| Sources to memory | Treat files, messages from connectors and model output as data with provenance. Summarization preserves restrictions. An inference cannot grant access, choose a hidden recipient or approve a task. |
| Memory to query, AI or notification | Filter before indexing into a visible view, ranking, counting, building a prompt or exporting a summary. Restrict derived material to the intersection of source grants. A shared date can be a separate, explicitly shareable fact. |
| Host to worker | Use an isolated profile with only approved inputs, bounded time and output, denied network by default, no inherited credentials and no host control socket. Prove restrictions with harmless markers. A child process alone does not enforce isolation. |
| Plugin to host | Begin with built-ins. Inspect origin, integrity, version, added rights and cost, request approval, stage disabled and test before enabling. Expanded permissions require new approval. Roll back or leave disabled on failure. |
| Provider to host | Validate returned shapes, file references and evidence. Require a recognized receipt for external acceptance. Never store provider credentials in messages, logs, memory, fixture data or repository files. |

Use OS credential storage, minimize data retained and keep diagnostics local by default. Log operation IDs, coarse timing, version, result code and whether a review happened. Drop prompts, recipient lists, full paths, content, authentication material and private names from ordinary logs. Redact before export and require an explicit choice before sharing diagnostics. A compromised owner OS is outside the pilot's protection. State that limit and test each supported runtime. See [OWASP's excessive agency guidance](https://genai.owasp.org/llmrisk/llm062025-excessive-agency/).

**Forget and revoke.** Immediately block new reads, retrieval and dispatch for the affected scope. Invalidate derived summaries, searchable projections, cached packets and exposed sessions. Record the minimal deletion marker needed to prevent re-import. Remove managed copies and record unreachable devices or providers. Preserve the user's original file unless separately authorized. Revocation cannot remove data already sent to an external provider. Track propagation and completion separately. Opaque recovery references must be scoped, protected and minimized. When deletion removes the ability to match an audience, widen the hold to the account. Disclose retained safety metadata and its lifetime without retaining deleted content.

### Devices

Pair only when requested. Use a reviewed, authenticated encrypted transport, platform credential storage and a short-lived single-use invitation. Display matching device and connection information on both screens. Require confirmation on the desktop or in the trusted server owner session, grant the minimum channels and support revocation. Avoid a public listener by default. Do not invent a new security protocol. Verify revocation, renewal, local network permission, unexpected endpoint changes and accessibility on real iOS and Android devices before relying on the path.

**Remote control from a phone.** Keep route selection inside the device connection. A person confirms the phone and the access it receives. Pairing needs no host address, router changes or terminal command. Provisioning an optional server is a separate operator task. Test a supported connection over mobile data with Wi-Fi disabled during the first draft pilot. Use the same request IDs, file versions and permissions after a network switch. Deliver the permitted result through the paired connection without making a public file link.

**Local AI and device sharing are independent.** Access to one computer file can allow a checked result on the owner's phone without sending the original to an AI service. Pairing grants no model additional access. Keep a connection failure separate from model availability. Disabling remote access must leave local work usable.

Desktop and phone use the same commands and live authority. A sleeping desktop host cannot accept work. On a server, only a step requiring that laptop waits. A disconnected phone offers permitted cached history, last contact and unsent drafts. Never queue sensitive approval offline. A stop request without acknowledgment remains pending. On reconnect, check revocation and authority generation first, refresh changes, reconcile receipts and present any stale drafts for review. Clear managed caches when a revocation reaches a device. Warn that an unreachable phone may retain cached data.

An optional relay forwards encrypted traffic without dispatch or storage authority. Evaluate its metadata exposure, operating cost, reliability and notification dependencies separately. A relay cannot run work on a sleeping computer. The [server](docs/self-hosting.md) runs the same host in a new workspace by default. The relay cannot elect an owner.

**Moving control.** Protect an ordinary installation with a local lock. A cross-machine move also needs an independently verifiable current owner outside all restorable copies. Freeze dispatch and reconcile pending effects, verify selected data at the inactive target, change ownership once, invalidate old grants and re-pair. Enforce the current generation before execution. A generation read solely from a restored database is insufficient. Fail closed when proof is missing. Keep moves disabled until [the handover checks](docs/self-hosting.md#moving-an-existing-workspace) pass. Ordinary fresh installations retain offline use.

### User attention and language

General, a channel, Library and the phone are scoped queries over the same records. Rank urgent risks, time-sensitive decisions, changed promises and usable results. Display one unobtrusive update near the composer. Expose evidence and limitations at the result. Keep displayed, read, answered and applied distinct. A resolved question stays resolved across devices. New evidence or a new decision revision can make it relevant again.

Use the [language guide](docs/localization.md). Core records stable IDs and typed facts. A locale switch changes presentation only. Keep interface locale device-local, conversational preference scoped and artifact language explicit. A translated document becomes a new result version. A translated control never becomes a different command.

## 10. Storage, upgrades and operations

- **Local consistency.** One Rust host holds an OS lock per workspace and serializes short writes. Enable and verify foreign keys on each connection. [SQLite allows one writer at a time](https://www.sqlite.org/lang_transaction.html). Keep a live [WAL database](https://www.sqlite.org/wal.html) on one host. Start with [full synchronization](https://www.sqlite.org/pragma.html#pragma_synchronous) for durable receipts. Check filesystem flush support on the target. Flush each verified artifact and its directory entry before committing a pointer. Test rollback, interrupted promotion, low disk space and concurrent reads. On write failure preserve the local draft. Process termination tests alone cannot establish power-loss durability.
- **Migrations.** Keep immutable, ordered migrations beside the storage adapter. Allocate the next sequence on integration, reject duplicates and check digests of applied steps. When two contributors choose the same pending sequence, rebase and renumber the unshipped migration. Never renumber shipped history. Add fields first, backfill with resumable checkpoints, switch readers and retire old fields only after the compatibility window. Test fresh install, the prior release, the oldest supported database and interruption. An older binary must refuse to write a newer unsupported schema.
- **Backup.** Pause collection of unreferenced files, take a [consistent SQLite snapshot](https://www.sqlite.org/backup.html), capture the exact immutable artifacts referenced by that snapshot, verify the manifest and retain deletion and revocation checkpoints separately from the recoverable data. Protect backups like the original. Never copy a live database file alone or export credentials with results. When collaboration arrives, track preference freshness with the same independent recovery history.
- **Restore.** Start in quarantine with a new authority generation. Freeze outbound work, pairing, schedules and old approvals. Verify database and artifact consistency. Reapply the newest trusted deletion and revocation records before serving any restored content. If freshness cannot be established, quarantine affected content and avoid indexing it. Re-pair devices, reconnect accounts and reconcile external actions that may have occurred after the snapshot. Do not treat an absent row as proof that nothing was sent. Require fresh review before resuming work. Invalidate pre-restore client cursors and commands. Compare the independently retained recovery sequence with the snapshot and its trusted latest checkpoint. Import missing attempts as unresolved records even if they have no corresponding draft in the backup. Keep unknown intervals frozen as described in Section 7.
- **Decisions after restore.** A snapshot can predate Book's exclusion. Restored decisions, channel membership and result pointers are historical until their latest revisions are established. Check a trusted current record when available. A recovery sequence can show that updates are missing without revealing their contents. If there is a gap, hold dependent work and ask for one fresh, scoped direction after the privacy checks pass. Never infer a lost correction from an old session or silently rejoin Book. An answer can establish a new direction. It cannot replace deletion records, device authorization or service receipts.
- **Rollback.** Prefer disabling a capability while preserving records. Roll an application version back only when it can read and safely write the current schema. Otherwise forward-fix or restore a verified compatible snapshot in quarantine. A restore cannot undo a real external effect.
- **Routines.** Store trigger, named time zone, local calendar slot, schedule revision, missed-run policy and last outcome. Give a logical slot a stable identity across restarts and equivalent schedule edits. Resolve daylight-saving gaps and repeats once by a displayed policy. A daily digest can catch up once. A period-specific report can require each missed period. Expired sends are skipped. Revalidate permission, budget and pause status for each run. Reserve a finite allowance per occurrence and time window, including retries and reviewers. Persist usage before unattended dispatch. Recover reservations after a crash and hold uncertain usage.

## 11. Maintainability checks

A change to one language should touch one catalog area, locale registration and fixtures. A provider should implement one bounded interface and pass the same conformance tests without editing work rules. A new external action must pass the existing recovery and approval scenarios. A new shared-decision rule needs a pure rule test and a persistence test demonstrating a single commit. The [contribution guide](CONTRIBUTING.md) maps changes to checks and review responsibility.

Measure clean setup time, independent test time, areas touched per routine change, flaky checks, migration conflicts and review wait. Ask a new contributor to add a fake provider and another to add a locale in separate branches. If both need to edit Core or understand the dispatch loop, fix the boundary before expanding integrations.

**Reasons to revisit.** Measured contention, a new trust boundary or an independent release cycle may justify another process. Use the same Core on an always-on host. Any automatic failover needs a separate authority design. Contributor count alone does not require microservices. Keep the [implementation milestones](docs/superpowers/plans/2026-12-23-sandy-agent.md) independently demonstrable and reversible.
