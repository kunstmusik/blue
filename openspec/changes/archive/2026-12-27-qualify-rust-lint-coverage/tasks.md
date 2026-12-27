## Implementation

- [x] 1.1 Exercise both workspaces with `clippy::undocumented_unsafe_blocks` and `clippy::dbg_macro` on available hosts. Include physical MIDI, desktop test targets and optional features. Review actual CI jobs and leave unqualified combinations visible.
- [x] 1.2 Distinguish direct trials from ordinary CI and simulated devices. Require Linux and Windows qualification before enabling permanent enforcement. Preserve the existing macOS, Linux and Windows jobs.

## Delivery

- [x] 2.1 Checks — Record the exact commands, revisions, operating systems and any pending Windows validation. Check the published run for regressions separately. Run `pnpm spec:check` and `git diff --check`.
- [x] 2.2 Licensing — Check scope and continued attribution.
- [x] 2.3 Review — Resolve independent review findings and repeat affected checks.
- [x] 2.4 Evidence — Record results and limitations in `openspec/specs/rust-development/evidence.md` and update the roadmap.
