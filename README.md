# Sandy Agent

*Let Sandy handle the technical details while you bring your vision to life.*

Sandy is a **personal AI agent** that handles the technical work for you. Tell Sandy what you need in everyday language. It picks the tools, does the work and checks the result.

Start for free or connect an AI subscription you already have. Either way, you can direct Sandy from your phone while you’re away from your computer. For work that continues with your laptop off, the plan also includes a personal server option.

> **Project status** · Design and implementation plan. There is no downloadable Sandy app yet. Much of what follows is a plan. The first build will use Rust for the agent on your computer or server and Flutter for the desktop and phone interface. The [handoff](CONTEXT.txt) tracks what has actually been tested.

## Try the early version on a Mac

1. With Xcode, Rust and Flutter 3.50.3 installed, run `scripts/open-app` in this folder. Or make the installable app from what is committed with `scripts/package`: open `app/build/Sandy.dmg` and drag Sandy to Applications. It needs an Apple silicon Mac with macOS 13 or later. Apple has not checked it, so a copy that was downloaded is refused until you allow it under System Settings, Privacy & Security.
2. On the first screen press **Start free** (a free OpenRouter account) or **Use my ChatGPT plan** (ChatGPT Plus or Pro). Read what it says about who reads your words and files, then open the browser and sign in.
3. Write what you need, with or without files, and press **Send**. In Indonesian the buttons are **Mulai gratis**, **Pakai paket ChatGPT saya** and **Kirim**.
4. Files Sandy makes appear in the answer, near its start. Files it sorted into folders show as those folders. **Save…** puts a file, or all files of an answer in their folders, where you choose, and replaces nothing there. **View** and **Look without saving** show copies in Sandy's own folder, for a look only: changes made there do not reach a saved file, and the next time Sandy starts it removes the copies you did not change. The chat still has the files. When a file was made from one you added or from an earlier version, its card can say which lines changed, counted by Sandy and not told by the AI. For a PDF, a picture or a drawing it says nothing of lines. Ask for a change in your next message. Your own files are not changed.

It reads files, makes new ones, runs small programs on copies and, when you allow it, searches the internet and opens public pages. It cannot sign in to a site, install anything or send anything yet, and there is no phone app.

**Not proven.** No real free AI account and no real ChatGPT account has been used with it. It has been run against a pretend AI, and through a test bridge against a small paid model that Sandy does not offer ([results](reports/general-loop-trial.md)). Nothing is known yet about the quality of the answers on either way, the sign-in pages or the daily limits.

## What makes Sandy different?

You add files and say what you want. Sandy reads them, runs small programs on copies, makes documents and, when you allow it, looks things up.

> **You** — Here are five photos of receipts. Who owes whom?
>
> **You** — Change the date and the name in this letter and keep the rest.
>
> **You, from your phone** — Make a printable page from the list on my computer.

There is no list of supported tasks. These are examples of what the same few tools can do.

## Start free or use your own AI

Free AI models come first. Signing in with ChatGPT is a second way. Which free model becomes the default is still being measured. In a [throwaway trial](reports/general-loop-trial.md), not Sandy itself, the small free models that run on a computer passed 0 or 1 of 14 requests and sometimes claimed things that had not happened, so without an account they can only help with words. A paid Claude model inside Claude Code passed 12 to 14 of the same requests, one run each on clean made-up files; neither way Sandy will connect to AI has been measured. Before your first words or files go to an online AI, Sandy tells you who will read them. Extra charges are off by default.

## Write, speak or show Sandy what you mean

Drop in a spreadsheet, paste a screenshot or take a photo on your phone. Dictate a correction and edit it before sending. You can attach any file type within the stated limits. Sandy shows what it can read and which files need a different tool.

Use **+** to explore, type **/** to find an action or **@** to mention a skill, file or earlier result. You can keep writing while Sandy works, send the next message, which becomes a task of its own, or press Stop. The [chat design](docs/chat-composer.md) sets out how we’ll compare the experience with ChatGPT and Claude.

## Take Sandy with you

Choose **Connect phone**, scan a code and confirm the device on your computer. Once paired, you can start work over mobile data, see progress, change instructions, review results or stop a task. You won’t need to set up a server or configure your home network.

By default, your computer runs the work and needs to stay awake and connected for remote control. If it’s unreachable, you can still read saved updates and draft a message. You decide which files Sandy can use and what each AI service may see. Sandy asks before installing tools, spending extra money or sending anything on your behalf.

## Keep Sandy running 24/7

Want something ready before you open your laptop? The [optional server mode](docs/self-hosting.md) lets Sandy work on a Linux server you control. Give it the files and access to a suitable AI, then check the result on your phone in the morning. Hosting, power and AI usage may have separate costs.

## What Sandy can help with

- **Handle the technical steps.** Ask for a finished document, a sum or a chart. Sandy chooses the tools, looks at what it made and says what it did.
- **Remember what you tell it.** Correct it or ask Sandy to forget it.
- **Keep working while you type.** Write the next request or press Stop at any time.
- **Find earlier work.** Open a file from weeks ago, also an older version.
- **Run by the clock.** Ask for a draft every Friday. Change or pause it in chat.
- **Manage AI usage.** Turn on Token Saver to reduce unnecessary AI calls.

## A second opinion when it matters

For a difficult decision, one AI can propose a solution while another independently checks its assumptions. Sandy weighs the evidence and gives you **one answer**. You can see what the review changed and where the two still disagree.

AI collaboration is optional. It turns on by default once you’ve connected and authorized at least two distinct AI services. Routine tasks can still use a single model. You can turn collaboration off or simply say, “Just use one AI for this.”

## Work in your language

Choose your interface language on each device. You can use Indonesian on your phone, English on your desktop, and ask Sandy to write a proposal in a different language. Switching the interface leaves the proposal and its approval unchanged.

English and Indonesian come first and are complete before any other language. Spanish and Simplified Chinese are proposed after that. The [language guide](docs/localization.md) covers further languages and review requirements.

## Explore the design

All repository documentation is in English. The design is open for review.

- [Product specification](SANDY-AGENT.md) describes the loop, the tools, the permissions and the exam.
- [AI access study](reports/ai-access.md) is the earlier comparison of local models, free online services and subscriptions.
- [Sandy and xopc](reports/m0-reassessment.md) explains what existing tools already offer and what would justify building Sandy.
- [First-use study](reports/pilot-baseline.md#the-first-task-and-phone-comparison) is the earlier study of how to compare Sandy with existing products.
- The [implementation plan](docs/superpowers/plans/2026-12-23-sandy-agent.md) links all five milestones to [specific tasks](docs/superpowers/plans/2026-12-23-sandy-agent.md#task-index).
- [Architecture](ARCHITECTURE.md) and the [contributing guide](CONTRIBUTING.md) explain the Rust and Flutter boundaries, parallel work, test-driven changes and pull request reviews.
- [Product review](PRODUCT-REVIEW.md), [open-source survey](reports/open-source-landscape.md) and [foundation evaluation](reports/foundation-evaluation.md) explain the alternatives and what still needs proof.

## License

[Sandy Agent](https://github.com/zakkyna/sandy-agent) is licensed under the [MIT License](LICENSE).
