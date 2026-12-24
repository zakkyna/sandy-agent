# Language support

**Design for the app and for contributors · 23 December 2026**

All repository documentation is in English. The app is multilingual. This guide defines expected behavior. No language pack or application ships yet.

## A user can change languages without changing the work

On first launch, use the best supported device language. Offer a visible language picker before pairing, sign-in or entering a project. **Settings → Language** lets people switch at any time, including offline, and return to **Use device language**. Show each supported language in its own name, with a localized secondary name when helpful. Skip flags. Keep focus, draft text, attachments, scroll position, active channel and selected reply intact.

Example. A person uses an Indonesian interface on a phone and an English interface on a desktop. They ask in Indonesian for an English release announcement. Both devices open the same English draft and the same approval. Changing the desktop language to Spanish updates controls only. Asking Sandy to translate the actual announcement creates a new draft for review.

| Concern | Default | Override and persistence |
|---|---|---|
| Interface, errors, notifications and accessibility labels | Device language, then English | Stored per device. Never change it because a message uses another language. |
| Sandy's conversational replies | Follow the user's current language. For a short or ambiguous reply, keep the conversation language, then use the chosen interface language. | A direct instruction for the reply wins, then a saved channel or personal preference. Summaries follow the reader's language when rendered from facts. |
| Result such as a proposal, message or report | Preserve the source or existing result language when editing. For a new result, use the requested language or the conversation language. | An explicit output instruction wins. Preserve approved bytes, file names, proper nouns, quotations, URLs and code. Translate user content only on request. |
| Region and time | Device region for display. The saved decision or routine owns its time zone and precision. | An explicit project or routine zone wins for scheduling. Changing language or traveling never moves a deadline. |

No extra model call is required to select a menu or display a saved fact. Translation by an external service is data sharing. Apply the same permission and cost checks as for any model. Where a service cannot handle the requested language, offer an eligible alternative or explain the gap.

Test the free first response in English and Indonesian independently of menu coverage. Use new prompts and check names, quantities, negation and dates. A local model that struggles with a language cannot silently transfer the text to a translation service. Describe the limitation in the selected interface language and preserve the original wording.

The [M0 text checks](../research_notes/m0/offline-checks.md#scorecard) exposed incorrect edits in both languages. Check task support independently of the translated interface. Try unseen price changes, two sizes with the same name and quotes with different pack sizes. Compare amounts in the original source and the opened result. Ask for a missing charge or explain when it would change the recommendation.

## Planned coverage

The owner requires selectable English, Indonesian and other popular languages. M1 to M5 ship English and Indonesian. The other languages stay a requirement and follow later. The following sequence is a proposal based on testing different scripts, layouts and formats. It is not a popularity ranking or a promise of simultaneous releases.

| Milestone | Proposed selectable languages | Acceptance |
|---|---|---|
| First testable build | English (`en`), Indonesian (`id`) | All first-use, recovery and safety text reviewed in both. Every new feature includes both catalogs. |
| Later, after M5: first further languages | Also Spanish (`es`) and Simplified Chinese (`zh-Hans`) | The same six flows on desktop, iOS and Android. Include text composition and search without space-separated words. |
| Additional reviewed packs | Brazilian Portuguese (`pt-BR`), French (`fr`), German (`de`), Japanese (`ja`), Hindi (`hi`) and Arabic (`ar`) | Release independently as reviewers and demand permit. Exercise right-to-left layout from the first build using a test locale. |

A language is selectable only when the matching build has a complete, reviewed interface. Keep each already supported language working across updates. Display both **Use device language** and an explicit choice so a traveler can override detection. When opening a backup on another platform, keep the content languages and resolve the new device's UI independently.

## Contract between Core and clients

1. Use [BCP 47 language tags](https://www.w3.org/International/articles/language-tags/) and a shared supported-locale list. Canonicalize legacy aliases such as `in` to `id`. Match the requested tag, then a supported compatible script or parent, then English. Resolve `id-ID` to `id` and `es-MX` to `es`. Do not silently map Traditional Chinese to Simplified Chinese or a specific regional variant to an incompatible one.
2. Core returns stable state codes, option IDs, revision, typed values and evidence links. A client renders a localized summary. Never identify a choice by displayed text, position, language or a translated response. A second client reading in another language does not create a new question.
3. Keep dates with their precision. April stays month-only, a calendar date stays a calendar date, an instant has a time zone for display, and a recurrence keeps its named time zone and wall-clock time. Prompt for ambiguous numerical dates before a consequential change. Record currency and integer minor units for money. Never convert currencies during translation.
4. Bind approval to the actual action, content, source versions, attachments, target and amount. Display the real recipient address and currency code. A UI language switch preserves an unchanged approval. Changing approved content, even by translation, requires a new review. Show the actual outbound document in the preview. Label any translated aid separately and bind approval to the original content digest. Repeat with English, Indonesian and Arabic, using a test locale until the last is released.
5. For unknown status or missing noncritical copy, use a reviewed English fallback and report the missing key without user content. If a required warning, recipient, amount, permission or action label cannot be presented reliably, keep the consequential action disabled, preserve the draft and offer a complete supported view. Never guess from a raw provider error or machine-translate an approval on demand.

## Writing and reviewing a language pack

Use [Flutter localization generation](https://docs.flutter.dev/ui/internationalization) with `app/l10n.yaml` and `app/lib/l10n/app_en.arb` as the reference. Use `app_id.arb` for Indonesian, then `app_es.arb` and `app_zh_Hans.arb` when ready. Group keys by feature. Record descriptions and typed placeholders in the template. Run `flutter gen-l10n` inside `app/`, check parity and run `flutter test test/language_test.dart`. Keep generated files out of manual edits. Rust returns stable facts and codes. Adding a language should leave work rules unchanged.

- Write whole messages with named placeholders. Use [ICU message formatting](https://unicode-org.github.io/icu/userguide/format_parse/messages/) and [CLDR plural rules](https://www.unicode.org/cldr/charts/latest/supplemental/language_plural_rules.html). Let translators reorder phrases. Keep text separate from markup, escape untrusted arguments and give the action, audience and available space in the English description.
- Format numbers, dates and times at the presentation boundary. Resolve the intended time zone before formatting. Preserve exact stored values, precision and original user text. Show unambiguous month names on consequential dates.
- Use logical start and end positions. Set the correct [base direction](https://www.w3.org/International/questions/qa-html-dir), isolate [mixed-direction values](https://www.w3.org/International/questions/qa-bidi-unicode-controls) and test email addresses, paths and numbers in right-to-left sentences. Preserve recipient identity. Never mirror file contents or numbers.
- Allow text growth, line breaks and dynamic text. Do not truncate a destination, a risk warning or a confirmation control. Respect active input composition before treating Enter as submission. Provide a literal search fallback where word segmentation is inadequate.
- Write for someone who only uses a messaging app. The plans say General and Library. There is only one chat and no file yet, so the screen shows no list of places and neither name. When the list comes back, call them **Chat** and **My files** (**Chat** and **File saya** in Indonesian). Before a screen ships, show only its picture to a person who has never seen Sandy. Give them one task. Fix the screen where they hesitate, and leave out text that explains it.
- A fluent reviewer checks meaning, tone, accessible labels, paired states such as pending and confirmed, and every verb authorizing an action. Reviewers use fictional data. Repository explanations, contributor instructions and screenshots' captions stay in English. Future catalog values are application resources.

## Release checks

| Check | Evidence to collect |
|---|---|
| L1 · Locale selection | First launch, offline use, restart, user override, unsupported locale, alias and script fallback. No network request on switch. Repeat U19 in both primary languages. |
| L2 · Message integrity | Every supported catalog compiles. Keys and placeholder types match. Exercise zero, one, two, larger counts and locale-specific categories. No raw key or hidden charge. |
| L3 · Two-device continuity | Repeat U04 and U16 with different device locales and identical visible option labels. For U24 and U25, request the price change from a phone, vary the display locale and verify the same numeric amount, currency, source, result bytes, approval and receipt on both devices. Repeat U26, U28 and U29 with a server time zone different from both devices. Preserve the scheduled slot, local display time and last contact. |
| L4 · Formatting | Month-only April, ambiguous numeric date, daylight-saving gap and overlap, changing device zone, zero-decimal currency, decimal separators and mixed-direction addresses. Reject uncertain consequential input. |
| L5 · Accessibility | At narrow width and enlarged text, check focus, reading order, screen readers, copy and paste, long pseudo-translations, right-to-left layout, non-Latin search and input composition. Use [WCAG reflow guidance](https://www.w3.org/WAI/WCAG22/Understanding/reflow.html) for a 320 CSS pixel web view and check corresponding native sizes. |
| L6 · Failure | Remove a safety message, introduce an unknown state and downgrade a client. Keep irreversible controls disabled. Check that unconfirmed receipt differs from confirmed failure, included quota differs from paid credits and a one-time transfer differs from ongoing permission. Switching to a supported view requires an up-to-date preview. |
| L7 · Review | Keep a versioned, English-language record of the locale, build, reviewer, device, six flows checked and known limitations. Report which tasks and model versions were verified in each language separately from interface coverage. Compare time to understand the same decision by locale. |

**Input and status language.** Localize [composer](chat-composer.md) search aliases, group names, keyboard hints, progress, file coverage and screen reader announcements. Accept the original command names in every locale. Translate labels around a skill or filename without renaming the item. Preserve unresolved text, selection, IME composition and structured IDs on a locale switch. U31 and U33–U36 cover drafts, files and dictation. Test spoken and typed amounts against the same intended value before submission.

**Tool setup.** For U37, U38 and U40, verify the same installation decision, exact host, download size, price, access, decline path and sign-in return in English and Indonesian. Keep an approved installation distinct from a finished job. Check an unavailable tool and a partial result. Preserve package identities when changing the interface language.

Distinguish **Not sent yet**, **Received by server**, **Server unreachable**, **Queue next**, **Steer now** and **Stop pending** in both primary languages. A lost connection must never sound like confirmation. Test a removed phone (U11) and a server restart (U29).

The [implementation plan](superpowers/plans/2026-12-23-sandy-agent.md) starts with [language selection and draft continuity](superpowers/plans/2026-12-23-sandy-agent-m1.md#t02-start-in-general-in-either-language). Compare [offline task results](superpowers/plans/2026-12-23-sandy-agent-m2.md#t08c-grade-the-installed-experience) and [supplier comparisons](superpowers/plans/2026-12-23-sandy-agent-m3.md#t12a-transfer-the-workflow-to-a-different-job) by language. Record [L1–L7 at T18](superpowers/plans/2026-12-23-sandy-agent-m5.md#t18-verify-additional-languages-and-accessibility) for each claimed pack. The cases are defined in [real cases](real-cases.md).
