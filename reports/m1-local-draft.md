# M1 local draft

This report is not complete. It holds the T05b part and the host part of T06. The M1 exit walkthrough in the [plan](../docs/superpowers/plans/2026-12-23-sandy-agent-m1.md#m1-exit-and-recovery) has not been run.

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

Use cases U24 and U44. The app side is not part of this, so no box of T06 is ticked.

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
- Nothing is made, and the reason is given, when such a table has no line totals (`no_line_totals`), when the sentence says this month and the file's dates fall in more than one month (`several_months`), when the list does not fit one page (`too_many_rows`), or when a name does not fit two lines (`name_too_long`).

The page picture of the December list was looked at: the title "December", eight rows, then a bold "Total" with Rp2.685.000. That is the sum in the fixture's key, worked out by hand.

### Sentences that work

Fixed rules read the sentences until a real model does (T08). A list starts only when every word is known. The attached file's own name may hold any word.

| What the person wants | English | Indonesian |
|---|---|---|
| A list from the file | make a PDF of this price list; please turn this into a PDF | tolong buatkan PDF daftar harga ini dong; ubah ini jadi pdf |
| A list with a total | tidy up my expenses; add it up | rapikan pengeluaran bulan ini; jumlahkan pengeluaran ini |
| A new amount | change iced tea to 5,000; iced tea is now 5,000; raise iced tea by 25% | es teh jadi 5rb; ganti harga mie ayam ke 13rb; naikkan es teh 25% |
| Two changes | change iced tea to 5,000 and fried rice to 16,000 | nasi goreng jadi 16rb dan es teh jadi 5rb |

A sentence with any other word starts no list, for example "make a pdf without prices" or "buat pdf hanya untuk es teh". A file sent without a word is answered with `what_to_do` and its name, so that the app can offer the sentence "Buat PDF dari {name}". A file that cannot be read as a list is named as such at once. The app does not draw that button in this change.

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
- A sum inside a file is left out when it adds up. One that does not add up is asked about when it is the last line or is called only total, subtotal or jumlah. "Total minggu 1" with a wrong sum in the middle is still read as an item.
- A column of numbers under an unlisted heading, such as a phone number, is taken as a count, and the total is refused (`no_line_totals`). So is a unit column that holds "pcs" or "kg".
- A column headed hari or bulan that holds day or month numbers, or one headed berat that holds the size of a pack, is taken as a count, and the total is refused.
- In a table with a count, a total line that leaves the price cell empty is refused as an unclear amount.
- "This month" is not compared with today's date: a file whose dates all fall in an older month is added up. It refuses a file with dates such as 1/12 and 2/12, which "bulan ini" reads as December.
- The app has no words yet for `no_line_totals`, `several_months`, `too_many_rows` and `name_too_long`. The last one does not say which line. The app side of T06 shows its general line about something unclear in the file.
- A total cannot be added to a list that was made without one. Sentences such as "add it up" without a file ask for the file.
- The fixed rules do not read "48k", or a new list and a price change in one sentence. Both are answered with "not yet".
