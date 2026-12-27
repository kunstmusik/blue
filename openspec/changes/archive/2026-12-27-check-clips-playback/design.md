## Electron UI reference

Compare `packages/blue-app/src/renderer/components/workbench/panels/ClipsPanel.tsx` at `1b733fb30`. Electron assesses the selected cell or occupied scene while standalone, then writes Project Messages. The GPUI action reports the compatibility of the native shared launcher in Output. It probes no project scripts and starts no player. Diagnostic scope matches the selected target while launcher capabilities remain explicitly narrower. Record matched capture conditions and unverified differences.

## Design

Use the existing native launcher’s eligibility checks on the requested bins only. Captured document, revision, frame and panel selection guard asynchronous publication. Targeted checks do not reserve or prepare a native performer. Unsupported media and scheduled graphs retain concrete diagnostics.

## Constitution and license review

Original implementation and tests reuse the existing desktop and portable licenses and dependencies. No new runtime, build, packaging or Node dependencies.

## Phase 258h review

Open the first Phrase in Music on the first Same scene from rust/fixtures/clip-source-piano-roll.blue. At 1200 × 768 and 100%, both apps place the grid directly under the launch options. At 900 × 650 and 120%, Score wraps. The Electron fallback result has separate short lines. Before this fix the GPUI result ran beyond the viewport and the lower edge of Score was clipped when Output opened. Keep the native idle action and Output route, make its scope visible on separate lines and reserve room for the toolbar and grid.

The Electron capture used the local reference build. All 1,436 tracked files under the app source directory matched ecbd0b403. The executable lacks commit metadata. GPUI used e624d14dc plus the Phase 258f changes and temporary display instrumentation. Repeat the comparison on the updated code at both sizes. These measures cover macOS at 2×. Physical input, other platforms and zoom extremes remain open. No new dependencies, assets, helpers or services.
