## Context

The live console prompt sits above its command. MIDI selectors shrink around their labels. Disabled repeat units disappear, the SoundFont hint clips and history buttons use Kit gray.

## Decisions

Use the zero vertical padding textarea size to align live commands with the existing transcript. Let Kit place dropdown carets inside a stretched trigger. Preserve read-only and disabled input gates. Retain the existing semantic list background, dock identity and local tabs, virtual keyboard emergency stop in detached frames and Mixer scrolling when space is limited. The bottom Mixer preview originally reused the 245-unit generic size, smaller than even an unpanned strip. Allow 480 logical units for the first preview, including its header, toolbar, strip and ordinary pan and peak controls. Preserve explicit preview sizes, shared dock height, and the existing 80% viewport cap.

## Electron UI reference

At 9e26a0e7e compare packages/blue-app/src/renderer/components/workbench/panels/repl-console/ReplConsolePanel.tsx, midi-input/MidiInputProcessorForm.tsx and tools/SoundFontViewerPanel.tsx. Keep Body label sizes, chevrons at the trailing edge and themed borders. Favor a visible hint over a single clipped line at constrained widths. Matched screenshot review at 1200×768 and 900×650 remains open.

## Constitution and license review

Original changes to GPL-3.0-or-later desktop code. Use existing Kit controls and assets with unchanged licensing and notices. Electron is a behavioral and visual reference only. No new host responsibilities, Node requirements or changes to project data.
