## Electron UI reference

Compare `packages/blue-app/src/renderer/components/libraries/editors/InstrumentLibraryEditor.tsx` and `packages/blue-app/src/renderer/components/instruments/blue-x7-editor.tsx` at `bacd7e5cc`. This slice reuses the existing detached Library Item name and comments fields. Capture or inspect the reference tab and the standard detached field layout. The library item label stays independent of the voice name.

## Design

Use existing resource field validation and the revision-checked library draft. The whole detached resource stays in its SQLite item, independent of project history or same-name resources. A full voice interface and embedded UDO editing need their own detached control owners.

## Constitution and license review

Original code and tests in the existing desktop and portable scopes. No new dependencies, production Node use or bundled assets.
