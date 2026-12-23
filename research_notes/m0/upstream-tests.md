# xopc source test record

23 December 2026 UTC · [M0 results](../../reports/pilot-baseline.md) · [Product observations](xopc.md)

**619 tests passed in 67 distinct files.** The initial two offline runs and one combined verification exited with status 0. Each reported zero failed, pending or todo tests. This is a selected subset of upstream tests. The counts describe developer checks, never people or product success rates.

| Selection | Files | Passed |
|---|---:|---:|
| First run, repeated from the [foundation evaluation](../../reports/foundation-evaluation.md#reproduction-record) | 16 | 176 |
| First run, additional source tests | 21 | 251 |
| Second run, additional source tests | 7 | 35 |
| Second run, web tests | 23 | 157 |
| **Distinct total** | **67** | **619** |

The first run reported 427 passes and the second 192. The prior 176 are included once. A third run in a fresh offline container used the union of both path lists and the second dependency set. It returned the same 619 passes and identical per-file counts across all 67 files. This repeat adds no distinct tests. No complete xopc test run, production installation, hardware test or Sandy build is implied.

## Repeat the checks

- Use the official [v0.0.598 release](https://github.com/xopcai/xopc/releases/tag/v0.0.598) at [commit 0720b18](https://github.com/xopcai/xopc/tree/0720b18ff8987b0d0e5f44f461ff1e12377dcc60). The GitHub source archive used here had SHA-256 `d587e1a34ef1272438ec5f1f954308df6ab4795b56d8299c9c80bef0ef96ce89`. The [lockfile](https://github.com/xopcai/xopc/blob/v0.0.598/pnpm-lock.yaml) had SHA-256 `1d0241fa20edd1d62047f78b3454ea0d603be6b36615f2965bcfa4ec77dac253` on all three runs.
- Use Linux arm64 and Node.js 26.12.1 Bookworm slim. The image digest was `sha256:88e480776c6149ff1d098cd304f44bf18057fb5d284a3329b78162d29821e28c`. Use pnpm 11.9.0. Exclude environment files, package manager credentials, editor and agent settings, install hooks and version-control metadata. Prepare dependencies in a separate temporary container with the frozen lockfile and installation scripts disabled. The first filter was `@xopcai/xopc...`. The second also included `@xopc/web...`.
- Supply the prepared tree read-only to a fresh unprivileged container and extract into a writable disposable directory. Disable external networking, drop capabilities and provide a temporary empty home. Use [the upstream configuration](https://github.com/xopcai/xopc/blob/v0.0.598/vitest.config.ts) and the corresponding path list below with `./node_modules/.bin/vitest run --maxWorkers=2 --reporter=json --outputFile=/tmp/results.json --silent=true`. All runs reported Vitest 4.1.5. The web setup also [blocks unmocked fetch calls](https://github.com/xopcai/xopc/blob/v0.0.598/web/test-setup.ts).
- Environment retries happened before test execution. Initial dependency preparation exhausted a 1 GiB temporary directory. A shared temporary package store resolved that. Archive extraction initially tried to change the mount root's metadata. Extracting under a directory owned by the unprivileged user resolved it. Neither required changes to upstream software.

Only the test totals and paths are retained here. The CLI experiments used the [published package](xopc.md#release-and-boundaries), installed separately from the source test tree. Passing upstream tests and satisfying Sandy's additional requirements are separate questions.

## Run one

| File | Passed |
|---|---:|
| [`src/agent/authorization/__tests__/hard-safety-floor.test.ts`](https://github.com/xopcai/xopc/blob/v0.0.598/src/agent/authorization/__tests__/hard-safety-floor.test.ts) | 5 |
| [`src/backup/__tests__/archive.test.ts`](https://github.com/xopcai/xopc/blob/v0.0.598/src/backup/__tests__/archive.test.ts) | 6 |
| [`src/connectors/__tests__/approval.test.ts`](https://github.com/xopcai/xopc/blob/v0.0.598/src/connectors/__tests__/approval.test.ts) | 2 |
| [`src/connectors/__tests__/connection-recovery.test.ts`](https://github.com/xopcai/xopc/blob/v0.0.598/src/connectors/__tests__/connection-recovery.test.ts) | 75 |
| [`src/gateway/__tests__/mcp-remote-http.test.ts`](https://github.com/xopcai/xopc/blob/v0.0.598/src/gateway/__tests__/mcp-remote-http.test.ts) | 1 |
| [`src/gateway/__tests__/task-external-actions-http.test.ts`](https://github.com/xopcai/xopc/blob/v0.0.598/src/gateway/__tests__/task-external-actions-http.test.ts) | 1 |
| [`src/gateway/hono/routes/__tests__/clarifications.integration.test.ts`](https://github.com/xopcai/xopc/blob/v0.0.598/src/gateway/hono/routes/__tests__/clarifications.integration.test.ts) | 1 |
| [`src/gateway/service/__tests__/durable-restart-recovery.test.ts`](https://github.com/xopcai/xopc/blob/v0.0.598/src/gateway/service/__tests__/durable-restart-recovery.test.ts) | 17 |
| [`src/mcp/__tests__/capability-server.test.ts`](https://github.com/xopcai/xopc/blob/v0.0.598/src/mcp/__tests__/capability-server.test.ts) | 5 |
| [`src/mcp/__tests__/full-product-capabilities.test.ts`](https://github.com/xopcai/xopc/blob/v0.0.598/src/mcp/__tests__/full-product-capabilities.test.ts) | 4 |
| [`src/mcp/__tests__/product-delivery.test.ts`](https://github.com/xopcai/xopc/blob/v0.0.598/src/mcp/__tests__/product-delivery.test.ts) | 4 |
| [`src/notes/__tests__/capabilities.test.ts`](https://github.com/xopcai/xopc/blob/v0.0.598/src/notes/__tests__/capabilities.test.ts) | 11 |
| [`src/notes/__tests__/service.test.ts`](https://github.com/xopcai/xopc/blob/v0.0.598/src/notes/__tests__/service.test.ts) | 20 |
| [`src/notes/__tests__/store.test.ts`](https://github.com/xopcai/xopc/blob/v0.0.598/src/notes/__tests__/store.test.ts) | 13 |
| [`src/notifications/__tests__/clarification.test.ts`](https://github.com/xopcai/xopc/blob/v0.0.598/src/notifications/__tests__/clarification.test.ts) | 10 |
| [`src/projects/__tests__/project-change-events.test.ts`](https://github.com/xopcai/xopc/blob/v0.0.598/src/projects/__tests__/project-change-events.test.ts) | 5 |
| [`src/projects/__tests__/project-context.test.ts`](https://github.com/xopcai/xopc/blob/v0.0.598/src/projects/__tests__/project-context.test.ts) | 4 |
| [`src/projects/__tests__/project-store.test.ts`](https://github.com/xopcai/xopc/blob/v0.0.598/src/projects/__tests__/project-store.test.ts) | 26 |
| [`src/projects/__tests__/project-workspace-creation.test.ts`](https://github.com/xopcai/xopc/blob/v0.0.598/src/projects/__tests__/project-workspace-creation.test.ts) | 5 |
| [`src/projects/__tests__/project-write-capabilities.test.ts`](https://github.com/xopcai/xopc/blob/v0.0.598/src/projects/__tests__/project-write-capabilities.test.ts) | 9 |
| [`src/storage/sqlite/__tests__/clarification-wait-repository.test.ts`](https://github.com/xopcai/xopc/blob/v0.0.598/src/storage/sqlite/__tests__/clarification-wait-repository.test.ts) | 9 |
| [`src/storage/sqlite/__tests__/conversation-backup.test.ts`](https://github.com/xopcai/xopc/blob/v0.0.598/src/storage/sqlite/__tests__/conversation-backup.test.ts) | 3 |
| [`src/storage/sqlite/__tests__/device-access-repository.test.ts`](https://github.com/xopcai/xopc/blob/v0.0.598/src/storage/sqlite/__tests__/device-access-repository.test.ts) | 4 |
| [`src/storage/sqlite/__tests__/device-pairing-approval.test.ts`](https://github.com/xopcai/xopc/blob/v0.0.598/src/storage/sqlite/__tests__/device-pairing-approval.test.ts) | 10 |
| [`src/storage/sqlite/__tests__/device-pairing-repository.test.ts`](https://github.com/xopcai/xopc/blob/v0.0.598/src/storage/sqlite/__tests__/device-pairing-repository.test.ts) | 3 |
| [`src/storage/sqlite/__tests__/global-search-repository.test.ts`](https://github.com/xopcai/xopc/blob/v0.0.598/src/storage/sqlite/__tests__/global-search-repository.test.ts) | 5 |
| [`src/tasks/__tests__/project-operating-view-service.test.ts`](https://github.com/xopcai/xopc/blob/v0.0.598/src/tasks/__tests__/project-operating-view-service.test.ts) | 1 |
| [`src/tasks/__tests__/task-application-service.test.ts`](https://github.com/xopcai/xopc/blob/v0.0.598/src/tasks/__tests__/task-application-service.test.ts) | 74 |
| [`src/tasks/__tests__/task-budget-policy.test.ts`](https://github.com/xopcai/xopc/blob/v0.0.598/src/tasks/__tests__/task-budget-policy.test.ts) | 7 |
| [`src/tasks/__tests__/task-context-assembler.test.ts`](https://github.com/xopcai/xopc/blob/v0.0.598/src/tasks/__tests__/task-context-assembler.test.ts) | 6 |
| [`src/tasks/__tests__/task-dependency-service.test.ts`](https://github.com/xopcai/xopc/blob/v0.0.598/src/tasks/__tests__/task-dependency-service.test.ts) | 1 |
| [`src/tasks/__tests__/task-language.test.ts`](https://github.com/xopcai/xopc/blob/v0.0.598/src/tasks/__tests__/task-language.test.ts) | 4 |
| [`src/tasks/__tests__/task-outbox-guard.test.ts`](https://github.com/xopcai/xopc/blob/v0.0.598/src/tasks/__tests__/task-outbox-guard.test.ts) | 2 |
| [`src/tasks/__tests__/task-outbox.test.ts`](https://github.com/xopcai/xopc/blob/v0.0.598/src/tasks/__tests__/task-outbox.test.ts) | 3 |
| [`src/tasks/__tests__/task-result-delivery.test.ts`](https://github.com/xopcai/xopc/blob/v0.0.598/src/tasks/__tests__/task-result-delivery.test.ts) | 42 |
| [`src/tasks/result-reader/__tests__/result-file-links.test.ts`](https://github.com/xopcai/xopc/blob/v0.0.598/src/tasks/result-reader/__tests__/result-file-links.test.ts) | 18 |
| [`src/tasks/result-reader/__tests__/result-reader.test.ts`](https://github.com/xopcai/xopc/blob/v0.0.598/src/tasks/result-reader/__tests__/result-reader.test.ts) | 11 |

## Run two

| File | Passed |
|---|---:|
| [`src/agent/memory/__tests__/context-recovery.test.ts`](https://github.com/xopcai/xopc/blob/v0.0.598/src/agent/memory/__tests__/context-recovery.test.ts) | 12 |
| [`src/agent/tools/__tests__/task-result-budget.test.ts`](https://github.com/xopcai/xopc/blob/v0.0.598/src/agent/tools/__tests__/task-result-budget.test.ts) | 3 |
| [`src/assistant/__tests__/reply-result.test.ts`](https://github.com/xopcai/xopc/blob/v0.0.598/src/assistant/__tests__/reply-result.test.ts) | 4 |
| [`src/gateway/hono/routes/__tests__/session-handoff.integration.test.ts`](https://github.com/xopcai/xopc/blob/v0.0.598/src/gateway/hono/routes/__tests__/session-handoff.integration.test.ts) | 1 |
| [`src/session/__tests__/handoff-context.test.ts`](https://github.com/xopcai/xopc/blob/v0.0.598/src/session/__tests__/handoff-context.test.ts) | 4 |
| [`src/tasks/__tests__/foreground-actions-handoff.test.ts`](https://github.com/xopcai/xopc/blob/v0.0.598/src/tasks/__tests__/foreground-actions-handoff.test.ts) | 3 |
| [`src/tasks/__tests__/task-main-update-input.test.ts`](https://github.com/xopcai/xopc/blob/v0.0.598/src/tasks/__tests__/task-main-update-input.test.ts) | 8 |
| [`web/src/features/chat/__tests__/background-task-result.test.ts`](https://github.com/xopcai/xopc/blob/v0.0.598/web/src/features/chat/__tests__/background-task-result.test.ts) | 1 |
| [`web/src/features/chat/__tests__/chat-run-resume-abort.test.ts`](https://github.com/xopcai/xopc/blob/v0.0.598/web/src/features/chat/__tests__/chat-run-resume-abort.test.ts) | 50 |
| [`web/src/features/chat/__tests__/use-session-unread-ack.test.tsx`](https://github.com/xopcai/xopc/blob/v0.0.598/web/src/features/chat/__tests__/use-session-unread-ack.test.tsx) | 2 |
| [`web/src/features/chat/clarification/clarification-submission.test.ts`](https://github.com/xopcai/xopc/blob/v0.0.598/web/src/features/chat/clarification/clarification-submission.test.ts) | 2 |
| [`web/src/features/chat/composer/__tests__/composer-approval-tier-control.test.tsx`](https://github.com/xopcai/xopc/blob/v0.0.598/web/src/features/chat/composer/__tests__/composer-approval-tier-control.test.tsx) | 7 |
| [`web/src/features/chat/context/page-context-draft.test.ts`](https://github.com/xopcai/xopc/blob/v0.0.598/web/src/features/chat/context/page-context-draft.test.ts) | 4 |
| [`web/src/features/chat/messages/__tests__/clarification-terminal-state.test.ts`](https://github.com/xopcai/xopc/blob/v0.0.598/web/src/features/chat/messages/__tests__/clarification-terminal-state.test.ts) | 4 |
| [`web/src/features/chat/product-delivery/__tests__/product-delivery-card.test.tsx`](https://github.com/xopcai/xopc/blob/v0.0.598/web/src/features/chat/product-delivery/__tests__/product-delivery-card.test.tsx) | 27 |
| [`web/src/features/chat/product-delivery/__tests__/task-delivery-group.test.tsx`](https://github.com/xopcai/xopc/blob/v0.0.598/web/src/features/chat/product-delivery/__tests__/task-delivery-group.test.tsx) | 10 |
| [`web/src/features/chat/session/__tests__/use-chat-session-agents-handoff.test.tsx`](https://github.com/xopcai/xopc/blob/v0.0.598/web/src/features/chat/session/__tests__/use-chat-session-agents-handoff.test.tsx) | 2 |
| [`web/src/features/notes/__tests__/mobile-notes-ergonomics.test.tsx`](https://github.com/xopcai/xopc/blob/v0.0.598/web/src/features/notes/__tests__/mobile-notes-ergonomics.test.tsx) | 3 |
| [`web/src/features/notes/__tests__/note-detail-page.test.tsx`](https://github.com/xopcai/xopc/blob/v0.0.598/web/src/features/notes/__tests__/note-detail-page.test.tsx) | 2 |
| [`web/src/features/notes/__tests__/notes-home-model.test.ts`](https://github.com/xopcai/xopc/blob/v0.0.598/web/src/features/notes/__tests__/notes-home-model.test.ts) | 5 |
| [`web/src/features/projects/__tests__/project-overview-model.test.ts`](https://github.com/xopcai/xopc/blob/v0.0.598/web/src/features/projects/__tests__/project-overview-model.test.ts) | 1 |
| [`web/src/features/search/global-command-palette/__tests__/global-command-palette-host.test.tsx`](https://github.com/xopcai/xopc/blob/v0.0.598/web/src/features/search/global-command-palette/__tests__/global-command-palette-host.test.tsx) | 4 |
| [`web/src/features/search/global-command-palette/__tests__/rank.test.ts`](https://github.com/xopcai/xopc/blob/v0.0.598/web/src/features/search/global-command-palette/__tests__/rank.test.ts) | 6 |
| [`web/src/features/tasks/__tests__/artifact-recovery.test.ts`](https://github.com/xopcai/xopc/blob/v0.0.598/web/src/features/tasks/__tests__/artifact-recovery.test.ts) | 1 |
| [`web/src/features/tasks/__tests__/task-detail-route.test.ts`](https://github.com/xopcai/xopc/blob/v0.0.598/web/src/features/tasks/__tests__/task-detail-route.test.ts) | 6 |
| [`web/src/features/tasks/__tests__/task-input-card.test.tsx`](https://github.com/xopcai/xopc/blob/v0.0.598/web/src/features/tasks/__tests__/task-input-card.test.tsx) | 1 |
| [`web/src/features/tasks/__tests__/task-result-presentation.test.ts`](https://github.com/xopcai/xopc/blob/v0.0.598/web/src/features/tasks/__tests__/task-result-presentation.test.ts) | 4 |
| [`web/src/features/tasks/task-detail-summary.test.ts`](https://github.com/xopcai/xopc/blob/v0.0.598/web/src/features/tasks/task-detail-summary.test.ts) | 9 |
| [`web/src/features/tasks/task-detail-sync.test.ts`](https://github.com/xopcai/xopc/blob/v0.0.598/web/src/features/tasks/task-detail-sync.test.ts) | 4 |
| [`web/src/i18n/__tests__/terminology.test.ts`](https://github.com/xopcai/xopc/blob/v0.0.598/web/src/i18n/__tests__/terminology.test.ts) | 2 |
