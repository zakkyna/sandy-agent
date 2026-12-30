# Starting free and using an existing AI account

**Note, 25 December 2026.** Later trials showed that the small free models on a computer do 0 or 1 of 14 requests in a [throwaway loop](general-loop-trial.md), so a model in the installer is not enough for real work. Free models still come first; which one is being measured. See the [specification](../SANDY-AGENT.md#1-what-should-feel-simple).

**Design research · 23 December 2026 · [Guest trial updated 27 December](#guest-trial-and-local-control-on-27-december-2026)**

The first message should produce a useful AI answer without setup or a bill. People who already pay for an AI service should be able to use it directly when their account and the integration allow it. These are product requirements. The choices of model, runtime and online services below are proposals.

## What to try first

Test a model and runtime included in the standard desktop installer. Open General immediately. Someone can paste meeting notes and get a reminder in their own language before connecting any account. Keep model names, provider settings and API keys out of that first conversation.

The trade-off is a larger download and more work on the computer. [Qwen3 0.6B in GGUF format](https://huggingface.co/Qwen/Qwen3-0.6B-GGUF/tree/main) has a Q8_0 file of about 639 MB before the runtime and app. We tested that file with [llama.cpp](https://github.com/ggml-org/llama.cpp) in an isolated text exercise. No model has been selected.

**What 64 replies revealed.** In the [offline check](../research_notes/m0/offline-checks.md#scorecard), the simple bakery change worked in both languages. Only 8 of 16 clear full-list changes passed across the wider set. None of four ambiguous or missing-item requests received the needed question in that format. Asking for a short row and amount produced an invalid example row 20 times. Removing the example still yielded zero valid pairs in 16 clear cases. These are repeated variants of ten cases plus four reminders. The [raw replies](../research_notes/m0/local-model-replies.csv) measure this model under these conditions. They establish neither the quality of other models nor an agent's ability to create a PDF.

Keep the free requirement. Evaluate previously unseen inputs on the target hardware. Use local tools to verify the intended item, calculate amounts and check the actual file independently of a model proposal. If the meaning is unclear, ask about the business choice. Requiring a hidden upgrade, upload or paid fallback fails the free path.

Before selecting a bundle, verify redistribution rights, notices, artifact integrity, memory, power, startup time and output quality. Document the full download size and supported hardware. Test a clean installation with the network disconnected. If a proposed bundle fails, change the bundle or narrow the supported hardware openly. A canned answer or an undisclosed upload fails the test. People who already run a [local Ollama model](https://docs.ollama.com/api/authentication) may choose it. Check where inference actually runs since a local server can also reach cloud models.

## Online options and their limits

| Option | What the user supplies | Proposed use |
|---|---|---|
| [Kilo Gateway](https://kilo.ai/docs/gateway/authentication) or [OVHcloud AI Endpoints](https://www.ovhcloud.com/en-gb/public-cloud/free-ai-api/) | No account on eligible guest routes | Optional experiment with public, non-sensitive text. OVHcloud describes anonymous use in its playground with [per-IP and per-model limits](https://docs.ovhcloud.com/en/guides/public-cloud/ai-machine-learning/ai-endpoints-capabilities). Verify rights for an app separately. |
| A service operated by the project | No user key | Consider only after deciding who operates it, pays for it and handles abuse and privacy. A shared quota can run out for everyone. |
| [OpenRouter free models](https://openrouter.ai/docs/guides/routing/model-variants/free), [GitHub Copilot](https://blog.github.com/changelog/2026-06-02-copilot-sdk-is-now-generally-available/) or [Gemini API](https://ai.google.dev/gemini-api/docs/pricing) | Account, sign-in or key depending on the service | Optional connections. Check each plan and data policy. [OpenRouter authorization](https://openrouter.ai/docs/guides/overview/auth/oauth) can issue a key without manual copying. |
| User-managed metered API | A separate, explicitly enabled billing route | Advanced use only with an enforceable limit. Never silently replace an expired subscription or exhausted free tier. |

For example, [Workers AI pricing](https://developers.cloudflare.com/workers-ai/platform/pricing/) lists 10,000 Neurons a day for the operator's free allocation. The number of requests depends on the work. Some models need billing. Any sponsored trial would need a hard stop, usage limits and operator credentials kept off user devices. No hosted service or budget is approved.

**Before an online trial**, show the service, possible recipients, exact outgoing text, logging and retention terms, uncertainty and limits. Require a one-time choice. On 28 December 2026 the owner replaced the choice per message by [one yes at the start](../SANDY-AGENT.md#the-gate), with the names behind a link. Exclude project history, attachments, private sources and tools. If the service cannot meet those conditions, leave the option unavailable. Declining, losing connectivity or hitting a limit preserves the draft. A text goes only to services that the yes named. Since 28 December 2026 these are the free models listed in `crates/host/src/brains/guest.rs`, asked one after another until one answers, each at most once. Only when the answer is that an earlier message has to be answered first does the text go to them again, after that. A service that is not on that list never gets the text because another one failed.

### Three anonymous requests

On 23 December 2026 we sent three non-streaming Indonesian requests with fictional or generic content directly to Kilo's `kilo-auto/free` route without credentials. All returned HTTP 200, identified `upstage/solar-mini-4-5-free` and reported zero cost. Durations include network time. The table paraphrases the examples in English.

| Request | Response | Elapsed |
|---|---|---|
| Reply with one specified word meaning “ready” | Correct word | 1.49 s |
| Choose between approved café menu v2 and draft v3. The printer has not confirmed receipt of the order. | Correctly chose v2. Incorrectly claimed the printer had **not received** the order. | 4.47 s |
| Repeat with an explicit distinction between confirmed, ruled out and unknown | Chose v2 and correctly described receipt as **unconfirmed**. | 6.63 s |

The third answer illustrates the value of clear instructions. One retry cannot establish reliability. The computer must derive consequential status from evidence and display it consistently, including in chat. A model cannot turn a missing receipt into a reason to repeat an order.

This was a connectivity and behavior check from one environment. It establishes no production rights, availability guarantee, quality ranking or future price. The [live catalog](https://ai-gateway.kilo.ai/api/v1/models) warned about possible prompt logging and training or service improvement on the automatic route. Exclude it from private and production work. [Models can change](https://kilo.ai/docs/gateway/models-and-providers), [guest limits apply](https://kilo.ai/docs/gateway/usage-and-billing) and [service terms](https://kilo.ai/terms) require separate review.

### Guest trial and local control on 27 December 2026

**Owner.** Can someone get a useful result and revise it for free before signing in? We tested that separately in Sandy and at a public endpoint. All inputs were fictional. Neither test is an unseen exam or a participant trial.

* **Unauthenticated Sandy.** On macOS with host build tree `654b587`, three English and three Indonesian practice runs with fresh profiles stopped in `needs_review` with `needs_brain`. No answer was produced. The guest route below was outside Sandy.
* **Direct service.** The [Kilo catalog](https://ai-gateway.kilo.ai/api/v1/models) snapshot listed 15 entries marked `isFree`, including automatic routing. All 15 set `mayTrainOnYourPrompts` to true. This count includes aliases. It gives neither the number of independent allowances nor a list of models proven to admit guests. We used [anonymous access](https://kilo.ai/docs/gateway/authentication) with no key, a single model ID `recursive/flint-v1.1:free` and one listed inference provider, Recursive. [Guest limits](https://kilo.ai/docs/gateway/usage-and-billing) depend on the IP address.

| Check | Observed result | Elapsed |
|---|---|---|
| Divide 24 seedlings equally among six pots in Indonesian | Correct, four per pot | 8.23 s |
| State in English what is known about a shipment without a receipt | First HTTP 200 response could not be assessed due to a client parsing error. A fresh attempt correctly left delivery unconfirmed | 15.14 s for the new attempt |
| Draft a short public notice in Indonesian | Correct hours and no invented confirmation of an event | 32.54 s |
| Revise the closing hour and tone, including the draft in the request | **Failed.** HTTP 200 with `finish_reason=length` and no visible text | 43.72 s |

The four measured calls reported zero cost. The unscored response stays unscored. The two-step task failed despite a usable draft. Never replace a good draft with an empty, truncated or failed answer. Keep the prior text editable. A retry uses another request and discloses text again. An anonymous trial should be opt-in, limited to the exact reviewed public text and recipient and excluded from automatic fallback, history, tools and recurring folder access. Verify the current provider, pricing, logging and terms before offering it.

## Lessons from six open-source projects

These are documentation findings. We did not install the routers. They form a follow-up to the [original survey](open-source-landscape.md).

| Project | Useful idea | Limit for Sandy |
|---|---|---|
| [9Router](https://github.com/decolua/9router) | Combine several accounts and route around unavailable services. | A [reported refusal on a free route](https://github.com/decolua/9router/issues/4127) illustrates why an advertised route needs a live eligibility check. |
| [FreeLM](https://github.com/shihabshahrier/freelm) | Start with guest endpoints such as Kilo and OVHcloud. | Parallel requests or automatic fallback could expose one request to multiple recipients. |
| [Freelane](https://github.com/trefeon/freelane#models-and-lanes) | Make the upstream service explicit and keep that choice stable. | A new gateway name does not create an independent reviewer. |
| [Free-LLM Router](https://github.com/nejib1/Free-LLM/blob/main/router/README.md#faq) | Show which guest routes currently work. | Guest access can disappear. A catalog cannot guarantee a first answer. |
| [OmniRoute](https://github.com/cheaper-inference/OmniRoute) | Filter by eligibility before ranking available services. | A new installation may have no eligible free route. A low-cost choice can still spend money. |
| [FreeLLMAPI](https://github.com/tashfeenahmed/freellmapi) | Present multiple provider allowances through one interface. | Bringing provider keys adds setup. Keep that path optional. |

Start with one direct connection at a time. A router can be useful later if it exposes the actual destination, billing and capabilities. The router's software license cannot grant access to an upstream account.

## Let an existing agent lead

One compatible agent can interpret the request, plan work, use permitted tools and check the draft. Sandy can coordinate that work without paying another model to route it. The local Core keeps decisions, permissions, budgets, schedules and the evidence for actions. Connecting an account gives no automatic access to earlier chats.

- **Codex.** Evaluate the [Codex app server](https://developers.openai.com/codex/app-server/) with [managed ChatGPT sign-in](https://developers.openai.com/codex/auth/). Verify the actual account and workspace. Check whether [credits](https://help.openai.com/en/articles/12642688-chatgpt-rate-card-for-plus-pro-and-business) can be consumed beyond the included allowance.
- **Claude Code.** Evaluate the published client with the user's own sign-in. Follow [Anthropic's product conditions](https://code.claude.com/docs/en/legal-and-compliance), including commercial terms, an unmodified client and access to its authentication choices. Verify [plan use](https://support.claude.com/en/articles/15036540-use-the-claude-agent-sdk-with-your-claude-plan) and [extra usage credits](https://support.claude.com/en/articles/12429409-manage-usage-credits-for-paid-claude-plans). In [programmatic use](https://code.claude.com/docs/en/headless), bare mode skips subscription login. The ordinary mode can discover existing hooks and tools, so test containment with the same mode used for sign-in.

Keep authentication in the official client. Never copy session tokens or borrow another product's credentials. If the client can bypass file, tool or spending limits, restrict it to a proven safe role or keep it disabled. Pause before any unapproved consumption of purchased credits, automatic reload or metered API usage. A subscription may have its own price and limits.

[xopc already documents account connections](https://github.com/xopcai/xopc/blob/v0.0.598/docs/models.md) and [external agents](https://github.com/xopcai/xopc/blob/v0.0.598/docs/external-agents.md). Compare the effort to achieve the same outcome with the same permissions and quality. A longer provider list alone tells us little. The [two offline xopc profiles](../research_notes/m0/offline-checks.md#xopc-with-an-empty-local-profile) had no available model. They cannot determine cloud pricing or ease of sign-in. Compare a clean install and the supported signed-in route in [M0](m0-reassessment.md).

## What remains unproven

The anonymous requests are separate from the [M0 comparison](pilot-baseline.md). Keep the two guest trials, 64 offline responses and 69 earlier scored replies separate. None is a participant trial. No model has passed a bundled-installation test. No subscription has been verified through Sandy. Test each advertised route independently using [U19–U25](../SANDY-AGENT.md#acceptance-scenarios-for-the-capabilities-being-released) before making a support claim. See the [plan](../docs/superpowers/plans/2026-12-23-sandy-agent.md) for the current implementation and validation requirements.

Claude Code Opus 5.6 reviewed a short design brief directly. It questioned whether reminder examples could establish broad usefulness and whether a simulated second service could establish real collaboration. The plan now includes unseen tasks in both primary languages, a live check for each advertised sign-in and a separate two-service trial. The reviewer did not run those tests.
