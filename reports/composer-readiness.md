# Composer readiness

24 December 2026. Unit T02, second part. This records what was exercised. It makes no parity claim with ChatGPT or Claude and no claim that a file, recording or transcription ever left the device. No real host, picker, drop target, microphone or screen capture exists yet.

## Versions

Flutter 3.50.3 (framework 493b58a7f9, engine 9512202666), Dart 3.14.3, material_ui 1.14.0, macOS 27.3.1 (26C91) on an Apple M1 Pro with 16 GB.

## Editor decision

The app keeps the plain Flutter `TextField` with formatting and chosen items held as ranges beside the text. Stored drafts and frozen requests do not depend on the widget.

It passed, in widget tests: the formatted round trip with two files both named `prices.xlsx`, restored offline and then offered choices in reverse order; atomic labels through backspace, undo, redo, cut and paste; composition left untouched during a language change, delayed results and Enter; headings, emphasis, code, code blocks, quotes, lists and links; a full-height editor that keeps the caret. It passed the latency targets below in a profile build.

Flutter Quill and Super Editor were not compared. The plan asks for that only when the first control has a measured blocker, and none appeared.

Known limits of this choice: bullets and quote bars are painted in the margin and do not indent the text; a heading or list chosen on an empty draft shows only after the first character; composition was simulated, so no real input method has been tried.

## Size and start

Release build for macOS, universal (Apple silicon and Intel). Sandy is 43,584 KB on disk. An empty app from `flutter create` built the same way is 37,828 KB. The difference, 5,756 KB, is mostly the compiled code in `App.framework` (12,508 KB against 7,120 KB).

Three launches of a profile build with `flutter run --profile --trace-startup`: first frame built after 413, 511 and 390 ms; first frame on screen after 548, 1,519 and 823 ms. The second launch was slow to reach the screen and was not investigated. A release launch was not timed.

## Dependency notices

Direct: flutter and flutter_localizations (BSD-3), intl 0.20.3 (BSD-3), material_ui 1.14.0 (BSD-3), path_provider 2.1.7 (BSD-3). Development only: flutter_lints 6.0.0, flutter_test and integration_test. No package was added in this unit. Among the locked transitive packages, clock, fake_async, material_color_utilities and webdriver are Apache-2.0, yaml is MIT and the other hosted packages are BSD-3. Atkinson Hyperlegible Next and Mono are bundled under the SIL Open Font License, with the license files registered in the app.

## U31 to U36

| Gate | Exercised | On what | Not exercised |
|---|---|---|---|
| U31 long draft and recovery | Restart, older format kept, offline restore, long paste folded and unfolded byte for byte, undo | Widget tests; one integration test on macOS | Forced termination cycles, editor upgrade, real keyboards |
| Slash, mention, touch (U32, retired on 25 December 2026, now an extra) | Same IDs from typing and from the plus menu; literals in addresses, paths, code, quotes and pasted text; aliases in both languages; equal names told apart | Fixture catalog | Restricted or hidden names (there is no permission filter yet), real screen readers |
| U33 mixed files | 12 items with duplicate names, order, drag and keyboard reorder, independent failures. A request leaves the composer on Send and its files copy in the conversation. Each copy is known by its attempt. A missing file always holds the request | Fixture picker and fixture transfer with a fake clock | Real drop, picker, image paste, bytes, coverage or digests |
| U34 queue, steer, Stop | A saved request can be stopped, continued, changed in a draft of its own, removed and brought back. Requests of one channel go in order | Model tests and widget tests | Queue next, steer, Stop of a running job, branching, retry against a host, races with a host |
| U35 voice and capture | Idle, recording, paused, cancelled, finished with an editable transcript, permission refused | Fixture capture only. The running app shows no microphone or capture control | Any real recording, transcription, route or choice of AI or effort |
| U36 speed and reference apps | Latency below | Profile build on macOS | Phones, reference apps |

Zero network: a widget test uses the composer's suggestion, rich paste with a link and a remote image, drop, plus menu, picker, dictation fixture, Send and Edit in its own draft while every socket and HTTP client is refused.

## Latency

`flutter drive --driver=test_driver/integration_test.dart --target=integration_test/latency_test.dart -d macos --profile`, one run. Draft of 10,000 characters, 12 ready files, 1,000 permitted items, a text answer updating every 30 ms beside the app. Time from the input to the end of rasterizing the first frame that shows it. It leaves out the display's own delay.

| Interaction | Samples | p50 | p95 | max | Target p95 |
|---|---|---|---|---|---|
| Key to painted edit | 100 | 10.5 ms | 13.3 ms | 14.1 ms | 50 ms |
| `@` to suggestions | 100 | 22.7 ms | 23.8 ms | 30.9 ms | 100 ms |
| Send to visible pending | 100 | 10.8 ms | 29.5 ms | 51.9 ms | 100 ms |

No character was lost, the caret stayed where expected and focus stayed in the editor. While typing 40 characters before the end, the scroll position was allowed to move by up to 4 points to keep the caret in view; a move of 1.25 points was seen and none near a reset. Keys came from the test's own text input, not from the system keyboard. The window could not be brought to the front (`open returned 1`), so the numbers may differ with the window in front. The send samples used an outbox cleared before each one. The Send figure was measured before a request left the composer at once and before the outbox was held in memory, and was not measured again.

## Behaviour worth knowing

- Attaching copies nothing. Send is the permission to copy. Send frees the composer at once and the request stands in the conversation while its files are copied for it. It goes when every file is on the computer.
- After Stop, a restart or Undo nothing is copied until Continue. A file that was copied to another computer is copied again only after Continue. A copy belongs to the computer it was started for.
- With a computer connected, a request that waits for the person after a restart or Undo says "Not sent yet" and has Send. Without one it says the computer is not connected.
- After the last attached file is removed with the keyboard, the next Enter in the editor does not send.
- Requests of one channel go in order. A later one waits while an earlier one has not been answered, after a lost answer and after a restart too.
- A request is marked on disk before it is handed over. Without an answer it says that it may have arrived. An edit of it keeps the earlier IDs on this device.
- An answered request says "Sent", also after a restart. Neither it nor an unanswered one says "Not sent" until the person edits it. Neither loses an item from this list, so an item taken back stays and reads "Unavailable item".
- A saved request this version cannot read asks for an update. It offers Remove only.
- When a button under a saved request goes away, the keyboard moves to that request, so the next Enter does nothing.
- A revoked item chosen again is marked unavailable at once and blocks Send. The app can give access back, but no host message does so yet.
- Edit opens a separate draft. It replaces the request only on Send.
- A request over 200 parts, 48 KiB of text or one 64 KiB line cannot be sent.
- A changed or removed skill blocks Send until the person decides.
- A request nobody received cannot be answered with Reply.
- A folded long paste is sent as its full text.
- A file named with `@` moves into the sentence, so it is sent once.
- A reply keeps its own draft. Text already typed stays with the draft it was typed in.
- Suggestions come from a local fixture and the running app has none.

## Words and first screen

- The plus button says **Add files** at every width and text size. Send takes its own line when the tools leave it no room. Dictation and formatting stay as icons on a phone, with a name for screen readers and on long press.
- Send is never greyed out. Pressed with nothing to send, it moves the cursor into the box, opens the keyboard and reads the line that explains again.
- An empty box has one microphone, for dictation. Live voice is in the Add menu. On a phone, Format shows only for a selection or formatted words.
- Actions in the menu say what they are for ("Create: a PDF, a document or an image") and no longer show the typed shortcut. The shortcut still works.
- What needs a connected computer sits under one heading that says so, instead of a reason on every row.
- Under a saved request its state is followed by a word for every step: Continue when sending its file stopped, or Send when it waits for the person, then Edit and Remove. There is no menu. Quote stands there only while words of the request are selected, and leaves with the highlight. While a request is being changed, only Quote is left.
- Cancel is a word at every width, on an open change and on a reply.
- The app says a file is sent, never copied.
- Rendered and inspected in Indonesian at 1280×800 and 360×780: empty, `@`, `/`, plus menu with and without a catalog, four files, a held request (before this change), dictation, long paste and two saved requests. No physical window or phone was photographed.
- After this change, rendered from a widget test and inspected in English and Indonesian: a saved request with a copying, a failed and a stopped file at 1280×800 and 360×780; the bar of an open change; the length and changed skill lines; and the first screen at 360×780 with 200% text and 320 points of keyboard, empty, written and too long. These renders are not kept in the repository.

## Known failures and weak points

- While a suggestion list is open it covers the toolbar and Send. Escape or choosing an item closes it.
- A widget test keeps Send above the keyboard at 360 points wide with 200% text. 320 points is not verified.
- At 100% text on a phone, a very long text on the first screen can put Send below an open keyboard until the screen is scrolled. The layout there did not change in this unit.
- Removing a failed file from a saved request sends the rest at once and has no undo of its own.
- The app cannot yet ask the host whether a lost request arrived. Editing it and sending again can run it twice. T06 has to ask the host by the IDs kept with the request.
- The contract has no receipt for a sent request yet. One the host answered without refusing stays in the list and reads "Sent" until the person removes it. Editing it sends it as a new message.
- A second copy of the app over the same folder cannot save requests once the first has changed the list. It says "Not saved yet" until it is restarted. This was tested with two stores in one process, not two processes. Two writes at the very same moment are not guarded.
- A saved request is not checked against a changed catalog. The host has to refuse an old version.
- A revocation is taken out of every stored draft and request at once. If the disk takes no write until the app is closed, it is lost on this device and the host has to send it again (T07). Files set aside as unreadable are not rewritten.
- A folded paste selected and copied in a saved request copies its label. Quote takes its full text.
- At 360 points wide, 200% text and an open keyboard, little room is left above the buttons. The line that explains scrolls there. In a render with the app's font only its button showed until it was scrolled. With the much wider test letters in English the line gets no height at all, so wider text than tried here could hide it.
- While another request is being changed, a request whose copying stopped offers no Continue until the change is sent or cancelled.
- The menu of a failed saved file notes where the keyboard was only after it has taken focus, so its actions can move focus away from the box on a phone. Not changed here.
- Pasting with the system keyboard's own paste button may skip formatting and the long-paste offer.
- Rich HTML reading handles the elements listed in the paste module; tables become lines of text and numbered lists show bullets.

## Check after requests leave the composer on Send

24 December 2026, on macOS 27.3.1 with Flutter 3.50.3, Dart 3.14.3 and rustc 1.100.1.

- `./scripts/check` exited 0 and ended with `All checks passed`. It ran 97 Rust tests and 168 Flutter tests with no failure.
- `flutter test integration_test/input_test.dart -d macos` built the debug app and passed its one test, a draft found again after a relaunch. The window could not be brought to the front (`open returned 1`).
- `integration_test/latency_test.dart` was adapted and analyzes clean. It was not run, so no new timing is claimed.
- Nothing was run on Linux, Android or iPhone.

## Check of the last piece

24 December 2026, on the same Mac. A temporary widget test with the app's fonts rendered the empty screen, a written sentence, a saved request, its open menu, a stopped copy and an open change in Indonesian at 390×844, and a saved request with a file in English at 1280×800. The pictures were inspected and are not kept in the repository. No phone or person has tried these controls.

`./scripts/check` exited 0 and ended with `All checks passed`. It ran 97 Rust tests and 213 Flutter tests with no failure, on Flutter 3.50.3. No package was added. The integration tests were not run again. Nothing was run on Linux, Android or iPhone.

## Check of the plain words under a request

25 December 2026, on the same Mac. A temporary widget test with the app's fonts rendered the empty screen, a written sentence, a waiting request, the same request with two words selected, a stopped file and an open change in Indonesian at 390×844, and a saved request with a file in English at 1280×800. Extra renders showed a sent and a waiting request with a computer connected, and 360 points wide with 200% text. The pictures were inspected and are not kept in the repository. Nothing was run on a phone, and no person has tried these controls.

`./scripts/check` exited 0 and ended with `All checks passed`. It ran 97 Rust tests and 240 Flutter tests with no failure. No package was added. The integration tests were not run again.

## Check of the keyboard and received requests

25 December 2026, on the same Mac. Three review findings were reproduced as failing widget tests and fixed. A temporary widget test rendered a text request holding the keyboard at 900×560, in Indonesian in light colours and in English in dark colours. Both pictures were inspected: the request is tinted as a focused file row is, and Tab goes on to its Edit and Remove. The pictures are not kept in the repository. The running app was not driven by hand.

`./scripts/check` exited 0 and ended with `All checks passed`. It ran 97 Rust tests and 244 Flutter tests with no failure. No package was added. The integration tests were not run again.

## Device gaps

No Android device is attached. An iPhone and an iPad are known to this Mac over wireless and were not used. No VoiceOver, TalkBack or desktop screen reader run was made; screen reader text was checked only in widget tests. No real input method composition was tried.

## Reference app inventory

Unverified. Neither ChatGPT nor Claude was opened or compared, on any version, device or plan. The table in [the composer document](../docs/chat-composer.md#reference-coverage) lists documented examples only.
