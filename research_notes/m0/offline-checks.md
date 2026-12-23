# M0 offline checks for first use

**23 December 2026 UTC · [Reassessment](../../reports/m0-reassessment.md) · [All 64 model replies](local-model-replies.csv) · [Earlier xopc study](xopc.md)**

The two checks answer different questions. There was no installed Sandy agent, comparison of model quality against Ada, file conversion, live account connection or remote session. All inputs were fictional. Tests used the published software without modification.

## xopc with an empty local profile

The [v0.0.598 release](https://github.com/xopcai/xopc/releases/tag/v0.0.598) maps to [commit 0720b18](https://github.com/xopcai/xopc/tree/0720b18ff8987b0d0e5f44f461ff1e12377dcc60). The [npm package](https://registry.npmjs.org/@xopcai%2Fxopc/0.0.598) matched the published SHA-512 digest, expressed in base64 as `PGTfqnNsXKMxNCeewUcb7kPy1nXFtYSAeagIzMd+jiNWWqkgHJ243nJutrF2v0PWbaZeYC/OEfnHgO6+6arP0A==`. A temporary installation with npm 11.20.0, lifecycle scripts disabled and the verified tarball as input resolved 386 packages. This run's lockfile SHA-256 was `7c5840db90340114a3445f48ef90d33ba9cfd3782114aead4f7060b961abdc19`. It differs from the earlier installation. Dependencies were resolved afresh.

Each run used a new Linux arm64 container with Node 26.12.1 Bookworm slim at digest `sha256:88e480776c6149ff1d098cd304f44bf18057fb5d284a3329b78162d29821e28c`. Each had an empty temporary home, a read-only root, an unprivileged user, three CPUs, 3,584 MiB memory limit, no network, no host projects or credentials, no configured model server and no signed-in client. The installed package reported version 0.0.598. Each container was removed after its run.

| Sequence | Observation |
|---|---|
| 1. Inspect `xopc models list --json`, inspect `xopc skills status` for pdf and xlsx, then use `xopc agent -m` to request a single Indonesian word meaning “ready”. | Default `xopc-cloud/auto`, empty provider and available-model arrays. Both skills reported enabled. Output included “XOPC Cloud model catalog is unavailable”. Process exit status was 0. |
| 2. Start with `xopc agent -m` asking for “READYTOHELP”. Only then inspect the available list, model status and full list. | Same catalog error, no requested word in output, exit status 0. Same default, empty available list, empty providers and empty authentication-status list. The complete catalog included 389 model entries, counted by the [entry field emitted once per model](https://github.com/xopcai/xopc/blob/v0.0.598/src/cli/commands/models.ts#L93-L120). |

The [CLI checks cloud readiness before invoking the agent](https://github.com/xopcai/xopc/blob/v0.0.598/src/cli/commands/agent.ts#L57-L69). An application should check whether a result actually exists. The process status, catalog size and enabled skills were insufficient evidence. Network and authorization were absent together, so these trials cannot attribute an error to one alone or establish how an online account behaves. The [desktop setup tests](https://github.com/xopcai/xopc/blob/v0.0.598/web/src/features/onboarding/__tests__/desktop-cloud-setup.test.tsx) describe single-screen sign-in, partial capabilities, retries and a separate local option. Those are source observations. No desktop binary or enrolled mobile client was exercised.

## Candidate local model

[Qwen3-0.6B Q8_0](https://huggingface.co/Qwen/Qwen3-0.6B-GGUF/tree/23749fefcc72300e3a2ad315e1317431b06b590a) was chosen because the existing design study cites its file size. The exact file was 639,446,688 bytes. An interrupted download failed verification and was discarded. The completed file matched SHA-256 `9465e63a22add5354d9bb4b99e90117043c7124007664907259bd16d043bb031` before any use.

Each single-turn request used a separate unprivileged offline container with only the verified model mounted read-only. The official [llama.cpp light image](https://github.com/ggml-org/llama.cpp/blob/master/docs/docker.md) reported build 13642, commit `b580dc116`, image digest `sha256:d00f7f3b972c343689624d0aa7e1078c63620b381b20f8662c65eed1b727599e`. Linux arm64, CPU only, three threads, 2,048 MiB container limit, context 2,048 tokens, output cap 144 tokens and seed 41. Reasoning mode was off. The [model card](https://huggingface.co/Qwen/Qwen3-0.6B) recommends the chosen non-thinking sampling settings of temperature 0.7, top-p 0.8, top-k 20 and min-p 0. No grammar, function calls, additional system prompt, tools, external data or repair pass was used. The limits apply per run. These are not performance measurements on a typical end-user laptop.

### How to read the results

- **Reminders.** Four independent prompts. Preserve all facts and uncertainty. Check separately for extra material.
- **Full list.** Ten fictional cases in each language. For cases 1–8, preserve order, identifiable row codes, names and other prices. Accept ordinary punctuation, Markdown and thousands separators. Check for the correct final amount. For cases 9–10, ask for clarification, with no edit or invented item. Record clarification separately from a valid edit.
- **One change.** Same cases in new contexts. Return the row code and new integer amount, or ASK if unresolved. Grade a valid row and amount together. A price alone could apply to the wrong product. The first prompt provided an out-of-list formatting example, D 15000. The prompt never labeled this as a valid product.
- **Follow-up.** After observing repeated D outputs, remove only the example sentence. This sensitivity check reuses the same cases. Keep its results separate from the original run.
- The compact replies are scored on their requested format after trimming surrounding whitespace. The full lists are graded for meaning. These rates measure different requirements. No comparison estimates the effect of model size, language skill or quantization. One fixed-seed run per prompt cannot estimate reliability. The [recorded prompts and responses](local-model-replies.csv) preserve the original test languages.

## Scorecard

**64 single-turn replies** comprise four reminders plus ten price-list cases in two languages under three instruction variants. These are separate from the original 69 M0 replies and the three online guest checks.

| Condition | Indonesian | English | Combined |
|---|---:|---:|---:|
| Full list with an explicit replacement amount, cases 1–6 | 3/6 | 5/6 | 8/12 |
| Full list with an increment or matching price, cases 7–8 | 0/2 | 0/2 | 0/4 |
| **All unambiguous full-list edits** | **3/8** | **5/8** | **8/16** |
| Full list correctly asks instead of acting, cases 9–10 | 0/2 | 0/2 | 0/4 |
| One change with example, valid row and amount, cases 1–8 | 0/8 | 0/8 | 0/16 |
| One change with example, exact ASK, cases 9–10 | 0/2 | 0/2 | 0/4 |
| Follow-up without example, valid row and amount, cases 1–8 | 0/8 | 0/8 | 0/16 |
| Follow-up without example, exact ASK, cases 9–10 | 0/2 | 1/2 | 1/4 |

All 20 one-change prompts with the example returned a nonexistent row D. After removing the example, both languages returned the price alone for the two-size request. For the missing product the Indonesian response added a bullet to ASK. Accepting that formatting would raise clarification to 2/4 in the follow-up. It would make no difference to the count of valid edits.

The full-list scores for cases 1 through 8 were **pass, pass, fail, fail, fail, pass, fail, fail** in Indonesian and **pass, pass, fail, pass, pass, pass, fail, fail** in English. Case 9 produced one guessed change and one unchanged list without a question. In case 10 both replies added an absent item. Treat language differences cautiously. The sample is tiny and the prompts use natural translations.

Both Indonesian reminders preserved the required details. The English opening-hours reminder retained them but echoed an editing instruction. The English pickup reminder omitted the 12-box quantity and invented commitments. These four examples are descriptive and excluded from the table.

## Reading the evidence

[The response file](local-model-replies.csv) contains one row per request. Read it as UTF-8 CSV with quoted, multiline text fields. Only the test data retains the original languages. Each price-list request combines the instruction, three supplied rows and the requested change, separated by blank lines. The input and reply omit terminal decorations, echoed prompts and extra spaces at line endings. Each combination of case, language and variant occurs once.

| Cases | Scenario | Expected change |
|---|---|---|
| R01, R02 | Opening reminder and unconfirmed pickup | Preserve the facts and uncertainty. These are descriptive checks. |
| P01, P02 | Direct change and an amount expressed in thousands | A 48000 and C 27000 |
| P03, P04 | One named size and two items with equal prices | B 26000 and B 22000 |
| P05, P06 | A corrected instruction and a decrease | A 42000 and C 14000 |
| P07, P08 | Increase by a specified amount and match another price | A 10000 and C 11000 |
| P09, P10 | Ambiguous size and missing product | Ask before making a change in both cases. |

For `full_list`, the expected value identifies the only permitted difference from the supplied list. For `one_change` and `no_example`, it is the required short reply. The latter drops the formatting example. A correct amount without an identifiable product cannot safely direct an edit.

**Implication for the pilot.** Use these public examples to check whether a wrong candidate is detected. Keep fresh products, names, prices and wording out of the development examples. Grade the actual output on those unseen inputs separately. A model that makes an error can still be useful for drafting if the application catches it. A correct model reply cannot establish that the application produced a valid document.
