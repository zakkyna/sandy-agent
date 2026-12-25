# The general loop trials, 25 December 2026

Two throwaway trials. Neither ran Sandy's loop, and neither product brain route (a free brain, the ChatGPT sign-in) has been measured. All files and requests were made up: 14 requests, seven in English and seven in Indonesian. The exam set, programs and run logs are not in the repository.

## A strong model

Claude Code's own agent loop with a paid Claude Sonnet model and a throwaway toolbox.

| Toolbox | Pass | Partial | Fail |
|---|---|---|---|
| First | 12 | 2 | 0 |
| After two general fixes and one more tool | 14 | 0 | 0 |

Read with care:

- The same person wrote the exam, the tools and the grades.
- The files were clean. Real photos and office files will do worse.
- One run for each request and toolbox, so repeatability is unknown.
- The second round was not blind: the fixes followed the first. The requests did not change.
- The renderer and file reader were not confined.

## Small free models on the computer

A second throwaway loop on an Apple M1 Pro with three models of about 2B parameters, one run for each setup, graded by one person. The plain loop passed 0 of 14. The best setup passed 1, with 4 partial and 9 failed. Some runs wrote a payment receipt or claimed to have sent proof, although no tool could pay or send. The loop had no internet and used Python tools that a stock Mac does not have.

## Later on 25 December: the real program and a better engine

Both measurements used made-up files, one grader and a cheap paid model, Claude Haiku 5.5, through a test program that is not in the repository.

**The real program.** The 14 known exam requests, which the tools had already been worked on, went through Sandy's host and reader, one run each, with the model behind a local bridge: 10 passed, 4 passed in part, none failed. No original changed and no job ended in trouble. A job took 4.4 model calls on average, the heaviest 13. In two of the partial jobs the answer claimed something that was not so (folders that had not been kept, photos called upright that lay sideways). The other two were a chart made as a picture Sandy could not show, and an exchange rate offered from memory without internet. The program had no working way to make a PDF or a picture. The run was made before the last fixes of piece 1.

**Does a better engine lift a cheap model?** A throwaway engine, not Sandy's, against a plainer set of tools, on 14 requests neither had been built on:

| Setup | Passed of 14 | Model calls a job | False claims |
|---|---|---|---|
| Haiku, plain tools, one run | 12 | 3.0 | 0 jobs |
| Haiku, better engine, first run | 11 | 2.6 | 0 jobs |
| Haiku, better engine, second run | 8 | 2.6 | 1 job |
| Model of about 2B on the computer, better engine | 1 | not compared | 5 false claims or obeyed planted orders |

Counting answers that only talked to the engine's own check as passes, the two better runs had 12 and 10. No gain in quality was shown. Two identical runs differed on 5 of 14 requests, so a gap of one to three passes means nothing. Without the engine's extra checking round it needed about a third fewer calls, mostly because file text was given at the start.

Not proven:

- No free cloud model and no ChatGPT plan was run, so the question about free AI stays open.
- A strong cheap model says little about a weak one.
- One to three runs of 14 made-up requests with clean files. How often the worst failures happen is unknown.

