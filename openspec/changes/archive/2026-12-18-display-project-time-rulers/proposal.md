## Why

The playbar follows the project's time formats, while the score only shows a fitted beat scale. Composers need to see the same time coordinates on the timeline when locating a cue or comparing measures with elapsed time.

## What Changes

- Draw the project's primary and optional secondary time rulers, following Electron's tick positions, units, colors and sizing.
- Align both with score objects and range editing at the project's initial magnification, retaining bounded layout for extreme scores and independent local zoom.
- Keep the primary ruler as the range editor and keep nested PolyObjects in local beats.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `desktop-workbench` specifies how project rulers display time and accept range gestures.

## Impact

The GPUI score view reads new Rust timing accessors. Project range snapping uses the same measure and frame positions as the ruler. No new dependencies, XML rules, document edits, engine or permission changes. Ruler configuration, marker editing and snap controls are separate work.
