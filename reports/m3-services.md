# M3 services evidence

## T12a supplier quotes

Date: 24 December 2026. Branch `feat/t12a-supplier-quotes`. Status: partial.

### What works

- The host reads a plain UTF-8 quote of at most 65,536 bytes. It keeps the SHA-256 of the original bytes. It refuses binary text, invisible characters and empty files.
- Core reads pack size, pack price, unit price and delivery from one quote, in English and Indonesian. Each fact keeps its line and the words it came from.
- A missing or unclear value becomes a named gap. A missing delivery charge is not turned into zero in the tested cases.
- A price or charge is firm only when the words beside it are in a short list of known words. Other wording becomes a question. So the reader asks more often than a person would.
- A review found that denied or conditional delivery, other currencies, discounts, deposits, dates, phone numbers and container prices were read as firm figures. Each now has a regression test.
- A unit price next to a larger quantity, such as "Rp60,000 per 24 boxes" or "per dozen", is now a question. Before the fix it was read as the price of one box and gave Rp1,440,000 per pack.

- Core reads the needed quantity from the request, rounds up to whole packs and adds delivery once per order. All sums are whole rupiah with overflow checks. The public example gives Rp324,000 for B and Rp340,000 for A. Without B's delivery charge, B costs less while its delivery stays below Rp28,000.
- A worker only proposes facts with the words they come from. Core compares each one with the pinned text and does the arithmetic itself. A wrong, missing or invented fact rejects the comparison.
- Minimum orders, expired or unclear validity dates, tax, discounts and similar terms are named beside the answer. They do not change the figures. An extra charge with an amount blocks the answer, because the total would leave it out. The caller supplies today's date.

### What does not exist yet

- Nothing outside the tests calls the comparison. It is not stored, not sent to the app and not shown on a screen.
- Sandy names a minimum order and does not judge whether the order meets it.
- A condition written in another sentence does not reach a pack price or a stated delivery fee. "Jakarta only." on its own line leaves "Delivery Rp12,000" firm.

### Evidence

- `cargo test --locked -p sandy-host --test quotes`: 58 passed, 0 failed.
- The tests cover 15 quote files, the 8 hand-written comparisons in both orders, 36 amounts, 15 delivery lines, 25 gap cases, 9 gap answers and 19 cases with extra terms.
- `reads_each_figure_where_the_quote_says_it` first failed with 0 facts instead of 3. `a_price_for_several_items_is_not_a_price_for_one` first failed with a pack price of Rp1,440,000. `compares_whole_packs_including_delivery` first failed because no comparison existed. `names_conditions_without_hiding_the_figures` first failed with no open fact for a minimum order.
- `./scripts/check` passed on macOS with rustc 1.100.1. Not run on Linux here.
- A 64 KiB file of digits took 90 seconds to read in a debug build. The whole suite now ends in under 1 second.
- No new direct dependency. `sha2` 0.11.3 was already listed.

### Limits and gaps

- Real included model in English and Indonesian: excluded from this unit. Later tests use scripted workers built from the key.
- Packaged offline run on the T08 reference machine: needs the T08 package.
- Plain-text model against a capable agent, and separate results by language and task: need real model runs.
- Approved menu, unapproved newer draft and missing order receipt surviving wrong AI prose: needs T05b, stored work and a real model reply.
- Natural-language repeat of T04, hypothetical questions and three-goal requests: needs the interpreter and a model.
- Grant recheck, revoked access, retries, restart and storing the answer: no store path calls this code.
- Showing the answer in the app in both languages: no screen in this unit.
- Quotes as PDF, spreadsheet or image, tables with a header row, spelled-out numbers, "box of 24 cups" as a pack and volume tiers are not read.
