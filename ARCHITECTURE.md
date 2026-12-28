# Sandy Agent architecture

**Implementation design for Rust and Flutter · 23 December 2026, revised 25 December 2026 · The [current handoff](CONTEXT.txt) names what is built**

**The new core.** Sandy runs one general loop: the brain gets the conversation and a few tools, a gate checks each use by its kind of action, a journal records it and Sandy checks what it made before handing it over. There is no list of operations and no sorting of requests. The [specification](SANDY-AGENT.md#3-how-sandy-works) describes it. Piece 1 of it is built: the loop, the tools and both ways to connect. It reaches `main` with its pull request. No real free AI or ChatGPT account has run it yet.

Sandy is a personal AI agent. A person describes a result. Sandy plans and performs the technical steps, checks the work and returns the result within that person's permissions. Start free on a supported computer and let a paired phone direct the same agent over mobile data. For overnight operation, the user can choose a private Linux server. The [same chat composer](docs/chat-composer.md) works with either host. A contributor should be able to improve one tool, integration, translation or view without changing how the rest of the agent operates.

**Owner decision.** Build a small independent host while [comparing existing alternatives](reports/m0-reassessment.md#what-would-justify-building-independently). Use what works from established libraries. Test the first usable slice early. Keep changes reversible as feedback comes in.

**Runtime.** A Rust host runs the agent on a computer or a private Linux server. One Flutter app presents the conversation on desktop, Android and iOS. A person can close a window, reconnect from a phone and see the same file. The host owns the workspace, so a client disconnect never doubles as a Stop request. Sleeping hardware cannot serve a phone. Use the optional server for continuous operation.

Read the [product scenarios](SANDY-AGENT.md), [foundation evidence](reports/foundation-evaluation.md), [delivery sequence](docs/superpowers/plans/2026-12-23-sandy-agent.md) and [contributor guide](CONTRIBUTING.md) alongside this document. Rust for desktop and server execution and Flutter for mobile are owner decisions. Reusing Flutter for desktop presentation is an engineering choice. Reconsider that view alone if measured editing or accessibility failures cannot be resolved.

## 1. What the first slice proves

[Piece 1](docs/superpowers/plans/2026-12-23-sandy-agent.md#next-work-the-new-core) proves that a person can ask for anything, with or without files, get an answer or files back, kill the program in the middle and still finish, with no original changed. A brain behind one small interface says something or asks for a tool. Tools work on copies inside the job's folder. Core owns the gate and the journal.

**Implementation references.** Use [the command rules](docs/superpowers/plans/2026-12-23-sandy-agent-m1.md#shared-command-rules). [Model screening](docs/superpowers/plans/2026-12-23-sandy-agent-m2.md#t08a-establish-feasibility-before-spending-on-packaging) and [transport assessment](docs/superpowers/plans/2026-12-23-sandy-agent-m2.md#t10a-decide-whether-a-route-is-viable) are records of isolated trials. The order of work is in the [task index](docs/superpowers/plans/2026-12-23-sandy-agent.md#task-index).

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

Only Core can accept an answer, make a result current, authorize an effect or change a budget. The brain and tools cannot write the database. Both clients submit the same commands. The brain decides how to do the work. Deterministic rules decide what it may do and what can be claimed. A process boundary enables isolation only with actual credential, file, tool and network restrictions.

## 2. Decisions and their costs

| Choice | Why start here | What would change the choice |
|---|---|---|
| Independent MIT Core, existing workers | One component can own task state, permission, cost limits, file verification and recovery across devices. | Reconsider if a supported integration delivers the same outcomes with less effort. See the [decision matrix](reports/foundation-evaluation.md). |
| Modular monolith in one repository | A single step can atomically update the journal, work and files. One release keeps compatible versions together. | Split a process for trust, a measured resource problem or an independently shipped platform. |
| One [Cargo workspace](https://doc.rust-lang.org/cargo/reference/workspaces.html) and two Rust crates | `sandy-core` owns rules. `sandy-host` owns OS access and wires them to real storage and workers. Run the same binary without a display. | Add another crate when it removes a demonstrated dependency, build or isolation problem. A separate crate alone cannot confine untrusted code. |
| One [Flutter app](https://docs.flutter.dev/platform-integration/desktop) with adaptive desktop and phone views | Share the editor, draft format, translations, command mapping and accessibility tests. Use native pickers, sharing, secure storage and notifications at the edges. | Compare another editor only for a measured gap. Test the real keyboards and screen readers before claiming parity. |
| A private local connection and a separate paired connection | Both carry the same commands. The UI can reconnect without embedding the agent or opening an HTTP port. | Test a local [Unix socket](https://doc.rust-lang.org/std/os/unix/net/struct.UnixListener.html) with [Dart](https://api.dart.dev/dart-io/InternetAddressType/unix-constant.html) on macOS first. Add a platform-specific adapter only for a supported target that needs one. |
| [SQLite](https://www.sqlite.org/lang_transaction.html) through one [rusqlite](https://docs.rs/rusqlite/latest/rusqlite/) adapter, with immutable files | A single transaction can record a step, its work and a receipt. Start with literal search. | Add [FTS5](https://www.sqlite.org/fts5.html) only if representative search fails. Keep the live database and its journal on one host. |
| Typed request and response messages with a resumable change feed | Local IPC and a paired device can share validation, conflict handling and evidence. | Introduce an external public SDK only after independent implementations demonstrate stable requirements. |

Pin tested toolchains and commit `Cargo.lock` at T01 and `app/pubspec.lock` at T02. Recheck library terms, native binaries, bundled model weights and fonts before distribution. Start with standard Rust, [Serde](https://docs.rs/serde/latest/serde/) and JSON. Use ordinary Flutter state and generated localizations. Add a runtime, queue, index or service only in response to a demonstrated need. No broker, mandatory vector store, public plugin SDK or hosted backend is required.

### Host lifetime

- **T01 and T03.** Run `sandy-host serve` in an isolated workspace. One process owns the OS lock for its lifetime. Acquire the lock before creating the socket or touching stale endpoints. A losing launch connects to the authenticated owner or reports a safe conflict. A newer program replaces an older one, never the reverse, and the workspace must be owned by this user and closed to other writers. Closing a connection only releases that session. A one-shot `--smoke` run uses private temporary state and exits.
- **T06 and T08b.** The desktop opens the existing private endpoint first and can start the bundled host once if absent. Use a private per-user runtime directory and verify local ownership in both directions through OS identities and a protected session binding. File names, process IDs and the first connecting client cannot establish ownership. Keep the worker outside this directory. Test the packaged app and its entitlements. Do not silently fall back to a public or unauthenticated port.
- **The macOS app runs outside App Sandbox.** Measured on 2026-12-25 on macOS: a process inside App Sandbox cannot apply a second confinement (`sandbox-exec: sandbox_apply: Operation not permitted`), so the T08b worker could not be locked in, while outside it that works. The app and `sandy-host` therefore carry no sandbox entitlement, and each program Sandy runs gets its own strict confinement on macOS. Without it `run_program` is not offered.
- **Documents and pictures.** `make_document` hands HTML or SVG to `sandy-maker`, a helper that has WebKit lay it out into a PDF or PNG. It reads the job folder, writes only its own temporary folders, runs none of the page's scripts and loads no address but files of the job and `data:`. One runs at a time. It ends itself after 30 seconds, or when the page needs too much memory, and the host ends it after 45. **A page from outside** (its source lies in `attached/`) gets no other file of the job, because it could hide one in the document. For every other page the outcome names the files that were loaded. What the helper says of a page's content stands in quotes and on one line, so that it cannot pass for Sandy's own words. **Words that do not show are said.** The helper draws the first three sheets, or the picture, once more without their words: a word that leaves the same dots is covered or has the colour of its ground. It does not see this on later sheets, in SVG drawings or for text that CSS writes (`content`). **A page is taken as it looks once nothing in it moves any more.** The helper turns transitions off and puts each animation at its end, in the page and in an SVG file, also one that follows scrolling. One without an end does not count, so what only such an animation shows is missing. `<animate>` in an SVG file, unlike in the page itself, is caught on its way. **The empty end of the last box gets no page of its own.** It is left out and said. But a box of which neither two thirds nor half a page would show begins the next page, because its room may be there to write in, and the title just above a box goes with it. **Arabic text in a PDF is partly stored wrongly.** In several fonts of macOS, among them Geeza Pro, the joined letters lam-meem become another sign when the sheets are put together: the sheet looks right, but such a word cannot be found or copied, and Sandy reads it wrongly. **One hole is accepted:** WebKit does not start unless the helper may talk to `com.apple.nsurlsessiond`, the macOS service for background downloads. A helper that was taken over could ask that service to fetch a web address, and so send data out. A hostile page cannot do this by itself: it would need a fault in WebKit's page process and a second one in the helper. The other ways to draw pages either lose tables or mean writing our own layout engine. **macOS 12 and 13 have one protection less.** From macOS 14 the helper also sends what reaches WebKit's network process to a closed port. Earlier systems cannot, so there a fault in WebKit's page process alone could probably tell something through name lookups. This is reasoned from how WebKit applies its rules, not measured. **macOS 15 and 26 have one less than 27.** There the confinement does not hold back WebKit's network process, and the closed port does not cover the addresses of this computer itself. Only the helper's rules for the page keep it from programs that listen there, and a page process that was taken over is not bound by them. On 26 a fault in that process alone could probably also tell something through name lookups, as on 12 and 13. Measured with a helper built without these rules: programs on this computer were reached, and on 26 names were looked up in spite of the closed port. With the rules, none of 152 ways for a page to ask for something reached a listener on 15, 26 or 27. The maker's tests have passed on macOS 27.3 and on GitHub's virtual Macs with macOS 15.8 and 26.7. On macOS 12 to 14, and on a real Mac with 15 or 26, nobody has run it. Without macOS the tool is not offered.
- **Close, quit and restart.** Closing the window keeps authorized work going, and the host ends when nothing is left that it can do by itself, or when its program file is removed or replaced; a job then goes on at the next start. A paired phone (T10b) has to keep it running again. An explicit host shutdown stops new starts, checkpoints running work, preserves uncertain actions and exits cleanly. Offer background and login operation only with the owner's choice. On version mismatch, negotiate compatibility before any write. Drain incompatible work safely before replacing the binary. A server uses its own service manager, never a desktop login.
- **T10.** Reuse the command handler through the paired device channel. A remote client neither launches a second host nor opens the workspace database. Treat a lost connection as an unknown response. Look up the original receipt before resubmitting. For an offline phone show last contact and pending edits. A pending Stop is distinct from a confirmed stop.

### Build only the part in use

Add a part when a piece or unit needs it. The [delivery map](docs/superpowers/plans/2026-12-23-sandy-agent.md#delivery-map) has the order. Every later ability is one more tool or one more way into the same loop.

## 3. Repository map and dependency rules

Create each area at first use. Start with `crates/core/src/lib.rs`, `crates/host/src/main.rs` and the first contract fixtures. These are ownership boundaries, not a request to scaffold all modules. A module can stay in a single file until splitting makes it easier to test or review.

| Proposed path | Owns | Allowed dependencies |
|---|---|---|
| `crates/core/src/protocol` | Public request, response, change and refusal types with version rules. | Rust data types and serialization only. |
| `crates/core/src/work` and `agent.rs` | Work states, versions, review rules and the types the loop shares. | Pure Rust. Pass time and identifiers as inputs. |
| `crates/core/src/policy` | Access, spending, revocation, approval and dispatch decisions. | Only data and rules. No provider code. |
| `crates/core/src/use_cases` | Apply a user action to the latest authorized state and describe changes and pending work. | Protocol, work, policy and any small local port needed by that use case. |
| `crates/core/src/ports` | Narrow interfaces introduced only when a use case needs an external dependency. | Core types. Prefer a value or function argument when sufficient. |
| `crates/host/src/store` and `files` | SQLite transactions, ordered migrations, snapshots, staged files and cleanup. | Core types, database and OS APIs. A transaction applies the checked change set without duplicating the rule. |
| `crates/host/src/brains`, `tools` and `delivery` | Brain adapters, confined tools, checks of made files, installation and receipt lookup. | Core contracts and the relevant integration only. Workers have no database handle. |
| `crates/host/src` and `link` | The loop (`agent.rs`), binary entry, composition, session authentication, local and paired transports, lock, lifecycle and dispatch. | The only place that wires concrete adapters to Core. No Flutter dependency. |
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
| Workspace owner | Workspace ID, host ID, ownership generation and activation state | One active writer and scheduler. Restoring a snapshot cannot grant authority to another host. |
| Work | Outcome ID, owning channel, acceptance criteria, state, priority, deadline, current direction revision, checkpoint | A goal survives new sessions, provider replacement and restarts. |
| Journal step | Work, order, what was said, or a tool call with its kind, "begun" and its outcome | After a kill, read, write, run and internet are done again. Install, money and send without an outcome are never repeated by themselves. |
| Question and permission | The exact thing, size or amount, recipient and full text, and the answer | One yes covers exactly one thing. A change voids it. A question hangs on the job and not on a step, so Try again keeps the answer. The yes to searching lasts, with the companies it was said of. The yes at the start is kept by the app for one route of the free AI. The app then signs each plain message with a digest of its exact text and the offer of this opening. The host checks both, writes the permission down as spent and only then sends, so nothing is sent twice. |
| Job guard | Work state and revision; what each step used, the actual model and service when known | A write of a job applies only while it runs at the revision it was taken at. Pause, resume and stop raise the revision, so a late worker cannot publish. Never store credentials here. |
| Result and evidence | Outcome ID and version, artifact reference, provenance, checks, failed or missing checks, current pointer and status | A usable comparison can still be incomplete for choosing a contractor. A source claim can be checked. |
| Device and grant | Device identity and generation, actor, channel, source, service, capability, scope, expiry and revocation version | Reading a summary, changing a date, exporting data and sending are distinct. |
| Tool selection and installation | Work revision, operation, host, reviewed package and dependency digests, approval, state, test evidence and revocation | A valid installation can be reused on its host. Each job checks input rights separately. Removing a tool preserves completed output. |
| Command receipt and change | Stable command ID, principal, authority generation, normalized request fingerprint, outcome references and sequence | A reconnect does not apply the same command twice. Replay must recheck current read access. |
| Budget and reservation | Root request, branch, service, allocation, actuals, certainty and settlement status | Concurrent branches share the limit. Tokens, subscription quota and extra money remain separate. |
| Approval, action and attempt receipt | Exact reviewed content and destinations, owner, expiry, action family, action ID, attempt ID, provider reference and evidence | An approved action may still be unsent or uncertain. A new version cannot inherit permission. |
| Memory, deletion and routine | Origin, layers derived from it, scope, confidence, deletion marker, procedure revision, zone, missed-run rule and occurrence ID | A summary inherits source restrictions. Restoring or changing a clock must not revive revoked work. |

Use opaque identifiers. Never use translated text, a channel name, title, date or provider conversation ID as a key. Persist a calendar month without a day, a date without a time and a timestamp without losing its named scheduling zone. Keep the source of the year explicit. For the fixtures below use 2027. Resolve a missing year before an irreversible action.

**Storage constraints.** Enforce one successful answer per question, one current result pointer per outcome, one receipt per authority, actor and command ID, one consumption per approval, one guarded running revision per job and one occurrence per routine and scheduled slot. Use unique constraints, foreign keys and conditional writes inside the same transaction as the state change. A later correction creates a new revision and preserves history. Prefer current rows with a compact audit history over rebuilding state from a complete event log.

## 5. Commands, queries and synchronization

Define wire types in `sandy-core` and decode only the required client fields in Dart. Keep provider and database formats private. Use shared valid and rejected examples in `protocol/fixtures/` for both suites. [Reject unexpected input fields](https://serde.rs/container-attrs.html) on closed write types, including attempts to supply an actor. Preserve forward-compatible informational reads. Avoid flattening a structure that must reject unknown fields.

**Initial exchange.** One UTF-8 JSON object per line on the local control channel. Start with one outstanding request per connection, a 64 KiB provisional frame cap before buffering and a bounded read deadline. Handle split characters, combined frames, invalid input, a closed peer and an oversized line. Close a desynchronized connection. Keep diagnostics out of the channel. A longer text or file uses a separate scoped transfer. While streaming, keep control and cancellation responsive. Reuse the same payloads over a message transport without requiring newline framing there.

The messages of the new core are `GetChat`, `SubmitMessage`, `GetReceipt`, `PutInput`, `ControlWork`, `AnswerQuestion`, `ReadFile`, `ControlBrain`, `ControlSearch` and `ControlSchedule`. Their examples live in `protocol/fixtures/`. Piece 1 removed the earlier `GetOverview`, `OpenResult`, `ReadArtifact`, `AnswerDecision` and `ReviseDirection`.

Treat IDs, revisions and cursors as opaque strings. Carry ordered text and reference parts across the boundary. Keep Dart's selection offsets inside the editor so emoji and non-Latin text cannot shift references in Rust. Test round trips and refusals in both languages. A user initiating a job does not hold a connection open until completion. Commit a receipt, then query the work by reference.

| Interaction | Request | Reply or durable effect |
|---|---|---|
| `GetChat` | Channel | The chat's messages, job states, open questions, answers, files, what was done, what went over the internet, what the person said no to, and the state of the brain and of searching. For a job at work also when it began, each finished step from the journal with its time and whether it failed, and the words of the answer while they arrive. Those words are held in memory alone. They go when a check fails or another model takes over. When the person presses Stop, the words shown so far are stored with the stopped job and never given to the AI. Reading never starts a send. |
| `SubmitMessage` | Stable command and message IDs, channel, draft ID and revision, ordered text, formatting marks and reference parts, optional reply target, output language and pace | Revalidate the frozen snapshot. A quick pace holds for this message alone and asks the quick free models first. Without one it is careful. Store one message and its job. Return their references. |
| `PutInput` | Item ID, version, name, size, digest, offset and data | Bounded, resumable pieces of one file, verified before the job starts. |
| `ReadFile` | File ID, optional page, offset and length | A piece of a made file or of the picture of a page. A file in the chat has a plain name and, when it was sorted, a `folder` with "/" between levels. The same name in another folder is another file with its own versions; a file handed over again as it was keeps its version. The app checks both again, writes copies only below its own folder and never over a copy somebody changed. |
| `ControlBrain` | Sign in, cancel or sign out | The brain's state. |
| `ControlSchedule` | Turn a schedule on, off or delete it | The chat with its schedules. |
| `ControlSearch` | Allow searching or not | The chat. It holds for all chats and settles the open questions about searching. |
| `GetComposerOptions` (later) | Channel, device scope, capability version and permitted source | Filter by access before caching. Search locally as the user types. A choice identifies an action, skill or input version. |
| `InstallCapability` (later) | Core-issued preview reference, task revision and decision on an exact component set for one host | Return the decision receipt. Track download, sample check and activation separately. Neither approval nor installation marks the task complete. |
| `GetHostStatus` (later) | Paired device and workspace | Return host identity, authority generation, eligible operations, last accepted sequence and scoped blockers. The client derives reachability from contact time. |
| `AnswerQuestion` | Question ID, expected revision and yes or no | One receipt. The yes covers exactly the shown content. A no goes back to the brain. The first answer counts: a second one, or one after Stop, is a conflict. An answer does not raise the revision, so several open questions can be answered one after the other. The job goes on when none is open. |
| `ControlWork` | Work ID, expected revision and pause, resume or stop | Acknowledged control state plus separately identified effects already started. |
| `ApproveAction` (later) | Single-use preview reference, action revision, exact reviewed intent reference, expiry and required user verification | Accepted, declined, stale, expired or blocked. Acceptance queues an action. It makes no claim of delivery. |
| `GetReceipt` | Original command ID | The stored receipt or an explicit need to refresh. |
| `GetChanges` (later) | Device-bound opaque cursor and negotiated protocol version | Authorized changes and a new cursor, or a fresh scoped snapshot when stale. |

Every write includes the protocol major and the current authority generation. `SubmitMessage`, `ControlWork` and `AnswerQuestion` carry a command ID generated before submission, and the last two the expected revision. `PutInput`, `ControlBrain`, `ControlSearch` and `ControlSchedule` need no command ID, because repeating them is harmless. The host establishes the actor and device from the authenticated session. Reject attempts to assert a role in a payload. A preview is issued by Core and names the real scope and version. A restricted view cannot approve a broader hidden change.

**The way to the internet.** Besides the brain only two tools take it, `search_web` and `open_address`, inside the program and never in a script. Each says beforehand what it wants, the gate in `sandy-core` decides, and what is about to be sent is written down before it leaves. Only then is the name of a site looked up. Every number the name gives must be a public one, and one of exactly those is dialled. The card promises what Sandy knows: the site, every piece of the address as text, and whether the chat has a file, by whatever tool it was read. It cannot say that nothing of a file is hidden in the address, because ordinary words can stand for anything, so in a chat with a file it says every time that something could be, and the person's yes is the gate. A redirect passes the same address and number checks without a new question. A site counts as soon as it is dialled, so the answer names every site on the way and one that gave no page. A search sends its words to one company, and to the second only when the first fails and searching is still on. The second one, Exa, gives its results as text, in which a page can write what looks like a result. So no address in them counts as known: opening one asks first, and none is named as a source unless it was opened. Tests put a pretend `Network` in the place of the real one and read from it what was looked up, dialled and sent. Not proven: Linux, and Exa's reply through this code outside a test.

**Processing order**

1. Authenticate, check current device generation and access, validate the schema and canonicalize typed values. Reject unknown consequential fields. Retain original approved content bytes.
2. In a short write transaction check the command receipt first. Identical authorized retries receive the existing reference, even if its original revision is now old. A different body under the same ID is a conflict. Redact or deny prior references when access has changed.
3. For a new command, compare the expected revision and membership, relevant grants, expiry, budget and state. Reject stale or incomplete scope as a whole. Return a permitted difference and a chance to reissue deliberately. A stale reply must never be silently applied to the latest version.
4. Commit changed records, receipt, necessary pending work and a change marker together. Acknowledge only after commit. No AI call, network operation or large file copy belongs inside this transaction.
5. Refresh the view. On acknowledgment loss, query the original ID. If no accepted request can be established, ask for a fresh preview for sensitive work. Preserve a draft without replaying approval.

Keep command receipts through the accepted replay window. Beyond it invalidate that device cursor and require a fresh snapshot. Never execute an expired duplicate as new. Preserve action identity and unresolved attempts across ordinary history cleanup. Keep receipts minimal enough to remove personal content while still preventing duplicate actions.

**Compatibility.** Start at protocol 1.0. Negotiate major, minor, feature flags and the minimum supported client. Minor changes add optional read fields. Older clients ignore unknown informational fields. Unknown control states disable the action. Changes to consent, recipient meaning, existing field types or required fields need an explicit version transition. Test the previous supported minor against the current host and the current client against that host version. Reject incompatible writes before dispatch, keep local drafts and explain the upgrade. Keep protocol, storage schema, catalog and app release versions independent.

**Recovery of views.** A device receives only permitted changes. Cursors are opaque and bound to the view, device, principal and authority generation. Exclude global counts, gaps and hidden channel names. Apply permission changes before resuming a feed. If data is missing or an authorization boundary changes, discard the affected cached projection and request a fresh snapshot. Use a generic notification as a wake-up hint. A missing push must never erase a decision.

**Channels.** Moving selected messages between channels is not offered. Renaming and archiving use the stable channel ID. Archiving asks separately about pausing routines.

### Chat input and submission

Keep [editing](docs/chat-composer.md) independent of streaming, model inference, previews and transfers. The platform editor owns native composition, accessibility and selection. Shared client logic normalizes deliberate selections, undo groups, draft recovery and the ordered request. Preserve user text verbatim. Convert clipboard formatting into a small set of safe marks and links. Discard executable markup, remote embeds and hidden content. Round-trip a collapsed paste without changing its original text. Keep optional suggestions outside the draft until accepted. A slash command or mention becomes structured only on explicit selection. Never interpret pasted text, filenames or a provider response as a grant.

Store unsubmitted drafts in protected device storage scoped to the user, workspace, conversation and reply. Bind temporary uploads to a single owner, destination and expiry. Clean up discarded items. Stream large files outside IPC control messages and database transactions. Verify size, bytes and version. An isolated reader returns supported coverage and provenance. Unknown formats can remain opaque. Allow bounded local previews only through a trusted reader. Prevent automatic execution, external lookups or model disclosure.

Freeze the exact user intent before the submission starts. If attached bytes are still in transit, keep that request pending locally. File transfers and request acceptance have separate receipts. Link verified inputs to the message atomically. Preserve typing in a successor draft while reconciling the original. A message sent while Sandy works is the next job and starts beside the others. **Stop** is separate and uses `ControlWork`. There is no queue to edit or reorder and no steering of a running job; neither is planned in the current units. Branches and regenerated answers never inherit external approval.

## 6. A change through to the result

A design walkthrough, not an executed test.

| Event | One authoritative change | Visible effect |
|---|---|---|
| A person corrects the request before the answer is there. | The correction is the next message. The brain is told that the first is still being worked on and asks to wait for it. Stop cuts the running job, and its late writes are refused. | The corrected result is a new version. |
| A person asks for something else meanwhile. | Another worker takes it. Neither waits. | Two tasks at work, two results. |
| The phone asks for a change and the answer is lost. | Record the command once. A retry reads the same receipt. | One new version. The older version still opens. |
| The program is killed during a tool run. | On restart, read the journal and repeat the unfinished safe step. | The same job finishes. |
| A message may have been accepted before an outage. | Keep the attempt unresolved until there is evidence. | “Not certain.” No second message by itself. |

## 7. Execution, results and external effects

### Work and checkpoints

A job is pending, waiting for its files, running, interrupted, paused, in need of review, finished or stopped. Up to three jobs run at the same time, the oldest first, whether or not they belong to the same chat. A worker holds its job in memory, so no two take the same one and none removes the folder of another. The brain of a job is told of the earlier jobs of the chat that have not ended, by number and first words. It can call `wait_for_task` with that number: the job goes back to pending with `waits_for` set, frees its worker and is taken up again once the other has ended, with that answer and its files. A job only ever waits for an earlier one, so none wait for each other. For as long as a job is in hand it keeps the view it began with, and a file it does not know of never becomes the version before its own. The free AI without an account is told of its own earlier messages without an answer and can wait in the same way. Its message then leaves a second time with that answer, and never again for any other reason. A reached limit of the plan holds for the later messages too. A manual pause is durable. There are no attempt leases: every write of a job applies only while it is running at the revision it was taken at, and pause, resume and stop raise the revision. A restart turns running into interrupted and goes on from the journal. A step begun without an outcome follows the rule for its kind.

Tools get copies of the files, permitted kinds of action, limits and a deadline. Use separate staging directories. Recheck current versions and grants before accepting their proposals. If a user edited the source, retain both versions and show the conflict. Do not apply an edit to the user's original unless the adapter can protect against a change between verification and replacement. Offer an exported copy when conditional replacement is unavailable.

**What counts as a correct result.** No rule can know this for every request. Today the host compares the originals and opens each made file, `make_document` hands the brain pictures of what it made (of a PDF the first 3 pages), and the prompt asks it to look at its result. A file made by a program is not shown by itself. Tracing figures to something read or calculated and naming what was not checked are not built. See [honest results](SANDY-AGENT.md#honest-results). This does not prove an answer right.

**The first step.** Before the brain is first asked about a message, the loop writes one `read_file` call for the files that came with it (at most 20, and a picture only when it is the only file). It passes the gate and the journal like any call, so what a file says stays the outcome of a call and is never Sandy's word to the brain.

**What changed.** Before made files are handed over, the program compares each with a file of the same kind in `attached/` or `results/` that has its name or holds at least half of what the new one says of its own; headings do not count. The names of sheets and slides are not lines of the person's file and are not compared. Of a web page its text is compared, not its code. A line that both files hold, one for one, is the same line wherever it stands. When only the order differs, the brain is told and the card says nothing. A line without a partner is gone or new, so a renamed row that keeps nothing else of its own is one gone and one new. The card of a file is written from this comparison, not from what the brain says.

**No lines of a PDF, a picture or an SVG drawing.** A line of a PDF is how its page breaks and how the reader puts the pieces together, and a line of a drawing is code that nobody sees. So the card says nothing of lines, no fresh look is asked, and `compare_files` answers that such a file cannot be compared line by line and that both can be read or looked at.

**Which line became which.** The lines left over are put together by what they hold, the closest first, over the whole file. Two lines can be one when they share a name that no other row has, or when what they share says at least as much as what tells them apart. An amount says little there, because amounts are what people change. Of several such lines the closest is the one whose shared cells tell the most together: day, article and quantity tell more than a sum that another row had before. A column tells less the fewer of its old values are still there, and a running number tells little, because people number a list anew. Where two lines stand decides only between equals.

**What can still go wrong.** In a list whose rows have no name of their own, such as sales, two rows that are the same but for what changed can be taken for each other. Which row is shown beside which is then wrong and the counts are right. When in such a list every amount and also many of the other cells change, a row that changed can be called gone and new: of made lists with every amount raised and a fifth of the articles, persons or states replaced, this happened in 11 of 40 with 600 rows and in none of 120 with 15 to 200 rows. It also happens in a list that holds only a kind and an amount, when every amount changes.

The program says that it cannot compare two files, and the card says nothing, in three more cases: one has more than 50,000 lines, more lines are without a partner on both sides than were found again, or it would take more than five million looks from one line at another. Made lists of 10,000 rows with every amount raised were within that, also with only day, kind and amount. One of 10,000 rows with only a kind and an amount was not.

**The fresh look.** Only when the comparison finds a line gone, one separate request without tools gets the request, the answer, the comparison and the new file. It judges only the lines: how the work was done is not shown to it. A reply that begins with OK changes nothing. Otherwise the finding goes back once, as a note of Sandy after the comparison, in one write of the journal. It stands there in quotes and on one line, because it is text of a model about a file. The note says to mend the file where the finding is right and to leave it where it is wrong, and that the person has seen neither the note nor the first answer. In the outcome of the comparison, where it stood before, a model took it for an order hidden in a file and told the person about it. The look never fails a job: when the mend breaks off, the first answer is handed over with the files from before it, a copy of which is kept beside the job folder.

**Tables in a PDF.** PDFKit takes the upright lines of a table for the edges of columns of text and can give such a table column by column, so that names and prices stand apart. The reader marks a page whose text goes back up the page, and `read_file` says that such a page is to be looked at where it holds a table. Putting the rows together again from the drawn lines was tried and taken out: it mended tables with lines around every cell, and broke invoices and bank statements that PDFKit had read rightly.

**First text recognition.** macOS builds its recognition model at first use, which can take longer than one reading may. The host therefore reads a picture of its own once for each version of the reader, in the background, and gives way to every reading a person waits for.

**Artifact consistency.** Write to a temporary file on the managed volume, finish and verify the bytes, then promote to a new immutable location before committing its metadata. Keep the current pointer and evidence in one transaction. A crash before commit can leave an unreferenced file. Collect it only after checking live work, backup references and a grace period. A missing or corrupt referenced file makes the result unavailable until verified recovery. Never silently point to an older file as current.

### Auto-Find the Right Tools

A missing tool is an action of kind install. The brain notices what is missing. After one [yes](SANDY-AGENT.md#from-request-to-capability) bound to the exact package, host, version, access, size and cost, the host installs it privately, tries it on a harmless sample and lets `run_program` use it. A failed setup leaves the tool off. There is no matcher. See [T15a](docs/superpowers/plans/2026-12-23-sandy-agent-m3.md#t15a-find-set-up-and-use-the-right-tools).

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

**Sending again.** A new send after "not certain" needs a new yes that says it may already have gone out.

**Recovery.** Local deduplication prevents competing local claims. It cannot guarantee a remote effect exactly once. After a crash, reconcile dispatching records by their stable reference without treating timeout, absence in a partial search or a local retry ID as proof. A route unable to support truthful recovery stays draft-only. See [OWASP transaction authorization](https://cheatsheetseries.owasp.org/cheatsheets/Transaction_Authorization_Cheat_Sheet.html). Adapters return typed observations rather than deciding success. Core classifies them, defaulting to unconfirmed. The Core team owns independent adapter tests that count actual requests at a fake endpoint after acceptance followed by disconnection. Rerun these on SDK and transport changes.

## 8. Brains, collaboration and cost

### One brain interface

A brain gets the rules, the conversation, the tool list and the pace of the request, and returns text or tool calls, with what it used. While it writes it hands on the words of the answer, never its reasoning or its calls, and takes them back when they are no answer after all. It keeps no state. Runtime, SDK and sign-in details stay in its adapter. Failures are named: no brain, signed out, a limit of the day or of the minute, busy, no free AI for this request, no credit, blocked, a reported price, offline, too long, broken. The adapters speak the OpenAI "Responses" format. A test must show the brain can see its tools, because a local server can accept a grouped tool list and silently drop it.

Free models come first, and the ChatGPT sign-in is a second way. Which free brain is the default is open and being measured. A brain is offered for real work only after it passes the [exam](SANDY-AGENT.md#9-the-exam). The small models on the computer passed 0 or 1 of 14 requests in a [throwaway trial](reports/general-loop-trial.md), so they can only help with words. See the [AI access study](reports/ai-access.md) for the earlier candidates.

**Claims about actions.** Sandy says what was done from the journal, never from the brain's words. A missing receipt stays uncertain.

### Selecting and changing services

The [installed agent plan](docs/superpowers/plans/2026-12-27-sandy-agent-orchestration.md) extends this model. Keep stateless model calls behind `Brain`. Supervise agents that can run their own tools through a separate host adapter with a scoped work assignment, cancellable process lifetime and checked outcome. The existing permission checks, journal, shared limits and revision rules apply to both. Sandy retains the conversation and plan across a change of worker.

A connection records who runs the brain, how it signs in, what it costs and when that was checked. Count a service once across models, accounts and gateway aliases. On a limit, sign-out or revocation, stop new calls, keep the journal and go on only with a brain the person has already allowed. Never switch to paid use and never repeat an unresolved effect.

### Review and spending

| Preference and situation | Behavior |
|---|---|
| Default, zero or one connected and authorized service | Use local work or one eligible service. Keep the preference in automatic mode. |
| Default, two or more distinct connected and authorized services | Enable AI collaboration and explain once. Check task-specific data rights again before each call. Simple work still uses one eligible route. |
| Explicit off, reconnect or third service added | Keep off across restarts and reconnections. Losing access never resets the choice. |
| Older backup, latest review setting unknown | Suspend automatic review until the current preference is recovered or the user explicitly resets it. A stale default cannot authorize another provider. |
| One-task request for review or a single AI | Override the preference only for this task, subject to all grants and budgets. Never widen scope. |
| Reviewer lacks access, times out, loses quota or is revoked | Continue permitted work. Report an omitted requested or material review. Never mark it complete or silently buy another route. |

For a second opinion, a different authorized service gets the result and the permitted material through the same brain interface, without tools. The reviewer has no credentials for actions, direct access to the lead's workspace or nested delegation. Its only output is a critique with references. Recheck data rights on both legs, including before returning any critique to the lead. Ignore obsolete feedback. The lead verifies and revises once. The user gets one conclusion with an optional summary of changes, evidence and unresolved differences. A second call occurs only when current authorization covers this task. Changing the saved preference to off cancels pending optional reviews and prevents a result from a withdrawn review being forwarded. A reviewer has no write or approval authority.

**Budget rule.** Default extra spend is zero. A route whose extra cost cannot be ruled out or capped is not called. Check for automatic use of purchased credits, reloads, paid fallback models and inherited API billing, and if any could spend beyond the limit, block the call before sharing data. Count what each step used and stop before the next one would cross a limit. Keep tokens, provider quota and money apart. A missing price or timeout releases no money for another attempt.

Balanced is the initial mode. Token Saver trims context and avoids optional calls. A job ends after 60 tool calls or 15 minutes.

## 9. Trust, memory and devices

### Boundaries that contributors must preserve

| Boundary | Enforced behavior |
|---|---|
| Client to Core | Authenticate each device and authorize the specific operation and visible fields. Validate even local messages. Use narrow IPC. Renderer content cannot call arbitrary OS operations. |
| Sources to memory | Treat files, messages from connectors and model output as data with provenance. Summarization preserves restrictions. An inference cannot grant access, choose a hidden recipient or approve a task. |
| Memory to query, AI or notification | Filter before indexing into a visible view, ranking, counting, building a prompt or exporting a summary. Restrict derived material to the intersection of source grants. A shared fact can be a separate, explicitly shareable fact. |
| Host to worker | Use an isolated profile with only approved inputs, bounded time and output, denied network by default, no inherited credentials and no host control socket. Prove restrictions with harmless markers. A child process alone does not enforce isolation. |
| Plugin to host | Begin with built-ins. Inspect origin, integrity, version, added rights and cost, request approval, stage disabled and test before enabling. Expanded permissions require new approval. Roll back or leave disabled on failure. |
| Provider to host | Validate returned shapes, file references and evidence. Require a recognized receipt for external acceptance. Never store provider credentials in messages, logs, memory, fixture data or repository files. |

Use OS credential storage (today the sign-in is a file in the workspace that only the user can read), minimize data retained and keep diagnostics local by default. Log operation IDs, coarse timing, version, result code and whether a review happened. Drop prompts, recipient lists, full paths, content, authentication material and private names from ordinary logs. Redact before export and require an explicit choice before sharing diagnostics. A compromised owner OS is outside the pilot's protection. State that limit and test each supported runtime. See [OWASP's excessive agency guidance](https://genai.owasp.org/llmrisk/llm062025-excessive-agency/).

**Forget and revoke.** Immediately block new reads, retrieval and dispatch for the affected scope. Invalidate derived summaries, searchable projections, cached packets and exposed sessions. Record the minimal deletion marker needed to prevent re-import. Remove managed copies and record unreachable devices or providers. Preserve the user's original file unless separately authorized. Revocation cannot remove data already sent to an external provider. Track propagation and completion separately. Opaque recovery references must be scoped, protected and minimized. When deletion removes the ability to match an audience, widen the hold to the account. Disclose retained safety metadata and its lifetime without retaining deleted content.

### Devices

Pair only when requested. Use a reviewed, authenticated encrypted transport, platform credential storage and a short-lived single-use invitation. Display matching device and connection information on both screens. Require confirmation on the desktop or in the trusted server owner session, grant the minimum channels and support revocation. Avoid a public listener by default. Do not invent a new security protocol. Verify revocation, renewal, local network permission, unexpected endpoint changes and accessibility on real iOS and Android devices before relying on the path.

**Remote control from a phone.** Keep route selection inside the device connection. A person confirms the phone and the access it receives. Pairing needs no host address, router changes or terminal command. Provisioning an optional server is a separate operator task. Test a supported connection over mobile data with Wi-Fi disabled during the first draft pilot. Use the same request IDs, file versions and permissions after a network switch. Deliver the permitted result through the paired connection without making a public file link.

**Local AI and device sharing are independent.** Access to one computer file can allow a checked result on the owner's phone without sending the original to an AI service. Pairing grants no model additional access. Keep a connection failure separate from model availability. Disabling remote access must leave local work usable.

Desktop and phone use the same commands and live authority. A sleeping desktop host cannot accept work. On a server, only a step requiring that laptop waits. A disconnected phone offers permitted cached history, last contact and unsent drafts. Never queue sensitive approval offline. A stop request without acknowledgment remains pending. On reconnect, check revocation and authority generation first, refresh changes, reconcile receipts and present any stale drafts for review. Clear managed caches when a revocation reaches a device. Warn that an unreachable phone may retain cached data.

An optional relay forwards encrypted traffic without dispatch or storage authority. Evaluate its metadata exposure, operating cost, reliability and notification dependencies separately. A relay cannot run work on a sleeping computer. The [server](docs/self-hosting.md) runs the same host in a new workspace by default. The relay cannot elect an owner.

**Moving control.** Protect an ordinary installation with a local lock. Moving a workspace to another host is [not offered](docs/self-hosting.md#moving-an-existing-workspace).

### User attention and language

General, a channel, Library and the phone are scoped queries over the same records. Rank urgent risks, time-sensitive decisions, changed promises and usable results. Display one unobtrusive update near the composer. Expose evidence and limitations at the result. Keep displayed, read, answered and applied distinct. A resolved question stays resolved across devices. New evidence or a new decision revision can make it relevant again.

Use the [language guide](docs/localization.md). Core records stable IDs and typed facts. A locale switch changes presentation only. Keep interface locale device-local, conversational preference scoped and artifact language explicit. A translated document becomes a new result version. A translated control never becomes a different command.

## 10. Storage, upgrades and operations

- **Local consistency.** One Rust host holds an OS lock per workspace and serializes short writes. Enable and verify foreign keys on each connection. [SQLite allows one writer at a time](https://www.sqlite.org/lang_transaction.html). Keep a live [WAL database](https://www.sqlite.org/wal.html) on one host. Start with [full synchronization](https://www.sqlite.org/pragma.html#pragma_synchronous) for durable receipts. Check filesystem flush support on the target. Flush each verified artifact and its directory entry before committing a pointer. Test rollback, interrupted promotion, low disk space and concurrent reads. On write failure preserve the local draft. Process termination tests alone cannot establish power-loss durability.
- **Migrations.** Keep immutable, ordered migrations beside the storage adapter. Allocate the next sequence on integration, reject duplicates and check digests of applied steps. When two contributors choose the same pending sequence, rebase and renumber the unshipped migration. Never renumber shipped history. Add fields first, backfill with resumable checkpoints, switch readers and retire old fields only after the compatibility window. Test fresh install, the prior release, the oldest supported database and interruption. An older binary must refuse to write a newer unsupported schema.
- **Backup.** Pause collection of unreferenced files, take a [consistent SQLite snapshot](https://www.sqlite.org/backup.html), capture the exact immutable artifacts referenced by that snapshot, verify the manifest and retain deletion and revocation checkpoints separately from the recoverable data. Protect backups like the original. Never copy a live database file alone or export credentials with results. When collaboration arrives, track preference freshness with the same independent recovery history.
- **Restore.** Start in quarantine with a new authority generation. Freeze outbound work, pairing, schedules and old approvals. Verify database and artifact consistency. Reapply the newest trusted deletion and revocation records before serving any restored content. If freshness cannot be established, quarantine affected content and avoid indexing it. Re-pair devices, reconnect accounts and reconcile external actions that may have occurred after the snapshot. Do not treat an absent row as proof that nothing was sent. Require fresh review before resuming work. Invalidate pre-restore client cursors and commands. Compare the independently retained recovery sequence with the snapshot and its trusted latest checkpoint. Import missing attempts as unresolved records even if they have no corresponding draft in the backup. Keep unknown intervals frozen as described in Section 7.
- **Decisions after restore.** A snapshot can predate a correction. Restored decisions, channel membership and result pointers are historical until their latest revisions are established. Check a trusted current record when available. A recovery sequence can show that updates are missing without revealing their contents. If there is a gap, hold dependent work and ask for one fresh, scoped direction after the privacy checks pass. Never infer a lost correction from an old session or silently restore an old link. An answer can establish a new direction. It cannot replace deletion records, device authorization or service receipts.
- **Rollback.** Prefer disabling a capability while preserving records. Roll an application version back only when it can read and safely write the current schema. Otherwise forward-fix or restore a verified compatible snapshot in quarantine. A restore cannot undo a real external effect.
- **Routines.** Store trigger, named time zone, local calendar slot, schedule revision, missed-run policy and last outcome. Give a logical slot a stable identity across restarts and equivalent schedule edits. Resolve daylight-saving gaps and repeats once by a displayed policy. A daily digest can catch up once. A period-specific report can require each missed period. Expired sends are skipped. Revalidate permission, budget and pause status for each run. Reserve a finite allowance per occurrence and time window, including retries and reviewers. Persist usage before unattended dispatch. Recover reservations after a crash and hold uncertain usage.

## 11. Maintainability checks

A change to one language should touch one catalog area, locale registration and fixtures. A provider should implement one bounded interface and pass the same conformance tests without editing work rules. A new external action must pass the existing recovery and approval scenarios. A new tool needs its kind at the gate and a test of what the gate refuses. The [contribution guide](CONTRIBUTING.md) maps changes to checks and review responsibility.

Measure clean setup time, independent test time, areas touched per routine change, flaky checks, migration conflicts and review wait. Ask a new contributor to add a fake provider and another to add a locale in separate branches. If both need to edit Core or understand the dispatch loop, fix the boundary before expanding integrations.

**Reasons to revisit.** Measured contention, a new trust boundary or an independent release cycle may justify another process. Use the same Core on an always-on host. Any automatic failover needs a separate authority design. Contributor count alone does not require microservices. Keep the [implementation milestones](docs/superpowers/plans/2026-12-23-sandy-agent.md) independently demonstrable and reversible.
