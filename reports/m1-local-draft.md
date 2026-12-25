# M1 local draft

This report is not complete. It holds the T05b part and the first part of T06 only. The M1 exit walkthrough in the [plan](../docs/superpowers/plans/2026-12-23-sandy-agent-m1.md#m1-exit-and-recovery) has not been run.

**25 December 2026.** The price list path this report describes (fixed sentences, menu and expense PDFs) was replaced by the general loop of piece 1 on branch `feat/ask-anything`. What follows is kept as a record and no longer describes the program.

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

- There are two kinds of job: a list, and a list with a total. The tests for work that depends on other work use menu files as stand-ins. That case was retired on 25 December 2026 ([real cases](../docs/real-cases.md)). Nothing in the running host declares such a dependency, and the code for it is removed in a later pull request.
- The worker is scripted, so this says nothing about AI quality. No real model has run.
- A file reaches the host by upload from the client. The owner's file grants come later. No app sends one yet.
- The source is read again inside the publish transaction. A file edited after that read and before the commit is not seen. The card says when the checked file changed outside.
- An instruction Sandy asked about is replaced by the next one. This includes a question the worker raised about the instruction.
- A person cannot yet see why a result waits for a look, beyond the state and a fixed reason. T06 draws it.
- A device that may not read an input of a job sees no result of it, in the overview or by its number, even one it opened before, and cannot control the job. A question Sandy asks about that job still shows.
- A revised direction settles a clarification. There is no separate answer command.
- Sandy cannot tell what a person had on screen when they answered. A second change that arrives while a wording question is open is asked about again, even if they had seen it.
- A new computer and an old backup (U18) belong to T09.
- Results outside General are still not listed in the General overview. Open questions from every granted channel now are.
- The crash tests kill the process. They do not prove durability against a power cut.
- The forty-seed race test does not record how often each order happened. Separate tests force each order.

## T06 host work, 25 December 2026

Use cases U24 and U44. This part was made and reviewed on its own, before it was joined to the app.

### What works in tests

- The running host takes an uploaded file and one sentence, saves a PDF and checks it with an independent reader. It survives a killed host.
- A correction makes the next version. The older one still opens.
- An unclear or missing item gets one question with ready answers.
- "Tidy up this month's expenses from my file" and "Rapikan pengeluaran bulan ini dari file saya" give a list with the person's own title and a total. Sandy adds the rows, prints the sum, reads it back from the PDF and compares it in the check `total`. A wrong, missing or hidden total is never marked checked.
- Last line: a name that starts with total, subtotal, jumlah, grand total or sub total is left out when it equals the sum above. Otherwise both amounts are asked about, also for a shop called Total Buah Segar.
- Count column: a heading such as qty, pcs, unit, banyaknya, jumlah, berat or weight counts, whatever the cells hold. A heading with Rp or IDR, or such as ukuran, isi, tahun, date, nota, kode or catatan, never does, and neither does a row number (no, nomor, #, no. urut). "# Items" and "No. Pax" count. Any other heading counts when every filled cell is a quantity, also 1/2. Under hari, day, bulan and month a date such as 1 Des or 1/12 is not one.
- With a count, the line totals are added, never the prices of one: a total column, or a jumlah or amount column that is not a count itself. A jumlah or amount column without Rp is taken when another count column times the price gives it on every line. There a line with an empty or dash count is one, and 1/2 is a half. A price list shows the prices of one.
- Without a count, a total or jumlah (Rp) column that repeats the price or keeps a running total is left out, and the prices are added.
- A clause that begins with a product's name and a new amount changes that product, also when the name starts like a verb, such as Ganti oli.
- Numbers in dates are read day first. "This month" also needs one month when numbers that could be either way are read month first.
- Nothing is made, and the reason is given, when such a table has no line totals (`no_line_totals`) or when the sentence says this month and the file's dates fall in more than one month (`several_months`).

The page picture of the December list was looked at: the title "December", eight rows, then a bold "Total" with Rp2.685.000. That is the sum in the fixture's key, worked out by hand.

### Sentences that work

Fixed rules read the sentences until a real model does (T08). A list starts only when every word is known. The attached file's own name may hold any word.

| What the person wants | English | Indonesian |
|---|---|---|
| A list from the file | make a PDF of this price list; please turn this into a PDF | tolong buatkan PDF daftar harga ini dong; ubah ini jadi pdf |
| A list with a total | tidy up my expenses; add it up | rapikan pengeluaran bulan ini; jumlahkan pengeluaran ini |
| A new amount | change iced tea to 5,000; iced tea is now 5,000; raise iced tea by 25% | es teh jadi 5rb; ganti harga mie ayam ke 13rb; naikkan es teh 25% |
| Two changes | change iced tea to 5,000 and fried rice to 16,000 | nasi goreng jadi 16rb dan es teh jadi 5rb |

A sentence with any other word starts no list, for example "make a pdf without prices" or "buat pdf hanya untuk es teh". A file sent without a word is answered with `what_to_do` and its name, so that the app can offer the sentence "Buat PDF dari {name}". A file that cannot be read as a list is named as such at once. The joined app draws that button (below).

### Command output

`./scripts/check` on macOS, rustc 1.100.1, Flutter 3.50.3, 25 December 2026. Exit 0, "All checks passed".

| Target | Passed |
| --- | --- |
| sandy-core | 20 |
| sandy-host unit tests | 2 |
| boot | 7 |
| card | 9 |
| change | 13 |
| headless | 12 |
| inputs | 17 |
| menu | 20 |
| question | 10 |
| restart | 40 |
| revision | 101 |
| shared_decision | 23 |
| total | 26 |
| Flutter | 68 |

`headless` runs the real host process over its private socket. Flutter analyze reported no issues. Schema version is 4 (`004-inputs.sql`). No new direct dependency. Not run on Linux here.

### Gaps

- No real model, no phone and no second computer.
- A sum inside a file is left out when it adds up. One that does not add up is asked about when it is the last line or is called only total, subtotal or jumlah. "Total minggu 1" with a wrong sum in the middle is still read as an item. For a menu asked for without a total, a wrong last line such as "Belanja total", with the word at its end, is printed as an item.
- A column of numbers under an unlisted heading, such as a phone number, is taken as a count, and the total is refused (`no_line_totals`). So is a unit column that holds "pcs" or "kg".
- A column headed hari or bulan that holds day or month numbers, or one headed berat that holds the size of a pack, is taken as a count, and the total is refused.
- In a table with a count, a total line that leaves the price cell empty is refused as an unclear amount.
- "This month" is not compared with today's date: a file whose dates all fall in an older month is added up. It refuses a file with dates such as 1/12 and 2/12, which "bulan ini" reads as December.
- A total cannot be added to a list that was made without one. Asked for it without a file, Sandy says it cannot do that yet. A new file sent with the sentence gets its total.
- The fixed rules do not read "48k", or a new list and a price change in one sentence. Both are answered with "not yet".

## T06: the first path, joined, 25 December 2026

Branch `feat/t06-path`: the first path on a Mac, `main` (T02b and T05b) and the host work above. Use cases U24 and U44. Not on `main` yet.

### What a person can do

Open Sandy, press "Try it" on a price list or on spending, pick one file and press Send. While Sandy works the request is a bubble with one line under it. The pages appear in the chat with what was checked. Spending gets its total. "Open file" opens a verified copy. "Ask for a change" gives the next version with the new amount marked. A name that appears twice asks which one. An earlier version opens as itself. After the app is closed and opened again, everything is still there. A list of any length takes as many pages as it needs, with a page number from two pages on.

The first screen offers only these two things. One attached file shows its name and a button to remove it. Numbers, order and the drag handle appear from two files on.

Fixed rules read the sentences. No model is used and nothing leaves the Mac.

### What was seen in the running app

The debug app was driven with the Flutter driver on macOS 27.3.1, arm64, in Indonesian, English, light and dark, at 1180 by 760 and 390 by 844 points. A test entry point replaced the system file window with a fixed file and recorded opened files. It was never committed. The window was made narrow by a temporary change to the Mac window code, also not committed.

- A list of 12 warung items gave one page with all 12, and the card pictured all of it then. "es teh jadi 6rb" made version 2 with Rp6.000 marked. "kerupuk jadi 4rb" asked which of two, and one press made version 3.
- A file of six spendings gave "6 baris, totalnya Rp2.375.000". The sum was also worked out by hand.
- Asking the price an item already has was answered that nothing was changed.
- Stop, then Continue, on a program that did not answer sent the request once.
- After closing and opening the app, the chat, the versions and the language were still there.
- The driver read no runtime error.

Faults found this way and fixed: a list headed "menu" or "layanan" was refused. The check details of a new list said that other prices stayed the same and left the total unnamed. A stopped request said "not sent" twice and showed a size in bytes.

The pictures are local files in the ignored `.workflow/renders/join` folder. Separate page pictures of longer lists, made from real PDFs, are there too.

### Review findings settled

The review of the joined branch found faults in the path above. Each was repeated on the tree with a test that failed for the stated reason (the card's shadow only by looking), then fixed.

- A change after a subtotal in the file went to the wrong line, or was refused.
- A total line of the file was printed as an item unless the sentence asked for a total.
- Empty rows at the end of a file refused it. A service or size column could be lost. A picture sign in a name ended without a reason.
- A name with brackets over two lines, or one that says "Rp", failed the check.
- Choosing the item that already had the price made an identical version.
- After words Sandy does not know, its buttons led to a dead end and offered banana bread to everybody. Sandy now uses the file sent last and offers only what works on it.
- The choices named line numbers. The first screen said "Early version".
- The card cut its picture through the list without saying that more follows. Its shadow was cut on the left. Send while scrolled up left the answer out of sight.

A second review found three more. Each was repeated with a failing test, then fixed.

- A product with "total" at the end of its name, last in a menu, refused the menu and said the file's total was wrong.
- Asking for the same menu again without the file made an identical version, or dropped the open question. Sandy now says the list is made, or that it still waits for the answer. The question moves under what was written last.
- After unknown words Sandy asked for a file that had been sent, and could offer a button that would be refused. It now asks for a file only when none was sent, and offers the list only when the sentence would make it.

The running app was driven again with the Flutter driver, in Indonesian, light, at its default window only. Seen: a spending list with its subtotal gave the right total on the card, and "gas jadi 200.000" moved it. A warung list of 12 showed 8 lines and "dan 4 barang lagi". The offered button made the page from the file sent before. Two items called Kerupuk were named with their prices, and choosing the price one already had was answered without a new version. Long names with brackets and "Rp" were checked. A hot restart kept the chat. The driver read no runtime error. English, dark and the narrow window were not looked at again.

After the second fixes the debug app was driven once more, in Indonesian, light, at its default window. A car wash list ending in "Cuci mobil total" gave its page. Asking for it again, asking during a question and unknown words gave the new answers. The question stood under the last one after a restart of the app.

### Tests of this unit and where they come from

| Test | Origin |
| --- | --- |
| `a_price_that_is_already_so_changes_nothing` | Use |
| `a_list_headed_menu_or_service_is_read` | Fault, seen in the running app |
| "the spending example gives the list with its total", "a file without words is offered one sentence", the reply words | Use |
| `a_month_of_60_expenses_has_its_total_on_the_last_page`, `a_list_of_120_items_is_checked_on_every_page`, `a_long_name_takes_more_lines` | Use |
| `a_page_that_is_missing_or_twice_is_not_checked` | Fault, a wrong file |
| "the card says which page it shows" | Use |
| "only what works is offered", "one attached file is its name and a button to remove it", "while Sandy works, the request is a bubble and one line" | Use |
| "the details of a new list name its total and nothing empty" | Use, seen in the running app |
| "Stop, then Continue" (the words said once) | Fault, the program not answering |
| `a_price_after_a_subtotal_is_changed`, `a_column_that_tells_two_items_apart_is_printed`, `a_name_the_page_cannot_print_is_named`, `a_name_with_brackets_or_rupiah_in_it_is_checked`, `the_card_is_cut_between_lines_and_says_how_many_follow` | Use |
| `a_total_line_of_the_file_is_never_an_item`, `empty_rows_say_nothing` | Fault, an ordinary wrong or untidy file |
| `choosing_the_item_that_already_has_the_price_makes_no_new_version`, `a_list_asked_for_without_a_file_uses_the_file_sent_last`, `with_no_file_ever_sent_nothing_is_offered`, `a_sum_that_cannot_be_added_to_a_list_is_not_reported_as_done` | Use |
| `a_product_with_total_in_its_name_is_listed`, `asking_for_the_same_menu_again_changes_nothing`, `a_file_that_was_sent_is_not_asked_for_again`, "after a file was sent, none is asked for", "an open question stays under what is written after it" | Use |
| "what Sandy offers after words it does not know works with one press", "with no file ever sent, the one thing offered adds a file", "two items that read the same are told apart by which comes first", "the card says how many items follow its picture", "Send while scrolled up shows what was just sent" | Use |

### Command output

`./scripts/check` on macOS, rustc 1.100.1, Flutter 3.50.3, 25 December 2026. Exit 0, "All checks passed".

| Target | Passed |
| --- | --- |
| sandy-core | 21 |
| sandy-host unit tests | 2 |
| boot | 7 |
| card | 9 |
| change | 19 |
| headless | 20 |
| inputs | 17 |
| menu | 23 |
| question | 11 |
| restart | 41 |
| revision | 101 |
| shared_decision | 23 |
| total | 36 |
| Flutter | 312 |

`flutter test integration_test/local_menu_test.dart -d macos` passed with the real program in a temporary workspace. Flutter analyze reported no issues. Schema version is 4. App dependencies `file_selector` 1.1.0 and `crypto` 3.0.8 are BSD-3-Clause. The PDF font is now Roboto (Apache-2.0). No new Rust dependency. Not run on Linux here.

### Gaps

- No real model (T08) and no phone (T10b). The narrow pictures show layout only. Topics, moving messages, the shelf and the news feed are the second part of T06.
- The system file window was not pressed by anyone. The release build's screen was not seen.
- The working line, its Stop and the copy percent were seen only with the program paused. It normally finishes in under a second.
- A request the program has accepted shows the working line until the chat lists it.
- One attached file still has a "More" menu that holds only "Replace".
- Once something is typed, the lower half of the first screen is empty.
- On a spending list the check lines still say "price" and "item".
- On a phone a long Indonesian result sentence can leave one word on its second line.
- The card's line for what follows says "barang" also on a spending list.
- A very long item name makes a very long button when Sandy offers a change of it.
- Sandy cannot print a picture sign such as an emoji. It names the item and asks for the sign to be removed.
- A file attached and then edited before Send goes with its current content when its size is unchanged.
- The app assumes authority generation 1. A restore (T09) changes it.
- The app no longer uses the macOS App Sandbox, so that it can start its work program. The security review of that and of the socket is still open.
- The program is built for arm64 only and carries the `get-task-allow` entitlement of a local build. This is not a release.
- The macOS menu shows the app name in lower case.
