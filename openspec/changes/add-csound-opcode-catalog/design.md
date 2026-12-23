## Context

Electron reads the catalog from `@kunstmusik/codemirror-lang-csound` 1.0.4, an MIT package. The package states that the catalog is generated from the Csound manual and from the signatures that `csound -z1` prints. The manual has its own license, and the MIT notice of the package does not settle the terms of text taken from the manual.

## Decisions

### Names, categories and page names only

The proposed file holds the opcode name, category and manual page name. It leaves out descriptions, syntax lines and examples, which are manual text. The Opcodes menu therefore inserts the opcode name, while Electron inserts a syntax line. The source revision, terms and notices of the file must be recorded before it is added.

An alternative is to ask the installed Csound for its opcode list. That needs no data file, but the list has no categories or manual pages and adds an engine request.

### Open Manual

The address is the manual root `https://csound.com/manual` and a page name from the catalog. Editor text cannot form an address. The entry is disabled when the caret is not on a known opcode. Electron's setting for another manual root is included.

## Electron UI reference

- Source: `packages/blue-app/src/renderer/components/workbench/panels/editors/csound-opcode-menu.ts`
- Revision: `fff17d9bf`
- Capture baseline: the context menu with the Opcodes submenu open, in the dark theme at 100% zoom.

## Testing

- Lookup, disabled states, manual address, insertion and undo.
- The catalog file matches its recorded source and contains no other fields.

## Constitution and license review

- Principle VI blocks the file until its source and terms are recorded and approved.
- No dependency or C++ source changes.
