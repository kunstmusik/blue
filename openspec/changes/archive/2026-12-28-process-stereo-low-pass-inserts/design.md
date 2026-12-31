## Context

Electron packages/blue-app/src/main/live-mixer-playback.integration.test.ts around line 1612 verifies that a valid stock stereo filter still waits for replay without cold preparation. Use its two-lane definition for comparison and different cutoffs to detect swapped lanes.

## Decisions

Admit a closed pair of direct butterlp calls on an ordinary ordered, unpanned stereo Score with independently verified routing and the original clock. Validate both literals strictly below Nyquist before publishing. Generate from the typed cutoffs and fixed lane names. Do not introduce text substitution or a separate slot pool. Use the existing order, owner, admission, retirement, correction and failure rules. A move carries the processor. Undoing a removal starts a fresh one. Keep Subchannel order and Master last.

## Risks and verification

Compare a held stereo capture to independent per-lane recurrences across the adoption boundary. Include different cutoffs, invalid or stale inputs, moves and history. Check the authored CSD separately from live admission. Keep shared playback, arbitrary DSP, saved startup qualification and replacement of a running definition outside the change. Roll back by withdrawing this program from live admission.

## UI scope

No visible change. The same Mixer menus, history, status and keyboard actions are used.

## Constitution and license review

Original implementation, test and documentation in existing licensed scopes. Electron is the behavioral reference. No imported code, runtime service, platform API, license, package or Node dependency change.
