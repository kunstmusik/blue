## Context

Matching panel counts cannot establish migration readiness.

## Goals / Non-Goals

Report the Electron inventory by workflow and dimension alongside individual project outcomes and platform qualification before considering release changes. Verify the report on current and malformed inventory inputs, reassess evidence gaps, rollback and the next parity milestones.

## UI scope

No visible change. Only internal behavior and its verification change. Keep the existing desktop presentation.

## Decisions

Keep assessment tooling in developer checks. Preserve existing full parity probes. Run only reviewed digest-pinned Java cases. Keep physical, simulated, generated and audible results distinct.

## Risks / Trade-offs

Partial evidence — When a workflow lacks an applicable verification, the assessment keeps the missing evidence visible.

Release decision — When a phase closes with open workflows, release defaults remain unchanged pending a separate decision.

## Constitution and license review

Original work in the existing GPL-3.0-or-later scope. No new runtime, build or packaging dependencies, helper operations, Node launches or assets. Existing notices apply.
