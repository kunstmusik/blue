## Scope and ownership

Extend apps/blue/src/workbench/files_test.rs around ProjectFile in apps/blue/src/project/file.rs.

Use disposable files and deterministic barriers around staging and publication. Preserve the final disk conflict comparison and commit-before-conflict semantics. Distinguish pending text from committed unsaved changes. Use independent windows or a controlled external writer if duplicate opens are prevented.

## Electron UI reference

At 8e9a90310 inspect packages/blue-app/src/main/application-menu.ts. Start from the Phase 178 visual audit. Its captures establish panel layout, leaving these interactions unverified. Before changes capture the running Electron states in tasks.md in a disposable profile. Use dark mode on macOS at 2×, 1200×768 at 100% and 900×650 at 120%. Record actual viewport, platform, control order, icon, size, typography, focus, disabled state and differences against DESIGN.md and docs/typography.md.

Capture dirty title, conflict prompt, draft after cancellation and clean title after recovery. Document any missing conflict UI in Electron.

## Running Electron baseline before implementation

On macOS at 4d01b6841, opened an isolated copy of `rust/fixtures/sine.blue` named shared.blue. Used a disposable application profile per size (the native home directory remained unchanged despite setting HOME) with audio muted and engine paths unavailable. From Window → Editors → Global Score, inserted `i1 0 1 660`, cancelled File → Save as..., changed the author to Other on disk, invoked File → Save, then used File → Save as... to write recovered.blue. The native Save As picker was stubbed for cancellation and destination selection. This does not verify native picker appearance.

Electron showed `Blue - shared.blue - [modified]` before and after cancellation. CodeMirror kept focus and the score text. **Save overwrote the competing bytes without a conflict prompt** and restored `Blue - shared.blue`. The recovered file contained the local text and the title became `Blue - recovered.blue`. See `application-menu.ts` and `main.ts` in `packages/blue-app/src/main` for Save, saveCurrentProject, writeProjectToDisk and doSave. GPUI should keep its stronger comparison and Save As recovery. That comparison still cannot exclude a write between the read and rename.

Dark mode, 2× display. At 1200×768 and 100%, the measured viewport was 1200×768 CSS pixels. At 900×650 and 120%, it was 750×541 CSS pixels with a device pixel ratio of 2.4. The transport's position and selection readouts moved above the icon row at the smaller size. Both sizes showed Score, Project Properties and the active Global Score tab above a focused line-numbered editor in 13px SFMono-Regular with 18.2px line height. The Play triangle and other transport controls preceded the dim Stop square. Save and Save as... were enabled. A lower-right checkmark confirmed success. Native titles were recorded separately from the renderer images. No GPUI styling changes are planned.

The reference captures cover dirty text, cancellation, competing Save and recovery. The two dirty-window Quit sequence is a separate GPUI check. The original prompt offered Cancel or Discard. The current coordinator offers Save, Don’t Save and Cancel. The recovery check cancels before an explicit Save.

## Constitution and license review

Original GPL-3.0-or-later verification within Blue. Preserve fixture provenance and existing notices under LICENSING.md. No new runtime, build or packaging dependencies, native integration, Node requirement, bundled assets or helper operations. Preserve Principle IV. Hosts own grants and execution, GPUI Project Play uses a committed snapshot and its private qualified server. Keep standalone execution separate.
