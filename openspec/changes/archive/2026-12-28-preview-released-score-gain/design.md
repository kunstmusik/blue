## Context

Electron checks automation ownership before returning to manual values. Rust keeps the amount and mode ports of each inserted automated gain private, even after the user removes the line.

## Decisions

Use the current opaque inserted control receipt, never a general numeric alias. Require a released amount, matching processor, active native pass and valid finite value. Serialize through the existing worker. Record the override separately from the confirmed amount and revision. A proven commit consumes the override without first restoring the initial level. An equal committed amount must still displace a different preview. Clear or restore before an unrelated adoption can invalidate its receipt. On definitive refusal restore the confirmed level. Retire uncertain authority if restoration cannot be confirmed.

## Risks and verification

Verify a matching and a changed commit, cancellation, failed restore, stale owner and reassignment using scripted peer messages and a guarded stereo capture. Compare both channels during transitions. Exclude unrelated processor families and shared sessions. Roll back by disabling transient delivery while retaining committed edits.

## UI scope

No visible change. Existing control, styling and gesture.

## Constitution and license review

Original Rust under existing package licenses. No new assets, dependency, platform privilege, Node service or third-party code.
