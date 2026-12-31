## 1. Fixes

- [x] 1.1 Restore committed Send amounts after a refused preview write with the bounded retry, and cover the refusal, race and limit cases.
- [x] 1.2 Record applied Send amounts for a superseded routing revision and cover a later restore.
- [x] 1.3 Keep meter layouts matched to a powered session after input edits, and cover the cases that must not match.
- [x] 1.4 Drain queued meter frames at transitions and discard the window of an observation that starts a new pass, with scripted peer and pass tests.

## 2. Tests and records

- [x] 2.1 Replace metering tests that use a disabled mixer with metered selection, launcher and generation tests, and rename the rest.
- [x] 2.2 Document that the engine lets a routing control replace Send automation, on `write_mixer_routing_control` and in evidence.
- [x] 2.3 Correct the evidence, parity and roadmap statements about shared meter scope, test coverage and the frame ceiling.

## Delivery

- [x] 3.1 Checks — Passed `pnpm rust:ui:verify` (1,340 passed, 0 failed, 62 ignored), `pnpm rust:verify` with 38 host CSD comparisons on Native Rust, Node WASM and Chromium WASM, `pnpm test:governance` (25 of 25), the scripted ZeroMQ peers and 12 opt-in real-engine tests. One opt-in test needs a Blue Engine from before Phase 71 and was not run against one.
- [x] 3.2 Licensing — Original Rust inside the GPL-3.0-or-later scope with no new dependency, asset or C++ change.
- [x] 3.3 Review — An independent Opus 5.6 reviewer found one code gap, three inaccurate spec statements and one unreachable path. All were fixed and retested, and the second round reported no actionable findings.
- [x] 3.4 Evidence — Corrected `openspec/specs/host-execution/evidence.md`, `openspec/specs/desktop-workbench/evidence.md` and `openspec/specs/csd-generation/evidence.md`, plus the parity inventory and roadmap.
