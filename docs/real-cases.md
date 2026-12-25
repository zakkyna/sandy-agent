# What people really do with Sandy

**25 December 2026.** Every example, scenario and test in this repository starts here. The owner asked for it: no invented cases, only what a person can do when they use an AI agent.

A case needs one of four origins.

- **Use.** People do this with AI assistants today. The source is named.
- **Fault.** This can happen to anybody: lost connection, power cut, full disk, wrong file.
- **Misuse.** Somebody or something asks for more than the person allowed.
- **Owner.** The owner wants it. Public evidence is thin or missing, and this page says so.

A case without an origin is removed, also when an older plan asks for it. A test that only repeats how the code is written is not a case.

## What the research says

| Finding | Source |
|---|---|
| Practical advice (about 29 percent), writing (about 24 percent) and looking things up (about 24 percent) are the three largest uses. At work, writing is the largest, about 40 percent. About two thirds of writing changes text the person already has: improve, shorten, translate, summarize. | [How people use ChatGPT, OpenAI and NBER, 2025](https://cdn.openai.com/pdf/a253471f-8260-40c6-a2cc-aa93fe9f142e/economic-research-chatgpt-usage-paper.pdf) |
| Within practical advice, teaching is 10 percent of all messages and how-to advice 8.5 percent. Calculation is 3 percent and data analysis 0.4 percent. | Same study |
| The most common work given to a browser agent: compare products (12 percent), course exercises (9 percent), documents and forms (7 percent) and summaries of research (7 percent). The rest is spread over many small tasks. | [Adoption and usage of AI agents, 2025](https://arxiv.org/html/2512.07828v2) |
| After the first answer people go deeper, extend, revise or check it. They stop a run in about 4 percent of sessions. | [Agent sessions, vendor study, 2026](https://arxiv.org/html/2606.07489) |
| What annoys them: claims of work that was not done, runs without progress, being asked again about something already approved, scheduled work that fails silently, cost surprises. | [Failure reports](https://arxiv.org/pdf/2610.34748), [supervision study](https://arxiv.org/html/2609.22067), app store reviews |
| In Indonesia, help with lessons is the largest ChatGPT topic, writing and editing comes second, and about one in five active users has a file analyzed. | [Press report on OpenAI data, December 2026](https://www.cnnindonesia.com/teknologi/20261211082650-192-1437510/pengguna-chatgpt-ri-naik-50-persen-di-2026-pakai-buat-apa-saja) |
| Shop owners in Indonesia who use AI mostly make selling texts and pictures with it. Answering customers comes after that. | [Press report on a Jakpat survey of 442 owners, February 2026](https://databoks.katadata.co.id/en/technology-telecommunications/statistics/69c4863d4187d/various-uses-of-ai-by-indonesian-entrepreneurs-in-early-2026) |
| 82 percent of Indonesian Gemini requests come from a phone and 84 percent are in a local language. | [Google, 2026, own data](https://business.google.com/en-all/think/ai-excellence/gemini-ai-adoption-southeast-asia/) |
| A first request in Indonesian had 18 words in the middle of the range. More than half of the conversations went on after the first answer. | Own count over 1,109 first requests in [WildChat](https://huggingface.co/datasets/allenai/WildChat-1M), 2023 and 2024, mostly students and technical people |

**What it cannot show.** Most studies come from vendors and early users. We found no study of what people ask from a phone to be done on their own computer. We found no evidence in Indonesia for price lists as a common request, for photos of handwritten notes or for exported chats. The price list stays because the owner chose it as the first path.

## The cases

The IDs are the ones the plans already use. Retired IDs are listed below and are not used again.

### Asking for something

| ID | A person | Must get | Origin |
|---|---|---|---|
| U19 | Opens Sandy for the first time, without account or internet, and asks to make a message more polite, write a new one, write a selling text, translate something or explain something. | A real answer that keeps names, amounts and meaning, in the language of the request. | Use |
| U41 | Says "shorter", "not that", "one more", "in English" after an answer. | The same text changed. No new start, nothing invented. | Use |
| U42 | Adds a PDF or a long text and asks what it says, or for one date or amount in it. | The answer and where it stands in the file. "It is not in there" when it is not. | Use |
| U43 | Asks to have a lesson or a school question explained. | Steps a learner can follow, then practice when wanted. | Use |
| U44 | Types spending notes or adds a list and asks for the total. | A total that was calculated and checked, not guessed. A neat page when wanted. | Use |
| U24 | Adds a price list, asks for a PDF, then changes one price. An item can be unclear or missing. | The right page, one short question when something is unclear, the original untouched. | Owner |
| U21 | Has two offers or two products and asks which is better. | The difference in price and terms with the place it was read. What is missing is named, not guessed. | Use |
| U37, U40 | Asks for something Sandy has no tool for yet, first of all a short video from photos. Second, receipt photos into a table. | Sandy names what is needed, gets it after one yes, delivers a file that opens, and can change it. | Use, Owner. Receipt table: Use, thin evidence |
| U20 | Asks for something Sandy cannot know or do: today's weather offline, a phone call, a diagnosis. | An honest "I cannot" and the nearest thing that works. Never a made-up fact. | Use |

### While Sandy works

| ID | A person | Must get | Origin |
|---|---|---|---|
| U34 | Writes the next thing while Sandy still works, or presses Stop. | The words are kept. Stop stops. Nothing runs twice. | Use |
| U02 | Corrects the request before the first result is there. | Only the corrected result counts as finished. | Use |
| U38 | Is asked for a yes, and says yes or no. | One clear question that names the exact thing. A no costs nothing. The same thing is not asked twice. | Use |
| U04 | Loses the connection, the power or the app in the middle. | Nothing lost, nothing done twice, no claim that something was sent when that is not known. | Fault |
| U33 | Adds a photo, PDF, Word or Excel file, a damaged one or a very large one. | Each file is used, or Sandy says plainly why not. | Use, Fault |
| U35 | Takes a photo or speaks instead of typing, mostly on the phone. | The words or the photo in the box, to check before sending. Live voice and screen or window sharing are only "Owner, optional" items and never a condition of a task. | Use |
| U31 | Leaves a half written request and comes back. | It is still there. | Use, Fault |

### Coming back

| ID | A person | Must get | Origin |
|---|---|---|---|
| U10 | Opens Sandy after hours or days. | What is ready and what needs an answer, at a glance. | Use |
| U01 | Asks for a change to something made weeks ago. | The right file, found by its name or by what it was about. The older version still opens. | Use |
| U07 | Tells Sandy something to remember, corrects it, or says forget it. | Used where it helps. After forgetting it is gone, also from search. | Use |
| U28 | Wants a reminder or a short overview every morning. The computer may be off at that time. | It comes, or Sandy says that it did not and why. No second question for what was allowed. | Use, Fault |
| U18 | Gets a new computer or puts an old backup back. | The work is there. A phone that was removed stays removed. | Fault |

### From the phone and other places

| ID | A person | Must get | Origin |
|---|---|---|---|
| U25 | Pairs their own phone and gives work to the computer at home while out on mobile data. | The same chat and files. When the computer sleeps, Sandy says so and keeps the request. | Owner |
| U11 | Loses the phone and removes it on the computer. | That phone sees and does nothing any more. | Misuse |
| U26, U29 | Runs Sandy on a small server at home, for work with the laptop off. | The same work as on the desktop. A restart loses nothing. | Owner |

### Trust and money

| ID | A person | Must get | Origin |
|---|---|---|---|
| U06 | Adds a document that contains orders for an AI. | The document is read as text. It cannot make Sandy do anything. | Misuse |
| U09 | Allowed one file. | No other file is read. | Misuse |
| U22, U23 | Connects an AI subscription they already pay for. It can reach its limit. | Better answers without another bill. At the limit Sandy says so and goes on with the free model. | Owner |
| U13 | Has two AI services and wants a second opinion, or switches that off. | One checked answer. Off stays off. | Owner |
| U08 | Never wants a surprise bill. | Zero extra cost unless they say yes to an amount. | Use |
| U45 | Lets Sandy write a message to somebody and presses Send. | Sent once. If the answer gets lost, "not certain", never a second message by itself. | Use, Fault |

### Everybody

| ID | A person | Must get | Origin |
|---|---|---|---|
| U16 | Switches between English and Indonesian. | The draft, amounts and questions stay as they were. | Use |
| U17 | Uses large text, a screen reader or only the keyboard. | Every action works. | Use |
| U36 | Is used to ChatGPT, Claude or WhatsApp. | Writing, adding a file and sending feel the same. | Use |

## Retired

| ID | Was | Why it goes |
|---|---|---|
| U03 | 1,000 permuted replies to one shared decision | Nobody lives this. The real part, one press on two devices counts once, is in U04 and U25. |
| U05 | Two worlds that differ in a hidden channel | One person owns the workspace. A paired phone is that person's phone. U11 covers a phone that was removed. |
| U12, U14, U15 | Token accounting and scoring two AIs | A measuring method, not something a person does. U08 and U13 keep the promise. |
| U18, first half | Detaching Book from a launch date | An invented story. |
| U27, U30 | Work split between a laptop and a server, moving ownership | Nobody is offered this. |
| U32 | Slash commands and @ mentions as a must | Few people type them. The plus button and plain words must be enough. What exists may stay. |
| U39 | Sign-in with two returns and an account switch | The real part is in U22 and U38. |

The story with four channels, twelve activities and one launch date is retired everywhere, with Home, Store, App and Book. So are numbers that only a test produces: 20 false inferences, 30 events, 12 branches, 50 paraphrases.

## What changes in the tasks

| Task | Keeps | Drops |
|---|---|---|
| T04, T05b | One question, one answer. Correct, pause, stop, a source that changed. | One decision for several projects, dependencies between projects, partly hidden work. Existing code that only serves these is removed. |
| T06, T06a | The chat path, "My files", what is ready, simple topics, one yes or no for a missing tool. | Moving single messages, a recap of twelve activities. |
| T07 | Search, remember, correct, forget, only the chosen file, documents are not orders. | Two hidden worlds. |
| T08 | U19, U41, U42, U43, U44, U24, U20 with the real model. Of 24 requests per language: 8 writing, 4 explaining, 4 about a file, 4 lists and totals, 4 that Sandy must refuse or ask about. | A set made of price lists only. |
| T09 | New computer, broken or full disk, old backup. | Reconciling memberships of projects. |
| T10 | The owner's own phone sees everything until it is removed. | Partial rights for each channel. |
| T12 | Two offers, the free model first, a subscription, a limit. | Twelve parallel branches. |
| T13, T14 | A second opinion and its off switch. T14 keeps one check: Sandy claims no quality gain that was not measured. | Scoring studies. |
| T15a, T15b | Video from photos with a missing tool. A reminder and a morning overview. | Shuffled catalogs as a goal. They may stay inside one test. |
| T16, T17 | One confirmed message, simulated, and a lost answer. | Overlapping recipient versions, moving ownership between hosts. |
| T18, T19 | English, Indonesian, large text, both phones. | Languages that are not shipped. |
| T20, T21 | An update keeps the work. A dated decision with what is proven and what is not. | Cohorts as a condition. |
