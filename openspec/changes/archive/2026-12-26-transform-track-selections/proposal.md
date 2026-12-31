## Why

A composer can select an AudioClip beside a SoundObject on a Track, but the arrangement menu only resolves SoundObjects. Even a selection of just Track SoundObjects uses the Score canvas rules for Reverse and Align Center. With unequal lengths these put the objects at different beats from Electron.

## What Changes

- Support Shift, Follow the Leader, Reverse and three alignments on Track entries through the existing typed selection edit. Use the Track span for both clips and placements. Keep Score geometry distinct.
- Expose the commands from selected Track entries. Reject unsupported combinations as a whole. Preserve ordering, clip boundaries, selection, authored units and reversible project history.
- Keep replacement, export, grouping and objective measurement eligibility separate.

## Capabilities

### Modified Capabilities

- `project-editing` — Transform a Track selection using occupied intervals.
- `desktop-workbench` — Invoke the same arrangement commands from a selected clip or SoundObject.

## Impact

Changes affect blue-data, its native and WASM consumers, GPUI timeline actions and comparison tests. Existing transform commands gain Track clip targets and Track-specific results. Project XML and execution permissions stay compatible.
