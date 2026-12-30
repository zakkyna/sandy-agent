# Where a decision model can help Sandy

**27 December 2026 · Research and recommendation.** Start with local retrieval for the current conversation, authorized sources and available capabilities. Keep an explicit option to ask for clarification. A separate model call adds little when one eligible choice remains. No new provider, download or routing behavior is enabled by this study.

## Which decisions benefit

| Decision | Useful model contribution | What the host must decide |
|---|---|---|
| Continue one long conversation | Retrieve likely prior decisions, corrections and relevant files. Propose which request is being revised. | Restrict retrieval to the current scope. Resolve exact versions, apply corrections and forgetting, and keep the active request intact. |
| Find a tool | Rank capabilities by the outcome requested in plain language. Include a candidate for missing information. | Check available tools, actual input support and trusted sources. Disclose installation, cost and recipients before an action requires approval. |
| Choose an agent and model | Rank eligible combinations by observed quality on comparable work, context budget, time and remaining allowance. | Enforce a project lock, data destination, spending ceiling and shared capacity. Reserve once per attempt and reconcile before switching. Unknown usage stays unknown. |
| Recover after an interruption | Suggest which verified step can be reused and what remains. | Inspect the journal and receipts. Never repeat an uncertain external effect. |
| Notice repeated work | Propose a routine and explain the scope once. | Wait for acceptance. Reuse a current grant only for that scope. Check each run, stop after revocation and ask again if the scope changes. |
| Check the result | Point to possible errors in wording, omissions or contradictory facts. | Open the output. Compare requested amounts, dates, identities, unchanged inputs and actual receipts. A model's confidence cannot confirm an action. |

A preference ranks an eligible choice higher. A lock keeps an unavailable choice paused. Similarity to a tool description never justifies a download, credential request or wider authority. Access to a service and [control of an installed agent](../docs/superpowers/plans/2026-12-27-sandy-agent-orchestration.md) require different evidence.

## Local experiment

**Owner and Fault probes.** We searched ten bilingual capability descriptions. Twenty unambiguous intents were each written in Indonesian, English and mixed language. Four additional underspecified intents had the same three variants. The catalog and probes were written separately from shared definitions. These are 24 related families, so 72 phrasings do not constitute 72 independent tasks. The experiment never ran a tool.

| Search | First match ID / EN / mixed, each out of 20 | Correct first out of 60 | In the first three out of 60 | Median warm time |
|---|---|---:|---:|---:|
| SQLite FTS5 with BM25 | 15 / 12 / 15 | 42 | 46 | 0.020 ms |
| Multilingual E5 small | 16 / 18 / 17 | 51 | 58 | 10.784 ms |
| Reciprocal rank fusion, k = 60 | 17 / 16 / 16 | 49 | 55 | 10.838 ms |

E5 improved the shortlist by 12 examples, but still supplied a candidate for all 12 ambiguous phrasings. The lexical and vector methods agreed on the first result for 44 clear phrasings and were both wrong five times. Start with local lexical search on a small catalog. Consider E5 if missing relevant candidates proves costly. The gain for the first Indonesian match was only one example.

The test ran on one Apple silicon Mac with one CPU thread. The [pinned ONNX model and tokenizer](https://huggingface.co/intfloat/multilingual-e5-small/tree/614241f622f53c4eeff9890bdc4f31cfecc418b3/onnx) occupy about 487 MB. The [model card](https://huggingface.co/intfloat/multilingual-e5-small) lists the MIT license. The first run took 2.349 s to load and 0.166 s to index. Warm times cover five passes over the queries. A separate run reproduced the hit counts. No account is required for inference once the files are on the device. Storage, memory, energy and download time still matter.

This measures retrieval only. A top-three hit cannot tell us which coding agent will produce the best file. Compare the [local agent rehearsal](pilot-readiness.md#a-controlled-comparison-outside-sandy) before requiring a separate worker for a short correction.

## Shortlist costs

Prices were checked on 27 December 2026. Assume 1,000 independent text decisions with 600 billable input tokens each. Multiply the posted input price per million by 0.6. These decision endpoints charge for input in this example. They exclude the chosen worker, tools, taxes, additional context, retries and any free allowance.

| Option | USD per million input tokens | USD per 1,000 decisions | Reason to evaluate |
|---|---:|---:|---|
| [Cloudflare Clef Flash](https://developers.cloudflare.com/workers-ai/models/clef-flash/) | 0.038 | 0.0228 | Low standard price for a bounded choice. Verify account, capacity and processing terms first. |
| [TypeSafe Jev](https://help.typesafe.ai/articles/5187202169-how-much-does-jev-cost) | 0.042 | 0.0252 | Several choices on the same input. Version 1.16.0 is listed at half price through 31 December 2026 UTC, or USD 0.0126 in this example. |
| [OpenAI Decisions with GPT-6 Luna](https://developers.openai.com/api/docs/guides/decisions) | 0.10 | 0.0600 | Independent questions over shared input. Verify the actual API account and pricing. |
| [Gemini Decision 2](https://aistudio.google.com/docs/pricing#gemini-decision-2) | 0.10 | 0.0600 | Consider when the input includes documents or media. Measure actual tokenization separately. |

A free allowance on a hosted endpoint can still require an account and send the task to another company. A provider deciding which other provider to call sees the input itself. Use a local shortlist unless that disclosure has a concrete benefit and permission. Recheck the rates and terms before enabling any provider. No comparative hosted accuracy test was run.

## How to decide whether to ship

1. Record the current choices on new bilingual requests (Use U16) and on wrong-project (Misuse U09), missing-input and unavailable-agent cases (Fault). Keep task families separate between development and evaluation.
2. In a replay with synthetic or authorized inputs, compare fixed rules, lexical search, E5 and a suitable decision model. Include a no-action response. Keep actual permissions and dispatch outside the experiment.
3. Measure usable checked outcomes, unnecessary questions, missed clarifications, wrong recipients, time, total tokens and cost per successful revision. Include any extra model calls, startup costs and fallback attempts.
4. Keep the simplest option that improves those outcomes. Stop a trial after an unauthorized effect, a changed original, a repeated action, an unapproved charge or an invented success. Apply the full [unseen exam](../SANDY-AGENT.md#9-the-exam) to a frozen product build before a readiness claim.
