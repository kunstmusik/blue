## 1. Reference and implementation

- [x] 1.1 Check Electron toolbar source, styles, licenses and desktop captures. Set the reference priority in AGENTS and OpenSpec.
- [x] 1.2 Update GPUI transport styling, responsive geometry and project time formatting. Preserve history, unavailable actions and failure feedback.
- [x] 1.3 Route displaced actions through File, Edit and View. Preserve keyboard access and non-macOS menus.

## 2. Verification

- [x] 2.1 Check the desktop tests with `pnpm rust:ui:test`, formatting, Clippy, build and zoom probe. Run `pnpm rust:verify`, `pnpm test` and `pnpm lint`.
- [x] 2.2 Compare the running Electron and GPUI captures at matching viewport, scale, zoom and state. Record the reference, results, limitations and commands in the desktop evidence and app guide.
- [x] 2.3 Review for regressions and validate with `pnpm spec:check` and `git diff --check`.
