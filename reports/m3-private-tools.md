# Private tool setup in M3

The [T15a goal](../docs/superpowers/plans/2026-12-23-sandy-agent-m3.md#t15a-find-set-up-and-use-the-right-tools) is to let a person approve a missing capability once and receive a checked file. The host now exercises that path with inert data in tests. The normal host has no package source and offers no packages.

## What the person approves

The host takes capabilities from a private source. It describes their purpose and accepted and produced media types to the model. It has no list of tasks or phrases. The model can propose an identifier, the files selected in this request and one output name. A step mixing that proposal with another call is refused in full. The ordinary program runner refuses the private form.

The [shared exchanges](../protocol/fixtures/tool-exchanges.json) show one question with the computer, purpose, publisher, pinned source and version, license, digest, size, cost, access, network setting, input and output types, chosen files and proposed output. A yes covers the displayed content, original call, work revision, owner, channel, computer, workspace authority and review. It expires after 15 minutes or when the review expires, whichever comes first. A no, a stopped request or a lost queued approval obtains nothing.

The current limits are one setup per request, one active copy per tool and channel, zero cost and no network. A package can contain up to 4 MiB. Each run accepts 1–10 explicitly selected files up to 8 MiB in total. It can return one new file up to 8 MiB. The host checks each input against the workspace copy and media type. The connector receives only selected bytes and their types. Scheduled work cannot request this access.

## What is saved

The source must supply separate preparer and reviewer identities, a report, a bounded review lifetime and a record covering the exact release, its isolation profile and expected sample result. Changes to the record invalidate the previous decision. The digest checks correspondence. Authenticating the reviewers remains the responsibility of a trusted source.

The host checks size and digest, then runs a harmless sample before sharing selected data on each use. The observations must match the approved release and profile and show access restricted to the selection with no network or child processes. A draft must open as a declared type before the host enables reuse. Migration 016 keeps the approved bytes inside the workspace database. They never become a program on disk.

The same reviewed release can be reused on a new selection in that channel. Removing it leaves finished files intact. The host rechecks trust on chat refresh and before use. An interrupted claim stays uncertain and cannot repeat automatically. The owner can clear it and approve a fresh request. Backups retain results and strip the private bytes and live approvals.

## Evidence and limits

The host harness uses temporary workspaces and a test-only connector that counts requests and copies synthetic bytes. It simulates an interrupted worker at three boundaries, then reopens the workspace. It also exercises changed input of the same size, expired prompts, withdrawal during work, damaged output, stale grants, backup and restore, and a later worker losing permission.

The focused checks passed locally. They covered 15 host cases, 10 contract tests including 11 new shared exchanges, and 9 regression tests for questions, migration, restart and backup. Formatting and the targeted Clippy check passed.

```sh
cargo test --locked --offline -p sandy-host --lib approved_tool_harness
cargo test --locked --offline -p sandy-host --test approved_tool --test contract
cargo test --locked --offline -p sandy-host --test backup --test restart --test questions -- \
  quiet_ upgrades_old_fixture_only_in_backup opens_with_its_files \
  what_the_gate_cannot_judge_does_not_run only_the_first_answer_to_an_open_question_counts \
  a_job_waits_for_the_last_of_its_cards a_yes_that_cannot_be_stored_allows_nothing
cargo clippy --locked --offline -p sandy-host --lib --test approved_tool -- -D warnings
```

The remaining product proof requires an independently approved real package and trusted source, an actual download after approval, operating-system isolation evidence and an end-to-end result in the app. The synthetic review records and isolation observations confer no production authority. No real package, video or download was tested.
