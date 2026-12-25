# Sandy Agent

*Let Sandy handle the technical details while you bring your vision to life.*

Sandy is a **personal AI agent** that handles the technical work for you. Tell Sandy what you need in everyday language. It picks the tools, does the work and checks the result.

Start for free or connect an AI subscription you already have. Either way, you can direct Sandy from your phone while you’re away from your computer. For work that continues with your laptop off, the plan also includes a personal server option.

> **Project status** · Design and implementation plan. There is no downloadable Sandy app yet. The first build will use Rust for the agent on your computer or server and Flutter for the desktop and phone interface. The [handoff](CONTEXT.txt) tracks what has actually been tested.

## Try the early version on a Mac

1. With Xcode, Rust and Flutter 3.50.3 installed, run `scripts/open-app` in this folder.
2. Make a file with one name and one amount on each line (CSV or text): a price list or your spending.
3. On the first screen press "Try it" under "Make the menu PDF" or "Tidy up my expense notes", pick your file and press Send. In Indonesian the two are "Buatkan PDF menu" and "Rapikan catatan pengeluaran saya". Spending gets its total.
4. Press "Ask for a change" and write, for example, "Change fried rice to 16,000". A long list takes as many pages as it needs.

That is all it can do so far. Fixed rules read the sentences. No AI model runs and nothing leaves the Mac.

## What makes Sandy different?

Imagine you run a bakery. Your price list is on the computer at the shop. Before heading out, you give Sandy access to that file and pair your phone.

> **You, from your phone** — Make a one-page PDF of today’s menu.
>
> **Sandy** — Here’s your menu. I checked all three prices against your list.
>
> **You** — Change the banana bread to Rp48,000 and leave everything else as it is.
>
> **Sandy** — Here’s the revised PDF. Banana bread changed from Rp45,000 to Rp48,000. I checked the other prices and kept the original file. Nothing has been published.

You open the PDF on your phone. You didn’t have to send yourself a spreadsheet, choose a model or set up a workflow. Next week, ask Sandy to use the same layout with the latest prices.

## Start free or use your own AI

Open Sandy on your computer and type a request. The plan is to include a local AI model for everyday tasks like rewriting a message, summarizing notes and preparing simple documents. You can keep using these features offline without an account, a payment card, an API key or a separate model download.

Already use Claude Code or Codex? We’re exploring how you could connect either one through its official sign-in and use an eligible subscription. When a job is beyond the available tools, Sandy explains what it can still do. Extra charges are off by default.

## Write, speak or show Sandy what you mean

Drop in a spreadsheet, paste a screenshot or take a photo on your phone. Dictate a correction and edit it before sending. You can attach any file type within the stated limits. Sandy shows what it can read and which files need a different tool.

Use **+** to explore, type **/** to find an action or **@** to mention a skill, file or earlier result. You can keep writing while Sandy works, queue a follow-up or change course right away. The [chat design](docs/chat-composer.md) sets out how we’ll compare the experience with ChatGPT and Claude.

## Take Sandy with you

Choose **Connect phone**, scan a code and confirm the device on your computer. Once paired, you can start work over mobile data, see progress, change instructions, review results or stop a task. You won’t need to set up a server or configure your home network.

By default, your computer runs the work and needs to stay awake and connected for remote control. If it’s unreachable, you can still read saved updates and draft a message. You decide which files Sandy can use and what each AI service may see. Sandy asks before installing tools, spending extra money or sending anything on your behalf.

## Keep Sandy running 24/7

Want tomorrow’s menu ready before you open your laptop? The [optional server mode](docs/self-hosting.md) lets Sandy work on a Linux server you control. Give it the price list and access to a suitable AI, then check the result on your phone in the morning. Hosting, power and AI usage may have separate costs.

## What Sandy can help with

- **Handle the technical steps.** Ask for a finished document or a comparison. Sandy chooses suitable tools, checks the result and explains any missing information.
- **Remember what you tell it.** Correct it or ask Sandy to forget it.
- **Keep working while you type.** Write the next request or press Stop at any time.
- **Review results.** Open the Library to compare drafts, check sources, and see which tests passed.
- **Set up routines.** Ask Sandy to draft a project update every Friday. Change or pause the routine in chat.
- **Manage AI usage.** Sandy picks a model for each task and uses local tools when possible. Turn on Token Saver to reduce unnecessary AI calls.

## A second opinion when it matters

For a difficult decision, one AI can propose a solution while another independently checks its assumptions. Sandy weighs the evidence and gives you **one answer**. You can see what the review changed and where the two still disagree.

AI collaboration is optional. It turns on by default once you’ve connected and authorized at least two distinct AI services. Routine tasks can still use a single model. You can turn collaboration off or simply say, “Just use one AI for this.”

## Work in your language

Choose your interface language on each device. You can use Indonesian on your phone, English on your desktop, and ask Sandy to write a proposal in a different language. Switching the interface leaves the proposal and its approval unchanged.

English and Indonesian come first and are complete before any other language. Spanish and Simplified Chinese are proposed after that. The [language guide](docs/localization.md) covers further languages and review requirements.

## Explore the design

All repository documentation is in English. The design is open for review.

- [Product specification](SANDY-AGENT.md) walks through a day with Sandy and six everyday tasks.
- [AI access study](reports/ai-access.md) compares local models, free online services and existing subscriptions, including what we could verify.
- [Sandy and xopc](reports/m0-reassessment.md) explains what existing tools already offer and what would justify building Sandy.
- [First-use study](reports/pilot-baseline.md#the-first-task-and-phone-comparison) describes how we’ll compare the menu task and a second job with existing products.
- The [implementation plan](docs/superpowers/plans/2026-12-23-sandy-agent.md) links all five milestones to [specific tasks](docs/superpowers/plans/2026-12-23-sandy-agent.md#task-index) and [the tests for each user scenario](docs/superpowers/plans/2026-12-23-sandy-agent.md#coverage-index).
- [Architecture](ARCHITECTURE.md) and the [contributing guide](CONTRIBUTING.md) explain the Rust and Flutter boundaries, parallel work, test-driven changes and pull request reviews.
- [Product review](PRODUCT-REVIEW.md), [open-source survey](reports/open-source-landscape.md) and [foundation evaluation](reports/foundation-evaluation.md) explain the alternatives and what still needs proof.

## License

[Sandy Agent](https://github.com/zakkyna/sandy-agent) is licensed under the [MIT License](LICENSE).
