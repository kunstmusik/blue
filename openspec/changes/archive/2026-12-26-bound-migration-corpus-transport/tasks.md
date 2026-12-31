## Implementation

- [x] 1.1 Check the two waiting processes, the Rust example protocol and every native invocation in rust/parity/corpus.mjs.
- [x] 1.2 Isolate the process exchange in rust/parity/corpus-process.mjs. Exercise concurrent output, large UTF-8 input, silent replacement, early exit, missing executable, malformed output, bounds, timeout and safe diagnostics.

## Delivery

- [x] 2.1 Checks — Run the new test file, full native, Node and Chromium verification via `pnpm rust:verify`, the local issue 770 XML check, a second corpus run, scoped formatting and lint, `pnpm spec:check` and `git diff --check`.
- [x] 2.2 Licensing — Confirm repository code and built-ins only, with no new distribution or notice obligations.
- [x] 2.3 Review — Obtain independent adversarial review of failure settlement, unchanged coverage, Node requirements and helper responsibilities. Fix and recheck findings.
- [x] 2.4 Evidence — Record observations and limitations in `openspec/specs/project-xml/evidence.md` and run `pnpm spec:ready bound-migration-corpus-transport` before archiving.
