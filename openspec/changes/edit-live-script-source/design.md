## Electron UI reference

Compare `packages/blue-app/src/renderer/components/workbench/panels/blue-live/LiveSpaceTab.tsx` at `1b733fb30`. Electron opens supported sound object editors through Live Space. GPUI reuses its Live Space inspector and presents only the source for the two added families. Compare the Live Space selection and editor area, distinguishing controls outside this slice. Record matched capture conditions and unverified differences.

## Design

A stable Blue Live cell owns one draft. Use a new typed source-only operation and one inverse while keeping the original GenericScore operation contract. Preserve identifiers, whitespace, Python On Load and project permissions. Draft updates invoke no interpreter.

## Constitution and license review

Original implementation and tests reuse the existing desktop and portable licenses and dependencies. No new runtime, build, packaging or Node dependencies.
