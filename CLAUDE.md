@AGENTS.md

# Sandy in Claude Code

When the owner asks to execute the plan, lead implementation from the first unfinished unit through [T21b](docs/superpowers/plans/2026-12-23-sandy-agent-m5.md#t21b-expanded-decision). A planning or review request stays within that scope. Read the **Current handoff** in [CONTEXT.txt](CONTEXT.txt), [task graph](docs/superpowers/plans/2026-12-23-sandy-agent.md#delivery-map) and [PR lifecycle](CONTRIBUTING.md#pull-request-lifecycle). A separate Codex session and cross-cli are optional.

## One goal through M5

For an owner-started [M1–M5 goal](CONTRIBUTING.md#run-m1-through-m5-with-claude-code), keep the same goal across tasks. A green test, a merged PR and the T21a pilot decision are intermediate results. Keep taking the next ready step. While only CI or review is running, wait and recheck it at reasonable intervals. Reconcile each worker's result before counting it.

Before reporting success, show fresh evidence in the conversation. The [goal evaluator](https://code.claude.com/docs/en/goal) can only assess what appears there.

1. Match every T01–T21b engineering unit, including split tasks, to its merged PR and commit on `main`. Check open PRs, queued merges, outstanding findings and work left in task worktrees. A closed, unmerged PR needs a verified merged replacement for its work.
2. Fetch `origin/main`. On a clean checkout of that revision, show the SHA, `./scripts/check` exit status, required build and test results and the actual checks for each claimed capability. Recheck if the revision changes. Fix failures through the normal PR cycle.
3. Verify the separate dated T21a and T21b decisions in `reports/pilot-readiness.md` on that revision. Show each decision and remaining gaps. Missing participants, hardware or account access can leave a claim unverified and a feature on hold. They cannot excuse unfinished engineering, a failed required check or an unmerged report.

If every remaining action needs outside intervention, refresh Git, PRs, reviews and CI first. Report **Incomplete — blocked** with the affected tasks, PRs, revisions, exact blocker and next action. Leave the [checkpoint](CONTRIBUTING.md#leave-a-short-checkpoint) ready to resume. Never declare success by narrowing the goal or replacing real evidence with a simulation.

## First run

1. Check the remote, Git history, worktrees, active PRs, current review results and uncommitted changes. Reuse unfinished work. If `main` lacks these documents, base T01 on the verified planning branch and integrate that PR first. On a documentation-only base, open [T01](docs/superpowers/plans/2026-12-23-sandy-agent-m1.md#t01-boot-a-private-workspace) and start with the failing General read.
2. Build two Rust crates for one local or Linux host and one adaptive Flutter app for desktop and phone. Start only the files needed by the current test. Keep the first useful path small. Show a real corrected PDF after restart at T06.
3. Once T01 fixes the contract, run T02 Flutter and T03 storage in parallel. Give spare capacity to the independent T05a document checks and T08a/T10a feasibility work. Keep one writer per file and one integrator for shared protocol changes, migrations, locks and merges. Each worker gets one testable assignment, branch and worktree. If another worker is unavailable, continue in dependency order.
4. For each behavior change, observe the intended test fail, implement the smallest fix, rerun it, then refactor and run the [applicable checks](docs/superpowers/plans/2026-12-23-sandy-agent.md#how-to-run-a-task). Inspect the real output. A skipped test, failed build or mock cannot prove real behavior.

## Delivery and recovery

- For owner-authorized execution, commit and push each verified unit on its task branch, create or reuse its PR, obtain GitHub Codex review on the current revision and fix every valid finding with a regression test. Check the new head again. Merge clean PRs one at a time under the [project rules](CONTRIBUTING.md#pull-request-lifecycle). Confirm the actual merge. Do not ask again for routine steps covered by that instruction.
- Work on other ready units while review or an external dependency is pending. No five-person study is required to start, iterate or merge. Keep absent proof visible and affected external routes disabled. Never treat silence, a limit or an older review as approval.
- Preserve earlier work. Resume from Git and GitHub after interruption, then reconcile the checklist and [checkpoint](CONTRIBUTING.md#leave-a-short-checkpoint). Finish the next useful task without waiting for another prompt. Report merged work, open reviews, working examples, real constraints and the next runnable step.
- Keep all repository prose in English. Start app copy in English and Indonesian. No direct push to main, force push, rules change, permission bypass, paid fallback, public release, production deployment or real delivery. A required strategic decision holds only the affected operation.
