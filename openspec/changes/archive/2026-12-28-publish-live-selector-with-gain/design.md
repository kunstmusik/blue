## Context

Electron packages/blue-app/src/main/live-mixer-playback.integration.test.ts near line 2871 compares a selector and a gain. Phase 309a tests direct native semantics. This change joins the Rust layers to that behavior. File names are compared by value only.

## Decisions

Use an ordinary unpanned stereo Score and a single independent Master Pre processor. Accept the exact four-line comparison with one manual 0–1 gain knob and enabled selector. Initially qualify only old.wav and new.wav. The knob differs from Electron's slider to use the existing proved Rust binding. Verify parameter ownership and each widget incarnation. Keep stable identity apart from values. Require independent startup and current private port names. Generate a fixed program from typed inputs without interpolating authored code or paths.

The host validates the complete batch, binds logical controls to the confirmed installation, and uses the same fence through preparation, writes and publication. A stale or refused operation must not publish part of a revision. Unresolved delivery retains the existing stop and reconciliation rules. The desktop includes selector state in equality and recovery checks. Numeric preview cannot publish a pending selector.

## Risks and verification

Check isolated and combined changes, same-length labels, Undo and Redo, removal, malformed bindings, stale ownership, cancellation and recovery. Verify existing numeric paths. Compare authored XML and CSD separately from silent running audio. Additional owners, moves, bypass, automation, shared playback, arbitrary labels, media reads and native file selection gestures remain separate. Disable the qualification to roll back without altering saved XML.

## UI scope

No visible change. This uses existing BSB and Mixer controls. No new keys, layout or style. Engine and queue tests do not establish physical device or picker behavior.

## Constitution and license review

Original Rust changes within existing license scopes and a controlled fixture derived from Blue's existing Mixer study. No imported code, new dependency, OS service, packaging change or Node runtime. The string comparison grants no filesystem access.

## Saved projects and history

The existing definition editor appends its current definition on OK. Treat an exact unchanged definition as part of the qualified control edit. Publish selector changes through the whole routing path. Deny independent numeric writes and previews when either the compiled or current effect requires a string channel. A saved selector remains a literal until playback restarts. Electron's bare filename expansion fails Csound syntax checking. Only the closed comparison substitutes the corresponding quoted literal, verified in each profile.
