## Implementation

- [x] 1.1 Reuse the reviewed exchange and reject input, XML, profile and disk digest mismatches before any engine execution.
- [x] 1.2 Compare offline PCM for both edits, timing and channel activity. Keep outputs disposable and document the opt-in command.

## Delivery

- [x] 2.1 Checks — Run `node --test rust/parity/exchange-measurements.test.mjs`, filtered exchange comparisons, the opt-in offline comparison, the existing audio check, scoped lint and formatting, `pnpm spec:check` and `git diff --check`. Verify failure on changed, silent and unchanged inputs.
- [x] 2.2 Licensing — Confirm example provenance and unchanged notices, dependencies and distribution.
- [x] 2.3 Review — Obtain independent adversarial review of gating, output measurement, execution limits and cleanup. Resolve findings and rerun affected checks.
- [x] 2.4 Evidence — Update `openspec/specs/csd-generation/evidence.md` and openspec/electron-parity.md with measured results, platform and remaining limitations.
