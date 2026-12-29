## Why

Remember MIDI import grouping.

## What Changes

Electron derives MIDI grouping from Project Defaults. Compare the MIDI settings and import captures at equivalent zoom and constrained widths. GPUI keeps a separate MIDI import default because the GPUI importer already has an editable destination group for each import. Persist the default only through Program Settings Apply. Capture the chosen default when opening the import.

## Capabilities

- `desktop-workbench`. Remember MIDI import grouping.
