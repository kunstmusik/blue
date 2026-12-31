## Implementation

- [x] 1.1 Recreate a writer input at 9a56ed36af. Verify the field belongs to the channel and that gain depends on dB and automation alone.
- [x] 1.2 Round-trip with the maintained TypeScript reader. Cover non-unity, unity, missing and conflicting values, atomic failure, edit history and both CSD profiles.

## Delivery

- [x] 2.1 Checks — Run focused tests, `pnpm rust:verify`, pnpm test, pnpm lint, pnpm spec:check and git diff --check.
- [x] 2.2 Licensing — Check provenance, unchanged distributions and notices.
- [x] 2.3 Review — Obtain independent adversarial review of data loss, conflicts, history, coverage, new Node requirements and expanded helper responsibilities. Resolve findings and rerun affected checks.
- [x] 2.4 Evidence — Update `openspec/specs/project-xml/evidence.md` and the migration disposition. Run `pnpm spec:ready retain-historical-mixer-volume` before archive.
