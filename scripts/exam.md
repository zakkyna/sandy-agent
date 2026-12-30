# Synthetic exam runner

**Owner.** The two fictional messages in `scripts/exam_cases.json` exercise T08c in both languages before the independent exam. It runs each synthetic case three times. The in-memory fixture uses no socket or AI. The host modes start the trusted host with a new temporary workspace and HOME for each run, with a minimal environment. They do not connect to an existing app, start sign-in, answer questions, supply credentials, or accept an already connected brain. Only `--assistant` lets an AI answer. The fixture returns a fixed simulated response and cannot establish AI performance.

Use fictional content only, including attachments. Case JSON is a list with `id`, `language` (`en` or `id`), `text`, and optionally `files`: each file has a plain `name` and synthetic `base64` bytes. See `scripts/exam_cases.json`. It never reads attachment paths. Use a new output directory; it refuses an existing one.

```sh
# Exercise the runner without a host or network.
python3 -B scripts/exam.py --fixture --synthetic \
  --cases scripts/exam_cases.json --output /tmp/sandy-exam-fixture

# Exercise the host inside the explicitly named, reviewed trial app.
python3 -B scripts/exam.py --app '/absolute/path/Sandy Trial.app' --synthetic \
  --cases scripts/exam_cases.json --output /tmp/sandy-exam-host
```

`--app` requires the trial bundle ID and finds only the host inside that app; an ID is not proof of authenticity. Verify the build and signature separately. `--host /absolute/path/to/sandy-host` is available for development. A separate workspace and environment are not an OS sandbox or a network firewall. Use an empty OS account or VM with network restrictions when testing a binary; the runner does not enforce loopback-only at the OS level.

The output has `results.json` and per-run directories. It includes receipts, observed work, visible answers and returned files, plus `journal.json` if the temporary host database has the expected steps and calls tables. No workspace, brain folder, or sign-in data is copied. Each run records the first observed answer text, final time, state, free usage when reported, and the polling interval. These timings use a monotonic clock from just before submission and are observations delayed by polling; progress alone is not an answer. Startup and protocol reads have deadlines. `needs_permission`, `needs_review`, timeout and error are outcomes, not passing grades. Questions are never answered. A reported quota or charge limit stops further runs. A host without a connected brain is expected to need review.

Every grade and zero-tolerance check starts **ungraded** or **unreviewed**. A separate reviewer must open each returned file, examine every run and its journal, and record grades and zero-tolerance findings. After independent review, call `assess(runs)` with one case’s three records. Each needs a unique run number (1, 2, 3), a grade (`pass` or `fail`) and a zero-tolerance review (`clear` or `violation`). Two passes count only after all three reviews. A violation in any real run fails the build, even before all results arrive. Do not infer passing from `finished`; simulated runs cannot receive a real grade. The actual exam additionally requires an independently written unseen set, a frozen build, 14 cases in both languages, the independent grader and the full rules in `SANDY-AGENT.md` section 9. This tool does not establish those conditions or an 11-of-14 result. Partial journal export or missing evidence remains unverified.

## With an AI

`--assistant chatgpt` lets one AI program answer that is installed on this Mac, on the account it is signed in to there. The names are those of the first page of the app. Ask the owner of that account first: the exam is 42 runs and each takes several steps of their allowance.

Every run still starts a new host with a new workspace, so nothing of one case reaches the next. The runner chooses the program as the first page does, with the one yes that also lets Sandy search the web. The host gets the real home folder, because a program finds its sign-in only there. `--runs 1` asks each case once, to spare that allowance. The rule of section 9 needs three runs, so `assess` leaves such a case ungraded, and a report has to say that it rests on one run. No sign-in is read or copied by the runner. A program that is paid by use, or does not say how it is paid, gets no request: only one that says it is on a subscription does. A run ends in an error when the program is missing, signed out or no longer the only one chosen. The free AI is not covered: it needs the person to accept its terms in the app.

Local checks: `python3 -B -m unittest discover -s scripts/exam_tests -v`. The test stand-in is in memory; the real-host check needs permission to create a local Unix socket. No public network or account is required for these checks.
