# M3: more brains, more tools, by the clock

[Plan](2026-12-23-sandy-agent.md) · [Specification](../../../SANDY-AGENT.md) · [Previous milestone](2026-12-23-sandy-agent-m2.md) · [Next milestone](2026-12-23-sandy-agent-m4.md)

**Goal.** A person can bring another brain, gets a missing tool after one yes and can have work start by the clock.

**Revised 25 December 2026.** Every part here is one more tool or one more way in to the same loop.

## T12 Prove a second task and bound each service

There is no second task to prove: requests are not sorted into tasks. What remains is limits, more brains and more ways in. Later connections to mail, calendar or a browser use one MCP client whose tools pass the same gate, and Sandy decides their kind.

### T12a Transfer the workflow to a different job

Retired: two offers is one request a person may make. A paid Claude model did one like it in a [throwaway trial](../../../reports/general-loop-trial.md) without code for it, and the [exam](../../../SANDY-AGENT.md#9-the-exam) covers breadth. The unmerged branch `feat/t12a-supplier-quotes` is not needed.

### T12b Select a route and reserve its cost

Changes.

- **Goal.** A person never gets a surprise bill.
- **Adds.** A rule: count what each step used and stop before the next one when a limit would be crossed. No paid route by itself.
- **Rules.** A route whose extra cost cannot be ruled out or capped is not called: check for purchased credits, automatic reloads, paid fallback models and inherited API billing. A local-only choice never leaves the computer. Before the first text or file goes to any online brain, Sandy says who reads it and whether they may log or train on it. A free service with unsuitable terms is not offered.
- **Extension, 27 December 2026.** Reserve against shared allowances before dispatch, including parallel work and retries. Choose by required capability and current project rules. Keep a single conversation across a change of worker. Never classify a request into a fixed scenario.
- **Shown in the app.** With a prepared brain at its limit, the job stops, keeps its work, says when it can go on and charges nothing.
- **Not proven** without a real account: real quota and billing.

### T12c Connect one eligible service at a time

The first model connections moved to [piece 1](2026-12-23-sandy-agent.md#next-work-the-new-core). Each additional service must pass the exam before it is offered for real work.

### Run and coordinate installed agents

**Owner requirement, 27 December 2026.** The [implementation steps and tests](2026-12-27-sandy-agent-orchestration.md#m3-implementation-order) extend T12b and T12c. Sandy chooses and supervises eligible agents from the main chat. A person may inspect, add, prioritize or lock them per project. Start with one checked result from Codex. Add Claude Code and Antigravity independently, then demonstrate an actual handoff. Record DeepSeek Harness, Kimi Code and OpenCode separately.

An installed agent may act through its own tools. Keep its execution distinct from a model response and the optional read-only T13 review. Require proof that Sandy can constrain and stop it before use. A listed name, an import or a working sign-in cannot close this work.

### T12d Verify voice and visual input

Changes.

- **Goal.** A person speaks or takes a photo instead of typing.
- **Adds.** A reader for sound, so `read_file` works on a voice note, and dictation in the box. Photos are already read.
- **Shown in the app.** Dictate a price, correct it, send it. Ask what a voice note says.
- **Not proven** without real devices. Speech through macOS needs the person's permission. Nothing was tried yet.

## T13 Add an optional independent review

Changes.

- **Goal.** A person with two services can have a result checked by the other.
- **Adds.** The same brain interface without tools. It reads the result and the permitted material and returns criticism. The first brain revises once. It also runs before money or send.
- **Falls away.** A separate reviewer contract and budget machinery.
- **Rules.** On by default with two distinct services. Off stays off, also after restore. Two models of one service count once.
- **Shown in the app.** Ask for a second opinion, switch it off, restart: no second call.
- **Not proven** without two authorized accounts.

## T14 Keep claims about a second opinion honest

Stays, one check. No screen claims a better answer. `reports/review-quality.md` says that the gain is not measured. Verify by reading every text of the second opinion in the app in both languages.

## T15 Find the right tools and schedule a draft

### T15a Find, set up and use the right tools

Changes, and takes in T08e.

- **Goal.** A person asks for something the computer cannot do yet, such as a video, says yes once and gets the file.
- **Adds.** The kind **install** at the gate, private storage for a reviewed package, and `run_program` using it.
- **Falls away.** The matcher, the scripted catalog and catalog shuffling.
- **Rules.** One question with computer, purpose, size, cost, access, publisher and version. Changed content voids the yes. No means zero downloads. All or nothing. Removing the tool keeps made files. The package's digest must match the reviewed one. A second maintainer checks publisher, source, license, pinned versions and isolation before a tool is offered; unknown or withdrawn trust is refused. Before the first run, show that the tool can read only the chosen files and reach nothing else. If that cannot be shown, the tool stays off.
- **Shown in the app.** Ask for a video, say yes, play it, change it and make another with no new install. Refuse once and get an honest answer.
- **Not proven** without an approved real package and a network download. No package is offered before that second review.

### T15b Schedule a draft

Changes.

- **Goal.** A person gets an overview or reminder by the clock.
- **Adds.** A saved message that the clock sends into the chat.
- **Falls away.** A separate procedure and routine engine.
- **Rules.** Shown before it is turned on. Nothing asks at night: what needs a yes waits. A missed run is said, and a run never happens twice.
- **Shown in the app.** Set one a few minutes ahead, then one while the computer is off.
- **Not proven:** a full day and night on real hardware.

## M3 exit and recovery

Each part passes the exam again with it switched on. A failing adapter or tool is turned off without changing the person's files or choices.
