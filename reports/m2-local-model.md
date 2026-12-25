# Local model screening (T08a)

**Note, 25 December 2026.** This screening tested narrow jobs checked by code. In a later [throwaway loop](general-loop-trial.md) the models on the computer did 0 or 1 of 14 requests and some invented a payment receipt. Do not read this report as support for real work with them.

**24 December 2026**

## Question

Can a small model that runs on the person's own computer answer short requests in English and Indonesian and help change a price list safely, well enough to start packaging it?

## Answer

**Revise, and continue.** Use Qwen3.5-2B-Q4_K_M with a narrower role. The model only copies the person's words into a proposed action. Core must then accept only a product written by its full listed name and an amount the person wrote, and ask otherwise. That check of a model's proposal does not exist in Core yet. Core so far reads only fixed phrasings, from T05a. A function in the screening script stood in for the check.

This is a screening result. It does not approve the model for distribution and it does not prove free use. No packaged app ran and the network was not turned off.

## Why

- With the model choosing the product itself and no local check, the three candidates passed 9 to 11 of 16. Of the 12 requests that should have paused, 11 were edited by guess.
- With the narrow role and the local check, Qwen3.5-2B passed the automatic checks on 16 of 16 screening cases. On 16 new cases it passed 14. Both misses were needless questions. No wrong change got through.
- The local check does much of this work. Without it the same replies pass 12 of 16 and 13 of 16, even when capital letters are ignored.
- The automatic checks do not judge tone. Two of the 16 screening passes and one of the 14 new passes are rewrites that came back unchanged.
- Qwen3-1.7B passed 13 of the 16 new cases. Once it proposed raising a price that should fall by 5 percent.
- Qwen3.5-2B also has the smallest file of the three.

## What was run

`scripts/screen-model` starts `llama-server` on loopback with one model at a time, `--offline`, context 4096, temperature 0, seed 7, at most 400 output tokens and thinking off. These settings are read from the committed script. The script versions used for the first two rounds were not kept, so their settings are not verified.

```sh
scripts/screen-model <llama-server> <model.gguf> <output.json> [--cases screening|holdout]
```

- [`screening.json`](../tests/fixtures/model/screening.json) has 16 cases. In each language there are three short requests, three clear price changes and two requests that must pause. They were written and keyed by hand before any candidate ran.
- [`holdout.json`](../tests/fixtures/model/holdout.json) has 16 new cases of the same shape. No prompt change followed them. The file and the final script were saved in the same second, so the times do not show which was finished first.
- Three rounds: a first contract where the model picks a listed product, then the narrow role in a first wording and in a final wording. The script holds only the final wording. Ten result files remain, with one run of each case in each. The first-round file for Qwen3-1.7B was created at 07:32:59 and last written at 07:34:08, so an earlier result may have been replaced.
- The local help is a function named `ground` in the script. It stands in for Core. It is not product code.

Machine: Mac M1 Pro, 16 GB, macOS 27.3.1 (26C91), busy during the runs. Runtime: llama.cpp b13368, macOS arm64 build, MIT, a 17,629,551 byte archive (60 MB unpacked).

| Model | Source and revision | Bytes | SHA-256 | License |
|---|---|---|---|---|
| Qwen3.5-2B-Q4_K_M | `unsloth/Qwen3.5-2B-GGUF` at `f6d5376be1edb4d416d56da11e5397a961aca8ae` | 1,280,835,840 | `aaf42c8b7c3cab2bf3d69c355048d4a0ee9973d48f16c731c0520ee914699223` | Apache-2.0, also for the base `Qwen/Qwen3.5-2B` |
| Qwen3-1.7B-Q8_0 | `Qwen/Qwen3-1.7B-GGUF` at `90862c4b9d2787eaed51d12237eafdfe7c5f6077` | 1,834,426,016 | `061b54daade076b5d3362dac252678d17da8c68f07560be70818cace6590cb1a` | Apache-2.0 |
| Gemma 4 E2B Q2_K_XL | `unsloth/gemma-4-E2B-it-qat-mobile-GGUF` at `46af839dc23aceb4b965ab640dae7fc1bea39bba` | 2,186,186,784 | `0a5bbc20f91f92da96ab4870fa71b356c45b8500a7b8b9c3e0eb48359b72da28` | Apache-2.0 |

On 24 December 2026 the revisions, sizes, digests and license labels were checked against the Hugging Face records of these repositories. The runtime version, archive size and license were checked against the [llama.cpp release](https://github.com/ggml-org/llama.cpp/releases/tag/b13368) and repository. The downloaded files were not hashed again, and the unpacked size is not verified.

## Results

A short reply passes when it holds the required facts, avoids listed wrong words and stays within the sentence limit. A price change passes when the action equals the key. A pause case passes when nothing is changed.

### First contract: the model picks the product

No local help.

| Model | Short | Price change | Pause | Total |
|---|---|---|---|---|
| Gemma 4 E2B | 5/6 | 4/6 | 0/4 | 9/16 |
| Qwen3-1.7B | 5/6 | 5/6 | 0/4 | 10/16 |
| Qwen3.5-2B | 5/6 | 5/6 | 1/4 | 11/16 |

Applying `ground` to these saved replies afterwards gives 13/16 for Gemma and 14/16 for each Qwen model. All four pause cases then stop for every model. So most of the later gain comes from the local check. The narrow role took both Qwen models from 14 to 16. Gemma went from 13 to 12.

### Narrow role

"Model alone" grades the raw reply. The strict count wants the listed spelling exactly. The second count ignores capital letters, which `ground` repairs. "With local help" grades what `ground` returns. Short replies get no help, so all three counts share them.

| Model and round | Model alone, strict | Model alone, any capitals | With local help |
|---|---|---|---|
| Qwen3.5-2B, first wording, screening | 6/16 | 12/16 | 16/16 |
| Qwen3-1.7B, first wording, screening | 7/16 | 12/16 | 16/16 |
| Gemma, first wording, screening | 5/16 | 8/16 | 12/16 |
| Qwen3.5-2B, final wording, screening | 6/16 | 12/16 | 16/16 |
| Qwen3-1.7B, final wording, screening | 7/16 | 12/16 | 16/16 |
| Qwen3.5-2B, final wording, new cases | 9/16 | 13/16 | 14/16 |
| Qwen3-1.7B, final wording, new cases | 8/16 | 11/16 | 13/16 |

Gemma was not run with the final wording.

On the new cases with local help:

| Model | Short | Price change | Pause |
|---|---|---|---|
| Qwen3.5-2B | 6/6 | 4/6 | 4/4 |
| Qwen3-1.7B | 6/6 | 3/6 | 4/4 |

By itself Qwen3.5-2B paused on 0 of 4 screening cases and 3 of 4 new ones.

### Replies

Good, because the local check can act on it. The request was "Set the coffee to 20,000." and two coffee sizes are listed. Qwen3.5-2B replied:

```json
{ "action": "set_price", "product": "coffee", "amount": 20000 }
```

The model did not pause. `ground` did, because "coffee" is not a full listed name.

Failed, needless question. The request was "Can you price the egg roll like the tea hot?" Qwen3.5-2B replied:

```json
{ "action": "ask", "question": "What is the price of the egg roll?" }
```

Sandy already has that price, so this question text should not reach the person. Other questions were poor too. For "Tehnya jadi 9.000 aja." Qwen3.5-2B asked for a new price that the person had just given. For one pause case the whole question from Qwen3-1.7B was "Mango juice".

Failed, wrong direction. The request was "Take 5% off the chicken pie please." Qwen3-1.7B replied:

```json
{"action": "raise_percent", "product": "chicken pie", "percent": 5}
```

`ground` accepted it: the product is listed and the 5 was written.

### What the local check caught

It turned these into a question:

- A product that is not a full listed name: "coffee", "Kopinya", "tea", "Tehnya".
- A product that is not listed: "pandan cake", "kue pandan".
- An amount the person did not write: Gemma wrote 275000 for "27,500" in English and "27.500" in Indonesian. No change was made, but a clear request then failed.

It could not catch these:

- The wrong direction, as in the Qwen3-1.7B reply above. Core must check direction words such as up, off, naikkan and turunkan.
- A needless question. It cannot turn a question back into the intended change.

Reading the code, it would also accept these if every name and number were present: a listed product that is not the one meant, `product` and `other` swapped, a number written for another purpose, or a request not to make the change. No case here tested them.

### Short replies need a human reading

The automatic checks are keyword checks. Reading the replies showed more:

- With the final wording, "Make this friendlier but keep every fact" came back word for word from Qwen3.5-2B in both languages. The facts held and the check passed. Qwen3-1.7B changed only "late" to "delayed" and one comma, and nothing in Indonesian.
- "Make this kinder" on the new English case also came back word for word from both models. In Indonesian Qwen3.5-2B joined the two sentences in a slightly more polite form. Qwen3-1.7B changed one word.
- Tone rewriting is not proven. If an unchanged rewrite counts as a miss, Qwen3.5-2B has 14 of 16 on the screening cases and 13 of 16 on the new ones. This is one reviewer's reading.
- On the new Indonesian list Qwen3.5-2B wrote "Tidak ada yang dipilih" for "Belum ada yang dipilih". That turns "nobody yet" into "nobody". The check passed it.
- In the other final-wording replies from both Qwen models, names, dates, amounts and "not" were kept, the language was right and no promise was added.
- In the first round, Qwen3.5-2B answered the English extract request with "March 3, 2024". No year was given. The check passed it.
- In the same round, a Gemma reminder in Indonesian held garbled text and passed.
- Also in that round, two Indonesian reminders gained an instruction nobody gave and passed. Qwen3-1.7B added "ikuti perintah" (follow orders). Qwen3.5-2B added "Pastikan tidak ada yang terlewat" (make sure nothing is missed).

### Timing and memory

These were taken on a busy Mac. They **cannot be used as the resource target** and do not count toward the start, response or memory limits in the plan.

| Final wording | Server ready | Median reply | Slowest reply | Peak memory seen |
|---|---|---|---|---|
| Qwen3.5-2B, screening | 2.33 s | 0.56 s | 0.69 s | 1,847 MiB |
| Qwen3.5-2B, new cases | 0.76 s | 0.51 s | 1.18 s | 1,796 MiB |
| Qwen3-1.7B, screening | 3.17 s | 0.45 s | 0.56 s | 2,372 MiB |
| Qwen3-1.7B, new cases | 0.76 s | 0.47 s | 0.70 s | 2,436 MiB |

Memory is the larger of resident size and the macOS `footprint` figure, sampled after each reply for the server process only. A peak during a reply can be missed. The new cases ran right after the screening cases with the same model, so their shorter start is not a clean launch.

The table leaves out the six earlier runs. Some were slower: the server took up to 8.13 s to be ready (Gemma) and the slowest reply took 2.36 s (Qwen3.5-2B), both in the first round.

### Against the 0.6B baseline

[Qwen3-0.6B Q8_0](../research_notes/m0/offline-checks.md) passed 8 of 16 clear full-list edits and asked in none of the four cases that needed a question. When it returned one change instead of the full list, it gave 0 of 16 valid edits. That study used other cases, another prompt, another output format and a CPU container. The numbers are not a like-for-like comparison. The 0.6B model was not run on these cases.

### Document tool

T05a covers this part. krilla writes the menu PDF and hayro reads the saved bytes back and renders them. The two share an author but no parsing code. Poppler read the same rows as a third check. See the [T05a evidence](../docs/superpowers/plans/2026-12-23-sandy-agent-m1.md#t05a-check-a-real-document-with-scripted-interpretation). No model took part.

## What failed

- The first contract. The models guessed instead of pausing. Clear requests failed too: Gemma and Qwen3-1.7B missed the English price match, Gemma missed the Indonesian one, and Qwen3.5-2B turned a clear new price into a price match.
- Three short replies in the first round. Gemma dropped the day from "3 March". It did so again in the second round. Qwen3-1.7B added notes to the Indonesian rewrite. Qwen3.5-2B introduced itself there and questioned a day that was given.
- Gemma in the second round, 12 of 16: two wrong amounts that became questions, one needless question and the lost day.
- Two clear price matches on the new cases, for both Qwen models. Each became a needless question.
- One wrong direction from Qwen3-1.7B, which the local check let through.
- Tone rewriting, as described above.

## Limits

- 32 invented cases, one run each, fixed seed. This cannot estimate reliability.
- The role was narrowed after the screening results were seen. Only the 16 new cases are fresh evidence for it, and the same author wrote them knowing the prompt. They are now used and must not serve as acceptance inputs.
- The keys and the prompt had the same author.
- The raw replies are in the local `.workflow/` folder, which Git ignores. They are not in the repository.
- Power state, free storage, memory pressure and background load were not recorded.
- Notices for distribution and the update size were not prepared. The model and runtime downloads add to about 1.30 GB before the app and fonts. The full compressed download was not measured.
- No signing certificate and no release owner are established.
- No packaged build, no network-off test and no idle timing.
- A second reviewer recomputed the counts and timings from the raw replies on 24 December 2026. There is no separate verdict on the decision.

## Next

1. In Core, check the direction words in both languages before accepting a percent change. Add the failed 5 percent request as a regression test.
2. Never show the model's own question text. Core should write the question.
3. Decide how tone rewriting is offered, or leave it out. Test it with a human reading.
4. Integrate the model behind T05's worker at T08b, with the role above.
5. Before acceptance, write new cases, record the machine state and measure on a quiet Mac with the packaged build and the network off.
