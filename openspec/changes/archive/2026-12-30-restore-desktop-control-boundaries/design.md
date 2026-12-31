## Context

Local controls use divider colors for interactive outlines, which fall below the 3:1 floor. Some radii and the Score drop target ignore zoom.

## Decisions

Use the shared control edge for custom outlines that cannot rely on Kit. Keep inactive Score actions quiet as a group. Their named glyphs identify them independently. Verify edge luminance against the real control surfaces. Keep fixed hairlines and authored swatches independent of app zoom.

## Electron UI reference

Electron reference at 9e26a0e7e in packages/blue-app/src/renderer/styles/index.css and packages/blue-app/src/renderer/components/workbench/panels/ScorePanel.tsx. Honor the shared contrast guide over faint Electron outlines. Preserve geometry where zoom already applies. The owner screenshot audit compared 1200×768 at 100% with 900×650 at 120%.

## Constitution and license review

Original changes to GPL-3.0-or-later desktop code. Use existing Kit controls and assets with unchanged licensing and notices. Electron is a behavioral and visual reference only. No new host responsibilities, Node requirements or changes to project data.
