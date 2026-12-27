# A second opinion on answer text

**The gain in answer quality has not been measured.** The examples use
prepared replies. They test who receives which words and what Sandy does
with them. They provide no evidence about two real accounts, billing, model
accuracy, or whether a reviewer makes answers better.

## What a person can rely on

Before enabling automatic sharing or asking once, show who can read the
text, what is known about retention, and that both services may use quota.
The other service receives the current request text and the proposed answer
text. This includes private details repeated in either. Sandy attaches no
files, pictures, earlier messages, hidden reasoning, credentials or tools.
Signing in alone gives no sharing permission.

Automatic review covers new, careful requests made locally that used tools. A direct
answer and a quick request normally use one service. A choice for one
message overrides automatic review for that message only. Scheduled work
gets no grant. An account change or a change in the disclosed readers
requires a fresh choice. A restored workspace starts with sharing off.

The reviewer quotes the draft and comments on it. Sandy checks the quote
against the actual words before asking the lead to consider one revision.
Only the lead's final answer is shown. The outcome applies to the words
alone. Files, sources and actions have their own evidence.

| Outcome | What the app can say |
| --- | --- |
| `revised` | The lead changed the words after a second opinion. |
| `unchanged` | The lead kept the words after a second opinion. |
| `skipped` | A second opinion could not be completed. The original answer remains. |
| Absent | Make no claim about a second opinion. |

A skipped check can still have used quota or shared text before it stopped.
Turning sharing off prevents further optional calls and discards late
feedback. It cannot recall words already sent. The host does not save a
second copy of the draft or the raw critique. It keeps service, outcome and
reported token counts with the work.

## Integration boundaries

Use the same connection checks for both calls as for ordinary work, including
T12b's zero-extra-spend and quota gates. The account label or a visible free
balance cannot establish eligibility. Two models behind one service count
once. No fallback to a third service is authorized.

The answer check cannot certify a send or payment preview. When integrating M4, run the
text check on the validated proposal before the first approval question.
For the simulator this is between `preview` and `plan_send`. Cover the
proposal body explicitly in the disclosure first. Pass the body alone with
the current request. Leave recipients, files, prices and authority in the
host. Validate the revised body, then bind the preview to those exact
words. Never repeat the check after approval, reuse an approval for changed
words, or claim review of a later edit. A review can never approve a send
or a payment.

The shared examples are in
[`review-exchanges.json`](../protocol/fixtures/review-exchanges.json).
The host exercises synthetic responses with `cargo test -p sandy-host
--lib review::` and `cargo test -p sandy-host --test review`. Before a
quality claim, compare representative tasks with and without review under
the same permissions and budget, record omissions and regressions, and have
people judge both answers without knowing which one was reviewed.
