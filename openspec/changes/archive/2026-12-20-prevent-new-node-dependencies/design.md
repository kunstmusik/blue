## Context

At `c3574234d`, `rust/libraries/helper.ts` dispatches both library and Blue Share operations. The bundle in `rust/libraries/build.mjs` uses Electron sources. Counting processes alone misses new services behind the same entry point.

## Goals / Non-Goals

Keep future desktop work independent of Node while retaining the current compatibility paths. Replacing the helper and automating dependency checks are separate changes.

## Decisions

Use the root policy and scoped instructions at implementation time. Include the dependency assessment in the existing design and review fields so older changes remain valid. Review the caller, helper operations and distributed files. Existing callers can use the shared library API. New services belong in native Rust.

## Risks / Trade-offs

A blanket JavaScript ban would interfere with authored scripts and live WASM comparisons. Follow the production dependency from the desktop feature to its host and distinguish reference tooling. Any exception needs explicit project-owner approval, rationale, scope and a removal plan before implementation.

## UI scope

No visible change. Only contributor instructions and the development contract change.

## Constitution and license review

Checked Principles I, IV and VI. Host execution stays outside the portable model and GPUI grants are unchanged. Original documentation within the existing GPL-3.0-or-later scope adds no dependencies, distributed material, inventory changes or notice obligations. No runtime, build or packaging dependency changes.
