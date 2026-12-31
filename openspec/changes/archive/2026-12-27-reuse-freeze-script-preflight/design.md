## Context

At 4ad8078f7, apps/blue-gpui/src/workbench/freeze.rs makes two full isolated snapshots per target before starting its worker. One failure path replaces accumulated needs and the other adds stored scripts. Neither should authorize an unvalidated render.

## Decisions

Workbench checks the originating frame, selection, document and revision before computing the required script kinds from isolated disk renders. It drops each isolated document immediately. Unfreeze contributes nothing. A failed target aborts the batch through the existing alert path. Use the same union for the permission gate and for recording which resolved host grants the job exercises.

The union lives only on the current stack. A prompt continuation enters Freeze again with the original request and repeats the scope checks. The job takes its snapshot after the gate so newly available helpers are included. Existing grant withdrawal, cancellation and publication checks continue to apply. The worker still isolates each target for rendering. Retaining all isolated documents would increase peak memory.

## Verification boundaries

The missing-helper fixture checks the grant recorded on a retained job and delivery of its cancellation signal. Its worker can already have failed. A separate test supplies a verified PCM16 stage and a successful worker result with the Java permission slot set. It revokes the permission before dispatch and checks disposal before the publication callback. Neither test runs Java or proves interruption of a live render. A competing edit prevents the pending Freeze request from starting work. The project-wide Allow Once decision remains a separate permission.

## UI scope

No visible change. Existing Score commands, permission dialogs, progress and error surfaces remain in place.

## Constitution and license review

Original GPL-3.0-or-later GPUI code and tests. No new runtime, build or packaging dependencies, Node services, assets, license obligations or platform integrations. The design preserves explicit host grants, history ownership and atomic publication.
