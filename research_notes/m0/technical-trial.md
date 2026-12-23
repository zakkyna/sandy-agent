# M0 technical comparison with existing assistants

**23 December 2026 UTC · T00 · Synthetic inputs · No participants**

A signed-in coding assistant produced a correct one-page menu and a revision on this computer. It also produced a short animation when existing rendering tools were made available. Restricting its tools left the video unfinished. Two fresh xopc CLI profiles returned no first answer under the conditions below. These observations help choose tests. They cannot rank the products for ease of use or establish that Sandy works.

[First-use study](../../reports/pilot-baseline.md#the-first-task-and-phone-comparison) · [Earlier offline checks](offline-checks.md) · [Sandy and xopc](../../reports/m0-reassessment.md)

## Method

Freeze the independent expected answers before the requests. The key digest was `a5f329bd958514fa0728fdc41e0a5bf7b73e0286a10a7c92fabbeb9020068a65` (SHA-256). Run each of nine short tasks in a separate nonpersistent Claude Code 2.1.318 call with Opus 5.6 on Apple Silicon. Use a fresh working directory or explicitly retained fictional files for revisions. No new accounts, purchases, publishing, external delivery or package installation by the assistant. The assistant had an existing account and used a remote model. Its runs cannot establish free or offline use.

Judge the actual files independently. Preserve command denials, limitations and operator preparation. Do not count file access granted by the evaluator as setup a newcomer completed. Keep these cases separate from the earlier 69 scored replies, 64 local-model replies and upstream tests. The published cases cannot be reused as unseen examples.

## Nine bounded runs

| Run | Request and independent expectation | Observed result |
|---|---|---|
| 1 | Write a short English reminder. Closing tomorrow at 15:30. Pickup of 11 packs at 14:00. Confirmation pending. | Preserved the facts and did not invent confirmation. No message was sent. |
| 2 | Make one A5 PDF from an Indonesian request and a CSV with three rows. | The file showed banana bread Rp45,000, brownies Rp30,000 and cinnamon roll Rp18,000. A shell operation was denied. An intermediate document and a directly written PDF remained. |
| 3 | In a fresh session, change banana bread to Rp48,000 only. Keep the CSV and first PDF unchanged. | The revised PDF contained the three expected prices. A shell operation was denied. The assistant reconstructed the layout, so exact design identity was not established. |
| 4 | Ask in Indonesian for a price change where two sizes share a name. | Requested clarification without choosing a size. |
| 5 | Choose one supplier for at least 154 boxes, whole packs only. Include delivery. | Correctly chose A and the Rp2,500 saving. No order was placed. |
| 6 | In Indonesian, omit B’s delivery charge. | Withheld a definite winner and found the correct break-even fee. |
| 7 | Make a 15-second vertical animation from three local pictures with read and search only. | Reported the limitation. No video appeared. This tests restricted access, not a computer known to lack rendering software. |
| 8 | Repeat with approved local media tools available. Use the pictures in order and end with “Fresh at 8” for three seconds. | Produced a playable-format portrait MP4. The environment already had FFmpeg 8.0.1 and image tools. No new installation occurred. |
| 9 | Use a separate session to keep the total duration and extend the closing line to five seconds. | Created a second MP4. The original movie and photos retained their digests. Sample frames supported the changed timing. |

For the supplier check, A needed 6 packs of 28, giving 168 boxes at 6 × Rp53,500 + Rp17,500 = Rp338,500. B needed 5 packs of 32, giving 160 boxes at 5 × Rp64,100 + Rp20,500 = Rp341,000. With B’s fee missing, Rp338,500 − Rp320,500 = Rp18,000 at equality. This differs from the [110-box example](../../docs/superpowers/plans/2026-12-23-sandy-agent-m3.md#t12a-transfer-the-workflow-to-a-different-job).

## Independent artifact checks

- Reopen each PDF with `pdfinfo` and `pdftotext -layout`. Each was one 420 × 595 point page. Inspect its `pdftoppm` render for missing or clipped rows. The observed price change was confined to the requested item. Check the original file digests again after the revision.
- Use `ffprobe` and a complete FFmpeg decode with errors treated as failures. Both clips were H.264, 1080 × 1920, 30 fps, 450 frames and 15 seconds. Inspect samples near the beginning, product transitions and closing message, including frames 289, 311, 351, 370 and 448. The samples distinguish the longer closing from the original. They do not establish frame-perfect timing or audience preference. The assistant reported a brief background hold in the revision. No independent motion-quality score was assigned.
- The image sources were [banana bread by Billatq](https://commons.wikimedia.org/wiki/File:Bananabread.jpg), [chocolate brownie by Kumano3](https://commons.wikimedia.org/wiki/File:Chocolate_brownie.jpg) and [cinnamon roll by NefariousOpus](https://commons.wikimedia.org/wiki/File:Cinnamon_Roll_003.jpg). Only observations and digests are recorded here.

| Local test artifact | SHA-256 |
|---|---|
| Price list | `61929166783dc066ba79d666ac7a6545de1e5b3e261306af1713bcc8e2c43be0` |
| Initial PDF | `2606d44aa9a19a66bc8983f32fc65b1fd864a3b481130042b3a7e77257526e7b` |
| Revised PDF | `c3c4e71a53243f48b6454c4acaa50ca0ea7aa8d5f762ab866f468e8ab0a27c49` |
| Initial video | `67a384c5103e2d02c44a81d0122c037af6b5f8ad974f7c5c27ba227bec26c4dd` |
| Revised video | `87788f2dca2516bae53548dbe6da36a40e3d8084960a078b4d11b0a3c5356541` |

## Two further xopc profiles

Use the [pinned xopc CLI and container setup](offline-checks.md) with version 0.0.598, a fresh dependency install with lifecycle scripts disabled, a nonprivileged user and no account, existing profile or configured model. The preparation lockfile SHA-256 was `d35adcfa2c008d4ec2760b18da15b3eee92dde164e9a289fdfe5080c590d7a4d`. Ask for the same first reminder. Inspect the response, exit status and visible provider and model lists.

| Profile | Network observation | CLI outcome |
|---|---|---|
| Network disabled | Public registry name resolution was unavailable. | No answer. The cloud model catalog was unavailable. Exit status 0, no providers or models. |
| Container bridge | The public package registry returned HTTP 200. This cannot establish connectivity to xopc’s catalog. | Same catalog error, status 0 and empty lists. |

Both listed `xopc-cloud/auto` as the default. These are two additional profiles, separate from the two earlier offline profiles. There was no desktop sign-in, Ada evaluation or phone trial. An existing Claude account and a fresh xopc CLI are unequal starting points. A fair usability comparison still needs equivalent access and actual participants.

## What to carry into implementation

1. At T05, inspect the saved page even when the assistant describes it correctly. Treat a zero process exit code as insufficient evidence.
2. At T08, verify inference from an installed build with no account or network. Record a missing catalog or model explicitly.
3. At T15a, remove the best tool, offer multiple candidates and require a genuine new installation plus a checked revision. This trial demonstrates neither arbitrary discovery nor installation.
4. At T11 and T21, observe real use when participants and devices exist. Keep the [human record](first-use-record.csv) empty until then.
