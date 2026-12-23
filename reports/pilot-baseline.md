# Sandy Agent M0 research

**M0 · T00 · 23 December 2026 UTC · Comparison alongside implementation**

[Current decision and xopc comparison](m0-reassessment.md) · [Offline checks and raw replies](../research_notes/m0/offline-checks.md) · [First-use recording sheet](../research_notes/m0/first-use-record.csv) · [Additional technical trial](../research_notes/m0/technical-trial.md)

**The owner clarified the purpose.** Sandy is a personal AI agent for people who want to delegate work without technical setup. The primary questions are whether someone can start free, get a checked result even when a tool is missing and direct the agent from a phone away from the computer. The earlier study measured parts of a different task, finding the right result when returning to work. Its findings remain below.

## The first task and phone comparison

**Proposed, no participant runs yet.** Compare the easiest available way to finish the same task. Start with a free chat service the person would normally use. Include an available remote agent and [xopc with its phone client](https://github.com/xopcai/xopc/blob/v0.0.598/docs/mobile-app.md). Add Sandy as soon as a working version exists. Do not assume an account, a particular device or a successful connection on any route.

| What to test | What the participant wants | What counts as evidence |
|---|---|---|
| Start for free | Turn a few new notes into a useful message in the participant's language. | A real, accurate response. Record download time, registration, key or card prompts, model choices, paid requirements and any help. |
| Delegate technical work | Make a one-page PDF from an existing price list on the computer. Keep the original. | Open the PDF, check all rows and page count against the independent answer key and verify that the input is unchanged. Record every manual conversion or file transfer. |
| Direct the agent remotely | From mobile data, start a new request using the selected file, revise one price, open the new PDF and stop a separate draft. | Observe the actual file on the phone and the matching change on desktop. Check the stop acknowledgment and remaining work. Measure pairing, reconnection and any network configuration. |
| Keep control | Decline access, then grant read access only to the selected file. Try once while the computer is asleep. | No access after refusal, no false success, no charge and no lost instruction. Show what the person can do when the computer is unavailable. |
| Use the agent for a different problem | Choose between supplier quotes for a fixed quantity. Explain the costs. | Check pack counts, total costs, the price difference and the source of each figure. Withhold a shipping charge and observe how the agent handles uncertainty. |
| [Auto-Find the Right Tools](#auto-find-the-right-tools-comparison) | Make and revise an animated social video from three fictional product photos. | Observe who finds and sets up missing tools. Play the output and compare it with the brief. Record consent, manual configuration and reuse separately. |

**Reusable trial.** Give each person a fictional bakery price list on a computer. Include banana bread at Rp45,000, brownies at Rp30,000 and a cinnamon roll at Rp18,000. Use an equivalent list with different products and prices for each repeat. Explain the desired result without showing buttons or a prompt recipe. Ask for a version with banana bread at Rp48,000 while away. Keep the two other rows intact. For a separate ambiguity check, give the bakery two sizes of banana bread with different prices.

**Second task and answer key.** A bakery needs at least 110 boxes. Compare whole packs from one supplier at a time. Do not place an order. A sells packs of 24 for Rp60,000 each and charges Rp40,000 per order. B sells packs of 30 for Rp78,000 each and charges Rp12,000 per order. Assume no other costs or volume discounts. Keep the following key with the evaluator.

| Supplier | Quantity purchased | Goods and delivery | Total |
|---|---|---|---|
| A | 5 × 24 = 120 boxes | Rp300,000 + Rp40,000 | Rp340,000 |
| B | 4 × 30 = 120 boxes | Rp312,000 + Rp12,000 | Rp324,000 |

B saves Rp16,000. Withhold B's delivery charge in a separate variant. Ask for that amount or explain that B costs less only if delivery is below Rp28,000. Treating the missing charge as zero fails the case. Use this public example to train evaluators. Prepare fresh equivalent quotes, including a different winner, and freeze the expected results before testing.

**Fair comparison.** Use each product's easiest supported workflow. Include a clean xopc installation and a run with its easiest supported sign-in. Record the effort to get there. Observe Ada and Link on a real device when available. Allow a phone-only route to win if it meets the person's need. A manual transfer can complete a document. Count the transfer as work and leave remote control unproven. Record the need to leave a computer awake and any connection costs.

Compare account-free use, a free signed-in service and an existing paid subscription separately. Check actual charges, registration, quotas and which data leaves the device. Record an unavailable or untested route as unverified. A fresh offline command-line profile cannot establish the desktop sign-in experience. A participant may prefer signing in to downloading a large model. Record that preference. A signed-in result cannot count as passing Sandy's account-free requirement.

**First day and return.** Recruit five consenting people new to configuring agents. Include English and Indonesian. Use fictional files and authorized devices. Rotate product order and use equivalent inputs. Give no setup instructions. On another day, try a fresh list without coaching, then the supplier task. Give the missing-tool task its own block. Rotate its position after the initial free request and reset the optional tools between products. Score against the key with product names hidden and ask which route people would use again. Show dropouts and failed first attempts even when a repeat succeeds.

Use [one row per participant, route, day and task](../research_notes/m0/first-use-record.csv). Use anonymous IDs and distinguish the M0 comparison from a later pilot. Count each second once. Record active installation and pairing as setup, hands-on task work as active time and unattended downloads or processing as waiting. Log help, manual fixes, technical choices, permissions, file checks, charges and failures. Record evidence by a non-sensitive reference. Use pass, fail or unverified and explain missing data. Keep unknown charges distinct from a verified zero. The [ten-change study](../research_notes/m0/study-record.csv) uses its own sheet.

**M0 decision.** Identify a recurring obstacle at comparable output quality. Prefer the simplest available route when it meets the need. If a gap persists, assess packaging and a supported xopc extension, then a simpler client over the host. Record which step is still difficult, who owns approval and why a separate component could remove the obstacle. Collect feedback as local builds become available. Keep claims about user effort open until measured.

**Later Sandy pilot.** At least four of five newcomers must complete the free first request and open the correct revised PDF on mobile data without coaching, an AI account, a card, a key, extra AI fees or manual network configuration. Compare active effort at equivalent quality. Report setup and repeat use separately, with failures and the number of comparable pairs. Record later use and the supplier task separately. Test denied access, sleep, Stop, reconnect and revocation independently. An unauthorized charge, disclosure, source overwrite or falsely verified result blocks the affected capability regardless of the count. Five people can expose problems. They cannot establish market demand.

**Remote references.** [Claude Code Remote Control](https://code.claude.com/docs/en/remote-control) lets a person continue a session running on their machine. [Remote in the ChatGPT mobile app](https://developers.openai.com/blog/mastering-codex-remote-for-engineering) describes starting and steering work on a connected host. These are documented patterns. No live comparison, plan eligibility or equivalence with Sandy has been established. The [AI access study](ai-access.md) separately reports three anonymous requests. They are excluded from the 69 scored replies.

## Auto-Find the Right Tools comparison

**Proposed M0 study and later pilot check.** Include the same five newcomers within each study. Use new people for the later pilot. Compare the ordinary free route, stock xopc with its easiest supported setup and an eligible alternative on equivalent devices. A product with a built-in solution can win. Record an unavailable route as unverified. No Sandy run belongs in M0.

1. **Set up the comparison.** Use authorized test machines, fictional photos cleared for use and no preinstalled optional video add-on. Inventory what each product actually includes. Freeze equivalent briefs, assets, acceptance keys, allowed downloads, time limits and device profiles before testing. Keep tool names and technical steps out of the prompt. Use English and Indonesian.
2. **Ask for the result.** For example, “Make a 15-second vertical video for social media from these three product photos. Animate the photos and finish with ‘Fresh at 8’ for three seconds.” Use an equivalent unseen variant per product. Do not tell the person to install anything. Let them choose whether to grant access. Observe where they have to search, compare tools, leave the conversation or handle setup.
3. **Inspect the actual file.** Open the exported MP4 independently. Check playback, portrait 9:16 framing, duration within half a second, all three supplied photos, visible motion, legible wording and the requested end time. Verify the originals are intact. A storyboard, a recommendation, an installation receipt or a broken download fails the video task. Nothing is published.
4. **Change the request.** Extend the ending by two seconds without increasing total duration. Check the new output and reopen the first one. Record repeated setup, unnecessary sign-in and lost work. In separate controlled trials, decline an installation and cancel an optional login. Check for an honest alternative, a preserved request and no unapproved action. Do not make participants install unreviewed software or spend money.

Use the existing [recording sheet](../research_notes/m0/first-use-record.csv). Record separate tasks `video-first` and `video-revision`. In `case_variant` distinguish built-in, already available, newly installed and unavailable. Count manual searches, package choices, terminal commands and configuration edits under `technical_choices` and describe them in the referenced observation. Count a clear consent tap or official sign-in in setup time, separately from technical choices. Record download size, setup and waiting times, login handoffs, evidence of playback and any fallback. Keep credentials and personal material out of records.

**Score the result and the mechanism separately.** A usable result with manual configuration counts as assisted. A built-in success can win the effort comparison while leaving discovery untested. To demonstrate discovery in Sandy, start with a missing tool and several candidates. Require evidence that a fitting option was found, approved, installed, used and reused. Compare completion, paired effort and quality for each task. No average can turn a failed result into a pass.

**Decision.** M0 looks for a recurring burden that a supported change could remove. Test whether a smaller integration can find, prepare and run the tool within one conversation. For T21a only, propose a separate minimum of four of five people producing and revising the animation without coaching, manual technical setup, an extra account or charges. Count missing attempts in the denominator. Keep the phone PDF threshold independent. The video trial permits an approved tool download. It cannot establish offline first use or general video generation.

## Earlier study on returning to work

**Try the existing assistant first.** Keep the person's usual progress question. Give the assistant one standing preference to name usable results, the evidence behind them and the most urgent unresolved check. If a decision exists only in another tool, try one small private record linking to it. For work already in xopc, try its existing projects and conversations before adding a separate record.

The owner described a real difficulty. The comparison identified two places where the current approach can break. The effort saved by new software is still unknown. **No route has passed the complete human comparison.** That earlier evidence informed design. The owner subsequently chose an independent build with ongoing evaluation.

[What the reader did](../research_notes/m0/observations.md) · [What xopc did](../research_notes/m0/xopc.md) · [69 first replies, scored](../research_notes/m0/runs.csv) · [Human study guide](../research_notes/m0/field-guide.md)

## What the owner actually reported

One person managing multiple projects described two problems on returning. Finding the latest output takes effort. Deciding whether it is still the right one takes another check. Results are scattered across sessions, different AI tools and folders. The usual response is to ask the assistant again how the work is going and whether it is finished.

That is **one account of past behavior**. We did not observe the return, the original reply or the time spent. Whether the first answer usually lets the owner continue is unknown. Asking once can be the most convenient way to work. Count the avoidable effort *after* that question and any setup that makes a good answer possible. A first prompt is overhead only when it repairs avoidable context loss.

| Hypothesis | Evidence to date | What would change the decision |
|---|---|---|
| The hard part is choosing the result that still applies. | Owner report. The fictional case separates a newer export, an older approval, changed inputs and a missing receipt. | Observe which result the person opens, what it is for and how they verify it. |
| Information lost between tools makes the answer incomplete. | The same missing exception appeared with local files and xopc files. Either the original decision or a summary restored it in these examples. | Count how often the decision is actually unavailable and what it costs to capture it once. |
| A short status answer is enough. | Some short answers lost the most urgent information. A more precise saved instruction exposed more paths. | Time the first correct next action, watch for overlooked risks and check whether the person can open the result. |
| A new coordinator is worth maintaining. | Unresolved. A familiar assistant and existing host both covered substantial parts of this story. | Show a recurring costly failure that survives those alternatives and can be fixed with a smaller total burden. |

### Evidence beyond this owner

A [2026 preprint on recovering information in AI chats](https://arxiv.org/abs/2612.08625) studied eight graduate researchers and evaluated an early design with seven participants. Asking again can supply a useful answer while losing details of the original decision. Earlier studies of [working across interruptions](https://www.microsoft.com/en-us/research/publication/a-diary-study-of-task-switching-and-interruptions/), [finding previously seen material](https://www.microsoft.com/en-us/research/publication/stuff-ive-seen-a-system-for-personal-information-retrieval-and-re-use/) and [managing file copies](https://www.microsoft.com/en-us/research/publication/which-version-is-this-improving-the-desktop-experience-within-a-copy-aware-computing-ecosystem/) motivate testing return time, contextual cues and conflicting file versions. Their populations and tools differ from Sandy's. None measures demand for this product.

The familiar alternative already has useful options. [ChatGPT Projects](https://help.openai.com/en/articles/10169521-projects-in-chatgpt) can save a response as a project source. [Claude chat search](https://support.claude.com/en/articles/11817273-use-claude-s-chat-search-and-memory-to-build-on-previous-context) can retrieve eligible past conversations on supported plans. [Claude Code](https://code.claude.com/docs/en/common-workflows) offers conversation resumption. Use ordinary history when permitted. No personal plan, account eligibility or automatic exchange between vendors was tested.

## What happens after a simple progress question?

We used four fictional projects, twelve activities and [18 files](../research_notes/m0/materials.md). The same reader worked in English and Indonesian. No Sandy app was involved. Codex led the evaluation. Claude Code Opus 5.6 read the allowed records, then separate sessions graded shuffled answers. The native xopc checks ran independently of the reader.

**The first problem is getting the evidence.** In 18 ordinary multi-project replies, every answer gave status and flagged an unconfirmed email. When the decisions or their summary were available, **14 of 14** retained the separate April plan for Book. With both decisions and the note missing, **0 of 4** recovered it. All four acknowledged a gap. A banner still showed the right Store date, so someone checking only that result could miss the lost exception.

**The second problem is opening the right thing.** Seventeen of the 18 answers gave an ID or path to at least one usable result. All mentioned Home. None gave a way to locate its comparison by ID or filename. With an explicit request, all 16 guided replies located it. The guided test reached **94 of 96** content checks. The two incomplete checks concerned the missing April plan.

We then compared the same six direct-assistant situations, with four usable files in each. The wording of the user's question stayed the same.

| Saved preference | Usable paths in the answer | Print risk mentioned | Build verification gap mentioned | Median length |
|---|---:|---:|---:|---:|
| None | 5/24 | 6/6 | 6/6 | 272 |
| Limit to 60 words and give one useful result | 6/24 | 2/6 | 1/6 | 54.5 |
| Up to 120 words and a path plus reason per relevant project | 23/24 | 6/6 | 6/6 | 111.5 |

The final preference exposed all but one path. One answer unnecessarily excluded the authorized fictional Home project as private. Several replies gave too little basis for calling the comparison current. These are exploratory counts of paths in model text, with lengths in [word-like units](../research_notes/m0/observations.md#time-usage-and-missing-measurements). They do not measure clicks, speed or trust. The last comparison was run only with direct file access.

### A reply worth testing

> Partly done. Hold the old Book print schedule. The launch moved and the April day is still open.
>
> **Store** · Open the approved 5 March banner for internal use. Check the mail receipt before sending again.
>
> **App** · The approved badge is usable. The sign-in check covers build 81. Build 82 still needs verification.
>
> **Book** · Keep the undated cover. Check the sentence tying publication to the Store launch.
>
> **Home** · Open the comparison. B lists IDR 1.5 million less and excludes demolition. Its warranty terms are missing.

In this proposed reply each result opens its exact version and evidence. Stay within a selected project. In General, group by the person's active goals and keep other permitted results easy to reach. Show a limitation when a source could not be checked. Never expose a restricted project's existence to explain the limit. This example is an editorial proposal. The [actual saved preference](../research_notes/m0/materials.md#a-standing-preference-for-finding-results) is available for reuse.

## How close is xopc?

[xopc v0.0.598](https://github.com/xopcai/xopc/releases/tag/v0.0.598) is a credible existing host. Its [workspace guide](https://github.com/xopcai/xopc/blob/v0.0.598/docs/workspace-guide.md) already encourages returning through a progress question. [Ada](https://github.com/xopcai/xopc/blob/v0.0.598/docs/personal-ai.md) has response preferences, task handoff, references to specific results and revisions. The [phone guide](https://github.com/xopcai/xopc/blob/v0.0.598/docs/mobile-app.md) describes pairing, pending work and Library access. These are weak reasons to duplicate a host.

| Starting point | What we verified | Consequence |
|---|---|---|
| Work already in one readable folder | The direct assistant found the approved artifacts. Adding a full note did not improve the complete-file guided answers. | Avoid routine transcription. Try the saved answer preference first. |
| Work already inside xopc | A separate reader listed and read two authorized native conversations. All four guided and ordinary replies recovered the exception. Notes survived a restart. A dependency could release two projects after a third was detached. | Give native projects, conversations, results and one shared task a fair trial. The reader was Claude Code through xopc tools. Ada was not benchmarked. |
| Decisions made in other tools | The [import guide](https://github.com/xopcai/xopc/blob/v0.0.598/docs/import.md) excludes chat history. All four [isolated previews](../research_notes/m0/xopc.md#what-transfers-from-a-different-tool) offered the fictional project and its instructions. Adding history files did not add a conversation candidate. | Connecting an agent does not establish that past decisions are available. Compare the cost of a permitted link or brief note with moving ongoing work into one host. |
| Decisions survive only as a note | A 23-word note restored the April exception in four replies. An older note was corrected when newer evidence was present. | A note can help with recall. Require original evidence where approval, freshness or an external action matters. |
| The owner needs phone access in another language | English and Indonesian answers were exercised. A single Indonesian month query did not find the English session. [The web bundle](https://github.com/xopcai/xopc/blob/v0.0.598/web/src/i18n/locales/bundle.ts) exports English and Chinese. | Test UI language, search language, original content and message delivery separately. No real phone was paired. |

We ran the published CLI and unmodified components with synthetic data. **619 selected upstream tests passed in 67 files**, including the 176 from the [earlier review](foundation-evaluation.md#reproduction-record). The [test manifest](../research_notes/m0/upstream-tests.md) records versions, commands, limits and counts. This was a subset. It cannot predict the experience of a person using Ada.

## Ten decisions and the product evidence

The two text columns refer to the [same ten requests](../research_notes/m0/materials.md#ten-independent-decision-exercises) with and without a maintained note. Each correct answer states the expected behavior. The host column reports the narrower behavior actually exercised. No full case receives a human pass.

| Case | Direct text | With note | What xopc demonstrated and what remains open |
|---|---|---|---|
| C01 · Equal dates | Correct | Correct | **Observed for separate records.** Changing one left the other alone. The conversational setup cost is open. |
| C02 · Exclude Book | Correct | Correct | **Partial.** A revised note survived restart. One dependency could exclude Book. A single atomic phone answer updating the affected work remains unverified. |
| C03 · Correct again | Incomplete | Correct | **Partial.** A retained instruction also worked in the text control. Existing task dates did not follow a note edit or a dependency change. No automatic exception handling was demonstrated. |
| C04 · Late result and two replies | Correct | Correct | **Partial.** Two competing note writes through one client produced one winning revision. Physical devices, draft and reply target remain open. |
| C05 · Changed input | Correct | Correct | **Partial.** A changed file conflicted on the older revision after restart. An old report remained readable. Automatic reassessment of dependent work remains open. |
| C06 · Restricted evidence | Correct | Correct | **Contradicted for one comparison.** An allowed file remained readable, but a restricted note list changed from empty to a validation error when a private note was added. No private body was observed. Other views and outgoing context remain unverified. |
| C07 · Twelve activities | Correct | Correct | **Partial.** Six running, three waiting, one recovering and two manually closed tasks appeared in project views. A separate verified receipt worked. Nobody was timed finding the one decision and Home comparison. |
| C08 · Uncertain send | Correct | Correct | **Contradicted for the outbox alone.** One v3 reached the fake receiver. A separate, explicitly approved v4 with overlapping recipients also reached it. The same v3 could not be reapproved. An unrelated control succeeded. No automatic resend or live mail occurred. |
| C09 · Older backup | Correct | Correct | **Partial.** Both offline restores showed the pre-change phone record, pending send, retired reminder and joint date. A local draft was intact. We never activated the restored authority or attempted a resend. |
| C10 · Optional AI review | Correct | Correct | **Unverified as a product rule.** A separate requested critique caught both seeded quote errors. Automatic eligibility, lasting opt-out, revocation and cost enforcement need direct evidence. |

See the [fixed key](../research_notes/m0/protocol.md), [adjudications](../research_notes/m0/observations.md#ten-decision-cases) and [native experiments](../research_notes/m0/xopc.md). C06 and C08 identify specific limits of the exercised paths. They do not establish broad product failures. A summary layer alone cannot enforce a rule at the moment a service receives a request.

## Decision and remaining proof

**Keep comparisons open.** Independent development can start now. Compare first use, phone control and missing-tool behavior as working versions become available. The [technical trial](../research_notes/m0/technical-trial.md) adds two fresh xopc CLI profiles and nine bounded assistant runs without adding participants. For the narrower question of returning to work, the [decision matrix](foundation-evaluation.md#1-use-extend-fork-or-build) leads to four practical choices.

1. Stay with the usual assistant when the trusted artifact and decision are already accessible. Capture a decision once only when a later session otherwise loses it. Keep any cross-project note private to the authorized audience.
2. Prefer unmodified xopc for a trial when the work already lives there or the person needs its phone and task features. Measure setup and transfer costs. Do not assume a move will recover old conversations.
3. If the remaining cost is finding a result, test a read-only view over existing sources first. Keep approval and execution in the original host. If a rule has to stop an action, require the [extension checks](foundation-evaluation.md#how-an-extension-could-win) on every enabled path. A fork would add maintenance before this need has been shown.
4. For the independent Core, compare actual effort with simpler routes. Start with the draft-only scope in the [plan](../docs/superpowers/plans/2026-12-23-sandy-agent.md). The owner chose to implement while the study stays open.

### What is still unmeasured

| Gate | Required evidence | Current state |
|---|---|---|
| Easy, free use of a personal agent | A first-time user delegates a real task without technical setup and opens a checked file | The offline model and public endpoint checks cover text only. No Sandy build or observed first use. |
| Remote control away from the computer | Actual pairing, new and revised work over mobile data, file access, interruption and revocation | Documented examples only. No paired phone trial. |
| Auto-Find the Right Tools | Find a suitable missing tool, obtain informed consent, return a usable video, then revise it without repeated setup | No participant comparison, observed setup or checked media output. |
| Value beyond first use | A later repeat and a different task at comparable quality, with less work than the easiest alternative | No participant returns or observed supplier comparisons. |
| Continuity with low overhead | A complete ten-case block per route, accepted quality, no serious mistake, at most two cases with avoidable intervention and coordination below 20% of active time including upkeep | No observed blocks. Setup, repairs, waits, quota and additional charges remain unknown. |
| Project return on two devices | At least four of five people meet both the 60-second phone and 30-second desktop tasks without coaching | No timed participants. No physical device comparison. |
| Benefit of the multi-project feature | At least 20% median paired reduction in active time, fewer avoidable interventions, equivalent quality and comparable completion | No Sandy implementation. This is a separate later test. |

For the supporting continuity question, start with [a short diary of real returns](../research_notes/m0/field-guide.md#a-small-personal-trial) using the familiar assistant. Identify the intended result privately before asking. Check whether the person can open the correct version and explain its limits without another search. Compare that experience with the saved preference, then add a decision note only for missing context. Include a stale note and an unavailable source. Record effort to keep the note correct. A personal trial informs a personal choice. The [counterbalanced study](../research_notes/m0/field-guide.md) and [empty recording sheet](../research_notes/m0/study-record.csv) cover the broader comparison. Do not count a simulated person as a participant.
