# The Sandy chat composer

**Product requirement and proposed acceptance tests · 23 December 2026**

Applies to General and every project on desktop, iPhone and Android, whether the work runs on the computer or a [personal server](self-hosting.md). No implementation, device trial or parity result exists yet.

Writing to Sandy should feel as fluid and capable as writing in ChatGPT and Claude. A first-time user can simply ask. Someone doing repeat work can pick a skill, bring in several sources, dictate the last sentence and steer a running job without leaving the conversation. A plain multiline text field alone fails this requirement.

**Implementation choice.** Use one adaptive Flutter editor on desktop, Android and iOS. [T02](superpowers/plans/2026-12-23-sandy-agent-m1.md#choose-one-editor-for-the-client) starts with Flutter editing controls and compares a rich editor only where needed. Keep the editable draft on the device. Submit a frozen sequence of text, formatting and selected references to the Rust host. Typing and selection run independently of AI streaming. Test actual keyboards, pasted content and assistive technology on each platform.

## One request, two ways to write it

A bakery owner drops a spreadsheet and a photo into General. They type “Make tomorrow’s menu like last Friday’s.” Sandy can offer the previous menu and ask which one if several fit. The same owner can type `/create`, select **PDF**, type `@`, pick **Menu layout** under **Skills**, then choose Friday’s exact PDF under **Results**. They can reference the sheet by name in the sentence and remove the photo before sending. Both routes use the same file permissions and checks.

On a phone, the owner can share the spreadsheet from Files, choose the project, photograph a price tag, dictate the correction and edit the amount before sending. The phone shows which computer or server will receive it. A fresh attachment does not give Sandy access to the rest of the folder.

## What the person can do

| Intent | Interaction | Required behavior |
|---|---|---|
| Write immediately | Multiline editor, **+**, microphone and one primary action | Open ready to type. Grow with the text, then scroll internally. Expand to a full editor and collapse at the same caret. Keep the action reachable above the keyboard. Send stays in one place and always looks the same. Pressed too early, it puts the cursor in the box and says again what is wrong. An empty box offers one microphone, for dictation. Live voice is in the Add menu. |
| Edit precisely | Select, cut, copy, paste, undo, redo, indent, quote, format text and code | Keep headings, emphasis, links, lists and line breaks from a rich paste. Support plain-text paste, Markdown, emoji, code fences and mixed writing directions. Preserve the visible formatting after Send. |
| Find an action | Type `/` or open **+ → Tools** | Search localized names, aliases and recent choices. Show what each action does and why one may be unavailable. Pick, inspect, change or remove it before sending. |
| Name a skill or source | Type `@` anywhere a new word can start, or open **+ → Mention** | Search **Skills**, attached files, Library results, permitted projects, conversations, connected apps and tools. Group results and disambiguate by source and version. Include only items this device may know exist. |
| Add context | Drop, paste, browse, use the OS share sheet or choose from Library | Mix multiple files, screenshots, a selected region, photos, camera scans, links, quoted replies and selected text from an earlier message. Reuse a permitted Library version without uploading it again. Preserve ordering and position. Show explicit file or folder scope before broader access. |
| Speak | Dictate, or separately start a live conversation | Dictation inserts editable text at the selection. Show recording, pause, cancel and finish. Live voice offers interrupt, mute, captions, text fallback and end. Preserve the draft across modes. |
| Show something | Choose a camera image, clip, window or screen where supported | Preview the selection and recipient. Keep capture visible with an immediate Stop sharing action. Stop capture on revocation or loss of the session. A one-time screenshot grants no continuous access. |
| Choose how to work | Open the current mode, or pick it with `/` | Default to Auto. Offer eligible AI, effort or thinking options where supported, response style, single AI or collaboration, allowed sources, output language and tools for this request. Explain extra quota, costs or transfers before changing them. Restore the default for the next request. |
| Continue or correct | Reply, quote, edit and resubmit, branch, retry a response, queue a follow-up or steer now | Preserve the original result and link a new revision or branch to its source. Never repeat an external action when regenerating a response. |

Keep the first view quiet. At a 360 CSS pixel width leave room for typing, with at most four idle controls. The **+** menu exposes the same actions as shortcuts. Use a single contextual line for an important change and let the person inspect it without losing their place. Reserve space for attachment progress and keep the send target stable. A thumbnail or a selected source should help the user recognize their own material. Avoid a permanent row of tools. Respect large text and reduced motion.

**Long paste.** When pasted material would fill the editor, offer a compact text attachment with a meaningful first line and size. Keep it on the device. **Show as text** returns the complete content to the original position. Preserve whitespace, code and selections through both conversions. A user can switch back, edit or undo in one step. Never truncate input to fit an AI context window. Explain the limit and let the person choose an excerpt.

**Suggestions.** Offer optional next-message suggestions using only allowed conversation context. Keep them separate from the person's words until accepted by touch or a documented shortcut. Typing dismisses them, and Tab still supports keyboard navigation. Accepting creates editable text and never sends. Provide a way to turn suggestions off. No draft leaves the device and no extra paid call runs to predict input.

### Slash commands and mentions

- Offer actions such as `/search`, `/research`, `/create` (document, canvas or image), `/analyze`, `/review`, `/schedule` and `/skills`. Route the choice through Sandy's actual tools. For example, `/schedule` drafts a schedule for review. The picker never installs a skill or starts a task. Keep disabled actions out of quick choices and explain missing capabilities in the full menu.
- `@` opens suggestions at the caret. `@skill` narrows to Skills. Searching the skill name directly works too. Show an inline, removable label and retain the surrounding sentence. Support several explicit selections, including a skill and two conflicting file versions. Let users inspect or remove each selection with touch or keyboard. A renamed skill retains its identity. A removed or changed one needs review. Never silently switch to another skill with the same name.
- Open suggestions on deliberate typing at a token boundary outside code. Preserve email addresses, paths, URLs, quoted text, pasted commands and unselected tokens literally. Avoid triggering actions during input method editor (IME) composition. Arrow keys navigate, Enter accepts a highlighted option, Escape dismisses and returns the caret. Selecting an option never sends. Announce the option, group and count to screen readers.
- Search a scoped local index first. A remote lookup requires an explicit source choice and permitted query. Exclude hidden project names, counts, previews and recents. Link previews must not contact websites while the user types or pastes. Use stable IDs, never parse a translated label back into authority.
- On touch devices, opening **+** preserves the cursor and draft. Provide a searchable sheet with recent actions, files, camera, tools and skills. Returning from the system picker, dismissing the sheet or denying permission restores the exact insertion point. Support keyboard-only equivalents for drag, reorder and removal.

## Attach any file type

The picker, drop target and upload path accept **any file extension**, including no extension, within disclosed size, count, storage, device and policy limits. A reader's list of supported formats must never filter the picker. Accept an unfamiliar binary as an opaque attachment when allowed. Distinguish three facts for every item. With an attachment alone, let the person send it and ask what they want done if the intent is unclear. Never start an installation from an uploaded package.

1. **Attached here** means the draft has a local reference or protected temporary copy. Show name, size, thumbnail or type, order, remove, replace and preview when safe. Keep accepting edits while inspecting files. Duplicate names can refer to different bytes.
2. **Available on the selected host** means a complete, verified version is accessible there. Explain a transfer before it starts. Show per-file progress, cancel, retry or resume on interruption. Recheck changed bytes and expired grants. Keep good files when another fails. A missing file requires reattachment or explicit removal. Allow users to send only the remaining items by choice.
3. **Usable for this request** states what Sandy can inspect and what, if anything, an AI service will see. Examples include “Read all three sheets”, “Text only, charts skipped”, “Can keep this file, no reader available” and “Password protected”. Show the actual coverage again with the answer. Offer an approved conversion, another representation or a supported tool. Preserve the original. Never report a conclusion based on unread material.

Target readers include text, source code, PDFs, documents, slides, spreadsheets, structured data, images, audio, video and archives. Test extraction by page, sheet, slide or time range. Apply resource limits to previews, decompression and derived content. Treat macros, executables, HTML and embedded instructions as inert data. Isolate readers. Do not run content, follow embedded links, request passwords in chat or unpack automatically. Never grant a whole folder because one file is present.

For the 12-file test, use two distinct spreadsheets named `prices.xlsx`, an extensionless text file, an unfamiliar binary, an oversized video, a broken PDF, a protected archive, an inert macro-enabled sample, a partially readable slide deck, a photo, a short audio clip and a source file. Define expected bytes, coverage and refusal per available reader before the run. Use fictional content. Compare the selected subset with the actual request and the final source list.

Keep data on the composing device until an explicit transfer within a visible grant. Sending to the selected host, using a connected app, sharing with a lead AI, sharing with a reviewer and delivering an attachment externally are distinct permissions. Show a compact destination summary, with the exact material available to inspect. Never carry transfer consent over to a different destination. Changing it cancels unfinished transfers and explains which copies already arrived. Request microphone, camera or screen access only for the chosen action. Disclose remote transcription before recording. Stop and release capture on cancel. Clean up temporary copies on discard or expiry, preserving original files and accepted versions.

## Sending without surprises

| Situation | What happens |
|---|---|
| Ready | Desktop Enter sends and Shift+Enter inserts a newline. Offer a preference for multiline Enter and a modified send shortcut. On touch keyboards Return makes a newline. Tap Send explicitly. IME confirmation, picker acceptance and held keys never submit by accident. |
| Files still transferring | Show progress per item. One explicit Send may authorize transfer and submission of the frozen selection when ready. Keep a separate editable draft available. If a file fails, hold the request and offer retry, replace, remove or cancel. Never silently send a subset. |
| Sandy is responding | Keep typing, attaching and selecting text possible. Label the default action **Queue next**. The desktop send shortcut follows that label. A separate **Steer now** targets the visible job and revision. Keep **Stop** reachable independently. Provide edit, reorder, send now and remove controls for waiting messages. |
| Stop or correction | Show pending until the host confirms. State what already finished. Hold dependent queued items for review after a stop, a changed target or a new permission requirement. Keep unrelated drafts intact. |
| Offline or acknowledgment lost | Show **Not sent yet** and why. Reconcile a possibly accepted message by its original ID before retrying. Never submit an offline draft or a sensitive approval automatically. A queued message already accepted by the host is visible on authorized devices. |
| App closes or language changes | Restore a draft per device, workspace, conversation and reply or branch, with its text, selected tools, references, ordering, caret and scroll position. Identify missing sources without deleting the text. Offer a deliberate handoff to a paired device. If both drafts changed, keep both. |

On Send, freeze one version of the request. New typing belongs to a new draft immediately. A retry of the same attempt uses the same message ID and exact bytes. An edit creates a new identity. Revalidate grants, source versions, route, usage and reply target at acceptance and before execution. The host can reject or ask for clarification without destroying the draft. Canceling an upload, stopping an answer, ending voice and stopping a running job are different actions. Give each its own label.

## How to prove it feels right

These are proposed gates. No performance results have been collected. Run scripted checks on each supported baseline, then compare the real interactions with ChatGPT and Claude. The [plan](superpowers/plans/2026-12-23-sandy-agent.md#coverage-index) tracks U31–U36.

| Check | Pass condition |
|---|---|
| Responsiveness | With a 10,000-character draft, 12 file entries, a 1,000-item permitted catalog and an answer streaming, measure at least 100 samples per interaction on each baseline. At the 95th percentile, key to painted edit ≤50 ms, trigger to local suggestions ≤100 ms and Send to visible pending state ≤100 ms. Report slower outliers and remote completion separately. No lost characters, jumping caret, stolen focus or scroll reset. |
| Recovery and controls | Interrupt 50 draft, transfer and restart cycles. Lose at most one second of unsaved typing on forced termination, nothing after a confirmed save. In 100 submit, retry, steer, queue and Stop races, zero unintended sends, duplicate effects, missing accepted messages or changes to the frozen request. |
| Attachments and permission | Mix 12 files including duplicate names, extensionless, unknown, oversized, damaged, protected, active and partially readable samples. Every item has a truthful state and a next action. Observe zero unapproved transfers of contents, names, draft queries or recordings. |
| Physical access | Start in M1 with an isolated editor on a real iPhone and Android device. Repeat on paired builds. Use Japanese or Chinese composition, Indonesian dictation, mixed right-to-left text, hardware keys, VoiceOver, TalkBack, desktop screen reader, large text and reduced motion. Complete attach, mention, edit, submit and Stop without losing focus. |
| Comparative usability | Recruit 12 regular users, six per reference app. Swap which app goes first. Have each group repeat the matched tasks on desktop, iPhone and Android with equivalent variants and rest breaks. For each run, write a multiline request, choose a tool or source, add mixed files, correct a dictated prompt and change course mid-answer. Match outcomes and use fictional material. Record version, platform, plan, assistance, errors and active time excluding model waits. Log unmatched features separately. |

For each app and device comparison, aim for at least equal completion, median active time no more than 115% of the reference, and five of six users rating Sandy at least as fluid. Use the same successful pairs for both medians. If the reference median is zero, report the absolute difference and require no increase. With no matched completions, mark the comparison unverified. Keep every failed or missing comparison visible. For each device, count the following checks independently. At least 11 of 12 should send a supplied short request within ten seconds without opening a menu, identify who gets which files and correctly choose between queue, steer and Stop on the first try. Treat this as a formative test. Never infer broad parity from a small sample or a fast synthetic run.

### Reference coverage

These are documented examples to check in the actual apps. Controls can differ by plan, build and device. They do not establish a live side-by-side comparison.

| Reference behavior | Sandy acceptance case |
|---|---|
| [ChatGPT app mentions](https://help.openai.com/en/articles/11487775-connected-apps-in-chatgpt) and [Claude’s plus and slash menu](https://support.claude.com/en/articles/11176164-use-connectors-to-extend-claude-s-capabilities) | U32. Discover a tool by touch, then select it by keyboard. Include skills as named choices alongside apps and files. |
| [ChatGPT release notes](https://help.openai.com/en/articles/6825453-chatgpt-release-notes) cover formatted paste, long text attachments, Library reuse and suggested replies. | U31 and U33. Move a paste back to the editor, reuse a result without retransmission and dismiss or edit a suggestion. |
| [ChatGPT file handling](https://help.openai.com/en/articles/8555545-uploading-files-audio-and-videos-to-chatgpt) and [Claude attachments](https://support.claude.com/en/articles/8241126-upload-files-to-claude) describe supported input types and limits. | U33. Attach a mixed batch and explain the actual coverage of each reader independently of upload support. |
| [Claude model, effort and thinking controls](https://support.claude.com/en/articles/8664678-change-the-model-effort-and-thinking-settings) | U35. Keep Auto as the starting point. Select an eligible override without losing the draft or changing future requests. |
| [ChatGPT dictation](https://help.openai.com/en/articles/12168547-voice-dictation-faq), [ChatGPT Voice](https://help.openai.com/en/articles/20001274-chatgpt-voice) and [Claude mobile dictation](https://support.claude.com/en/articles/10065434-use-dictation-on-claude-mobile) | U35. Edit a transcript before sending. Separately interrupt a live conversation, return to text and confirm capture has ended. |

Sandy's `@skill` selector, arbitrary-file attachment policy and default queue behavior are design choices.

At M1 and again in M5, inventory the actual controls, shortcuts, overflow menus, long presses, accessibility actions and in-progress states in both reference apps where available. Record each capability by version, account tier and device alongside Sandy's equivalent interaction, evidence and any gap. Include capabilities found outside the table above. Mark unavailable comparisons unverified. A visible button with no working path fails. Report gaps in the release decision and avoid a blanket claim of parity.
