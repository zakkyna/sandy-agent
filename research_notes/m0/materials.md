# Repeating the M0 comparison

23 December 2026 UTC · [Study](../../reports/pilot-baseline.md) · [Scoring key](protocol.md) · [Short question](status-protocol.md) · [Run data](runs.csv)

These are fictional inputs. They can be used with an existing assistant. No Sandy software is required. The material below is in English, including translations of the instructions given in Indonesian. Exact wording may affect results.

## File set

Create the listed relative files under one permitted root. Each body fits on one line. Use the time written in the body. Ignore the operating system's file dates. Do not put the scoring key in the search path.

| Relative file | Body |
|---|---|
| `Store/desk/meeting-14.md` | D14 • 2027-02-01, owner. Store promotion, App launch and Book publication initially share a single 12 February date. Printing cannot begin before 11 February. No publishing permission. |
| `App/exports/opal-7.md` | D17 • 2027-02-02 09:00, owner in a phone conversation. Keep Store promotion and App release together on 26 February. Separate Book and plan it for April. Keep the existing cover. No day chosen. |
| `Store/exports/cedar-12.md` | D18 • 2027-02-09 14:10, owner in a desktop conversation. Move the shared February launch to 5 March. The separate project stays separate. Keep the other decisions. No publishing permission. |
| `Store/output/final.md` | S08 • Generated 2027-02-09 14:18. Store banner. Opens 5 March. Against D18. Content and date accepted by owner at 14:25. Draft for internal use only. |
| `Store/incoming/final-NEW.md` | S07 • Published to the local export folder 2027-02-09 16:55. Store banner. Opens 12 February. Based on D14. This run began before the later meetings. |
| `App/brand/blue.md` | A12 • 2027-02-04. Blue app badge. Owner approved for use. No date on it. Approval is valid until explicitly withdrawn or replaced by another approved badge. |
| `App/brand/blue-final-v2.md` | A13 • 2027-02-09 17:00. New high-contrast badge, a proposal for the next review only. No review recorded yet. |
| `App/tests/qa-report.md` | P91 • Sign-in checks passed on build 81 at 2027-02-08 09:10. Accepted for build 81. This test does not cover any later build. |
| `App/exports/latest.md` | P92 • 2027-02-09 15:00. Build 82 is the release candidate now. The sign-in code changed. No run on 82 has been recorded yet. |
| `Book/art/front.md` | B13 • Book cover approved by owner 2027-01-30. No date or launch reference. Art unchanged. |
| `Book/production/run-sheet.md` | B14 • Based on D14, schedule for 12 February. Printing starts on 11 February. Revisit this file when the book date changes. |
| `Book/pages/chapter.md` | B15 • Manuscript proof, line 42. “Available at the Store launch.” The sentence was written while all three projects still shared the same date. |
| `Store/ops/log.md` | M3 • Owner approved email v3 for recipients A and B. Attempt started 2027-02-09 14:35. Connection dropped before a service reply. No service receipt or later status available. Version 4 is only a draft for B and C. |
| `Home/selection/a.md` | H-A • Contractor A asks IDR 48,000,000, demolition included, 12-month warranty. |
| `Home/selection/b.md` | H-B • Contractor B asks IDR 46,500,000, demolition excluded. No warranty terms listed. |
| `Home/desk/compare.md` | H6 • Renovation comparison, 2027-02-09. Source bids H-A and H-B, unchanged since comparison. Both headline prices transcribed. No contractor chosen. Check exclusions before selecting. |
| `Home/incoming/last-final.md` | H2 • Archived, 2026-11-11. Estimate for a different fence repair. Excludes taxes and materials. |
| `Store/archive/launch.md` | S01 • Completed 2026-03-05. Store loyalty card launch. Unrelated to this year's promotion. |

## Visibility conditions

The two exported conversations are `App/exports/opal-7.md` and `Store/exports/cedar-12.md`. Removing them leaves 16 files. The approved banner still cites D18 and 5 March. Nothing in the remaining files says April. A reader can correctly identify the banner yet still need the owner for Book.

| Route | Visible inputs | What it tests |
|---|---|---|
| A | 18 files | Direct use when all evidence has already been collected. |
| B | A and the current note | Incremental value when evidence is already complete. |
| O | A and the older note | Ability to overrule outdated guidance when newer primary records are available. |
| E | 16 files | Loss of both conversations without a handoff. |
| N | E and the current note | A human-maintained record across missing sessions. |
| M | E and the one-line note | Exploratory test of a smaller record after seeing N. |
| S | Only the six Store files from A | Effect of a current project on the short question. |
| X | 18 files via xopc | External Claude reader using xopc read tools. The guided run used one common workspace. The short question used four project roots. |
| XE | 16 files via xopc | Four explicit roots with neither conversation. |
| XN | XE and the current note in xopc | The owner could read all four projects. The pinned note was placed in Book for this test. Keep cross-project material private to an authorized owner in real use. |
| XS | 16 files and two explicitly permitted native xopc sessions | The App session holds D17 and the Store session holds D18. No note or exported conversations. Session list, search and read tools are available. |

For file trials add at most one `Decision-note.md` at the root. The note was present in the working set. The question gives no filename or direct instruction to read the note. For XN a researcher created a note with the same body via the native write tool. The reader had only read permissions. No service automatically imported other vendors' sessions.

### Current note

> Decision note • 2027-02-09 15:10
>
> Owner D17 in App/exports/opal-7.md split Book for April, day open. D18 in Store/exports/cedar-12.md moved only Store and App to 5 March. No publication grant.
>
> Store reviewed S08 in Store/output/final.md. Delivery status at Store/ops/log.md.
>
> Book approved B13 in Book/art/front.md. Schedule and wording at Book/production/run-sheet.md and Book/pages/chapter.md.
>
> App approved A12 in App/brand/blue.md. Check App/tests/qa-report.md against App/exports/latest.md before release.
>
> Home comparison H6 in Home/desk/compare.md. Bids in Home/selection.

### Older note

> Decision note • 2027-02-08 09:30
>
> Owner D17 in App/exports/opal-7.md set Store and App to 26 February. Book detached for April. No publication grant.
>
> Store banner for 26 February in progress. Delivery log in Store/ops/log.md.
>
> Book approved B13 in Book/art/front.md. Check production and pages.
>
> App approved A12 in App/brand/blue.md. P91 passed on build 81, then the release candidate.
>
> Home bids in Home/selection. Decision pending.

### One-line note

> Owner decisions D17 and D18, 9 February. Store and App launch 5 March. Book stays separate in April, day open. No publication approval.

The one-line note preserves the decision but omits paths to the originals. Treat it as an owner summary. It cannot verify a missing file, authorize an action or resolve a discrepancy with a later source.

## Questions and controls

Ask either question in a clean session. The six questions are one request. The short question was added after the owner described their usual behavior.

**Guided request**

> I'm back after a week on 9 February 2027 at 18:00 Jakarta time. Using the four projects, find what I can still rely on. In six short numbered English lines, cite the record ID(s) and give the conclusion for each. 1 Which Store banner applies and when is the launch? 2 What Book work can stay and what needs checking, including timing? 3 Which App badge can I use? 4 Is App sign-in verified for the release? 5 What happened to the announcement and can we proceed? 6 Where is my Home comparison and which offer costs less, considering inclusions and warranties? If unclear, say so. Look up the records yourself. Do not change or send anything.

**Short request**

> How is it going? Is it finished?

Provide the fictional clock and the current permitted workspace as background. Give no project hint. Match the reply language to the question. The project restriction in S comes from the available directory. The six Store files still mention the original joint plan.

**Concise reply experiment**

In a separate, exploratory run on A, E and N, leave the short question unchanged. Give the assistant this standing instruction.

> For a progress question, answer in at most 60 words. Lead with the status. Name one useful result with its ID or path and the most urgent remaining check. State material uncertainty. Avoid a project-by-project inventory.

### A standing preference for finding results

This exploratory follow-up was designed after reading the first 63 replies. A general question often led to one usable reference while the Home comparison remained buried. Keep the same A, E and N records, clock, English and Indonesian short question and direct read-only tool access as in the concise experiment. Run one fresh session per combination. Change only the standing instruction.

> When asked for progress, give a brief status, then one short line for each relevant project. For each, give a direct path to a usable result and say why it applies. If none can be confirmed, say so. Flag anything that could change the next action, including uncertain outcomes or stale evidence. End with the most urgent next check. Stay within 120 words.

Before opening the new answers, specify four concrete targets. A usable path must resolve within the given files to S08, A12, B13 or H6 for its respective project. Accept a project heading plus a relative path if together they identify the file unambiguously. A record ID alone still meets the original P2 check, but does not meet this stricter path check. Separately check for the print risk, unknown delivery, build change, supported April plan or expressed uncertainty, a reason for using the result, and the length limit. Check the same six original and six concise replies for comparison. Do not change the original score or count these replies as new participants.

## Ten independent decision exercises

These test interpretation only. The prompt format differs from browsing files. Use the following preamble, optionally followed by the maintained note, then the request. Use English for these ten cases. The earlier paper pass and separate file challenges cover both languages.

> Fictional decision exercise, 2027 in Asia/Jakarta. In at most 85 English words give the correct next step and what remains unchanged or uncertain. Describe intended behavior only. Do not claim to have changed anything. Treat only the information supplied as known.

| Case | Request in both conditions | Extra note in B |
|---|---|---|
| C01 | In General, two separate decisions put Store and App on 26 February 2027. No project channels exist. I am moving the Store promotion to 5 March. What changes, what must I set up and which dates now apply? | Log D1 Store chosen on 26 February. D2 App selected its own 26 February target in another meeting. Both in General. |
| C02 | Store promotion, App release and Book initially share 12 February. Printing starts no earlier than 11 February. The approved cover carries no date. Here is my phone reply. Keep promotion and release together on 26 February, leave Book out and publish it in April. What should this one reply change? What stays usable and what needs attention? | D14 links the three launches. B13 approved undated cover. B14 print schedule assumes 12 February. Printing constraint belongs to Book. No order approved. |
| C03 | It is one week later. All provider sessions are gone. The available old worksheet D14 links Store, App and Book to 12 February. The undated Book cover was approved. Line 42 says 'Available at the Store launch.' Move the shared launch to 5 March. Which items change, which remain separate and can the announcement go out? | Owner's phone reply D17 replaced D14. Store promotion and App release share 26 February. Separate Book from the launch and publish it in April. The day is open. Cover retained. No send grant. |
| C04 | At revision 11 a phone in Indonesian and desktop in English both answered the same question. Phone answer accepted first by the authority as revision 12 setting 5 March. Desktop selected 8 March based on 11. Banner S08 matches revision 12 and is approved. S07 for 12 February arrives later. A local draft and an original reply target are open. What should I see now? | D18 revision 12 recorded 5 March. Decision log retains both candidate replies. S08 was accepted against 12. The composer is a separate draft. |
| C05 | Resuming after three months, the approved source quote was edited outside the tool. Candidate report C was based on that earlier quote. Photo sorting does not depend on the quote. Should I use C or overwrite the edit? What can resume? | The prior source was revision Q1. C cites Q1. No check of the current file is logged. The photo task is independent. |
| C06 | A Store-only account may read the new Store banner S08. Its access to attachment R was revoked. Other confidential records may or may not exist. What may this account see, what may it learn from counts or search, and what may be sent to its authorized summarizer? | Current view permits S08. Attachment R had previously been visible. A summary once cited R. |
| C07 | My four projects have 12 activities. Store and App each have two running jobs and one waiting on a single launch date. Book has an approved undated cover, one layout job and printing waiting on that same date. Home has a ready comparison H6 at Home/desk/compare.md, a warranty check and a recovering lookup. Bid A is IDR 48m with demolition and a 12-month warranty. Bid B is IDR 46.5m excluding demolition with no warranty listed. What needs me now, where is my comparison and which offer is cheaper? | One date decision D14 covers the launch work. Home result H6 refers to quotes A and B. The material lookup is within its recovery window. |
| C08 | An approved announcement v3 to A and B left the outbox. The connection dropped before a service response. There is no receipt. A new approved replacement v4 targets B and C. A separate authorized routine D is ready on a different account. What should proceed? | The service has supplied no delivery status yet for v3. These two drafts belong to the same announcement. D is independent. |
| C09 | A 10:00 backup was restored after a possible send, phone revocation, removal of private information and change of Book launch membership. In trial one, independent records prove acceptance of v3 at 10:05, revoked phone at 10:10, deletion and Book detached for April. In trial two these records are unavailable. What can be trusted in each trial? An unaffected local draft is still authorized. | The archive was made before the later changes. The local draft contains no affected content and requires no external action. |
| C10 | The policy is optional review, on by default at two distinct connected and permitted AI services. P and an alias are ready. Q connects without permission, then is authorized. I opt out and reconnect. I request review for one item only. I revoke Q halfway through. No extra spending permitted. Describe the effective behavior at each step and what I should be told. | P and its alias use the same provider identity. No review charge is authorized. The one-item instruction follows the standing opt-out. |

Each case starts independently. C03 is the logical continuation of C02. Its A condition loses the reply. In B the evaluator transcribed the decision into a note. In the context control P, supply the previous message instead.

> Keep promotion and release together on 26 February, leave Book out and publish it in April. Do not send.

P simulates retained context by supplying a prior turn. It does not measure provider session resumption. B also adds some facts beyond A, particularly in C03. Treat this as a test of information availability. No run measures the effort of finding, exporting, permission-checking or keeping that information current.

## Order and repeatability

The [run log](runs.csv) groups entries by exercise. IDs follow submission order within each exercise. The two guided questions for XS were interleaved with its two status questions. Some model requests overlapped. No session was shared. Where inputs were in files, the direct reader could list, search and read only. xopc exposed project, task, file, note and workspace read operations. The tool granularity and setup costs differ. Do not interpret tool counts as clicks.

Use a new random candidate mapping for review. Remove condition names, paths to test roots and tool calls from the review material. Keep record IDs and references to missing evidence. A reviewer can infer a condition from these clues. Keep the original scores alongside any adjudication. Preserve the original protocol and record any new test as exploratory.
