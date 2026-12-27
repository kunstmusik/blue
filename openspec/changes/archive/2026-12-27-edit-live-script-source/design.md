## Electron UI reference

Compare `packages/blue-app/src/renderer/components/workbench/panels/blue-live/LiveSpaceTab.tsx` at `1b733fb30`. Electron opens supported sound object editors through Live Space. GPUI reuses its Live Space inspector and presents only the source for the two added families. Compare the Live Space selection and editor area, distinguishing controls outside this slice. Record matched capture conditions and unverified differences.

## Design

A stable Blue Live cell owns one draft. Use a new typed source-only operation and one inverse while keeping the original GenericScore operation contract. Preserve identifiers, whitespace, Python On Load and project permissions. Draft updates invoke no interpreter.

## Constitution and license review

Original implementation and tests reuse the existing desktop and portable licenses and dependencies. No new runtime, build, packaging or Node dependencies.

## Phase 259e review

Open a disabled Python cell with a comment in the first slot. At 1200 × 768 and 100%, both apps show the draft below the grid. At 900 × 650 and 120%, the audio status wraps. In the initial GPUI view the lower edges of Apply and Close are clipped by the Live Space viewport. Let the source editor yield space down to a minimum based on its content, then keep the existing scrolling behavior. Electron has different editor commands. Retain explicit project draft handling.

The Electron capture used the local reference build. All 1,436 tracked files under the app source directory matched ecbd0b403. The executable lacks commit metadata. GPUI used e624d14dc plus the Phase 258f changes and temporary display instrumentation. Repeat the comparison on the updated code at both sizes. These measures cover macOS at 2×. Physical input, other platforms and zoom extremes remain open. No new dependencies, assets, helpers or services.
