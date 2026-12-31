## Context

Aggregate counts conceal changed outcomes and different files under similar names.

## Goals / Non-Goals

Report individual load, canonical reload and disk and realtime generation results by path and original digest. Keep the existing manifest authoritative and never run project scripts during routine scans.

## UI scope

No visible change. Only internal behavior and its verification change. Keep the existing desktop presentation.

## Decisions

Preserve existing contracts outside this scope. Keep host I/O and lifecycle in the host and preserve cancellation and failure diagnostics.

## Risks / Trade-offs

Original identities — When an optional report is requested, the 134 original paths are tied to the 77 distinct digests and live comparisons preserve the individual results.

Changed outcome — When two original results differ despite unchanged aggregate counts, the manifest check diagnoses the affected entries.

## Constitution and license review

Original work in the existing GPL-3.0-or-later scope. No new runtime, build or packaging dependencies, helper operations, Node launches or assets. Existing notices apply.
