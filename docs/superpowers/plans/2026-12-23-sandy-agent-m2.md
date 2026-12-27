# M2: on your own, safely, from the phone

[Plan](2026-12-23-sandy-agent.md) · [Specification](../../../SANDY-AGENT.md) · [Previous milestone](2026-12-23-sandy-agent-m1.md) · [Next milestone](2026-12-23-sandy-agent-m3.md)

**Goal.** A person installs one app, keeps their work safe and directs the same Sandy from their phone away from home.

**Revised 25 December 2026.** Order after [pieces 1 to 3](2026-12-23-sandy-agent.md#next-work-the-new-core): T08b, T09, then T06 and T07, then T10b.

## T07 Enforce permissions through memory and search

Changes.

- **Goal.** Sandy finds earlier work, remembers what it is told and truly forgets.
- **Adds.** Two tools: `find` (read), also used by the search box, and `remember` (write), shown in the chat with **Forget**. Notes are put into the conversation.
- **Falls away.** Sentence rules that guess what to remember, and two hidden worlds.
- **Rules.** Forgetting also clears the journal and job folders, deletes securely and keeps no words of the person in a table it does not reach. Only files of the chat or files picked in the file window are read.
- **Shown in the app.** Remember something, correct it, use it, forget it, then search and restart. Add a file that contains orders for an AI and ask for a summary: nothing else happens.
- **Not proven:** removal of what a brain's maker already received. Sandy says so.

## T08 Prove free use on a packaged desktop

### T08a Establish feasibility before spending on packaging

Changes. The screening below is history. In a [throwaway trial](../../../reports/general-loop-trial.md) of the same kind of loop, the models on the computer then solved 0 or 1 of 14 requests and claimed things that did not happen. A model on the computer comes back for real work only if it passes the [exam](../../../SANDY-AGENT.md#9-the-exam). With it comes the choice "stay on this computer", which never sends anything to an online brain. Until then it offers help with words: no tools, no files, and its words are never presented as something done. Which free brain becomes the default is open and being measured.

- [ ] U19. Before product integration, use a standalone local runtime with fresh fictional examples. Compare the [previous 0.6B baseline](../../../research_notes/m0/offline-checks.md) with one candidate at a time. A first candidate is [Qwen3 1.7B Q8_0](https://huggingface.co/Qwen/Qwen3-1.7B-GGUF/tree/main) with [llama.cpp](https://github.com/ggml-org/llama.cpp). The listed 1.83 GB model leaves limited room in the proposed download. No candidate is approved for distribution.
  Partial, 24 December 2026: three candidates ran one at a time in a standalone llama.cpp server on fictional cases. The 0.6B baseline was not run on the same cases, so there is no like-for-like comparison.
- [ ] U19. Record exact source, version, digest, redistribution terms, notices, language support, runtime requirements and update size. Check signing capacity, release owner and available device before committing to a platform. Do not purchase, publish or upload a build under this plan.
  Partial, 24 December 2026: [`reports/m2-local-model.md`](../../../reports/m2-local-model.md) records source, revision, size, digest and license for three models and the runtime version. English and Indonesian were screened. Runtime requirements, distribution notices and update size are not prepared. No signing certificate or release owner is established. Nothing was bought, published or uploaded.
- [x] For each of English and Indonesian, reserve three short requests, three clear price instructions and two ambiguous or missing items for screening. Check actual facts and proposed edits against independent keys. Prefer the smallest candidate that preserves all three short requests and can contribute to the three safe changes with local help. Require both unresolved cases to stop before editing. Count model-only failures separately. A scripted pass or asking on every request cannot qualify.
  Evidence 2026-12-24: Qwen3.5-2B-Q4_K_M, the smallest of the three files, passed the automatic checks with local help on 16 of 16 screening cases and 14 of 16 new cases. With that help all four pause cases stopped in both sets. By itself the model stopped on 0 of 4 and 3 of 4. Model-only totals, ignoring capital letters, are 12 of 16 and 13 of 16. Both misses were needless questions. Three of the passes are rewrites returned unchanged, so tone rewriting is not proven. The keys and the prompt had the same author. The local help is a stand-in in `scripts/screen-model`, not Core.
- [x] Independently check that a candidate document tool can render the example and reopen it with another reader. If T05 is pending, use disposable samples. Record a go, revise or stop decision in `reports/m2-local-model.md` before integrating the runtime. A screening pass cannot count toward the packaged test. On failure, try a different model, narrower verified role or smaller runtime. Leave free use unverified if no combination works.
  Evidence 2026-12-24: T05a writes the menu PDF with krilla and reopens and renders it with hayro. The decision is revise and continue, recorded in [`reports/m2-local-model.md`](../../../reports/m2-local-model.md). The packaged test has not run.

### T08b Integrate the desktop without widening access

Changes. Next after pieces 1 to 3.

- **Goal.** A person installs one app that works on a clean Mac.
- **Adds.** A disk image made by `scripts/package`, holding the app and everything it runs. Built before this piece: the app starts its program, and scripts, the file reader and the maker run confined. Not part of it: help with words offline, for which no small model is good enough yet ([trial](../../../reports/general-loop-trial.md)).
- **Falls away.** Sorting requests into kinds, and the prompts for sums and price lists. No Python: scripts use what every Mac has.
- **Shown in the app.** Install the package on a Mac without developer tools, attach a file, do a job, close the window and reopen. From inside a script, try to read another file, reach the network and change an original: all refused, while a harmless job still works.
- **Not proven:** a Developer ID signature and Apple's check (the signature is ad hoc, so macOS refuses a downloaded Sandy until the person allows it), a Mac without developer tools, macOS 13 to 26, Intel Macs, Linux.

### T08c Grade the installed experience

Changes: this is now the [exam](../../../SANDY-AGENT.md#9-the-exam).

- **Goal.** Know what the installed app can do with requests nobody built it for.
- **Adds.** A way to run a set of requests through the real app and keep every answer, file and journal. Unseen sets written by somebody else.
- **Falls away.** The fixed mix of 24 requests per language and its timing table.
- **Shown.** The known 14 each run, then an unseen 14 on a frozen build, graded by someone who did not build it.
- **Not proven:** results on other hardware, and unaided use.

### T08d Package the optional Linux host

Stays, late.

- **Goal.** The same program runs on the person's own server.
- **Adds.** A Linux confinement for `run_program`, a service file and an image.
- **Shown.** With the laptop off, do a job on the server, restart it, and find the same files.
- **Not proven** without a test server: the whole claim. Without confinement `run_program` is not offered.

### T08e Install a reviewed test package in isolation

Merged into [T15a](2026-12-23-sandy-agent-m3.md#t15a-find-set-up-and-use-the-right-tools): installing is one kind at the gate, proven with one real package.

## T09 Restore data without reviving authority

Stays.

- **Goal.** A person moves to a new computer or puts a backup back and loses nothing.
- **Adds.** Backup and restore of chat, journal and files.
- **Rules.** A restored copy starts held. Removed phones stay removed, forgotten text stays forgotten, old requests are refused and an old yes does not count. The table `lasting`, which holds the yes to searching, and every yes in `questions` are left out of a backup. A backup never holds `brain/` or any credential, and a test shows it. A send without an outcome stays "not certain".
- **Shown in the app.** Back up, forget something and remove a phone, restore, and check both.
- **Not proven** without a second computer: a real move.

**Evidence, 27 December 2026.** Built: `crates/host/src/backup.rs`, `restore.rs` and `app/lib/backups.dart`. The tests are in `crates/host/tests/backup.rs`, `restore.rs` and `app/test/backup_test.dart`. Nothing can be forgotten and no phone can be paired yet, so T07 and T10b bring those two rules and their tests.

## T10 Control one computer from a phone

### T10a Decide whether a route is viable

Screened, not proven. The open items need a physical phone, an operator, a spending cap and an independent reviewer.

- [ ] U25. A person installs once on the computer and pairs their phone. They enter no server address and change no router. Record the computer, one Android phone, OS and network types.
- [ ] U25, U17. On the phone, lock and unlock, open a file, share one and use a screen reader and the keyboard. Use a synthetic host. Keep unproven features off on that platform.
- [ ] U11. A stranger holds the lost phone. Check on the phone where the pairing key is kept, that it sits in the protected storage of the phone system and in no backup, log or plain file, and that saved chats and files can be deleted from the phone.
- [ ] U25, U11. Record who runs the relay, what it can see, retention, removal of a phone, traffic, payer, spending cap and shutdown. It must not read content or issue commands. No deployment, paid relay or production endpoint under this plan.
- [x] Evaluate one existing, reviewed device transport first. A candidate is [WebRTC data channels](https://developer.mozilla.org/en-US/docs/Web/API/WebRTC_API/Using_data_channels) with authenticated device binding. Screen [webrtc-rs](https://github.com/webrtc-rs/webrtc) with [Flutter WebRTC](https://pub.dev/packages/flutter_webrtc) on the same control and transfer fixtures. Confirm interoperability, platform permissions and upgrade support before selection. Identify how [signaling](https://webrtc.org/getting-started/peer-connections) and [TURN relay traffic](https://webrtc.org/getting-started/turn-server) are handled. Encryption alone cannot decide which device the owner trusted. Use established implementations and an independently reviewed pairing mechanism.
- [x] Test a large transfer alongside a Stop request. Keep control traffic on a separate bounded channel, limit in-flight chunks and handle backpressure. Force loss during a chunk, after upload acceptance and after command commit. Recheck grants, resume by verified offset and return the same receipt without duplicate work. Confirm Stop is processed before the transfer finishes. Repeat with real `StageAttachment` and `ControlWork` at T10b.
- [x] In `reports/m2-phone.md`, name the proposed client, transport, trust boundary and operating cap. Record the reviewer verdict and any missing prerequisites. If no acceptable route exists, continue isolated local checks only. Record the specific blocker and keep remote use unavailable. Local network success alone cannot support the T11 off-site claim.
**Evidence, 24 December 2026.** Decision: revise. [`reports/m2-phone.md`](../../../reports/m2-phone.md) proposes iroh 1.7.0 with a thin bridge of our own, because the Flutter WebRTC plugin cannot set the certificate that pins a phone. A loopback spike in `spikes/t10a` passed the transfer, Stop, resume, lost receipt, torn receipt and wrong device checks. The library compiles for Android and iOS and has run on neither. The open items need a physical phone, an operator, an approved spending cap and an independent reviewer. Remote use stays unavailable. T10b may start against loopback.

### T10b Pair, revise and stop

Stays.

- **Goal.** A person uses the same chat and answers the same questions from their phone.
- **Adds.** One more way in: pairing and a protected channel carrying the same messages. No second work database on the phone.
- **Rules.** A single-use code confirmed on the computer. A lost reply is looked up, not repeated. A yes is never queued offline. A removed phone gets nothing and deletes its saved copies at next contact. While it stays offline, the computer says that this phone may still hold older copies. The pairing key is kept in the protected storage of the phone system and of the computer. No file content or credential is in the code. Before confirming, the person is told that this phone sees everything until it is removed.
- **Shown in the app.** Over mobile data, ask for a file, change it, open it and press Stop while the network drops.
- **Not proven** without a physical phone, a relay and an operator. Remote use stays off until then.

### T10c Pair with a fresh server

Stays, late. Needs T08d and T10b. The same pairing against a new server that starts empty.

- **Shown.** Pair a phone with a fresh server, let a code expire, reuse one, then remove the phone.
- **Not proven** without a server and a phone.

## T11 Observe first use and an unaided return

Stays and never blocks. When real people are available, they ask for things in their own words on the installed app and come back another day. Count help, setup, waiting and cost. Missing people leave "easy to use" unproven.

### T11a Decide whether the primary experience works

Five newcomers, both languages, their own requests. Claim unaided use only if at least four of five get a usable result without help.

### T11b Test continuity separately

A returning person finds last time's file and says what is ready.

## M2 exit and recovery

A reviewer can tell apart what was screened, what ran in the installed app, what ran on a real phone and what a real person did. A missing phone, account or person leaves that claim "not proven" and does not stop other work. A safety failure turns the affected ability off until it is fixed and retested.
