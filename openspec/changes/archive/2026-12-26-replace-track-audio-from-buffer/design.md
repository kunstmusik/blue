## Context

Phase 252d follows Track geometry editing. The shared clipboard already serializes detached clips and the Track controls already capture document revision and clipboard generation.

## Electron UI reference

At 22163e82d, packages/blue-app/src/renderer/components/workbench/panels/score/layer-groups/TrackLayerGroupCanvas.tsx lines 945–1004 and 2651–2658 show Replace with SoundObject in Buffer before arrangement, using editor-context-menu__item and one clipboard entry. packages/blue-app/src/shared/project-editor/patch-score.ts lines 653–713 override the start, keep excerpt duration, apply target duration to plain audio and append only accepted types. GPUI will use the existing text-only Body 13/16 popup item and keyboard/focus policy. Hide incompatible actions as for SoundObject replacement. Preserve Track interleaving instead of removing then appending. Reject cross-kind and mixed selections until independent conversion safety is proved. Comparison owner captured replaceRef/replace.blue on macOS at 1200 × 768 and 750 × 541, 2× display, effective 2× and 2.4×. The donor menu shows Fit to Beats, disabled replacement, Follow the Leader, Reverse, Align, Shift, objective duration, Cut, Copy, Copy to Clips, Remove, color actions and Export. After Copy, replacement enables on the target. Initial bars at x=100 (width 100) and 500 (width 300) become a single visible first bar. Saved Electron XML from both sizes retains the donor plus an independently named copy of the donor at 2.5 seconds with duration 1.5 seconds. A visual gap is not proof of serialized loss. GPUI must preserve both slots and reject an invalid edit atomically. Use rust/fixtures/mixer-track-audio-interleaved.blue, copy the first mono clip, right-click the second, normal and constrained dark windows. Before and after XML and the menu remain the comparison targets. A narrower GPUI label specifies AudioClip for this command.

## Goals / Non-Goals

Replace detached audio placements without granting media access or reading files. Retain donor source, processing and excerpt bounds. Preserve exact destination timing units for plain audio. Cross-kind conversion and Clips slot replacement remain separate.

## Decisions

Parse the donor once as a typed clip after checking the clipboard expansion budget. Resolve the whole selection, validate placement against project playback timing and stored media metadata and allocate fresh keys before swapping any entry. Retain detached prior keys and clip data at the same slots for linear history. Check final document budgets with rollback before publication. Use the existing project clipboard boundary and guard stale menu actions again at dispatch. Do not save, relink, grant access or schedule playback independently.

## Risks / Trade-offs

Missing recordings cannot prove physical source length. Reject known overruns and keep ordinary missing-media policy. Complete excerpts can change the occupied length. Preserve explicit source bounds in preference to stretching them.

## Constitution and license review

Original Rust, tests and declarations within existing GPL-3.0-or-later scope. Electron supplies behavioral references only. No new runtime, build or packaging dependencies, Node requirements, helper responsibilities, host services, assets or notices. Rechecked portable ownership, typed history, explicit XML and permissions after design.

## Destination timing, ownership and failure

The desktop checks the current document against the donor document, the menu and clipboard generations, revision, selection and individual audio inspector. A plain clip can be individually inspected while the structural selection stays empty. The portable and JS edit imports detached XML and accepts no filesystem grants. It validates destination keys against its patch document. The XML string alone has no originating document claim.

Check the positive occupied interval and representable end of each destination and candidate. A plain donor inherits the authored duration only if the resolved interval is identical. Reject changing playback span under a Global Score tempo map, including a one-second original excerpt spanning two beats at 120 BPM where a plain second would occupy one. An excerpt donor keeps its exact source bounds. Swap validated leaf identities in the same parent slot to avoid renumbering neighboring keys on large fan-out.
