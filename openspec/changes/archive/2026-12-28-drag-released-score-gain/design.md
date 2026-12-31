## Context

Electron checks automation ownership before returning to manual values. Rust keeps the amount and mode ports of each inserted automated gain private, even after the user removes the line.

## Decisions

Coalesce intermediate positions by the active gesture identity. Reject automated, pending or unrelated targets. Preserve an eligible same-owner preview into its committed amount update. Restore on cancellation, no edit, competing revision or refusal. Reassignment and replacement must prevent stale callbacks from writing. Only the committed transaction enters project history. Use the existing notices for deferred changes and failures.

## Risks and verification

Verify a matching and a changed commit, cancellation, failed restore, stale owner and reassignment using deterministic queue checks and a guarded detached-knob interaction. Compare both channels during transitions. Exclude unrelated processor families and shared sessions. Roll back by disabling transient delivery while retaining committed edits.

## UI scope

No visible change. Existing control, styling and gesture.

## Constitution and license review

Original Rust under existing package licenses. No new assets, dependency, platform privilege, Node service or third-party code.
