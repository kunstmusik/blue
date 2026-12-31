## Implementation

- [x] 1.1 Use ordinary Rust module paths for the library conflict helper, BlueX7 diagram data and launcher refresh tests. Keep one shared host audio fixture and document its integration test path.
- [x] 1.2 Preserve module visibility, test names, generated references and all diagram content. Check for references before moving files.

## Delivery

- [x] 2.1 Checks — Compare test discovery and file content. Run `pnpm rust:ui:verify` and the affected portable tests. Run `pnpm spec:check` and `git diff --check`.
- [x] 2.2 Licensing — Check scope and continued attribution.
- [x] 2.3 Review — Resolve independent review findings and repeat affected checks.
- [x] 2.4 Evidence — Record results and limitations in `openspec/specs/rust-development/evidence.md` and update the roadmap.
