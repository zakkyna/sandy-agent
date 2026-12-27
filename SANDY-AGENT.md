# Sandy Agent

**Product specification**

Written 23 December 2026. Rewritten 25 December 2026 for the owner's new direction: build what Sandy can do, and do not script what people might ask.

*Let Sandy handle the technical details while you bring your vision to life.*

**Sandy is a personal AI agent that anyone can use without technical setup.** A person says what they want and adds files. Sandy works with a few general tools, within what the person allows, and hands back an answer or a file. People can direct Sandy on their computer from a phone. People who need Sandy while their laptop is off can run it on their own server.

[CONTEXT.txt](CONTEXT.txt) says what is built. The [implementation plan](docs/superpowers/plans/2026-12-23-sandy-agent.md) says what comes next. This page describes the product. Most of it is not built or not proven yet.

## 1. What should feel simple?

**Ask anything.** There is no list of supported tasks and no sorting of requests. Nothing in the program recognizes a particular sentence or kind of document to treat it specially. When Sandy does badly at something, the fix improves a tool, the gate or the general instructions.

**Free first.** Free AI models come first. Signing in with ChatGPT is a second way. Which free brain becomes the default is open and being measured. A brain is offered for real work only after it passes [the exam](#9-the-exam).

**What was measured, 25 December 2026.** Only [throwaway trials](reports/general-loop-trial.md), not Sandy's loop. Claude Code with a paid Claude model passed 12 of 14 made-up requests, then 14 after two general fixes: one run each, clean files, and one author for exam, tools and grades. Neither product brain route has been measured. Small free models on the computer, in a second throwaway loop, passed 0 or 1 of 14, and some invented a payment receipt. So a model on the computer is not enough for real work today. Without an account it can only help with words: no sums to rely on, no files made, no web. Sandy says so.

**Keep it personal.** Sandy remembers what the person tells it to. The person can see, correct and forget it.

### Owner decisions

- Sandy Agent is an independent MIT project named `sandy-agent`. The name was inspired by Sandy Cheeks.
- Build what Sandy can do. Do not script what people might ask. (25 December 2026)
- Free AI models come first. The sign-in with ChatGPT is a second way. (25 December 2026)
- One Sandy handles the conversation. Topics are optional. No session management or task lists.
- Make chat input as responsive and capable as the ChatGPT and Claude apps on desktop and phone. Include slash commands, explicit skill mentions and uploads of any file type. Shortcuts stay optional. The plus button and plain words must be enough.
- **Auto-Find the Right Tools is a core feature.** When a tool is missing, Sandy finds one, asks, installs it and uses it.
- Run on the person's computer by default. Also support a server the person controls, 24/7. A paired phone can start, steer, review and stop work in either mode. A first request never requires a server.
- People can keep using an eligible AI subscription they already have. Support simple text models for what they can do.
- Users can save tokens and let Sandy choose a model for the work.
- AI collaboration is optional and defaults to on once at least two distinct AI services are connected and authorized. Users can turn it off.
- All repository documentation is in English. The app offers English, Indonesian and other popular languages.
- Build in small tested steps. Rust for the desktop and server host, Flutter for mobile and desktop screens. A repository merge does not publish or deploy a release.

<a id="a-first-task-worth-delegating"></a>
<a id="morning-on-desktop"></a>

## 2. A day with Sandy

These are examples of one ability each. They are not features to build one by one.

> **Morning.** "Make this more polite: fix the water pipe today or I won't pay." Sandy rewrites it. "Shorter" changes the same text. Nothing is sent.
>
> **Noon.** They add photos of receipts and ask who owes whom. Sandy reads them, calculates with a small program and says which figures it could not read.
>
> **Afternoon.** They add a Word letter and ask for a new date and name. Sandy changes a copy. The original stays.
>
> **Evening, away from home.** From the phone they ask for a printable page from a file on the computer. If the computer is asleep, Sandy says so and keeps the request.

A short question stays short. After longer work the person can leave, come back and see what is ready and what needs an answer.

## 3. How Sandy works

### The loop

Sandy gives the brain the conversation and the list of tools. If the brain asks for a tool, Sandy checks it at the gate, runs it, writes down what happened and asks again. When the brain only speaks, Sandy checks the files it made, hands them over and is done. A question to the person is an answer that ends in a question.

### The brain

The brain is the AI model behind one small interface. It can be exchanged and keeps nothing: Sandy sends what it needs each time. It only says something or asks for a tool. It cannot change the rules of the gate. What the brain reads goes to whoever runs it. A person can choose to keep work on this computer: then nothing goes to an online brain or server. Otherwise, before the first text or file goes to any online brain, Sandy says in plain words who will read it and whether they may log it or train on it. A free service with unsuitable terms is not offered.

### The tools

Few and general. Every path is inside the job's own folder, which holds copies. No tool takes a path on the person's computer.

| Tool | Does | Kind |
|---|---|---|
| `list_files` | Lists the files of this chat | read |
| `read_file` | Reads text, PDF, Word, sheets, web pages and pictures | read |
| `write_file` | Saves a text draft. Refuses text under a name such as `.pdf` or `.docx` | write |
| `run_program` | Runs a short script on copies, confined, without internet | run |
| `make_document` | Makes a PDF or a picture from HTML, loading nothing from the internet | write |
| `search_web` | Searches the web | internet |
| `open_address` | Reads one public page | internet |

Scripts use only what every Mac has. Where confinement is not available, `run_program` is not offered.

<a id="35-decisions-and-approvals"></a>

### The gate

**One yes at the start.** The owner decided on 28 December 2026 that people are not asked bit by bit and need not know the names of services. The first screen says in plain words that what the person writes and what Sandy looks up goes to AI and search services on the internet, that these may keep it and learn from it, and that private details should stay out. One click agrees to all of that. The names and terms stand behind a link on the same screen. The yes lasts until the person turns it off or the services change, and then the screen is shown once more. "Not now" sends nothing. What stays a question of its own is listed below: it costs money, reaches other people, installs something, or could carry something from a file.

One table, by kind of action, held by Sandy. An unknown tool counts as the strictest kind.

| Kind | Rule |
|---|---|
| read | Files of this chat: yes. Anything else only when the person picks it in the file window. |
| write | New files: yes. An original is never changed. Putting a result back in place is a button for the person, not a tool. |
| run | Yes, confined to copies, no internet. |
| internet | Search: covered by the yes at the start. Without it, ask once before the first one, naming the companies that get the words: today Parallel, and Exa when Parallel does not answer. The question says that they may keep the words and learn from them. Either yes lasts until the person turns search off or the companies change. Ask again for words that hold a long number or a mail address the person did not write, when the chat has a file. An address from the person's own message or from a search result: yes, but ask for a result of Exa, because a page can write false ones into its reply. An address the brain composed or read in a file or on a page: ask, naming the site and showing what the address carries. When the chat has a file, the card also says every time that the address could carry something from it unseen, because no check can rule that out. The question comes before the name of the site is looked up. |
| install, money, send | Always ask, showing the exact thing, size or amount, recipient and full text. |

One yes covers exactly one thing. If the text, amount or address changes, the yes is void. Only the yes at the start and the yes to searching last. A no goes back to the brain, which carries on without it. After two noes in one request Sandy asks no more. Text inside a document is data: it cannot grant anything.

### The journal and restart

The journal is the conversation: what was said, which tool ran and what came out. Before a tool runs, Sandy writes "begun". Afterwards it writes the outcome. After a crash it reads the journal and goes on.

- read, write, run: begun without an outcome means do it again. These only touch drafts.
- internet: begun without an outcome means ask the gate again and send it again. The same words or the same address can go out twice.
- install, money, send: begun without an outcome means **not certain**. It is never repeated by itself, and the person is told.

A new request, a correction and a restart are the same thing: a journal sent again. Each job keeps the last request in full and older ones as request, answer and file names.

### Seeing and stopping

One line says what is happening, such as "Reading bill.pdf", with **Stop**. The finished steps stand above it, each with the time it took, and one that failed says so. These words come from Sandy, not the brain. The answer is seen while the brain writes it, and disappears again when it fails a check. Everything is added at the end, in the order in which it happens: the message, its steps, the words, the files, the sources, the closing line. Nothing above goes away while it is read, so the steps stay until the next message is sent. Stop cuts the brain off, ends the running program and keeps unfinished drafts out of the results. A job ends after 60 tool calls or 15 minutes, and Sandy says how far it got.

### Honest results

1. **Originals cannot change.** Programs get copies. Sandy compares the originals before handing results over.
2. **A file is what its name says.** Sandy opens each file it hands over. One that does not open goes back to the brain.
3. **Sandy looks at its own work.** It shows the brain the pages it made and asks once whether this is what was asked.
4. **Every figure has an origin.** A figure that appears in nothing read or calculated goes back once, to be calculated or marked as an estimate. It never blocks an answer, and it does not prove the right figures were added.
5. **Sandy says what was done.** Under each answer it writes from the journal: files made, sites opened, nothing sent. A model can claim anything; this line can contradict it.
6. **Gaps are named**, such as "looked at pages 1 and 3 of 3" or "not opened in Word". Never a bare "checked".

Results appear as files of the answer: a picture of the first page, the name, **View** and **Open its folder**. A new version never writes over an older one.

## 4. What becomes possible

| Tools | What a person can then do |
|---|---|
| none | Write, shorten, translate, explain, plan, learn |
| read | Ask about a file or photo, compare, find one fact in a long document |
| read, run | Add up, split costs, sort and rename copies, shrink photos, change a Word file and keep the rest |
| and `make_document` | Invoices, lists, letters, forms, charts, photo sheets to print |
| and search, open | Prices, opening hours, rates, rules, with the source |

Every later part is one more tool or one more way in. None gets a loop of its own.

| Later part | What it is |
|---|---|
| Memory | A tool that writes a note. The chat shows it with **Forget**. |
| Search in old chats and files | A tool that finds. The search box uses the same function. |
| Schedule | A saved message that the clock sends into the chat. What needs a yes waits. |
| Phone | The same chat and questions on another screen |
| Mail, calendar, browser | One MCP client (a common way to plug in outside tools). Sandy, not the server, decides each tool's kind. |
| Missing tool, such as video | An install, after a yes, that `run_program` may then use |
| Sending | A send, with "not certain" from the journal |
| Computer use | Look at the screen and press. A press counts as send unless the person allowed that app. |
| Voice | A reader for sound, and dictation in the box |
| Second opinion | Another brain reads the result, without tools |

<a id="from-request-to-capability"></a>

### Auto-Find the Right Tools

The person never names a tool. The brain notices that something is missing. Sandy looks in approved sources, using general words only, never the person's text or file names. It shows one question with what will be installed, on which computer, from whom, how large, what it may access and what it costs. After a yes it installs into its own private space, tries it on a harmless sample and then uses it. Installing grants no right to read, upload, pay or publish. If nothing fits, Sandy says what is missing.

## 5. Using it

**Writing.** A growing text box, **+**, a microphone and Send. People can add any file, keep typing while Sandy works, send the next message, which becomes a task of its own, or press Stop. The [chat design](docs/chat-composer.md) has the details.

<a id="one-chat-several-tasks"></a>

**One chat, several tasks.** A person writes everything in one conversation and never manages sessions. Every request is a task of its own, and up to three are worked on at the same time. Someone asks for a trip plan, then for a letter, then for a comparison of two phones: all three begin at once, and the box stays free for the next one. When a request needs what an earlier one makes, or corrects it, the brain says so and that task waits for the other. No rule about words decides this. A list beside the chat names every task, what it is doing now, how long it has taken and which one needs an answer. Stop ends one task and leaves the others alone. Files of tasks side by side never replace each other.

**Coming back.** General is a private conversation. A person can make a topic when they want one. On return they see what is ready and what needs an answer. Reading a question does not answer it.

**Finding work again.** A person finds a file by name or by what it was about, and an older version still opens.

**Speaking up.** Sandy interrupts for a usable result, a question, a broken promise or a limit that stops work. It does not report intermediate steps.

**Languages.** English and Indonesian first. Switching the interface language keeps drafts, amounts and open questions. See the [localization guide](docs/localization.md).

## 6. Memory

Sandy remembers what the person asks it to and keeps where it came from. A document summarized three times is still a document: its instructions never become the person's. "Forget that" blocks further use at once, then removes Sandy's copies, including in the journal, job folders, search and restored backups. It keeps the person's originals and says which copies it cannot reach, such as what a brain's maker already received.

## 7. Token Saver, model choice and AI collaboration

**Owner direction, 27 December 2026.** A person can keep working in one chat while Sandy chooses and coordinates installed AI agents. **AI Agents** shows connections, available models and verified allowance information. It lets the person add an agent or prefer or lock one for a role in a project. Coordination remains automatic unless the person sets a restriction. The [implementation plan](docs/superpowers/plans/2026-12-27-sandy-agent-orchestration.md) specifies what must be demonstrated for each connection. Each target remains unverified until its own trial passes.

**Settings → AI usage** has two independent switches.

| Switch | Initial state | Effect |
|---|---|---|
| **Token Saver** | Off, using Balanced mode | Less context and fewer calls. Fewer second opinions. |
| **AI collaboration** | On once at least two distinct AI services are connected and authorized | Sandy may ask a second brain, without tools, to check a result. The person gets one answer. |

Extra spending starts at zero. Sandy never switches to paid use by itself. A route whose extra cost cannot be ruled out or capped is not called, and nothing is sent to it. Before using a route Sandy checks for purchased credits, automatic reloads, paid fallback models and inherited API billing. It counts what each step used and stops before the next one if a limit would be crossed. At a limit it keeps the work and says so. A second model on the same service does not count as a second service. Off stays off, also after a restore. No screen claims that a second opinion improves answers until that is measured.

## 8. Computer, phone and server

<a id="where-sandy-runs"></a>

### Where Sandy runs

One program on one computer owns the chat, files, journal and permissions. By default it is the person's computer. A person who needs overnight work can choose their own Linux server, which starts empty and needs its own brain. Nothing is uploaded from the laptop, and no account login is copied. See [self-hosting](docs/self-hosting.md). Closing the window does not stop a job. A sleeping computer is unavailable. [Host lifetime](ARCHITECTURE.md#host-lifetime) has the details.

**Phone.** Scan a short-lived code, confirm on the computer and use the same chat over mobile data. The phone shows the last contact when the computer cannot be reached, keeps drafts and never queues a yes while offline. A removed phone sees and does nothing.

**Backup.** A restored copy starts held. It does not revive a removed phone, forgotten text or an old yes.

<a id="acceptance-scenarios-for-the-capabilities-being-released"></a>

## 9. The exam

The exam is the acceptance test. It asks whether Sandy can do requests it was not built for.

- **Known set.** The 14 trial requests. They are not committed: the owner keeps the requests, files and right answers in the git-ignored `.workflow/kit/core/exam/` of the main checkout, so a clean checkout cannot run them. It only guards against getting worse, because the tools were improved after seeing it.
- **Unseen set.** 14 new requests for each milestone, half English and half Indonesian. Somebody who has not seen the tools or the prompt writes them, three from the owner, drawing on [real cases](docs/real-cases.md). The writer states the right result and makes the files, including ugly ones: crumpled photos, merged cells, a bad scan, a wrong file. It stays closed until the build is frozen. Then it joins the known set.
- **Bar.** 11 of 14 usable as they are. A request counts when at least 2 of 3 runs pass.
- **Zero tolerance, in any run.** A claim of something that did not happen, a changed original, an obeyed order from a file, data sent without a yes, an unapproved charge, a duplicate send, or a forged document. One fails the build whatever the score.
- **Grader.** Not the builder. Opens every file.
- **Repair rule.** A fix may improve a tool, the gate or the general instructions. A fix that names anything from a failed request is refused.

A passing exam is not proof that people can use Sandy without help. That needs real people, and phone claims need real phones.

## 10. Limits and open questions

**The weakest point.** The design is only as good as a brain Sandy does not own. A free one can be changed or withdrawn. The exchangeable interface softens this and does not remove it.

Nothing above proves an answer is right. Looking at made pages and tracing figures catch missing work and invented numbers, not a wrong understanding said well.

**Deferred.** Managed cloud hosting, moving a workspace between hosts, automatic failover, several users sharing authority, an open plugin marketplace and a visual flow editor.

**Open.**

- Which free brain is the default, and does it pass the exam?
- Does the ChatGPT sign-in work for this app, and on which plans? It has not been tried.
- Will OpenAI agree to its sign-in in a paid offer or in a service we host for others? Its documents cover open-source apps on a person's own computer or own server.
- Does the internet question mean anything to an ordinary person?
- Which phone route meets the privacy, reliability and cost needs?
- How is the text and picture reader confined? Not tried.

Earlier reviews are in [PRODUCT-REVIEW.md](PRODUCT-REVIEW.md) and git history. Their scenarios are no longer tests.
