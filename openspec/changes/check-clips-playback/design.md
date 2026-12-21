## Electron UI reference

Compare `packages/blue-app/src/renderer/components/workbench/panels/ClipsPanel.tsx` at `1b733fb30`. Electron assesses the selected cell or occupied scene while standalone, then writes Project Messages. The GPUI action reports the compatibility of the native shared launcher in Output. It probes no project scripts and starts no player. Diagnostic scope matches the selected target while launcher capabilities remain explicitly narrower. Record matched capture conditions and unverified differences.

## Design

Use the existing native launcher’s eligibility checks on the requested bins only. Captured document, revision, frame and panel selection guard asynchronous publication. Targeted checks do not reserve or prepare a native performer. Unsupported media and scheduled graphs retain concrete diagnostics.

## Constitution and license review

Original implementation and tests reuse the existing desktop and portable licenses and dependencies. No new runtime, build, packaging or Node dependencies.
