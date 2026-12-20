## 1. Compatibility

- [x] 1.1 Reproduce the original failure and identify the historical TypeScript and Java behavior.
- [x] 1.2 Apply the precise SL-H10 rule in the reusable PianoRoll reader.
- [x] 1.3 Check original and canonical saves, non-default tuning, warning paths, conflicts and atomic rejection.

## Delivery

- [x] 2.1 Checks — Run `pnpm rust:test --test piano_roll historical_scale`, `pnpm rust:verify` for native and WASM parity against live TypeScript, and `pnpm spec:check`.
- [x] 2.2 Licensing — Verify provenance and unchanged dependency and distribution scope.
- [x] 2.3 Review — Review the integrated work independently and rerun checks for any fixes.
- [x] 2.4 Evidence — Record input provenance, verification and remaining limits in `openspec/specs/project-xml/evidence.md`.
