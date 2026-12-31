## 1. Model proof

- [x] 1.1 Check Electron placement and the portable revision, identity and undo rules. Cover a consecutive positive sequence and failures for wrong successors, branches, gaps, grouped publication, replay and stale removal.
- [x] 1.2 Record one revision of typed intent and expose a bounded proof. Validate detached removal, preserved keys, unchanged authored state and refusal of editing and replay on the projection.

## Delivery

- [x] 2.1 Checks — Run focused portable tests, `pnpm rust:verify`, `pnpm test`, `pnpm lint`, `pnpm spec:check` and `git diff --check`. Record any unavailable checks.
- [x] 2.2 Licensing — Verify original code and unchanged dependencies, notices and distribution.
- [x] 2.3 Review — Resolve independent findings on branch identity, memory bounds, projection isolation, replay and new Node or helper dependencies. Repeat affected checks.
- [x] 2.4 Evidence — Update `openspec/specs/project-editing/evidence.md` with results and limitations. Keep Score publication and audio evidence separate.
