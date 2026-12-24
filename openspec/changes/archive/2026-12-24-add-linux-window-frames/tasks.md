## 1. Windows

- [x] 1.1 Show a title bar in every window that reports client decorations.
- [x] 1.2 Remove the menu row from floated panels and keep their shortcuts.
- [x] 1.3 Remove the two compiler warnings of the Linux build.
- [x] 1.4 Resize a window from its sides and corners.

## Delivery

- [x] 2.1 Checks — Passed `pnpm rust:ui:verify`, `pnpm rust:verify` and `pnpm test:governance` at `9e3592a1b`; the project owner verified side and corner resizing on Linux on 2026-12-24 (Windows build/run remains unverified).
- [x] 2.2 Visual — Compared GPUI title bar and floated panel layout against Electron `workbench-window-manager.ts` (`fff17d9bf`) using macOS captures with forced client decorations and owner inspection of live Linux resizing; matched live Linux/Electron screenshots of the floated panel and native buttons remain a follow-up check.
- [x] 2.3 Licensing — Confirm that no dependency, asset or C++ source changed.
- [x] 2.4 Review — Obtain an independent adversarial review, resolve findings and rerun affected tests.
- [x] 2.5 Evidence — Updated `openspec/specs/desktop-workbench/evidence.md` and the window rows in `openspec/electron-parity.md`.
