## Electron UI reference

Compare `packages/blue-app/src/renderer/components/workbench/panels/MidiImportDialog.tsx` at `1b733fb30`.

The reference MIDI dialog puts stream fields and the Import and Cancel footer in one dark modal. Its grouping follows the Electron Project Defaults settings; there is no import-specific persisted choice to capture. The GPUI MIDI settings place the import choice after device preferences and keep Apply and Cancel.

## Design

Electron derives MIDI grouping from Project Defaults. Compare the MIDI settings and import captures at equivalent zoom and constrained widths. GPUI keeps a separate MIDI import default because the GPUI importer already has an editable destination group for each import. Persist the default only through Program Settings Apply. Capture the chosen default when opening the import.

## Constitution and license review

Existing source license and dependencies. No new assets, runtime, packaging or production Node requirements.
