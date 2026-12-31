## 1. Reviewed exchange

- [x] 1.1 Extend the parity owner's `rust/parity/bundled-exchange.mjs` and project suite with source guards, two instrument edits, inverse replay, stale patch rejection, canonical reload, diagnostics and complete CSD comparisons.
- [x] 1.2 Extend the opt-in `rust/parity/exchange-audio.mjs` batch with reviewed disk digests and channel measurements. Test drift, silence and incorrect edits without audio.

## Delivery

- [x] 2.1 Checks — Run focused Node tests, `pnpm rust:parity --target all --fixture 'bundled exchange'`, `pnpm rust:verify`, the opt-in offline exchange, scoped formatting and lint, `pnpm spec:check` and `git diff --check`. Separate unrun targets and physical playback.
- [x] 2.2 Licensing — Verify unchanged example, distribution, license and notice boundaries.
- [x] 2.3 Review — Independently review the integrated change, source and rendering gates, history, new Node requirements and expanded helper responsibilities. Resolve findings and repeat affected checks.
- [x] 2.4 Evidence — Update `openspec/specs/csd-generation/evidence.md` with measured results and gaps. Reconcile the parity inventory and roadmap.
