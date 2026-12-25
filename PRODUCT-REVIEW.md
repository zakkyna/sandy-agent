Older text. The cases in it are replaced by docs/real-cases.md.

# When the owner changes their mind

**Product and architecture review · 22 December 2026**

English edition of the review of the [owner's goals](CONTEXT.txt) and [original design](SANDY-AGENT.md). Dialogues and thresholds are proposals. The subsequent [foundation evaluation](reports/foundation-evaluation.md) covers alternatives and the [architecture](ARCHITECTURE.md) records the current recommendation.

**Scope.** This early review concerns returning to several projects. Its proposed research sequence is historical. Follow the [current delivery plan](docs/superpowers/plans/2026-12-23-sandy-agent.md#delivery-map) for implementation. The [M0 reassessment](reports/m0-reassessment.md) covers the primary goal of delegating work for free and using a phone away from the computer.

## Recommendation

**Keep one local authority. First find out whether a person can change one decision on a phone and leave without checking every task.** When the owner has to repeat the project history or discover the impact of a correction, extra agents add more work to supervise.

The beta [Claude Projects](https://code.claude.com/docs/en/claude-projects) experience already describes parallel work from one conversation, phone access and, for some plans, carrying decisions between projects. [Remote Control](https://code.claude.com/docs/en/remote-control) supports phone access to local sessions. Availability on the owner's account was not tested.

Compare the existing agent plus a short note listing active decisions, affected work, exceptions and last evidence. Include the time spent maintaining the note. If it suffices, the cost of maintaining another app, phone connection and set of integrations is hard to justify.

The decisive test is the **second change**. Once Book leaves the shared launch schedule, does it stay separate a week later, after a device change, an unrelated conversation and the loss of old AI sessions?

## Four moments to test

### 1. Begin in General without setup

Section 2 of the specification assumes linked projects and sharing permissions. Section 3.1 promises the user can start without setting either up. Test the latter first.

> **You** — Draft a promotion for February 26. Also plan the app release for February 26. Don't send anything.
>
> **Sandy** — I'll prepare both for review on February 26.
>
> **You** — Move the promotion to March 5.
>
> **Sandy** — The promotion moves to March 5. The release stays on February 26.

Coincidence does not establish a relationship. When the request and read permissions suffice, avoid asking the user to create a channel, choose a model or confirm a second time. If “move that one” is ambiguous, ask “Promotion or release?” Continue unrelated work.

### 2. One answer on a phone changes three pieces of work

Now use four channels and twelve activities. The owner has explicitly asked the promotion, release and book to share a date and allowed that decision to be shared.

> **Sandy** — I recommend February 26 for all three. February 12 would leave one day for printing. **Review date**
>
> **You** — Use February 26, except the book. Publish the book in April.
>
> **Sandy** — The promotion and release use February 26. Printing no longer constrains them. The book moves to April. Its printing day is still open. No announcement has been sent.

This response assumes the computer saved the change and verified the sending status. **The exception removes the reason for the original recommendation.** Honor the selected date and acknowledge that the constraint disappeared. Recheck before claiming February 12 is feasible.

When the user later says “Move the launch back a week”, only the promotion and release move. Keep an unaffected cover. Check language such as “published alongside the promotion” in the manuscript even though it contains no date.

### 3. Say what a result is ready for

The morning comparison can be ready for reviewing prices while warranty terms remain unverified. It may be premature to select a contractor. Add a difference that would change the decision.

> **Home** — The quotes look close, but B excludes demolition. I'm still checking the warranties. **Compare quotes**

If known information could reverse the choice, surface it in the first summary. A user should not have to read every source to discover a material limitation Sandy already knows about.

### 4. Separate permission from evidence of an effect

Only display the state supported by the available evidence for announcement version 3.

| Known state | Phone copy |
|---|---|
| Offline before approval | “The draft is on this phone. Review it when the computer reconnects.” |
| Connection lost after tapping Send | “I'm checking whether the computer received your approval.” |
| Computer accepted the approval and has not started | “Approval received. Sending hasn't started.” |
| Attempt made, no conclusive response | “The announcement may have gone out. I haven't sent it again. **Check status**” |
| Service confirmed acceptance | “The mail service accepted version 3. **View receipt**” |

**Check status** only looks for evidence. Explain when the provider offers no lookup. Sensitive approvals stay out of offline queues. Approval must still be valid upon receipt and immediately before dispatch. Expiry says nothing about a prior attempt.

**What if version 4 is ready?** Link it to the original announcement. Hold the whole send while version 3 is uncertain and any audience overlaps. Keep the recipient list intact. If an urgent correction is required, prepare a self-contained correction, explain who may already have received version 3 and request specific approval. An unrelated message to the same person can proceed.

## Changes to the six flows

Keep General, optional channels, the original-message marker, evidence and controls. Reduce the number of concepts a user must learn.

| Flow | Recommendation |
|---|---|
| First use | When a check was already requested and permitted, give the first finding immediately. Avoid asking again. |
| General | One gentle reminder while typing. On return, lead with unresolved risks, decisions with deadlines and important results. Skip empty sections and repetitive reports. |
| Channels | When linking, offer narrow sharing such as “Share only the launch date with these three channels?” Moving a discussion grants no further access. |
| Parallel work | Pin the reply target as composition starts. On revision, show the difference without redirecting the reply. Connect old messages to current results. |
| Decisions and approvals | Show scope changes once. Explain when the rationale disappears. Bind external approval to reviewed content and target. |
| Library | Lead with **Results**. Reach sources, versions, evidence and memory corrections from a result. Move administration of devices, tools and usage to settings. |

## Architecture boundaries

One modular local application suffices for a pilot. Core owns authoritative decisions, permissions, budgets and versions. Desktop and phone read permitted views. AI interprets and proposes. Workers return candidate results with evidence. Only a Core-controlled route may modify an original or act externally.

### Start with three kinds of work record

- **Message** records the channel and reply reference. A short question can end here.
- **Work and its result versions** record the promise, constraints, completion criteria, sources, evidence and remainder. Create work when something will be awaited or kept. One message may request several outcomes. A result need not exist yet.
- **Versioned decision** records the source, included work and exceptions. A worker starts with pinned decision and source versions. Its provider session is disposable.

These are conceptual groups. Access controls, usage limits and attempt history are required from the first agent. One-time consent and service receipts are required before external actions. General, channels, search and summaries share the same underlying records.

### Four rules for trustworthy state

1. **Save the whole scope.** Accept one valid answer per revision. Save the date change and the Book separation together. Execution can follow. Check late phone answers against the version they addressed. Never silently reinterpret one as a new instruction.
2. **Limit repeated work.** Core can know which sources a model saw without knowing which affected every sentence. Start with explicit references. Recheck potentially affected work and hold only what remains uncertain. Measure unnecessary holds. Avoid a graph of every sentence.
3. **Check permission before selecting context.** Reading a summary, changing a decision and sending data to a provider are separate rights. Revocation affects derived summaries, indexes and exposed sessions. Recheck externally edited files and avoid inventing the reason. Documents cannot grant access.
4. **Recover conservatively.** A 10 AM backup can predate a 10:05 email and a 10:10 phone revocation. A restore must leave devices, routines and old queues inactive. Reconcile receipts and file state first. If the latest deletion list is unavailable, quarantine affected sources and explain the recovery limit.

### Simplify technical choices

**Computer and phone.** Let a user know before leaving if a deadline depends on the computer remaining awake. Show last contact while disconnected. Stop remains pending without an acknowledgment. Test local networking first, cellular separately, including closed-app notifications and revocation. A shared web client is worth testing, subject to [Apple's Home Screen and permission requirements for Web Push](https://developer.apple.com/documentation/usernotifications/sending-web-push-notifications-in-web-apps-and-browsers).

**Agents and capabilities.** Try one controllable integration first. If its built-in powers cannot be bounded, restrict it to a demonstrably isolated analysis route or exclude it. Check at execution as advised in [OWASP's agent guidance](https://cheatsheetseries.owasp.org/cheatsheets/AI_Agent_Security_Cheat_Sheet.html). A direct Claude Code consultation for this design does not establish product rights for Sandy. Verify [Anthropic's conditions](https://code.claude.com/docs/en/legal-and-compliance), data permissions and billing per integration.

**Routing.** Start with Balanced and a Token Saver switch. Prefer local search, a light model for easy-to-check summaries and a stronger eligible model for hard diagnoses. Share one budget across branches. Serialize uncertain quota use. Block paid routes when zero extra cost cannot be enforced. Record tokens, quota and money separately.

**Skills, tools, plugins and routines.** Use authorized features first. Explain purpose, access, cost and alternatives before installing anything. Once approved and tested, continue the original request. Repeated corrections can suggest a routine. Start with a recurring draft that can be paused and revoked. Keep installation, data access, scheduling and sending rights separate.

**Later choices.** SQLite and local text search are sufficient candidates. Test client technology before committing to it. Leave an interface for remote workers without adding another authority. Defer self-learning routing, a broad plugin catalog and 24-hour scheduling.

## How to challenge the recommendation

### Before building

Use ten representative changes of direction with the current agent and one decision note. Use fictional material for sensitive cases. No real mail.

| Example | Expected behavior |
|---|---|
| Two independent identical dates, then change one | Keep the other unchanged. |
| Separate Book, leave and change the shared date again | Preserve April with no guessed printing day, keep the cover and recheck linked wording. |
| A new decision arrives during a reply to an older version | Prevent silent authorization or overwrite. |
| User changes a source externally and returns after session loss | Notice the change without requiring a complete restatement. |
| Similar-looking quotes differ in scope | The difference is clear in the first summary. |

Record session hunting, repeated explanations, setup, status checks and repairs. Count necessary human choices separately.

Keep the simpler method if no more than two of ten changes need avoidable intervention, coordination takes under one fifth of active time and there are no high-impact mistakes. Investigate any failed condition. Ten examples are indicative.

### If the problem is demonstrated

- **Understanding.** Aim for four of five people to explain the effect, exclude Book and find the Home result in one minute on the phone without a process list. On desktop, allow 30 seconds to describe the change and show the evidence. Test a lost connection without coaching.
- **Value across days.** After authorization, compare equivalent tasks with alternating order and the same models where possible. Include corrections and note maintenance in active minutes per accepted result. Target a median reduction of at least 20% and fewer interventions at equivalent quality. Report failures, waiting and missed deadlines. Defer expansion for a small difference.
- **Reliability.** Keep U01–U12. Measure unnecessary holds for U02, old-reply behavior for U03, cross-version sending for U04, revocation after summarization for U05–U07 and old-backup recovery for U11. Evaluate Token Saver separately. Any unauthorized action, disclosure or unsupported success fails the corresponding check.

A written walkthrough can test comprehension today. An initial technical pilot needs drafts only. Demonstrate recovery with a fake provider before any real delivery. Comprehension alone cannot establish safe execution.

## Review background

Codex led the evaluation. Claude Code Opus 5.6 independently reviewed both original documents, discussed an alternative design and challenged the evaluation draft in three separate sessions. The same model had participated in the original design. No user comparison had been conducted.

Two suggestions were narrowed. Late approvals should expire, but a ten-minute limit has no supporting evidence yet. When version 3 is uncertain, a resend after a single warning is too permissive. Hold repetition and handle a necessary correction separately.
