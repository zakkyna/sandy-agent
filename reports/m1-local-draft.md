# M1 local draft

This report is not complete. It holds the T05b part and the first T06 path only. The M1 exit walkthrough in the [plan](../docs/superpowers/plans/2026-12-23-sandy-agent-m1.md#m1-exit-and-recovery) has not been run.

## T05b: stale work and controls, 24 December 2026

### What works in tests

- A check keeps its name and what was expected and found. Older text evidence still reads.
- A result becomes current only from the live attempt and Sandy's own checks.
- Interrupted work resumes once after a restart. Two places and a fixed turn for background work.
- Pause, resume and stop use one command in the Rust host and the Dart client. A control moves the revision a client sees, so a delayed one is refused. So does each new wording question, so a Resume tapped before it was on screen is refused. A Stop or Pause tapped at that moment still works. A Resume tapped while the price list is away answers no question. A device that may not read every input is not shown that count.
- A published change stays when the file or the plan changes. A later instruction about the same product replaces one that never ran. After an outside edit Sandy asks once when a relative change lost its base.
- A request that met an unreadable file runs when the file changes. A direction the menu cannot follow, such as a date, is asked about.
- A storage error frees the lease and keeps a saved candidate.
- A job records what it is made from and what it only mentions. When a file, a date or a decision changes, a result made from it is redone in the background, and a result that only mentions it waits for a look. A result with both kinds of change also waits, and the owner's Resume redoes it. Resume covers what Sandy asked about. If that changed again before the answer arrived, Sandy asks once more. A redo that failed, asked about a file or was cut off by a crash still waits for that Resume, and so does work that was paused when the mention changed. Everything else stays. Something Sandy may no longer see holds the result until access returns, without a new run.
- A device that may not read one of those inputs is told the same thing before and after the hidden input changes. It cannot open a result of that job, pause, resume or stop it, or read the receipt of such a control. A refused control reads the same for hidden and for unknown work.
- A retry or redo that Sandy starts itself keeps the queued follow-up waiting, also one sent while it runs.
- An older look at the files is read again instead of overruling a newer one.
- The General revision is a fingerprint of what the view shows, without the scope references that the clock renews. It moves when something shown changes, such as a result going old or losing its file, and cannot tell a device about hidden work. A view with nothing in it has revision 0.

### Command output

`./scripts/check` on macOS, rustc 1.100.1, Flutter 3.50.3. Exit 0.

| Target | Passed |
| --- | --- |
| sandy-core | 12 |
| sandy-host unit tests | 2 |
| boot | 7 |
| headless | 8 |
| menu | 19 |
| restart | 39 |
| revision | 100 |
| shared_decision | 23 |
| Flutter | 61 |

Flutter analyze reported no issues. Schema version is 3 (`003-attempts.sql`). No new direct dependency. Not run on Linux here.

### Gaps

- The menu is the only kind of job. The tests for work that depends on other work use menu files as stand-ins. That case was retired on 25 December 2026 ([real cases](../docs/real-cases.md)). Nothing in the running host declares such a dependency, and the code for it is removed in a later pull request.
- The worker is scripted, so this says nothing about AI quality. The loop is not wired into the running host.
- Tests read real files from a temporary folder. The owner's file grants come later.
- The source is read again inside the publish transaction. A file edited after that read and before the commit is not seen. T06 must check when the file is opened.
- An instruction Sandy asked about is replaced by the next one. This includes a question the worker raised about the instruction.
- A person cannot yet see why a result waits for a look, beyond the state and a fixed reason. T06 draws it.
- A device that may not read an input of a job sees no result of it, in the overview or by its number, even one it opened before, and cannot control the job. A question Sandy asks about that job still shows.
- A revised direction settles a clarification. There is no separate answer command.
- Sandy cannot tell what a person had on screen when they answered. A second change that arrives while a wording question is open is asked about again, even if they had seen it.
- A new computer and an old backup (U18) belong to T09.
- Results outside General are still not listed in the General overview. Open questions from every granted channel now are.
- The crash tests kill the process. They do not prove durability against a power cut.
- The forty-seed race test does not record how often each order happened. Separate tests force each order.

## T06: the first path on a Mac, 25 December 2026

### What a person can do

Open Sandy, pick one price list, write "Make the menu PDF" or "Buatkan PDF menu" and press Send. The page appears in the chat with what was checked. "Open file" opens a verified copy. "Ask for a change" gives a second version with the new amount marked. An earlier version opens as itself. A name that appears twice asks which one, and one press finishes. After the app is closed and opened again the chat, the cards, the unfinished text and the file it is about are still there.

The request reader is scripted. It knows two kinds of sentence. No model is used and nothing leaves the Mac.

### What was seen in the running app

The debug app was driven with the Flutter driver on macOS 27.3.1, arm64, at 1180 by 760 and 390 by 844 points. The test entry point replaced the system file window with a fixed file. It was never committed.

- Version 1 showed banana bread at Rp45.000, brownies at Rp30.000 and cinnamon roll at Rp18.000. After "Ubah banana bread jadi 48.000" version 2 showed Rp48.000 marked and the other two unchanged.
- Both opened PDF files were rendered with `sips`. `Bakery.pdf` held Rp48.000 and `Bakery 1.pdf` held Rp45.000.
- The app was closed and started again. The work program kept running in between.
- A question about two items named bread was answered 6 minutes and 52 seconds after it appeared, longer than the program offers one answer for. The work finished.

The pictures are local files in the ignored `.workflow/renders/path` folder.

The release build was also built and started on a spare home folder. It started the work program from inside the app. Its screen was not pictured or pressed, because this Mac grants no screen capture or control to the builder.

### Command output

`./scripts/check` on macOS, rustc 1.100.1, Flutter 3.50.3. Exit 0.

| Target | Passed |
| --- | --- |
| sandy-core | 15 |
| sandy-host unit tests | 2 |
| boot | 7 |
| card | 9 |
| change | 14 |
| headless | 17 |
| inputs | 17 |
| menu | 20 |
| question | 9 |
| restart | 41 |
| revision | 91 |
| shared_decision | 23 |
| Flutter | 274 |

`flutter test integration_test/local_menu_test.dart -d macos` passed with the real program in a temporary workspace.

New direct app dependencies are `file_selector` 1.1.0 and `crypto` 3.0.8, both BSD-3-Clause. No new Rust dependency. Not run on Linux here.

### Gaps

- The system file window was not pressed by anyone. The release build's screen was not seen.
- No real model (T08), no phone (T10b). Topics, moving messages, the shelf and the news feed are the second part of T06.
- Stop and Resume on a running line were tested with a stand-in program only. The real program finishes this work in under a second.
- The same amount asked a second time, or naming the price an item already has, ends in "needs a look" with unfinished drafts. This is a known fault in the scripted worker, not yet fixed.
- A list takes one page. A longer one, about 41 items with short names, is answered with the number of items that fit. Sandy does not make a second page.
- A file attached and then edited before Send goes with its current content when its size is unchanged.
- The app assumes authority generation 1. A restore (T09) changes it.
- The app no longer uses the macOS App Sandbox, so that it can start its work program. The security review of that and of the socket is still open.
- The program is built for arm64 only and carries the `get-task-allow` entitlement of a local build. This is not a release.
- The macOS menu shows the app name in lower case.
