## Context

Electron packages/blue-app/src/main/engine-bridge.ts updates automation for dynamic owners on its project clock. Rust's ordinary Score uses seconds and a private channel per installed processor. The host contract in update-inserted-gain-curve is the prerequisite. This path must never supply a private channel name through the general automation API.

## Decisions

Require a settled inserted owner on the same running Score, the same automation identity and a single eligible continuous lane. A Score layer can display the same enabled lane without changing the sound. Use a typed queue request and the serial worker to check current ownership again before writing. Only acknowledgement can advance the confirmed curve. Match future gates and placement against the acknowledged state. Keep other grouped writes atomic and preserve manual preview, refusal and epoch guards. Keep project history independent of rejection. Reconcile Undo to the sounding value without replaying a refused write.

## Risks and verification

Challenge pending paste, stale worker replies, withdrawal and replacement, lost acknowledgement, grouped automation, unrelated changes, gate reopening and Undo. Exercise typed desktop point edits and measure stereo output separately from the lower-level host and any physical tests. Do not infer pointer coverage from typed edits. Keep release to manual, broader clocks and incompatible topology separate. Roll back by deferring these edits to the next Play.

## UI scope

No visible change. Reuse current Score automation edits, history, and existing playback status.

## Constitution and license review

Original Rust work and existing Blue fixtures in the GPL desktop scope. No new dependency, third-party code, permission, Node service or packaging change.
