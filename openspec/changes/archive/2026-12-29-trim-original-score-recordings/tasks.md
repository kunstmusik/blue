## Implementation

- [x] 1.1 Reproduce the Phase 332 overrun and cover streamed mono and stereo entry, adjacent events and unaffected reader paths.
- [x] 1.2 Gate the TypeScript stream, review generated differences and update only the affected pins.
- [x] 1.3 Verify the complete original and edited stereo outputs including the last selected sample and padding.

## Delivery

- [x] 2.1 Checks — Run focused TypeScript tests, `node rust/parity/welcome-exchange.mjs verify`, `pnpm spec:check` and `git diff --check`.
- [x] 2.2 Licensing — Verify existing licenses, unchanged notices and no new dependencies.
- [x] 2.3 Review — Independently review integrated playback, permissions and pin changes, resolve findings and rerun affected checks.
- [x] 2.4 Evidence — Update `openspec/specs/desktop-workbench/evidence.md` with reviewed CSD changes, measured output and limits.
