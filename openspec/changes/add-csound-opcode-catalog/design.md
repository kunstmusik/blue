## Context

Electron reads a fixed catalog from `@kunstmusik/codemirror-lang-csound` 1.0.4. Its build script merges the Csound manual's page metadata and syntax lines with the signatures that `csound -z1` prints. The application never asks Csound for opcodes. Java Blue also shipped a fixed `opcodes.xml` generated from the manual.

`csound -z1` takes 0.044 s here and prints 1,633 distinct names. It gives names and argument types but no categories or manual pages. Blue Engine already loads `csoundNewOpcodeList` and `csoundDisposeOpcodeList`, which return the same data.

## Decisions

### Ask the installed Csound

`blue-engine --probe-csound --json --opcodes` adds an `opcodes` array to the probe report. Each item holds the name, output types, input types and deprecated flag. The engine creates one Csound instance, loads Csound's plugins, copies the list, disposes the list and destroys the instance. It starts no performance and opens no device. Csound loads plugins only when something needs them, so a list taken from a new instance misses plugin opcodes. The full list has 1,841 names, including deprecated ones that `csound -z1` hides. The capability `csound-opcodes-v1` is reported when both library functions are available. The existing probe output without `--opcodes` stays the same.

Rust checks the capability first through the ordinary probe, because an older engine rejects the new option. The report has its own size limit. Blue uses the engine and library paths from Program Settings, the same as the runtime check.

Running `csound -z1` directly was rejected. Blue would need to find a command line program that may be absent or belong to another Csound.

### Scan once, away from the interface

The scan starts when a Csound editor first receives focus. It runs on a background worker with a time limit. The result is kept for the application until the engine or library path changes. A result from an earlier path is discarded. A menu never waits for the scan.

### Names, categories and page names only

The bundled table holds the opcode name, category and manual page name from the page metadata of the Csound manual. The manual is under the GNU Free Documentation License. The table leaves out descriptions, syntax lines and examples, and argument types come from the running Csound. These fields are factual identifiers. The notice credits the manual and records its revision and terms. The table is not copied from the Electron package or from `opcodes.xml`.

- Source: `https://github.com/csound/manual`, commit `6f17ce4f9255f0f574f27d5b0ac361d0e3875318`, `docs/opcodes/*.md`
- Destination: `apps/blue-gpui/assets/`
- Regeneration: an opt-in Rust test reads a manual checkout and compares or writes the table. It adds no Node script.

### Menu

- The scan decides which opcodes appear. The table decides the group. Names missing from the table appear under Other.
- Until a scan succeeds, or when it fails, the menu shows the names in the table and inserts the name alone.
- Groups follow the category path and sort alphabetically, as in Electron.
- Deprecated opcodes stay when the manual documents them and the table therefore has them, such as `outs`. A deprecated name is left out when a current name differs from it only in case or `_`, such as `ATSadd` beside `atsadd`. Other deprecated names and names that are not valid Csound identifiers are left out.
- An opcode with one form inserts it directly. An opcode with several forms opens a submenu of its forms.
- A form is written as output types, name and input types, separated by commas, such as `a oscili k, k, j, o`. Csound's own type codes are kept. Electron inserts a syntax line with argument names, which is manual text. A run of more than eight identical codes is written as `i, i, ...`, because opcodes such as `slider64` otherwise give rows with hundreds of codes.
- Other holds several hundred names, so more than 40 of them are split into submenus by first letter. Table groups stay flat, as in Electron.
- The fallback leaves out table names that are syntax or page titles, such as `if`, `sr` and `chn`.
- Opcodes appears in every editor that offers the Blue insertion menus. Electron omits it in the Global Score editor.

### Open Manual

The caret lookup ignores case, as in Electron. The address is the manual root and a page name from the table. Editor text cannot form an address. The setting defaults to `https://csound.com/manual` and follows Electron's rules: an absolute `https:` or `file:` address without credentials, query or fragment. An invalid address is refused with a reason. The setting is on a **General** page, as in Electron. Electron has no shortcut for Open Manual, so GPUI adds none. A `file:` address opens `opcodes/<page>/index.html`.

Blue opens the page in the system browser. Electron first asks the server whether the page exists. GPUI leaves this out, because the browser already reports a missing page and Blue would otherwise make its own network request.

## Failure handling

- Missing or older engine, missing Csound, a time-out, an oversized report or malformed output: the table is used. The editor and playback are unaffected.
- A failed scan is not repeated for each menu. It runs again when a path changes or the application restarts.

## Electron UI reference

- Source: `packages/blue-app/src/renderer/components/workbench/panels/editors/{csound-opcode-menu,csound-opcode-help}.ts` and `packages/blue-app/src/main/csound-manual-service.ts`
- Revision: `fff17d9bf`
- Capture baseline: the context menu with the Opcodes submenu open and the settings page with the manual address, in the dark theme at 100% zoom.

## Testing

- Engine: listing with a real Csound, unchanged ordinary probe, rejected option combinations and a library without the listing functions.
- Host: capability check, limits, malformed reports, older engine and cancellation.
- Desktop: grouping, Other, forms, fallback, stale scan, insertion, undo, read-only editors, lookup, disabled states and address validation.
- The table contains only its three fields and matches its recorded source.

## Constitution and license review

- Principle IV: Csound stays in the engine process. No script or audio runs.
- Principle VI: the source, revision, terms and notice of the table are recorded with the file. The owner's approval settles the design and does not change third-party terms.
- The C++ addition is limited to the probe listing. No dependency changes.
