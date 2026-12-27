## Purpose

Sandy is a personal AI agent for people who want to delegate work without technical setup. A person describes the result they want. Sandy chooses the tools, does the work and checks the result within the permissions they gave it. They can start for free, use an eligible AI subscription they already have and direct work on their computer remotely from a phone.

Check whether a first-time user can get a useful result and revise it away from home without technical help. Compare setup, manual work, cost and quality with the simplest existing alternative. A person should also be able to leave and return, find the finished file and see what is ready without retelling the history.

## Language

Write repository documentation, including plans and research, in English. Keep the application multilingual. English and Indonesian are first-class choices. Follow the [localization guide](docs/localization.md) for additional languages.

## Project handoff

The **Current handoff** at the top of [CONTEXT.txt](CONTEXT.txt) names the active task, evidence and next action. The [session guide](CONTRIBUTING.md#continuing-a-task) covers solo work, interrupted sessions and optional cross-cli review. The [task index](docs/superpowers/plans/2026-12-23-sandy-agent.md#task-index) links to the detailed checklists.

## Use Graphify first

For every Sandy codebase task, including planning, debugging, reviews and handoffs, start with one focused Graphify lookup in the current checkout. Use `./scripts/graph query "<symbol>"` for a small result or `./scripts/graph path "<from>" "<to>"` for a connection. Repeat the relevant lookup after edits or integration and before handing off. Give each worker the symbol and revision to check.

Follow the [contributor rules](CONTRIBUTING.md#local-code-map) for setup, scope, privacy and unavailable tools. Verify the source and tests. Keep the map local and pass on only the verified paths.

## Code Review Rules

- Every example, scenario and test names its origin as [real cases](docs/real-cases.md) defines it: Use, Fault, Misuse or Owner. Flag one without an origin. It is removed.
- Flag code that recognizes a particular request, sentence or kind of document in order to handle it specially.
- Flag paths that can change a source, spend money, install a tool, reveal data or dispatch an action without current, scoped permission. A model reply, login or previous installation cannot authorize it.
- Check that retries, a late worker, a host restart or a restored snapshot cannot duplicate work, revive access or turn a missing receipt into success. Require a regression test for the affected behavior.
- Check host and Flutter agreement on supported and refused messages. Keep drafts, selected IDs, amount and scope intact across locale changes. Flag claims of a checked file, real device run or supported AI route that exceed the recorded evidence.
