## 1. Implementation

- [x] 1.1 Capture the Electron behavior and visual reference for clip transfers.
- [x] 1.2 Transfer eligible library SoundObjects and root Track placements to bins, move or copy bins, and place clips and finite scene passes back at an explicit Score beat. Reject conflicts before publication.
- [x] 1.3 Resolve the source and target at commit. Use independent copies with new identities and one atomic history entry per transfer. Preserve intentional references and isolate SQLite writes. Cancel stale drags and previews on replacement.
- [x] 1.4 Test native and WASM edits, rejected stale targets, history and reload.

## Delivery

- [x] 2.1 Checks — Run `pnpm rust:verify`, `pnpm rust:ui:verify`, `pnpm spec:check` and `git diff --check`.
- [x] 2.2 Licensing — Recheck license scope, provenance, dependencies and notices.
- [x] 2.3 Review — Request independent adversarial review, fix findings and rerun checks.
- [x] 2.4 Evidence — Record checks and limits in `openspec/specs/project-editing/evidence.md` and `openspec/specs/desktop-workbench/evidence.md`.
- [x] 2.5 Visual — Compare matched Electron and GPUI screenshots at both sizes and record differences.
