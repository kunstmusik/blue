## Electron UI reference

Use revision `7c919c0a2` of `packages/blue-app/src/renderer/components/workbench/panels/score-object/editors/PianoRollEditor.tsx` and its `pianoroll` PitchHeader, TimeBar, PianoRollCanvas, NoteCanvasMouseListener and types. Before editing, open the first placement at beat 5 in a copy of `examples/soundObjects/pianoRoll.blue`. The macOS dark Electron capture uses a 1200 × 800 window, 2× display and 100% zoom. Select Notes, align the viewport on 8.00 and compare the GPUI result in the same state. The pitch label column is 72 logical pixels. The ruler is 20 high. Each beat takes 64 pixels, a row is 15 high, and the pitch below 8.00 is degree 12 of the previous octave. Preserve the alternating octave backgrounds, grey notes, selected note and label colors. Show useful roll information and omit unavailable actions.

## Ownership and behavior

The document owns note order, custom fields, template overrides and tuning. Reuse the opaque placed object key and bind the note index to the current document and revision. This change never sorts, inserts or removes notes. Validate coordinates before writing. Preserve finite signed offsets in line with Electron. Pitch moves use the local degree count and 16 octaves, or the 128 MIDI lanes. An opaque inverse can restore the previous coordinates exactly. Check native history, the JS facade and direct bindings. Compare XML, realtime and disk CSD before and after the move and canonical reload against the live TypeScript data model. Use the existing parameter ID normalization only.

ProjectEditor caches one roll projection for the inspected placement per revision. The bottom dock owns disposable selection, scroll and one captured preview. Use the same scaled geometry for painting and hit tests. Apply the pointer's snapped time delta to the authored start and move by pitch rows. A valid release over the grid may publish one typed command through Workbench. Release outside, Escape, focus or activation loss, stale authority, viewport or selection changes discard the preview. Invalidate pending playback on a committed change or history transition. Keep the asset and host boundary unchanged. Roll back the new operation and consumers together without converting saved files.

## Review decisions

Share the ordered placement walk and typed target resolution with object properties and the pattern grid. The editor binds a move to the current selection, placement and revision. Check the visible dock tree at publication since tab activity notifications may arrive later. Reserve scrollbar hit areas and reject the blank region below the last pitch. Draw a moving preview above stationary notes.

Keep the first ruler in local beats. Show the template and snap label as information. Short docks give the note grid priority. This change does not alter a roll's saved time display, scale, pixel dimensions, field definitions or template. For existing CSD profile parity, match the TypeScript PCH spelling on negative wraps and avoid platform-specific power rounding for exact integral periods.

## Constitution and license review

Original GPL-3.0-or-later changes in the existing Rust and desktop scopes. Electron and the TypeScript data model are behavioral references. Use the existing assets and dependencies and preserve notices. No new host access or migration.
