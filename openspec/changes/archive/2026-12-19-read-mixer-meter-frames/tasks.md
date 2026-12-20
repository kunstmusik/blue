# Phase 64 tasks

## 1. Native one-shot acquisition

- [x] 1.1 Document the optional per-pass contract in `native/blue-engine/README.md` and add failing conformance tests for counts, lengths, version, full-scale units, unavailable support, invalid keys, truncation and sequence boundaries. Keep default invocation and server clients compatible.
- [x] 1.2 Implement the opt-in path in `native/blue-engine/src/main.cpp` and `src/csound/CsoundRuntimeServices.cpp` with preallocated handoff and native tests. Verify meter sampling after completed blocks, a single burst between progress reports, lost capability, full/stalled receiver, early close, clean teardown, progress monotonicity and Csound errors.
- [x] 1.3 Test native endpoint and reader lifetimes on supported platforms with bounded shutdown. Verify that another process retaining an endpoint cannot hang stop. Report any platform not exercised and preserve unmetered operation.

## 2. Player ownership and proof

- [x] 2.1 Carry the Phase 63 compile map alongside the exact playback snapshot through `apps/blue-gpui/src/project/session.rs` and the workbench playback path. Verify matching project revision, no duplicate host requests, ignored stale compile completions and no meter request on raw CSD, missing legacy enablement, a disabled mixer or a disabled preference. Check stale host and Java completions.
- [x] 2.2 Integrate `apps/blue-gpui/src/engine.rs` and `engine/output.rs`. Use deterministic frame tests for out-of-order sequence, unknown keys, wrong lane count, nonfinite data, bounded storage and replacement during load, loop, stop, child error and parent close. Check playback without meter support and document compatibility.
- [x] 2.3 Run a real one-shot engine integration with a known stereo signal, muted return, loop and silence, writing to temporary files. Exercise full scale 1, non-unit and omitted at half, full and over scale. Include colliding long meter prefixes and reversed dependencies. Assert normalized RMS, peaks, channel attribution, ordinary audio equivalence, progress, status, diagnostics, reader release and absence of surviving children. Keep synthetic lifecycle tests separate from signal evidence.

## Delivery

- [x] 3.1 Checks — Run `pnpm rust:ui:test`, the locked format, build and Clippy checks with and without zoom-probe, the focused offline engine checks, `pnpm --filter @blue/engine-native test`, `pnpm --filter @blue/engine-native test:integration`, `pnpm test`, `pnpm lint`, `pnpm spec:check` and `git diff --check`.
- [x] 3.2 Licensing — Verify sources, scope and notices against the design. Recheck affected inventories and packaged notices if dependencies or bundled content change.
- [x] 3.3 Review — Independently review the integrated work against the scenarios, including failure and cancellation. Resolve findings and repeat affected checks before closing.
- [x] 3.4 Evidence — Record results, references, differences and unresolved checks in `openspec/specs/desktop-workbench/evidence.md`. Update the roadmap after verification.
