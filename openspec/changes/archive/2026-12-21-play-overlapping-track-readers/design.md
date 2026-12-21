## Context

Overlapping Track recordings need independent playback cursors, confirmed publication and lifetime ownership.

## Goals / Non-Goals

Install each prepared recording with an exact acknowledgement and run qualified events on independent readers. Verify real output, identity, playback replacement between runs, failures, resource retirement and teardown.

## UI scope

No visible change. Only internal behavior and its verification change. Keep the existing desktop presentation.

## Decisions

Use the existing native shared Track media contract and observe receipts before publishing. Preserve explicit fallback for unsupported profiles and avoid retrying uncertain commands.

## Risks / Trade-offs

Concurrent audio — When two verified events overlap in one eligible pass, each contributes its intended signal.

Teardown — When a pass ends or is cancelled, media stays alive until the owning reader is retired and the process reaped.

Replay — When a recording is replaced between plays, fresh preparation uses the new recording.

## Constitution and license review

Original work in the existing GPL-3.0-or-later scope. No new runtime, build or packaging dependencies, helper operations, Node launches or assets. Existing notices apply.
